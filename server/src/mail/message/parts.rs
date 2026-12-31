//! The structure IMAP tells about a message, and the text of its parts.
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub number: String,
    pub kind: String,
    pub name: Option<String>,
    pub size: u64,
    pub cid: Option<String>,
    pub disposition: Option<String>,
    pub encode: String,
    pub charset: String,
}
/// Parameters ("NAME" "x" "CHARSET" "utf-8") read back like a real header: so names split up or
/// in other alphabets (RFC 2231, 2047) are decoded the same way as in whole messages.
pub(super) fn parameter(l: Option<&V>, name: &str) -> Option<String> {
    let l = l?.list()?;
    let mut h = b"Content-Type: x/y".to_vec();
    for c in l.chunks_exact(2) {
        let (k, v) = (c[0].bytes()?, c[1].bytes().unwrap_or_default());
        if !k.iter().all(|c| c.is_ascii_graphic() && *c != b';' && *c != b'=') {
            continue;
        }
        h.extend([b";\r\n ", k, b"="].concat());
        let bare = k.ends_with(b"*");
        if !bare {
            h.push(b'"')
        }
        for &b in v {
            match b {
                b'"' | b'\\' if !bare => h.extend([b'\\', b]),
                b'\r' | b'\n' => {}
                _ => h.push(b),
            }
        }
        if !bare {
            h.push(b'"')
        }
    }
    h.extend(b"\r\n\r\n");
    let m = reader().parse_headers(&h)?;
    let v = m.content_type()?.attribute(name).map(String::from);
    v.filter(|s| !s.is_empty())
}
/// Leaf parts with their IMAP numbers.
pub fn parts(root: &V) -> Vec<Part> {
    fn walk(v: &V, number: String, prof: usize, out: &mut Vec<Part>) {
        let Some(l) = v.list() else { return };
        if prof > 20 || out.len() > 1000 {
            return;
        }
        if l.first().is_some_and(|x| x.list().is_some()) {
            for (i, f) in l.iter().take_while(|x| x.list().is_some()).enumerate() {
                walk(
                    f,
                    if number.is_empty() { format!("{}", i + 1) } else { format!("{number}.{}", i + 1) },
                    prof + 1,
                    out,
                );
            }
            return;
        }
        let s = |i: usize| l.get(i).and_then(V::text).unwrap_or_default();
        let kind = format!("{}/{}", s(0), s(1)).to_lowercase();
        // After the 7 common fields: texts have lines, messages have envelope+structure+lines; then md5 and disposition.
        let extra = if kind.starts_with("text/") {
            8
        } else if kind == "message/rfc822" {
            10
        } else {
            7
        };
        let disp = l.get(extra + 1).and_then(V::list);
        let encode = s(5).to_lowercase();
        let size = l.get(6).and_then(V::number).unwrap_or(0);
        out.push(Part {
            number: if number.is_empty() { "1".into() } else { number },
            name: parameter(disp.and_then(|d| d.get(1)), "filename").or_else(|| parameter(l.get(2), "name")),
            charset: parameter(l.get(2), "charset").unwrap_or_default(),
            // base64: lines of 76 characters + CRLF, 4 characters every 3 bytes.
            size: if encode == "base64" { size * 76 / 78 * 3 / 4 } else { size },
            cid: l.get(3).and_then(V::text).map(|c| normal_cid(&c)).filter(|c| !c.is_empty()),
            disposition: disp
                .and_then(|d| d.first()?.text())
                .map(|d| d.to_lowercase())
                .filter(|d| d == "inline" || d == "attachment"),
            kind,
            encode,
        });
    }
    let mut out = vec![];
    walk(root, String::new(), 0, &mut out);
    out
}
pub struct PartPlan {
    pub html: Vec<Part>,
    pub text: Vec<Part>,
    pub attachments: Vec<Part>,
}
pub fn plan(s: &V) -> PartPlan {
    let mut p = PartPlan { html: vec![], text: vec![], attachments: vec![] };
    for x in parts(s) {
        if x.body("text/html") {
            p.html.push(x)
        } else if x.body("text/plain") {
            p.text.push(x)
        } else {
            p.attachments.push(x)
        }
    }
    p
}
/// Up to this size, a plain text that also exists as HTML isn't trusted.
const DUBIOUS_TEXT: u64 = 80;
/// Part to take the preview from: the plain text, which says at once what the message says. Some senders leave only a
/// placeholder there ("TEXT_FORMAT_BODY"): when it's that short its HTML version counts, and if it was a true text it says the same.
pub fn preview_part(s: &V) -> Option<Part> {
    let p = plan(s);
    let html = p.html.into_iter().next();
    let Some(text) = p.text.into_iter().next() else { return html };
    match html {
        Some(html) if text.size <= DUBIOUS_TEXT && same_words(s, &text, &html) => Some(html),
        _ => Some(text),
    }
}
/// Whether the two are versions of the same text, and not one after the other: `html` is inside the "alternative" that holds `text`.
fn same_words(root: &V, text: &Part, html: &Part) -> bool {
    let parent = text.number.rsplit_once('.').map_or("", |x| x.0);
    let mut holder = Some(root);
    for n in parent.split('.').filter(|n| !n.is_empty()) {
        holder = holder.and_then(V::list).and_then(|l| l.get(n.parse::<usize>().ok()?.checked_sub(1)?));
    }
    let kind = holder.and_then(V::list).and_then(|l| l.iter().find(|x| x.list().is_none())).and_then(V::text);
    kind.is_some_and(|k| k.eq_ignore_ascii_case("alternative"))
        && (parent.is_empty() || html.number.starts_with(&format!("{parent}.")))
}

