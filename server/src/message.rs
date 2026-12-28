//! Reading messages: headers, body, attachments, IMAP structure, previews.
use crate::{crypto, invoices, imap::values::V, sanitize::{self, Allegata, Fonti, norma_cid, parte_valida, scappa}, types::*};
use mail_parser::{HeaderName, Message, MessageParser, MessagePart, PartKind, decoders::html::html_to_text};
use regex::Regex;
use serde::Serialize;
use std::{collections::HashMap, sync::LazyLock};

/// Past this size the message is opened in pieces: text first, attachments only if needed.
pub const LEGGERO: u64 = 2 * 1024 * 1024;
pub const MAX_CORPO: usize = 8 * 1024 * 1024;
const MAX_INCORPORATA: usize = 5 * 1024 * 1024;

static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^<>\s]+>").unwrap());
static IMMAGINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^image/(png|jpe?g|gif|webp|avif|bmp)$").unwrap());

pub fn lettore() -> MessageParser {
    MessageParser::default().max_depth(50).max_parts(2000)
}
fn indirizzi(l: Option<mail_parser::AddressList<'_>>) -> Vec<Indirizzo> {
    l.map(|l| l.mailboxes().filter_map(|m| Some(Indirizzo { name: m.name().unwrap_or("").into(), address: m.address().filter(|a| !a.is_empty())?.into() })).collect()).unwrap_or_default()
}
/// Raw value of a header, on a single line. If repeated the first, the newest, wins:
/// the ones below may have been written by the sender.
fn grezzo(m: &Message, nome: &str) -> Option<String> {
    let h = m.headers().all(HeaderName::from(nome)).next()?;
    Some(String::from_utf8_lossy(h.raw_value()).split_whitespace().collect::<Vec<_>>().join(" "))
}
fn ids(s: Option<String>) -> Vec<String> {
    s.map(|s| ID.find_iter(&s).map(|m| m.as_str().to_string()).collect()).unwrap_or_default()
}
pub fn filo(m: &Message) -> Filo {
    let mut r = ids(grezzo(m, "References"));
    // The root and the closest ancestors are enough to rebuild the conversation.
    if r.len() > 30 { r.drain(1..r.len() - 29); }
    let id = grezzo(m, "Message-ID");
    Filo { message_id: ids(id.clone()).into_iter().next().or(id).filter(|s| !s.is_empty()), in_reply_to: ids(grezzo(m, "In-Reply-To")).into_iter().next(), references: r }
}
fn data(m: &Message) -> Option<i64> {
    m.date().filter(|d| d.is_valid()).map(|d| d.to_timestamp() * 1000)
}

pub const INTESTAZIONI: &str = "BODY.PEEK[HEADER.FIELDS (DATE FROM TO SUBJECT MESSAGE-ID IN-REPLY-TO REFERENCES LIST-ID LIST-UNSUBSCRIBE PRECEDENCE AUTO-SUBMITTED REPLY-TO AUTHENTICATION-RESULTS)]";

/// What is needed to recognise a list and know how to leave it.
pub const INTESTAZIONI_LISTE: &str = "BODY.PEEK[HEADER.FIELDS (DATE FROM SUBJECT LIST-ID LIST-UNSUBSCRIBE LIST-UNSUBSCRIBE-POST PRECEDENCE AUTO-SUBMITTED AUTHENTICATION-RESULTS)]";

/// Addresses that by their name send newsletters.
static NOTIZIE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(news|newsletter|marketing|promo|promotions?|offers?|offerte|angebote|digest|mailing|campaign)([._+-]|@)|@(news|newsletters?|marketing|promo)\.").unwrap());

/// Account and support addresses, like `help@acct.example.com`. Many services put List-Unsubscribe on everything they
/// send, account mail included: that alone doesn't make it a newsletter, and leaving could mean losing important notices.
/// Real discussion lists say so with List-Id and `Precedence: list`.
fn di_servizio(m: &Message, da: &str) -> bool {
    static SERVIZIO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(help|help-?desk|support|supporto|assistenza|accounts?|acct|verify|verification|login|sign-?in)([._+-][^@]*)?@|@(accounts?|acct)\.[^.@]+\.").unwrap());
    let discussione = m.headers().contains(HeaderName::from("List-Id")) && grezzo(m, "Precedence").is_some_and(|p| p.eq_ignore_ascii_case("list"));
    SERVIZIO.is_match(da) && !NOTIZIE.is_match(da) && !discussione
}

