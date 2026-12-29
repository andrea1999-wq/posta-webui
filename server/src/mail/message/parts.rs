//! The structure IMAP tells about a message, and the text of its parts.
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Parte { pub numero: String, pub tipo: String, pub nome: Option<String>, pub misura: u64, pub cid: Option<String>, pub disposizione: Option<String>, pub codifica: String, pub charset: String }
/// Parameters ("NAME" "x" "CHARSET" "utf-8") read back like a real header: so names split up or
/// in other alphabets (RFC 2231, 2047) are decoded the same way as in whole messages.
pub(super) fn parametro(l: Option<&V>, nome: &str) -> Option<String> {
    let l = l?.lista()?;
    let mut h = b"Content-Type: x/y".to_vec();
    for c in l.chunks_exact(2) {
        let (k, v) = (c[0].byte()?, c[1].byte().unwrap_or_default());
        if !k.iter().all(|c| c.is_ascii_graphic() && *c != b';' && *c != b'=') { continue }
        h.extend([b";\r\n ", k, b"="].concat());
        let nudo = k.ends_with(b"*");
        if !nudo { h.push(b'"') }
        for &b in v { match b { b'"' | b'\\' if !nudo => h.extend([b'\\', b]), b'\r' | b'\n' => {} _ => h.push(b) } }
        if !nudo { h.push(b'"') }
    }
    h.extend(b"\r\n\r\n");
    let m = lettore().parse_headers(&h)?;
    let v = m.content_type()?.attribute(nome).map(String::from);
    v.filter(|s| !s.is_empty())
}
/// Leaf parts with their IMAP numbers.
pub fn parti(radice: &V) -> Vec<Parte> {
    fn giro(v: &V, numero: String, prof: usize, out: &mut Vec<Parte>) {
        let Some(l) = v.lista() else { return };
        if prof > 20 || out.len() > 1000 { return }
        if l.first().is_some_and(|x| x.lista().is_some()) {
            for (i, f) in l.iter().take_while(|x| x.lista().is_some()).enumerate() {
                giro(f, if numero.is_empty() { format!("{}", i + 1) } else { format!("{numero}.{}", i + 1) }, prof + 1, out);
            }
            return;
        }
        let s = |i: usize| l.get(i).and_then(V::testo).unwrap_or_default();
        let tipo = format!("{}/{}", s(0), s(1)).to_lowercase();
        // After the 7 common fields: texts have lines, messages have envelope+structure+lines; then md5 and disposition.
        let extra = if tipo.starts_with("text/") { 8 } else if tipo == "message/rfc822" { 10 } else { 7 };
        let disp = l.get(extra + 1).and_then(V::lista);
        let codifica = s(5).to_lowercase();
        let misura = l.get(6).and_then(V::numero).unwrap_or(0);
        out.push(Parte {
            numero: if numero.is_empty() { "1".into() } else { numero },
            nome: parametro(disp.and_then(|d| d.get(1)), "filename").or_else(|| parametro(l.get(2), "name")),
            charset: parametro(l.get(2), "charset").unwrap_or_default(),
            // base64: lines of 76 characters + CRLF, 4 characters every 3 bytes.
            misura: if codifica == "base64" { misura * 76 / 78 * 3 / 4 } else { misura },
            cid: l.get(3).and_then(V::testo).map(|c| norma_cid(&c)).filter(|c| !c.is_empty()),
            disposizione: disp.and_then(|d| d.first()?.testo()).map(|d| d.to_lowercase()).filter(|d| d == "inline" || d == "attachment"),
            tipo, codifica,
        });
    }
    let mut out = vec![];
    giro(radice, String::new(), 0, &mut out);
    out
}
pub struct Piano { pub html: Vec<Parte>, pub testo: Vec<Parte>, pub allegati: Vec<Parte> }
pub fn piano(s: &V) -> Piano {
    let mut p = Piano { html: vec![], testo: vec![], allegati: vec![] };
    for x in parti(s) {
        if x.corpo("text/html") { p.html.push(x) } else if x.corpo("text/plain") { p.testo.push(x) } else { p.allegati.push(x) }
    }
    p
}
/// Part to take the preview from.
pub fn parte_anteprima(s: &V) -> Option<Parte> {
    let p = piano(s);
    p.testo.into_iter().next().or(p.html.into_iter().next())
}