/// Removes the transfer encoding, even from a piece cut in half.
pub fn decode(b: &[u8], encode: &str) -> Vec<u8> {
    match encode {
        "base64" => {
            use base64::{
                Engine,
                alphabet::STANDARD,
                engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
            };
            let clean: Vec<u8> =
                b.iter().copied().filter(|c| c.is_ascii_alphanumeric() || *c == b'+' || *c == b'/').collect();
            let n = clean.len() - usize::from(clean.len() % 4 == 1);
            GeneralPurpose::new(
                &STANDARD,
                GeneralPurposeConfig::new()
                    .with_decode_padding_mode(DecodePaddingMode::Indifferent)
                    .with_decode_allow_trailing_bits(true),
            )
            .decode(&clean[..n])
            .unwrap_or_default()
        }
        "quoted-printable" => {
            let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
            while i < b.len() {
                if b[i] != b'=' {
                    out.push(b[i]);
                    i += 1;
                    continue;
                }
                let hex = |c: Option<&u8>| c.and_then(|c| (*c as char).to_digit(16));
                if let (Some(x), Some(y)) = (hex(b.get(i + 1)), hex(b.get(i + 2))) {
                    out.push((x * 16 + y) as u8);
                    i += 3;
                } else if b[i + 1..].starts_with(b"\r\n") {
                    i += 3
                } else if b.get(i + 1) == Some(&b'\n') {
                    i += 2
                } else {
                    if i + 3 < b.len() {
                        out.push(b'=')
                    }
                    i += 1
                }
            }
            out
        }
        _ => b.to_vec(),
    }
}
pub fn text(b: &[u8], charset: &str) -> String {
    let c = if charset.is_empty() || charset.eq_ignore_ascii_case("us-ascii") { "utf-8" } else { charset };
    mail_parser::decoders::charsets::decode(c.as_bytes(), b).into_owned()
}
/// Characters of text in a list row: enough for the five lines one can choose in the settings.
pub(super) const PREVIEW: usize = 320;
pub fn preview(b: &[u8], p: &Part) -> String {
    words_only(&text_of(b, p)).chars().take(PREVIEW).collect()
}
/// The readable text of a part, even cut in half, on one line and without quotes.
pub fn text_of(b: &[u8], p: &Part) -> String {
    let mut t = text(&decode(b, &p.encode), &p.charset);
    if p.kind == "text/html" {
        if let Some(a) = t.rfind('<')
            && !t[a..].contains('>')
        {
            t.truncate(a)
        }
        // A <style> cut in half must not end up in the preview.
        let b = t.to_ascii_lowercase();
        if let Some(a) = b.rfind("<style")
            && !b[a..].contains("</style")
        {
            t.truncate(a)
        }
        t = html_to_text(&t);
    }
    one_row(&t)
}
/// On one line, without quotes and without the invisible fillers of newsletters, also when they come written out ("&zwnj;"):
/// some senders put them in the plain text too, or encode them twice.
pub fn one_row(t: &str) -> String {
    static ENTITY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)&(?:amp;)*(zwnj|zwj|nbsp|shy|lrm|rlm|ensp|emsp|thinsp|hairsp|numsp|wj|zerowidthspace|nobreak|#0*(?:160|173|847|6158|819[2-9]|820[0-7]|8288|65279)|#x0*(?:a0|ad|34f|180e|200[0-9a-f]|2060|feff));|&(?:#x?|z|zw|zwn|zwnj|zwj|nb|nbs|nbsp|s|sh|shy)?$").expect("regex")
    });
    static WRITTEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"&(amp|quot|apos|#39|#0*34|euro|rsquo|lsquo|rdquo|ldquo|hellip|ndash|mdash|agrave|egrave|eacute|igrave|ograve|ugrave);").expect("regex")
    });
    let t = t.lines().filter(|l| !l.trim_start().starts_with('>')).collect::<Vec<_>>().join(" ");
    let t = ENTITY.replace_all(&t, " ");
    let t = WRITTEN.replace_all(&t, |c: &regex::Captures| html_to_text(&c[0]));
    // The invisible fillers of newsletters say nothing.
    t.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '\u{200b}'..='\u{200f}' | '\u{34f}' | '\u{ad}' | '\u{feff}' | '\u{180e}' | '\u{2060}' | '\u{fffd}'
            )
    })
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" ")
}