/// Subjects about something the reader did or owns: orders, payments, renewals, access. Sent with a List-Unsubscribe or
/// not, they aren't a newsletter; unless they are selling something.
fn di_conto(oggetto: &str) -> bool {
    static CONTO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(fattur\w+|ricevut[ae]|invoice|receipt|rechnung|quittung|ordine|(your|tuo) order|order (confirm\w*|#?\d+|n)|bestellung|spedi(to|zione)|shipped|shipment|deliver(y|ed)|consegna(to)?|versand\w*|pagament[oi]|payment|zahlung|rinnov\w+|renew(al|ed|s)?|verlänger\w+|scad(e|enza|uto|rà)|expir\w+|läuft ab|password|passwort|verif\w+|bestätig\w+|avviso di sicurezza|security alert|new (login|sign-?in)|nuovo accesso|prenotazione|booking|reservation|buchung|codice|otp)\b").unwrap());
    static VENDITA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\d ?%|\b(scont[oi]|offert[ae]|saldi|sale|gratis|deals?|save|rabatt\w*|angebote?|coupon|promo\w*|newsletter|black friday)\b").unwrap());
    CONTO.is_match(oggetto) && !VENDITA.is_match(oggetto)
}

/// People, notifications or newsletters: decided from the headers automatic senders must add, from the
/// address and from the subject. An address of a program (`updates@`, `no-reply@`) is never a newsletter just for its headers.
fn categoria(m: &Message, da: Option<&Indirizzo>) -> Categoria {
    static ROBOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(^|[._+-])(no-?_?reply|do-?_?not-?_?reply|non-?rispondere|nicht-?antworten|notifications?|notify|notifiche|alerts?|mailer-daemon|postmaster|bounces?|automated|system|service|security|billing|account-?update|updates?|info-?noreply)([._+-]|@|$)").unwrap());
    let ha = |n: &str| m.headers().contains(HeaderName::from(n));
    let precedenza = grezzo(m, "Precedence").unwrap_or_default().to_lowercase();
    let auto = grezzo(m, "Auto-Submitted").is_some_and(|v| !v.to_lowercase().starts_with("no"));
    let da = da.map_or("", |a| a.address.as_str());
    let lista = ha("List-Unsubscribe") || ["bulk", "list"].contains(&precedenza.as_str()) && ha("List-Id");
    let discussione = precedenza == "list" && ha("List-Id");
    if NOTIZIE.is_match(da) || lista && !auto && !ROBOT.is_match(da) && !di_servizio(m, da) && (discussione || !di_conto(m.subject().unwrap_or(""))) {
        Categoria::Newsletter
    } else if auto || ROBOT.is_match(da) || ha("List-Unsubscribe") || ["bulk", "junk", "auto_reply"].contains(&precedenza.as_str()) {
        Categoria::Notification
    } else { Categoria::Person }
}

/// List entry from the headers alone (without flags or preview).
pub fn riepilogo(intestazioni: &[u8], arrivo: Option<i64>, misura: u64, struttura: Option<&V>) -> Riepilogo {
    let vuoto: &[u8] = b"\r\n";
    let m = lettore().parse_headers(intestazioni).or_else(|| lettore().parse_headers(vuoto));
    let mut r = Riepilogo { account_id: String::new(), folder: String::new(), uid: 0, uid_validity: String::new(), filo: Filo::default(), subject: String::new(), from: vec![], to: vec![], date: String::new(),
        snippet: String::new(), seen: false, flagged: false, answered: false, draft: false, has_attachments: struttura.is_some_and(|s| parti(s).iter().any(Parte::vero_allegato)), size: misura,
        category: Categoria::Person, snoozed_until: None, spam: None, topic: None, rispondi_a: None, falso: false, arrivo: arrivo.unwrap_or(0) };
    if let Some(m) = &m {
        r.filo = filo(m);
        r.subject = m.subject().unwrap_or("").to_string();
        r.from = indirizzi(m.from());
        r.to = indirizzi(m.to());
        r.category = categoria(m, r.from.first());
        r.rispondi_a = indirizzi(m.reply_to()).into_iter().next();
        r.falso = !m.headers().contains(HeaderName::from("List-Id")) && r.from.first().and_then(|a| norma_dominio(&a.address))
            .is_some_and(|d| grezzo(m, "Authentication-Results").and_then(|v| esito_scritto(&v, "dmarc", &d)).as_deref() == Some("fail"));
        let d = data(m).or(arrivo).unwrap_or(0);
        r.date = iso(d);
        r.arrivo = arrivo.unwrap_or(d);
    }
    r
}

// ---- IMAP structure (BODYSTRUCTURE) --------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Parte { pub numero: String, pub tipo: String, pub nome: Option<String>, pub misura: u64, pub cid: Option<String>, pub disposizione: Option<String>, pub codifica: String, pub charset: String }
impl Parte {
    fn corpo(&self, tipo: &str) -> bool { self.tipo == tipo && self.nome.is_none() && self.disposizione.as_deref() != Some("attachment") }
    pub fn vero_allegato(&self) -> bool {
        self.disposizione.as_deref() == Some("attachment") || self.tipo == "message/rfc822"
            || self.nome.is_some() && !(self.disposizione.as_deref() == Some("inline") && self.tipo.starts_with("image/"))
    }
}
/// Parameters ("NAME" "x" "CHARSET" "utf-8") read back like a real header: so names split up or
/// in other alphabets (RFC 2231, 2047) are decoded the same way as in whole messages.
fn parametro(l: Option<&V>, nome: &str) -> Option<String> {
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
const ANTEPRIMA: usize = 320;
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

// ---- whole message ----------------------------------------------------------------------------

#[derive(Clone)]
pub struct Allegato { pub nome: Option<String>, pub tipo: String, pub dati: Vec<u8>, pub cid: Option<String>, pub in_linea: bool }

pub struct Letto {
    pub filo: Filo, pub oggetto: String,
    pub da: Vec<Indirizzo>, pub a: Vec<Indirizzo>, pub cc: Vec<Indirizzo>, pub bcc: Vec<Indirizzo>, pub rispondi_a: Vec<Indirizzo>,
    pub data: Option<i64>,
    pub html: Option<String>, pub testo: Option<String>,
    pub allegati: Vec<Allegato>,
    /// First Authentication-Results: the only one written by the server that delivered the message to us.
    pub verifica: Option<String>,
    pub disdetta: Option<Disdetta>,
    pub categoria: Categoria,
}

/// How to stop receiving a newsletter, according to the headers its sender added.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Disdetta {
    /// The server asks by itself, after the user says yes.
    Clic { #[serde(skip)] url: url::Url, host: String },
    /// A message to send.
    Mail { mailto: String },
    /// A page to open.
    Pagina { url: String, host: String },
}
fn disdetta(elenco: &str, un_clic: bool) -> Option<Disdetta> {
    static VOCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<\s*([^<>]{1,4000}?)\s*>").unwrap());
    // A long address may be split over several lines: inside the brackets spaces don't count.
    let voci: Vec<url::Url> = VOCE.captures_iter(elenco).take(10).filter_map(|c| url::Url::parse(&c[1].split_whitespace().collect::<String>()).ok()).collect();
    let web = voci.iter().find(|u| u.scheme() == "https" && matches!(u.host(), Some(url::Host::Domain(_))) && u.username().is_empty() && u.password().is_none());
    let host = |u: &url::Url| u.host_str().map(|h| idna::domain_to_unicode(h).0).unwrap_or_default();
    if un_clic && let Some(u) = web { return Some(Disdetta::Clic { url: u.clone(), host: host(u) }) }
    if let Some(m) = voci.iter().find(|u| u.scheme() == "mailto" && u.path().contains('@')) { return Some(Disdetta::Mail { mailto: m.to_string() }) }
    web.map(|u| Disdetta::Pagina { url: u.to_string(), host: host(u) })
}

fn tipo_di(p: &MessagePart) -> String {
    p.content_type().map(|c| format!("{}/{}", c.ctype(), c.subtype().unwrap_or("octet-stream")).to_lowercase()).unwrap_or_else(|| if p.is_text() { "text/plain".into() } else { "application/octet-stream".into() })
}
/// Body to show: (html, text). If a message alternates HTML and plain text parts (for example
/// a mailing list footer), both go into the HTML version.
fn corpo(p: &MessagePart, prof: usize, allegati: &mut Vec<Allegato>) -> (Option<String>, Option<String>) {
    if prof > 50 { return (None, None) }
    let tipo = tipo_di(p);
    if matches!(p.kind(), PartKind::Multipart) {
        let figli: Vec<_> = p.children().map(|c| corpo(&c, prof + 1, allegati)).collect();
        let unisci = |l: Vec<String>| (!l.is_empty()).then(|| l.join("\n"));
        let testi = unisci(figli.iter().filter_map(|f| f.1.clone()).collect());
        if figli.iter().all(|f| f.0.is_none()) { return (None, testi) }
        let alternative = tipo == "multipart/alternative";
        let html = figli.into_iter().filter_map(|(h, t)| h.or_else(|| t.filter(|_| !alternative).map(|t| format!("<div>{}</div>", scappa(&t).replace('\n', "<br>"))))).collect();
        return (unisci(html), testi);
    }
    let nome = p.attachment_name().map(String::from).filter(|n| !n.is_empty());
    let disp = p.content_disposition().map(|d| d.ctype().to_lowercase());
    if nome.is_none() && disp.as_deref() != Some("attachment") {
        match p.kind() {
            PartKind::Html => return (p.text().map(|t| t.into_owned()), None),
            PartKind::Text if tipo == "text/plain" => return (None, p.text().map(|t| t.into_owned())),
            _ => {}
        }
    }
    allegati.push(Allegato { nome, dati: p.decoded().into_owned(), cid: p.content_id().map(norma_cid).filter(|c| !c.is_empty()), in_linea: disp.as_deref() == Some("inline"), tipo });
    (None, None)
}
pub fn leggi(crudo: &[u8]) -> Letto {
    let vuoto: &[u8] = b"\r\n";
    let m = lettore().parse(crudo).or_else(|| lettore().parse(vuoto));
    let Some(m) = m else { return Letto { filo: Filo::default(), oggetto: String::new(), da: vec![], a: vec![], cc: vec![], bcc: vec![], rispondi_a: vec![], data: None, html: None, testo: None, allegati: vec![], verifica: None, disdetta: None, categoria: Categoria::Person } };
    let mut allegati = vec![];
    let (html, testo) = corpo(&m.root_part(), 0, &mut allegati);
    Letto { categoria: categoria(&m, indirizzi(m.from()).first()), filo: filo(&m), oggetto: m.subject().unwrap_or("").into(), da: indirizzi(m.from()), a: indirizzi(m.to()), cc: indirizzi(m.cc()), bcc: indirizzi(m.bcc()), rispondi_a: indirizzi(m.reply_to()),
        data: data(&m), html, testo, allegati, verifica: grezzo(&m, "Authentication-Results"),
        disdetta: grezzo(&m, "List-Unsubscribe").filter(|_| !indirizzi(m.from()).first().is_some_and(|a| di_servizio(&m, &a.address))).and_then(|l| disdetta(&l, grezzo(&m, "List-Unsubscribe-Post").is_some_and(|p| p.eq_ignore_ascii_case("List-Unsubscribe=One-Click")))) }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VistaAllegato {
    pub index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    pub filename: String, pub mime_type: String, pub size: u64, pub inline: bool, pub content_id: Option<String>,
    /// Page and apps offer to read it as an invoice.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub invoice: bool,
}
pub fn nome_allegato(nome: Option<&str>, tipo: &str, i: usize) -> String {
    // Never paths or control characters in a file name.
    let n: String = nome.unwrap_or("").chars().map(|c| if c.is_control() || matches!(c, '/' | '\\' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') { '_' } else { c }).collect();
    let n = n.trim().trim_start_matches('.').to_string();
    if n.is_empty() { format!("allegato-{}{}", i + 1, if tipo == "message/rfc822" { ".eml" } else { "" }) } else { n }
}
/// A message saved or forwarded as a file.
pub fn e_messaggio(nome: &str, tipo: &str) -> bool { tipo == "message/rfc822" || nome.to_lowercase().ends_with(".eml") }
/// Images the message HTML can use.
pub fn fonti(m: &Letto, da_dopo: Option<&[Parte]>, remote: bool, scaricate: HashMap<String, Option<String>>) -> Fonti {
    let mut cid = HashMap::new();
    for p in da_dopo.unwrap_or_default() {
        if let Some(c) = &p.cid && IMMAGINE.is_match(&p.tipo) && parte_valida(&p.numero) { cid.entry(c.clone()).or_insert(Allegata::Parte(p.numero.clone())); }
    }
    for a in &m.allegati {
        if let Some(c) = &a.cid && IMMAGINE.is_match(&a.tipo) && a.dati.len() <= MAX_INCORPORATA { cid.insert(c.clone(), Allegata::Dati(format!("data:{};base64,{}", a.tipo, crypto::b64(&a.dati)))); }
    }
    Fonti { remote, scaricate, cid, ..Default::default() }
}
/// Attachments to list, without the images already shown in the text.
pub fn allegati(m: &Letto, da_dopo: Option<&[Parte]>, p: Option<&sanitize::Pulito>) -> Vec<VistaAllegato> {
    let usato = |c: &Option<String>| c.as_ref().is_some_and(|c| p.is_some_and(|p| p.cid.contains(c)));
    match da_dopo {
        Some(l) => l.iter().enumerate().map(|(index, x)| VistaAllegato { index, part: Some(x.numero.clone()), filename: nome_allegato(x.nome.as_deref(), &x.tipo, index), mime_type: x.tipo.clone(), size: x.misura,
            inline: x.disposizione.as_deref() == Some("inline") || usato(&x.cid), content_id: x.cid.clone(), invoice: invoices::sembra(x.nome.as_deref().unwrap_or(""), &x.tipo, None) }).collect(),
        None => m.allegati.iter().enumerate().filter(|(_, a)| !usato(&a.cid)).map(|(index, a)| VistaAllegato { index, part: None, filename: nome_allegato(a.nome.as_deref(), &a.tipo, index), mime_type: a.tipo.clone(),
            size: a.dati.len() as u64, inline: a.in_linea, content_id: a.cid.clone(), invoice: invoices::sembra(a.nome.as_deref().unwrap_or(""), &a.tipo, Some(&a.dati)) }).collect(),
    }
}

// ---- domains and DMARC ---------------------------------------------------------------------------

/// Domain in lowercase ASCII form; also accepts "name@domain", "@domain" and "*.domain".
pub fn norma_dominio(s: &str) -> Option<String> {
    let s = s.trim();
    let s = s.rsplit('@').next()?.trim_start_matches("*.").trim_end_matches('.');
    let a = idna::domain_to_ascii(s).ok().filter(|a| !a.is_empty() && a.len() <= 253)?;
    let l: Vec<&str> = a.split('.').collect();
    let ok = |x: &&str| !x.is_empty() && x.len() <= 63 && !x.starts_with('-') && !x.ends_with('-') && x.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-');
    (l.len() >= 2 && l.iter().all(ok) && !l[l.len() - 1].bytes().all(|c| c.is_ascii_digit())).then_some(a)
}
pub fn vista_dominio(d: &str) -> serde_json::Value {
    serde_json::json!({"domain": d, "display": idna::domain_to_unicode(d).0})
}
pub fn dominio_mittente(m: &Letto) -> Option<String> { m.da.first().filter(|a| a.address.contains('@')).and_then(|a| norma_dominio(&a.address)) }
pub fn dominio_permesso(d: &str, elenco: &[String]) -> Option<String> {
    elenco.iter().filter(|a| d == a.as_str() || d.strip_suffix(a.as_str()).is_some_and(|x| x.ends_with('.'))).max_by_key(|a| a.len()).cloned()
}
/// An address or a domain, always written the same way.
pub fn norma_mittente(s: &str) -> Option<String> {
    match s.trim().rsplit_once('@') {
        None => norma_dominio(s),
        Some((n, d)) => (!n.is_empty() && n.len() <= 200 && !n.chars().any(|c| c.is_whitespace() || c.is_control())).then(|| Some(format!("{}@{}", n.to_lowercase(), norma_dominio(d)?)))?,
    }
}
/// The list entry concerning this sender: their address, otherwise the domain.
pub fn mittente_permesso(da: &str, elenco: &[String]) -> Option<String> {
    let da = norma_mittente(da).filter(|a| a.contains('@'))?;
    if elenco.contains(&da) { return Some(da) }
    let domini: Vec<String> = elenco.iter().filter(|x| !x.contains('@')).cloned().collect();
    dominio_permesso(da.rsplit_once('@')?.1, &domini)
}
/// Result of a sender check ("dmarc", "dkim") written by the server that delivered the message, if
/// it concerns this very domain. If the mailbox does no checks, the sender may have written the header.
pub fn esito_verifica(m: &Letto, metodo: &str, dominio: &str) -> Option<String> { esito_scritto(m.verifica.as_ref()?, metodo, dominio) }
fn esito_scritto(verifica: &str, metodo: &str, dominio: &str) -> Option<String> {
    static COMMENTO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\([^()]*\)").unwrap());
    static ESITO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*([a-z]+)\s*=\s*([a-z]+)").unwrap());
    static DA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\bheader\.(from|d|i)\s*=\s*"?([^\s";]+)"#).unwrap());
    // A real header is short; a very long one with a thousand parentheses would keep the processor busy.
    let mut v = verifica.chars().take(8000).collect::<String>();
    loop { let n = COMMENTO.replace_all(&v, " ").into_owned(); if n == v { break } v = n; }
    let dmarc = metodo == "dmarc";
    let l: Vec<String> = v.split(';').skip(1).filter_map(|p| {
        let e = ESITO.captures(p).filter(|c| c[1].eq_ignore_ascii_case(metodo))?;
        let chi = DA.captures_iter(p).find(|c| c[1].eq_ignore_ascii_case("from") == dmarc).and_then(|c| norma_dominio(&c[2]));
        // A signature is valid for the signing domain and those below it.
        let suo = match chi { Some(d) => d == dominio || !dmarc && dominio.strip_suffix(d.as_str()).is_some_and(|x| x.ends_with('.')), None => dmarc };
        suo.then(|| e[2].to_lowercase())
    }).collect();
    // For DMARC the worst counts, for signatures one good one is enough.
    let cerco = if dmarc { "fail" } else { "pass" };
    l.iter().find(|e| *e == cerco).or(l.first()).cloned()
}
/// Did the server that delivered the message mark a forged sender?
pub fn dmarc_fallito(m: &Letto, dominio: &str) -> bool { esito_verifica(m, "dmarc", dominio).as_deref() == Some("fail") }

#[cfg(test)]
mod prove {
    use super::*;
    use crate::imap::values::Lettore;
    #[test]
    fn disiscrizione() {
        let d = |l: &str, p: &str| leggi(format!("From: a@x.it\r\nList-Unsubscribe: {l}\r\n{p}\r\nciao").as_bytes()).disdetta;
        const UN_CLIC: &str = "List-Unsubscribe-Post: List-Unsubscribe=One-Click\r\n";
        assert!(matches!(d("<mailto:via@x.it?subject=x>, <https://x.it/via?\r\n id=1>", UN_CLIC), Some(Disdetta::Clic { url, host }) if url.as_str() == "https://x.it/via?id=1" && host == "x.it"));
        assert_eq!(d("<https://x.it/via>, <mailto:via@x.it?subject=x>", ""), Some(Disdetta::Mail { mailto: "mailto:via@x.it?subject=x".into() }));
        assert!(matches!(d("<https://x.it/via>", ""), Some(Disdetta::Pagina { .. })));
        for l in ["<http://x.it/via>", "<https://127.0.0.1/via>", "<https://a:b@x.it/>", "<javascript:alert(1)>", "https://x.it/senza-parentesi", "<>"] { assert_eq!(d(l, UN_CLIC), None, "{l}") }
    }
    #[test]
    fn strutture() {
        let s = Lettore::tutto(b"(((\"TEXT\" \"PLAIN\" (\"CHARSET\" \"utf-8\") NIL NIL \"7BIT\" 10 1 NIL NIL NIL)(\"TEXT\" \"HTML\" NIL NIL NIL \"BASE64\" 104 2) \"ALTERNATIVE\" (\"BOUNDARY\" \"x\"))(\"IMAGE\" \"PNG\" (\"NAME\" \"a.png\") \"<Foto@X>\" NIL \"BASE64\" 78000 NIL (\"INLINE\" NIL) NIL)(\"APPLICATION\" \"PDF\" NIL NIL NIL \"BASE64\" 4 NIL (\"ATTACHMENT\" (\"FILENAME*0*\" \"utf-8''Fatt%C3%BCra\" \"FILENAME*1*\" \"%20x.pdf\")))(\"MESSAGE\" \"RFC822\" NIL NIL NIL \"7BIT\" 50 (NIL NIL) (\"TEXT\" \"PLAIN\" NIL NIL NIL \"7BIT\" 1 1) 3) \"MIXED\")");
        let p = parti(&s[0]);
        assert_eq!(p.iter().map(|x| x.numero.as_str()).collect::<Vec<_>>(), ["1.1", "1.2", "2", "3", "4"]);
        assert_eq!((p[2].cid.as_deref(), p[2].nome.as_deref(), p[2].misura, p[2].vero_allegato()), (Some("foto@x"), Some("a.png"), 57000, false));
        assert_eq!((p[3].nome.as_deref(), p[3].vero_allegato()), (Some("Fattüra x.pdf"), true));
        assert!(p[4].vero_allegato() && p[4].tipo == "message/rfc822");
        let pi = piano(&s[0]);
        assert_eq!((pi.html.len(), pi.testo.len(), pi.allegati.len()), (1, 1, 3));
        let sola = Lettore::tutto(b"(\"TEXT\" \"PLAIN\" NIL NIL NIL NIL 5 1)");
        assert_eq!(parte_anteprima(&sola[0]).unwrap().numero, "1");
    }
    #[test]
    fn decodifiche_tagliate() {
        assert_eq!(decodifica(b"Y2lhbyBtb25kbw", "base64"), b"ciao mondo");
        assert_eq!(decodifica(b"Y2lh\r\nb", "base64"), b"cia");
        assert_eq!(decodifica(b"citt=C3=A0 =\r\nx=C", "quoted-printable"), "città x".as_bytes().iter().copied().chain(*b"C").collect::<Vec<_>>());
        let p = |t: &str| Parte { numero: "1".into(), tipo: t.into(), nome: None, misura: 0, cid: None, disposizione: None, codifica: "7bit".into(), charset: "utf-8".into() };
        assert_eq!(anteprima(b"<style>a{}</style><p>Ciao <b>Anna</b></p><img src=\"x", &p("text/html")), "Ciao Anna");
        assert_eq!(anteprima("è ".repeat(900).as_bytes(), &p("text/plain")).chars().count(), 320);
        assert_eq!(anteprima(b"<p>Ciao</p><style>a{color:red", &p("text/html")), "Ciao");
        // Fillers written out, in the plain text or encoded twice, and one cut in half at the end.
        assert_eq!(anteprima("BBVA &zwnj; &zwnj;&nbsp;&#847; Buone feste &amp; auguri a te &zw".as_bytes(), &p("text/plain")), "BBVA Buone feste & auguri a te");
        assert_eq!(anteprima(b"<p>BBVA &amp;zwnj; &zwnj; &#8204; Ciao</p>", &p("text/html")), "BBVA Ciao");
        assert_eq!(anteprima(b"Tom & Zoe, R&D; 5 < 6", &p("text/plain")), "Tom & Zoe, R&D; 5 < 6");
        assert_eq!(anteprima("Ok\u{200b}\u{200b} va\n> citato\nbene".as_bytes(), &p("text/plain")), "Ok va bene");
    }
    #[test]
    fn anteprime_di_sole_parole() {
        for (t, atteso) in [
            (r#"Scopri le offerte (https://x.it/a?b=1&c=(2)) di Natale"#, r#"Scopri le offerte di Natale"#),
            (r#"Ciao <https://x.it/a> Anna <mailto:a@b.it>, come va"#, r#"Ciao Anna, come va"#),
            (r#"[image: Logo] Il tuo ordine [https://t.co/aa] è partito"#, r#"Il tuo ordine è partito"#),
            (r#"[Vedi ordine](https://x.it/o/1) entro oggi"#, r#"Vedi ordine entro oggi"#),
            (r#"<div style="a">Ciao <b>An</b>na<br/>bene</div> <a href="https://x.it"#, r#"Ciao Anna bene"#),
            (r#"Guarda https://www.youtube.com/watch?v=1, è bello"#, r#"Guarda youtube.com, è bello"#),
            (r#"Vai su https://example.com."#, r#"Vai su example.com."#),
            (r#"5 < 6 e 7 > 3, ti voglio bene <3"#, r#"5 < 6 e 7 > 3, ti voglio bene <3"#),
            (r#"Tom & Zoe, R&D; 5 < 6"#, r#"Tom & Zoe, R&D; 5 < 6"#),
            (r#"*Novità* ---- ******** 3*4*5 (vedi sotto) :)"#, r#"Novità 3*4*5 (vedi sotto) :)"#),
            (r#"<!DOCTYPE html><html><head><title>x</title><style>a{}</style></head><body>Ciao"#, r#"Ciao"#),
            (r#"<!--[if mso]><p>no</p><![endif]-->Sì"#, r#"Sì"#),
            (r#"Offerta (https://x.it/lungo-tagl"#, r#"Offerta"#),
            (r#"Mario <mario@x.it> ha scritto"#, r#"Mario <mario@x.it> ha scritto"#),
            (r#"Ciao (www.x.it) e chiama (tel:+39055)"#, r#"Ciao e chiama"#),
            (r#"a <b"#, r#"a <b"#),
            (r#"Leggi [1] e (nota)"#, r#"Leggi [1] e (nota)"#),
            (r#"Scrivi x<y"#, r#"Scrivi x<y"#),
        ] { assert_eq!(solo_parole(t), atteso, "{t}") }
        let p = |t: &str| Parte { numero: "1".into(), tipo: t.into(), nome: None, misura: 0, cid: None, disposizione: None, codifica: "7bit".into(), charset: "utf-8".into() };
        assert_eq!(anteprima(b"Ciao Anna,\r\nleggi qui (\r\nhttps://example.com/a?b=c ) e dimmi", &p("text/plain")), "Ciao Anna, leggi qui e dimmi");
        assert_eq!(anteprima(b"<p>Ciao &lt;b&gt;Anna&lt;/b&gt; <a href=\"https://example.com/x\">apri</a></p>", &p("text/html")), "Ciao Anna apri");
        // Rules and codes still see everything.
        assert!(testo_di(b"Vai (https://example.com/a)", &p("text/plain")).contains("https://example.com/a"));
    }
    #[test]
    fn messaggi_interi() {
        let m = leggi(b"From: =?utf-8?q?Ren=C3=A9?= <r@x.it>\r\nSubject: =?iso-8859-1?q?Citt=E0?=\r\nMessage-ID: <a@b>\r\nReferences: <1@x>\r\n <2@x>\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: multipart/alternative; boundary=c\r\n\r\n--c\r\nContent-Type: text/plain\r\n\r\ntesto\r\n--c\r\nContent-Type: text/html\r\n\r\n<p>html</p>\r\n--c--\r\n--b\r\nContent-Type: text/plain\r\n\r\npie<di>pagina\r\n--b\r\nContent-Type: text/plain; name=\"../a.txt\"\r\n\r\nallegato\r\n--b--\r\n");
        assert_eq!((m.oggetto.as_str(), m.da[0].name.as_str(), m.filo.references.len(), m.filo.message_id.as_deref()), ("Città", "René", 2, Some("<a@b>")));
        let h = m.html.as_ref().unwrap();
        assert!(h.contains("<p>html</p>") && h.contains("pie&lt;di&gt;pagina") && !h.contains("testo"), "{h}");
        assert!(m.testo.as_ref().unwrap().starts_with("testo"));
        let l = allegati(&m, None, None);
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].filename, "_a.txt".to_string().replace("_a", "_a"), "{}", l[0].filename);
        for rotto in [&b""[..], b"\xff\xfe", b"Content-Type: multipart/mixed; boundary=\r\n\r\n--"] { leggi(rotto); }
        assert!(leggi(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/mime/latin1.eml")).unwrap()).testo.is_some());
    }
    /// Messages made to block or crash the server. The stack is that of the threads serving requests.
    #[test]
    fn messaggi_bomba() {
        let conta = |nome: String, f: Box<dyn FnOnce() + Send>| {
            let t = std::time::Instant::now();
            std::thread::Builder::new().stack_size(2 * 1024 * 1024).spawn(f).unwrap().join().unwrap();
            println!("{:>7} ms  {nome}", t.elapsed().as_millis());
            assert!(t.elapsed().as_secs() < 20, "{nome}");
        };
        let mime: Vec<(&str, String)> = vec![
            ("multipart annidati", (0..20_000).map(|i| format!("Content-Type: multipart/mixed; boundary=b{i}\r\n\r\n--b{i}\r\n")).collect()), ("rfc822 annidati", "Content-Type: message/rfc822\r\n\r\n".repeat(100_000)),
            ("molte parti", format!("Content-Type: multipart/mixed; boundary=b\r\n\r\n{}", "--b\r\n\r\nx\r\n".repeat(200_000))), ("molte intestazioni", format!("{}\r\nx", "X-A: b\r\n".repeat(300_000))),
            ("destinatari", format!("To: {}\r\n\r\nx", "a <a@b.it>, ".repeat(200_000))), ("gruppi", format!("To: {}\r\n\r\nx", "g: (".repeat(200_000))), ("riferimenti", format!("References: {}\r\n\r\nx", "<a@b> ".repeat(400_000))),
            ("dmarc", format!("From: a@x.it\r\nAuthentication-Results: m; {}{}\r\n\r\nx", "(".repeat(300_000), ")".repeat(300_000))), ("oggetto", format!("Subject: {}\r\n\r\nx", "=?utf-8?q?".repeat(200_000))),
        ];
        for (nome, m) in mime { conta(nome.into(), Box::new(move || { let l = leggi(m.as_bytes()); allegati(&l, None, None); dmarc_fallito(&l, "x.it"); riepilogo(m.as_bytes(), None, 0, None); })) }
    }
    #[test]
    fn categorie() {
        let c = |h: &str| riepilogo(format!("{h}\r\n\r\n").as_bytes(), Some(1), 0, None).category;
        assert_eq!(c("From: Anna <anna@x.it>"), Categoria::Person);
        assert_eq!(c("From: Negozio <ciao@negozio.it>\r\nList-Unsubscribe: <https://x>"), Categoria::Newsletter);
        assert_eq!(c("From: GitHub <notifications@github.com>\r\nList-Unsubscribe: <https://x>\r\nPrecedence: list"), Categoria::Notification);
        assert_eq!(c("From: Banca <no-reply@banca.it>"), Categoria::Notification);
        assert_eq!(c("From: x <x@y.it>\r\nAuto-Submitted: auto-generated"), Categoria::Notification);
        assert_eq!(c("From: newsletter@y.it"), Categoria::Newsletter);
        // An address that sends updates about what one bought, with all the headers of a list.
        let via = "List-Unsubscribe: <https://x>\r\nList-Id: <1.x.example>\r\nPrecedence: bulk";
        assert_eq!(c(&format!("From: updates@m.domini.example\r\n{via}")), Categoria::Notification);
        assert_eq!(c(&format!("From: updates@news.domini.example\r\n{via}")), Categoria::Newsletter);
        for (oggetto, attesa) in [("Your domain expires in 5 days", Categoria::Notification), ("La tua fattura di marzo", Categoria::Notification), ("Rinnova ora: 50% di sconto", Categoria::Newsletter), ("Le novità di marzo", Categoria::Newsletter)] {
            assert_eq!(c(&format!("From: Domini <ciao@domini.example>\r\nSubject: {oggetto}\r\n{via}")), attesa, "{oggetto}");
        }
        assert_eq!(c("Subject: senza mittente"), Categoria::Person);
    }
    /// Account mail isn't a newsletter even with List-Unsubscribe, and doesn't offer to leave; shops and real lists stay as they were.
    #[test]
    fn posta_di_servizio() {
        let e = |h: String| { let t = format!("{h}\r\n\r\n"); (riepilogo(t.as_bytes(), Some(1), 0, None).category, leggi(t.as_bytes()).disdetta.is_some()) };
        let via = "List-Unsubscribe: <https://x.example/via>";
        for da in ["Epic Games <help@acct.epicgames.com>", "support@negozio.example", "Help.IT@negozio.example", "ciao@accounts.negozio.example"] {
            assert_eq!(e(format!("From: {da}\r\n{via}")), (Categoria::Notification, false), "{da}");
            assert_eq!(e(format!("From: {da}\r\n{via}\r\nList-Id: <1.x.example>\r\nPrecedence: bulk")), (Categoria::Notification, false), "{da}");
        }
        for da in ["ciao@negozio.example", "helpful@negozio.example", "ciao@supporters.example", "ciao@account.example", "news@acct.negozio.example"] {
            assert_eq!(e(format!("From: {da}\r\n{via}")), (Categoria::Newsletter, true), "{da}");
        }
        assert_eq!(e(format!("From: help@liste.example\r\n{via}\r\nList-Id: <help.liste.example>\r\nPrecedence: list")), (Categoria::Newsletter, true));
        // A person answering from the support address is still a person.
        assert_eq!(e("From: Anna <support@negozio.example>".into()), (Categoria::Person, false));
    }
    #[test]
    fn mittenti_permessi() {
        assert_eq!(norma_mittente(" Ada@Example.COM ").as_deref(), Some("ada@example.com"));
        for x in ["@example.com", "a b@example.com", "ada@", "ada@localhost", ""] { assert_eq!(norma_mittente(x), None, "{x}") }
        let l = ["ada@example.com".to_string(), "shop.it".to_string()];
        assert_eq!(mittente_permesso("Ada@example.com", &l).as_deref(), Some("ada@example.com"));
        assert_eq!(mittente_permesso("info@news.shop.it", &l).as_deref(), Some("shop.it"));
        for x in ["bob@example.com", "x@falsoshop.it", "example.com"] { assert_eq!(mittente_permesso(x, &l), None, "{x}") }
    }
    #[test]
    fn domini() {
        assert_eq!(norma_dominio("news@News.Example.COM."), Some("news.example.com".into()));
        assert_eq!(norma_dominio("Bücher.example"), Some("xn--bcher-kva.example".into()));
        for d in ["com", "non un dominio", "127.0.0.1", "a..b.it", "", "not_a_domain", "a_b.it"] { assert_eq!(norma_dominio(d), None, "{d}") }
        let l = ["example.com".to_string()];
        assert!(dominio_permesso("news.example.com", &l).is_some() && dominio_permesso("badexample.com", &l).is_none());
        let m = |a: &str| leggi(format!("Authentication-Results: mx; {a}\r\nAuthentication-Results: mx; dmarc=pass\r\nFrom: a@x.it\r\n\r\n").as_bytes());
        assert!(dmarc_fallito(&m("spf=pass; dmarc=fail (p=reject) header.from=x.it"), "x.it"));
        assert_eq!(esito_verifica(&m("dkim=fail header.d=x.it; dkim=pass header.i=@x.it"), "dkim", "news.x.it").as_deref(), Some("pass"));
        assert!(esito_verifica(&m("dkim=pass header.d=altro.it; spf=pass"), "dkim", "x.it").is_none());
        assert!(!dmarc_fallito(&m("dmarc=pass header.from=x.it"), "x.it") && !dmarc_fallito(&m("dmarc=fail header.from=altro.it"), "x.it"));
    }
}