/// Removes the transfer encoding, even from a piece cut in half.
pub fn decodifica(b: &[u8], codifica: &str) -> Vec<u8> {
    match codifica {
        "base64" => {
            use base64::{Engine, alphabet::STANDARD, engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig}};
            let puliti: Vec<u8> = b.iter().copied().filter(|c| c.is_ascii_alphanumeric() || *c == b'+' || *c == b'/').collect();
            let n = puliti.len() - usize::from(puliti.len() % 4 == 1);
            GeneralPurpose::new(&STANDARD, GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent).with_decode_allow_trailing_bits(true)).decode(&puliti[..n]).unwrap_or_default()
        }
        "quoted-printable" => {
            let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
            while i < b.len() {
                if b[i] != b'=' { out.push(b[i]); i += 1; continue }
                let esa = |c: Option<&u8>| c.and_then(|c| (*c as char).to_digit(16));
                if let (Some(x), Some(y)) = (esa(b.get(i + 1)), esa(b.get(i + 2))) { out.push((x * 16 + y) as u8); i += 3; }
                else if b[i + 1..].starts_with(b"\r\n") { i += 3 } else if b.get(i + 1) == Some(&b'\n') { i += 2 }
                else { if i + 3 < b.len() { out.push(b'=') } i += 1 }
            }
            out
        }
        _ => b.to_vec(),
    }
}
pub fn testo(b: &[u8], charset: &str) -> String {
    let c = if charset.is_empty() || charset.eq_ignore_ascii_case("us-ascii") { "utf-8" } else { charset };
    mail_parser::decoders::charsets::decode(c.as_bytes(), b).into_owned()
}
/// Characters of text in a list row: enough for the five lines one can choose in the settings.
pub(super) const ANTEPRIMA: usize = 320;
pub fn anteprima(b: &[u8], p: &Parte) -> String { solo_parole(&testo_di(b, p)).chars().take(ANTEPRIMA).collect() }
/// The readable text of a part, even cut in half, on one line and without quotes.
pub fn testo_di(b: &[u8], p: &Parte) -> String {
    let mut t = testo(&decodifica(b, &p.codifica), &p.charset);
    if p.tipo == "text/html" {
        if let Some(a) = t.rfind('<') && !t[a..].contains('>') { t.truncate(a) }
        // A <style> cut in half must not end up in the preview.
        let b = t.to_ascii_lowercase();
        if let Some(a) = b.rfind("<style") && !b[a..].contains("</style") { t.truncate(a) }
        t = html_to_text(&t);
    }
    una_riga(&t)
}
/// On one line, without quotes and without the invisible fillers of newsletters, also when they come written out ("&zwnj;"):
/// some senders put them in the plain text too, or encode them twice.
pub fn una_riga(t: &str) -> String {
    static ENTITA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)&(?:amp;)*(zwnj|zwj|nbsp|shy|lrm|rlm|ensp|emsp|thinsp|hairsp|numsp|wj|zerowidthspace|nobreak|#0*(?:160|173|847|6158|819[2-9]|820[0-7]|8288|65279)|#x0*(?:a0|ad|34f|180e|200[0-9a-f]|2060|feff));|&(?:#x?|z|zw|zwn|zwnj|zwj|nb|nbs|nbsp|s|sh|shy)?$").expect("regex"));
    static SCRITTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"&(amp|quot|apos|#39|#0*34|euro|rsquo|lsquo|rdquo|ldquo|hellip|ndash|mdash|agrave|egrave|eacute|igrave|ograve|ugrave);").expect("regex"));
    let t = t.lines().filter(|l| !l.trim_start().starts_with('>')).collect::<Vec<_>>().join(" ");
    let t = ENTITA.replace_all(&t, " ");
    let t = SCRITTE.replace_all(&t, |c: &regex::Captures| html_to_text(&c[0]));
    // The invisible fillers of newsletters say nothing.
    t.split(|c: char| c.is_whitespace() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{34f}' | '\u{ad}' | '\u{feff}' | '\u{180e}' | '\u{2060}' | '\u{fffd}')).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Only the words, for the rows of the lists and for notifications: tags written in the plain text or encoded twice, addresses
/// between brackets, names of pictures and lines of dashes say nothing there. Of an address written by itself the site stays.
/// The open message, the rules and the one-time codes don't pass through here.
pub fn solo_parole(t: &str) -> String {
    static VIA: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| [
        // Styles, scripts and comments with what they hold; tags inside a word, then the others, also cut in half at the end.
        (r#"(?is)<!--.*?(?:-->|$)|<(?:style\b.*?(?:</style\s*>|$)|script\b.*?(?:</script\s*>|$)|head\b.*?(?:</head\s*>|$)|title\b.*?(?:</title\s*>|$))|<[!?][a-z\[][^<>]*>"#, " "),
        (r#"(?i)</?(?:b|i|u|em|strong|font|span|sup|sub|small|big)(?:\s[^<>]*)?/?>"#, ""),
        (r#"(?i)</?(?:html|body|head|meta|link|base|div|p|br|hr|a|img|table|tbody|thead|tfoot|tr|td|th|center|h[1-6]|ul|ol|li|dl|dt|dd|pre|code|blockquote|section|article|header|footer|main|nav|figure|figcaption|picture|source|video|button|form|input|label|map|area|abbr|address|cite|del|ins|s|strike|mark|wbr|o:p|v:[a-z]+|w:[a-z]+)(?:\s[^<>]*)?/?>|</?[a-z][a-z0-9:]*\s+[a-z-]+\s*=[^<>]*$|</[a-z]*$"#, " "),
        // "[words](address)", "[image: name]", "(address)".
        (r#"\[([^\[\]]{1,300})\]\(\s*(?:https?://|mailto:|www\.)[^\s()]*(?:\([^\s()]*\)[^\s()]*)*\s*(?:\)|$)"#, "$1"),
        (r#"(?i)\[(?:image|immagine|bild|cid|img)\s*:[^\[\]]*(?:\]|$)"#, " "),
        (r#"(?i)\(\s*(?:https?://|mailto:|tel:|www\.)[^\s()]*(?:\([^\s()]*\)[^\s()]*)*\s*(?:\)|$)|\[\s*(?:https?://|mailto:|tel:|www\.)[^\s\[\]]*\s*(?:\]|$)|<\s*(?:https?://|mailto:|tel:|www\.)[^\s<>]*\s*(?:>|$)"#, " "),
    ].map(|(r, con)| (Regex::new(r).expect("regex"), con)).into());
    static NUDO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)https?://(?:[^\s/@]*@)?(?:www\.)?([^\s/?#<>()\[\]"']+)[^\s<>()\[\]"']*"#).expect("regex"));
    static FREGI: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| [(r#"(^|[\s(])\*{1,2}([^*\s](?:[^*]*[^*\s])?)\*{1,2}"#, "$1$2"), (r#"[-_=*~#•·–—|+]{3,}|\(\s*\)|\[\s*\]|<\s*>"#, " "), (r#"\s+([.,;])(\s|$)"#, "$1$2")].map(|(r, con)| (Regex::new(r).expect("regex"), con)).into());
    let mut t = t.to_string();
    for (r, con) in VIA.iter() { t = r.replace_all(&t, *con).into_owned() }
    t = NUDO.replace_all(&t, |c: &regex::Captures| {
        let segno = |x: &char| matches!(x, '.' | ',' | ';' | ':' | '!' | '?');
        c[1].trim_end_matches(|x| segno(&x)).chars().chain(c[0].chars().last().filter(segno)).collect::<String>()
    }).into_owned();
    for (r, con) in FREGI.iter() { t = r.replace_all(&t, *con).into_owned() }
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// For notifications, after `solo_parole`: only what was written in this message, without the one quoted below. It begins with
/// "Il … ha scritto:" and the like, with a year or a time in it, or with Outlook's headers. All quote: as it is, better than nothing.
pub fn senza_citazione(t: &str) -> &str {
    static CITATA: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!(
        r"(?is)(?:^|\s)(?:il|on|am|le|el|op|(?:lun|mar|mer|gio|ven|sab|dom|mon|tue|wed|thu|fri|sat|sun|die|mit|don|fre|sam|son)[^\s\d]{0,7})\s.{0,200}?(?:\d{4}|\d{1,2}[:.]\d{2}).{0,200}?(?:ha scritto|wrote|a écrit|escribió|schreef|schrieb[^:]{0,150})\s*:",
        r"|(?:^|\s)(?:(?:original message|messaggio originale|ursprüngliche nachricht)\s+)?(?:da|from|von):\s.{0,250}?\s(?:inviato|data|sent|date|gesendet|datum):")).expect("regex"));
    let suo = CITATA.find(t).map_or(t, |m| &t[..m.start()]).trim();
    if suo.is_empty() { t } else { suo }
}

/// The one-time code in a message, if there is one.
pub fn codice(oggetto: &str, testo: Option<&str>, html: Option<&str>) -> Option<String> {
    const MAX_HTML: usize = 200_000;
    let t = match (testo.filter(|t| !t.trim().is_empty()), html) {
        (Some(t), _) => t.to_string(),
        (None, Some(h)) => html_to_text(&h[..h.floor_char_boundary(MAX_HTML)]),
        _ => String::new(),
    };
    crate::codes::trova(oggetto, &t)
}

impl Parte {
    pub(super) fn corpo(&self, tipo: &str) -> bool { self.tipo == tipo && self.nome.is_none() && self.disposizione.as_deref() != Some("attachment") }
    pub fn vero_allegato(&self) -> bool {
        self.disposizione.as_deref() == Some("attachment") || self.tipo == "message/rfc822"
            || self.nome.is_some() && !(self.disposizione.as_deref() == Some("inline") && self.tipo.starts_with("image/"))
    }
}