/// Only the words, for the rows of the lists and for notifications: tags written in the plain text or encoded twice, addresses
/// between brackets, names of pictures and lines of dashes say nothing there. Of an address written by itself the site stays.
/// The open message, the rules and the one-time codes don't pass through here.
pub fn words_only(t: &str) -> String {
    static STREET: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
        [
            // Styles, scripts and comments with what they hold; tags inside a word, then the others, also cut in half at the end.
            (r#"(?is)<!--.*?(?:-->|$)|<(?:style\b.*?(?:</style\s*>|$)|script\b.*?(?:</script\s*>|$)|head\b.*?(?:</head\s*>|$)|title\b.*?(?:</title\s*>|$))|<[!?][a-z\[][^<>]*>"#, " "),
            (r#"(?i)</?(?:b|i|u|em|strong|font|span|sup|sub|small|big)(?:\s[^<>]*)?/?>"#, ""),
            (r#"(?i)</?(?:html|body|head|meta|link|base|div|p|br|hr|a|img|table|tbody|thead|tfoot|tr|td|th|center|h[1-6]|ul|ol|li|dl|dt|dd|pre|code|blockquote|section|article|header|footer|main|nav|figure|figcaption|picture|source|video|button|form|input|label|map|area|abbr|address|cite|del|ins|s|strike|mark|wbr|o:p|v:[a-z]+|w:[a-z]+)(?:\s[^<>]*)?/?>|</?[a-z][a-z0-9:]*\s+[a-z-]+\s*=[^<>]*$|</[a-z]*$"#, " "),
            // "[words](address)", "[image: name]", "(address)".
            (r#"\[([^\[\]]{1,300})\]\(\s*(?:https?://|mailto:|www\.)[^\s()]*(?:\([^\s()]*\)[^\s()]*)*\s*(?:\)|$)"#, "$1"),
            (r#"(?i)\[(?:image|immagine|bild|cid|img)\s*:[^\[\]]*(?:\]|$)"#, " "),
            (r#"(?i)\(\s*(?:https?://|mailto:|tel:|www\.)[^\s()]*(?:\([^\s()]*\)[^\s()]*)*\s*(?:\)|$)|\[\s*(?:https?://|mailto:|tel:|www\.)[^\s\[\]]*\s*(?:\]|$)|<\s*(?:https?://|mailto:|tel:|www\.)[^\s<>]*\s*(?:>|$)"#, " "),
        ]
        .map(|(r, with)| (Regex::new(r).expect("regex"), with))
        .into()
    });
    static BARE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)https?://(?:[^\s/@]*@)?(?:www\.)?([^\s/?#<>()\[\]"']+)[^\s<>()\[\]"']*"#).expect("regex")
    });
    static DECORATIONS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
        [
            (r#"(^|[\s(])\*{1,2}([^*\s](?:[^*]*[^*\s])?)\*{1,2}"#, "$1$2"),
            (r#"[-_=*~#•·–—|+]{3,}|\(\s*\)|\[\s*\]|<\s*>"#, " "),
            (r#"\s+([.,;])(\s|$)"#, "$1$2"),
        ]
        .map(|(r, with)| (Regex::new(r).expect("regex"), with))
        .into()
    });
    let mut t = t.to_string();
    for (r, with) in STREET.iter() {
        t = r.replace_all(&t, *with).into_owned()
    }
    t = BARE
        .replace_all(&t, |c: &regex::Captures| {
            let punctuation = |x: &char| matches!(x, '.' | ',' | ';' | ':' | '!' | '?');
            c[1].trim_end_matches(|x| punctuation(&x))
                .chars()
                .chain(c[0].chars().last().filter(punctuation))
                .collect::<String>()
        })
        .into_owned();
    for (r, with) in DECORATIONS.iter() {
        t = r.replace_all(&t, *with).into_owned()
    }
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// For notifications, after `words_only`: only what was written in this message, without the one quoted below. It begins with
/// "Il … ha scritto:" and the like, with a year or a time in it, or with Outlook's headers. All quote: as it is, better than nothing.
pub fn without_quote(t: &str) -> &str {
    static QUOTED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?is)(?:^|\s)(?:il|on|am|le|el|op|(?:lun|mar|mer|gio|ven|sab|dom|mon|tue|wed|thu|fri|sat|sun|die|mit|don|fre|sam|son)[^\s\d]{0,7})\s.{0,200}?(?:\d{4}|\d{1,2}[:.]\d{2}).{0,200}?(?:ha scritto|wrote|a écrit|escribió|schreef|schrieb[^:]{0,150})\s*:",
            r"|(?:^|\s)(?:(?:original message|messaggio originale|ursprüngliche nachricht)\s+)?(?:da|from|von):\s.{0,250}?\s(?:inviato|data|sent|date|gesendet|datum):"
        ))
        .expect("regex")
    });
    let own_text = QUOTED.find(t).map_or(t, |m| &t[..m.start()]).trim();
    if own_text.is_empty() { t } else { own_text }
}

/// The one-time code in a message, if there is one.
pub fn code(subject: &str, text: Option<&str>, html: Option<&str>) -> Option<String> {
    const MAX_HTML: usize = 200_000;
    let t = match (text.filter(|t| !t.trim().is_empty()), html) {
        (Some(t), _) => t.to_string(),
        (None, Some(h)) => html_to_text(&h[..h.floor_char_boundary(MAX_HTML)]),
        _ => String::new(),
    };
    crate::codes::find(subject, &t)
}

impl Part {
    pub(super) fn body(&self, kind: &str) -> bool {
        self.kind == kind && self.name.is_none() && self.disposition.as_deref() != Some("attachment")
    }
    pub fn true_attachment(&self) -> bool {
        self.disposition.as_deref() == Some("attachment")
            || self.kind == "message/rfc822"
            || self.name.is_some()
                && !(self.disposition.as_deref() == Some("inline") && self.kind.starts_with("image/"))
    }
}
