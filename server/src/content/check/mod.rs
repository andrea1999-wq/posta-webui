//! Check of a message, when it's opened or the user asks: antivirus on attachments (`virus/`, and clamd) and signs of fraud. All on the
//! server, nothing goes to external services and no link is opened. It finds what is known or suspicious: a
//! "clean" message is no guarantee, and the interface says so.
use crate::{
    corrections::Basis,
    crypto,
    message::{self as msg, Read},
    sanitize::Cleaned,
    types::MailAddress,
    virus::{Lists, What},
};
use regex::Regex;
use serde::Serialize;
use std::{collections::HashSet, path::Path, sync::LazyLock, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixStream,
};

mod antivirus;
mod names;
#[cfg(test)]
mod tests;

pub use antivirus::*;
pub(crate) use names::registrable_domain;
use names::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[serde(rename = "ok")]
    Good,
    Info,
    Warning,
    Danger,
}
use Level::*;
#[derive(Clone, Debug, Serialize, serde::Deserialize)]
pub struct Note {
    pub level: Level,
    pub text: String,
    /** To learn from it if the user says it's wrong. It stays on the server. */
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<About>,
}
/// What a warning is about, without its words.
#[derive(Clone, Debug, Default, Serialize, serde::Deserialize)]
pub struct About {
    pub area: String,
    /** The rule of the antivirus, or the kind of file. */
    #[serde(default)]
    pub what: String,
    /** The attachment: its name, and the fingerprint of what it holds. */
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub print: Option<String>,
    /** A known virus, not a suspicion. */
    #[serde(default)]
    pub certain: bool,
}
fn n(level: Level, text: impl Into<String>) -> Note {
    Note { level, text: text.into(), about: None }
}
fn about(l: &mut [Note], a: About) {
    for x in l {
        x.about = Some(a.clone())
    }
}

// ---- sender -----------------------------------------------------------------------------------------------------

/// Did the mailbox write the check results? If it does no checks, the sender may have added the line: it would sit below
/// the mailbox's "Received" and would have to guess its name. This reduces deception, it doesn't rule it out: see the README.
fn written_by_mailbox(headers: &str) -> bool {
    let mut fields: Vec<String> = vec![];
    for r in headers.lines() {
        if r.starts_with([' ', '\t']) {
            if let Some(u) = fields.last_mut() {
                u.push(' ');
                u.push_str(r.trim())
            }
        } else {
            fields.push(r.to_lowercase())
        }
    }
    let Some(k) = fields.iter().position(|c| c.starts_with("authentication-results:")) else { return false };
    let from: Vec<&str> = fields[..k]
        .iter()
        .filter(|c| c.starts_with("received:"))
        .filter_map(|c| c.split_whitespace().skip_while(|p| *p != "by").nth(1))
        .map(|h| h.trim_end_matches([';', '.']))
        .collect();
    // Only the last receiver can write at the very top.
    if !fields[..k].iter().any(|c| c.starts_with("received:")) {
        return true;
    }
    let who = fields[k]["authentication-results:".len()..]
        .split(';')
        .next()
        .unwrap_or("")
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_string();
    // Microsoft doesn't write its own name and starts right away with the results.
    if who.is_empty() || who.contains('=') {
        return from.iter().any(|h| registrable_domain(h) == "outlook.com");
    }
    from.iter().any(|h| h.contains('.') && registrable_domain(h) == registrable_domain(&who))
}
/// True if the mailbox says the sender is genuine.
fn sender(raw: &[u8], m: &Read, out: &mut Vec<Note>) -> bool {
    let Some(d) = msg::sender_domain(m) else {
        out.push(n(Warning, tr!("Il mittente non ha un indirizzo valido.")));
        return false;
    };
    let who = readable(&d);
    if m.from.len() > 1 {
        out.push(n(
            Warning,
            tr!("Il messaggio dichiara più di un mittente: è insolito, e serve anche a confondere i controlli."),
        ))
    }
    let headers = &raw[..raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(raw.len()).min(256 * 1024)];
    // Mail passing through a mailing list often fails the check through no fault of its own.
    let our = written_by_mailbox(&String::from_utf8_lossy(headers));
    let list = headers.to_ascii_lowercase().windows(10).any(|w| w == b"\r\nlist-id:");
    let dmarc = msg::check_outcome(m, "dmarc", &d);
    match dmarc.as_deref() {
        Some("pass") if !our => out.push(n(Info, tr!("Il messaggio dice di essere verificato, ma non risulta che l'abbia scritto la tua casella: non è una prova che arrivi da {0}.", who))),
        Some("pass") => out.push(n(Good, tr!("Il mittente è verificato: secondo la tua casella arriva davvero da {0}.", who))),
        Some("fail") if list => out.push(n(Warning, tr!("Il controllo del mittente è fallito. Può capitare con le liste di discussione, ma non è sicuro che arrivi da {0}.", who))),
        Some("fail") => out.push(n(Danger, tr!("Il controllo del mittente è fallito: probabilmente non arriva da {0}.", who))),
        _ if our && msg::check_outcome(m, "dkim", &d).as_deref() == Some("pass") => {
            out.push(n(Info, tr!("Il messaggio è firmato, ma il dominio del mittente non dice come riconoscere i falsi.")))
        }
        _ => out.push(n(Info, tr!("Non si può dire se arrivi davvero da {0}: la casella non riporta il controllo del mittente.", who))),
    }
    // Google Calendar writes for whoever organises the event, and replies go to them: it's how it works. But anyone can send an
    // invitation this way, so we say who it comes from.
    let real = our && dmarc.as_deref() == Some("pass");
    let invite = m.reply_to.first().filter(|_| real && google_calendar(&m.from[0].address));
    if let Some(r) = invite {
        out.push(n(Info, tr!("È un avviso di Google Calendar per un evento di {0}: Google garantisce l'invio, non chi ha organizzato l'evento.", short(&r.address))))
    }
    out.extend(
        deceptions(&m.from[0], &d, m.reply_to.first().filter(|_| invite.is_none())).into_iter().map(|(l, t)| n(l, t)),
    );
    if let Some(x) = msg::on_behalf_of(&m.from[0]) {
        out.push(n(
            if real { Info } else { Warning },
            tr!(
                "È una busta PEC che {0} dice di aver scritto per conto di {1}. La firma del gestore non è verificata.",
                who,
                short(x)
            ),
        ))
    }
    real
}
pub fn google_calendar(from: &str) -> bool {
    ["calendar-notification@google.com", "calendar-invite@google.com"].contains(&from.trim().to_lowercase().as_str())
}
/// Signs of a sender posing as another, from what it declares. `d`: the domain of `from`.
pub fn deceptions(from: &MailAddress, d: &str, reply_to: Option<&MailAddress>) -> Vec<(Level, String)> {
    let (name, who, mut out) = (from.name.trim(), readable(d), vec![]);
    if let Some(t) = disguised(d) {
        out.push((Danger, tr!("L'indirizzo del mittente è sospetto: {0}.", t)))
    }
    static ADDRESS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)[a-z0-9._%+-]+@([a-z0-9.-]+\.[a-z]{2,})").unwrap());
    // A certified envelope carries two addresses by design: `sender` says so.
    if msg::on_behalf_of(from).is_some() {
    } else if let Some(x) = ADDRESS.captures(name).and_then(|c| msg::normal_domain(&c[1]))
        && registrable_domain(&x) != registrable_domain(d)
    {
        out.push((Danger, tr!("Il nome mostra un indirizzo di {0}, ma il messaggio parte da {1}.", readable(&x), who)));
    } else if let Some(brand) = pretends_to_be(name, d) {
        out.push((Warning, tr!("Si presenta come {0}, ma scrive da {1}.", brand, who)));
    }
    if let Some((a, r)) = reply_to.and_then(|a| Some((a, msg::normal_domain(&a.address)?)))
        && registrable_domain(&r) != registrable_domain(d)
        && FREE.contains(&label(&r))
        && !FREE.contains(&label(d))
    {
        out.push((Warning, tr!("Le risposte non vanno a {0} ma a una casella gratuita: {1}.", who, short(&a.address))));
    }
    out
}

// ---- links ----------------------------------------------------------------------------------------------------------

static A: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?is)<a\b[^>]*?\shref="(https?:[^"]*)"[^>]*>(.*?)</a>"#).unwrap());
static BARE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)https?://[^\s<>"')\]]+"#).unwrap());
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<[^>]*>").unwrap());
fn hyperlinks(m: &Read, p: Option<&Cleaned>, lists: Option<&Lists>, out: &mut Vec<Note>) {
    static SEEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(https?://|www\.)?((?:[a-z0-9-]+\.)+([a-z]{2,}))(?::\d+)?([/?#]\S*)?$").unwrap()
    });
    let from = msg::sender_domain(m).unwrap_or_default();
    let mut l: Vec<(String, String)> = p
        .iter()
        .flat_map(|p| A.captures_iter(&p.html).take(3000))
        .map(|c| (c[1].replace("&amp;", "&"), TAG.replace_all(&c[2], "").replace("&nbsp;", " ").trim().to_string()))
        .collect();
    if l.is_empty()
        && let Some(t) = &m.text
    {
        l = BARE.find_iter(t).take(3000).map(|x| (x.as_str().into(), String::new())).collect()
    }
    let (mut told, mut how_many) = (HashSet::new(), HashSet::new());
    let mut of = |level, t: String| {
        if told.len() < 8 && told.insert(t.clone()) {
            out.push(n(level, t))
        }
    };
    for (u, was_seen) in &l {
        let Ok(x) = url::Url::parse(u) else { continue };
        let Some(h) = x.host_str().map(|h| h.trim_end_matches('.').to_lowercase()) else { continue };
        how_many.insert(h.clone());
        if !x.username().is_empty() {
            of(
                Danger,
                tr!(
                    "Un collegamento è scritto per ingannare: sembra portare a {0}, ma porta a {1}.",
                    short(x.username()),
                    readable(&h)
                ),
            )
        }
        if matches!(x.host(), Some(url::Host::Ipv4(_) | url::Host::Ipv6(_))) {
            of(Danger, tr!("Un collegamento porta a un indirizzo numerico ({0}) invece che a un sito con un nome.", h));
            continue;
        }
        if let Some(t) = disguised(&h) {
            of(Danger, tr!("Un collegamento è sospetto: {0}.", t))
        }
        if let Some(c) = SEEN.captures(was_seen) && let Some(v) = msg::normal_domain(&c[2])
            && (c.get(1).is_some() || c.get(4).is_some() || ["com", "net", "org", "it", "de", "eu", "info", "fr", "es", "ch", "at", "uk"].contains(&c[3].to_lowercase().as_str()))
            // Senders often count clicks through an address of their own: it's common and not a deception.
            && registrable_domain(&v) != registrable_domain(&h) && registrable_domain(&h) != registrable_domain(&from)
        {
            of(Warning, tr!("Un collegamento mostra {0} ma porta a {1}.", readable(&v), readable(&h)))
        }
        if let Some(e) = extension(x.path())
            && PROGRAMS.contains(&e.as_str())
        {
            of(Warning, tr!("Un collegamento scarica un programma (.{0}) da {1}.", e, readable(&h)))
        }
    }
    // The lists of whoever collects the addresses that spread viruses.
    let known: Vec<url::Url> = l.iter().filter_map(|x| url::Url::parse(&x.0).ok()).collect();
    for (u, page) in lists.map(|e| e.dangerous(&known)).unwrap_or_default() {
        let h = readable(u.host_str().unwrap_or_default());
        if page {
            of(Danger, tr!("Un collegamento porta a una pagina nota perché diffonde virus, su {0}. Non aprirlo.", h))
        } else {
            of(Warning, tr!("Un collegamento porta a {0}, un sito dove sono stati trovati dei virus.", h))
        }
    }
    let k = how_many.len();
    if k > 0 && told.is_empty() {
        out.push(n(
            Good,
            if k == 1 {
                tr!("Nessun inganno nei collegamenti: portano a un solo sito.")
            } else {
                tr!("Nessun inganno nei collegamenti: portano a {0} siti.", k)
            },
        ))
    }
}

// ---- what it asks for --------------------------------------------------------------------------------------------------

/// "Your account is blocked, confirm your data": what almost every phishing message says, in our three languages. Genuine
/// messages say it too, so on its own it proves nothing: see who calls it.
pub fn puts_in_a_hurry(text: &str) -> bool {
    static HURRY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)",
            r"\b(account|conto|profilo|carta|casella|utenza|accesso|spid|abbonamento)\W+(?:\w+\W+){0,4}(sospes|bloccat|limitat|disattivat|scadut|in scadenza)",
            r"|\b(verific|conferm|aggiorn)\w*\W+(?:\w+\W+){0,3}(dati|identità|account|conto|password|credenziali|informazioni|metodo di pagamento)\b",
            r"|\b(pacco|spedizione|consegna)\W+(?:\w+\W+){0,5}(giacenza|bloccat|sospes|in attesa|non riuscita|spese|dogan)",
            r"|\b(account|mailbox|card|access|subscription)\W+(?:\w+\W+){0,4}(suspended|locked|limited|restricted|disabled|deactivated|expire)",
            r"|\b(verify|confirm|update|validate)\W+(?:\w+\W+){0,3}(account|identity|password|payment|billing|information|details)\b",
            r"|\b(package|parcel|delivery)\W+(?:\w+\W+){0,5}(on hold|pending|failed|customs|fee)\b",
            r"|\b(konto|karte|postfach|zugang)\W+(?:\w+\W+){0,4}(gesperrt|eingeschränkt|deaktiviert|läuft ab)",
            r"|\b(bestätigen|aktualisieren|verifizieren) sie\b"
        ))
        .unwrap()
    });
    HURRY.is_match(text)
}
/// Where anyone can put up a page in a minute, and where addresses are hidden behind a short one.
const HOSTS: &[&str] = &[
    "weebly.com",
    "web.app",
    "firebaseapp.com",
    "pages.dev",
    "workers.dev",
    "r2.dev",
    "github.io",
    "blogspot.com",
    "glitch.me",
    "000webhostapp.com",
    "wixsite.com",
    "vercel.app",
    "netlify.app",
    "forms.gle",
    "jotform.com",
    "bit.ly",
    "tinyurl.com",
    "is.gd",
    "cutt.ly",
    "t.ly",
    "rb.gy",
    "ow.ly",
    "shorturl.at",
    "tiny.cc",
];
fn is_free_host(h: &str) -> bool {
    HOSTS.iter().any(|o| h == *o || h.strip_suffix(o).is_some_and(|x| x.ends_with('.')))
}

/// Frauds without a false address or an attachment: they are recognised by what they ask.
fn requests(m: &Read, p: Option<&Cleaned>, verified: bool, out: &mut Vec<Note>) {
    static BLACKMAIL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(webcam|telecamera|masturb\w*|siti? (porno|per adulti)|porn\w*|adult (web)?sites?|kamera)\b")
            .unwrap()
    });
    static CURRENCY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\b(bc1[a-z0-9]{25,60}|[13][a-km-zA-HJ-NP-Z1-9]{25,34}|0x[0-9a-fA-F]{40})\b").unwrap()
    });
    static IBAN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b((nuov[oe]|cambi\w+|modific\w+|aggiornat\w+|variazion\w+)\W+(?:\w+\W+){0,4}(iban|coordinate bancarie)|(iban|coordinate bancarie)\W+(?:\w+\W+){0,4}(cambiat\w|modificat\w|aggiornat\w|variat\w)|(new|changed|updated) (bank (account|details)|iban)|neue (iban|bankverbindung))\b").unwrap()
    });
    let Some(d) = msg::sender_domain(m) else { return };
    let text: String = match (&m.text, p) {
        (Some(t), _) if !t.trim().is_empty() => t.chars().take(60_000).collect(),
        (_, Some(p)) => TAG.replace_all(&p.html, " ").replace("&nbsp;", " ").chars().take(60_000).collect(),
        _ => String::new(),
    };
    if CURRENCY.is_match(&text) && BLACKMAIL.is_match(&text) {
        out.push(n(Danger, tr!("È un ricatto molto diffuso: dice di averti ripreso e chiede criptovaluta. Lo mandano a caso a migliaia di persone: non pagare e non rispondere.")))
    }
    if IBAN.is_match(&text) {
        out.push(n(Warning, tr!("Parla di un IBAN nuovo o cambiato: è una truffa frequente anche da caselle vere rubate. Prima di pagare chiedi conferma al telefono, a un numero che conosci già.")))
    }
    if !puts_in_a_hurry(&format!("{}\n{text}", m.subject)) {
        return;
    }
    let sites: HashSet<String> = p
        .iter()
        .flat_map(|p| A.captures_iter(&p.html).take(3000).map(|c| c[1].replace("&amp;", "&")))
        .chain(m.text.iter().flat_map(|t| BARE.find_iter(t).take(3000).map(|x| x.as_str().to_string())))
        .filter_map(|u| Some(url::Url::parse(&u).ok()?.host_str()?.trim_end_matches('.').to_lowercase()))
        .collect();
    let outside: Vec<&String> = sites.iter().filter(|h| registrable_domain(h) != registrable_domain(&d)).collect();
    if let Some(brand) = m.from.first().and_then(|a| pretends_to_be(&a.name, &d)).filter(|_| !sites.is_empty()) {
        out.push(n(Danger, tr!("Si presenta come {0}, mette fretta e chiede di aprire un collegamento: è così che si rubano password e carte. Entra dal sito o dall'app di {0}, non da qui.", brand)));
    } else if let Some(h) = outside.iter().filter(|h| is_free_host(h)).min() {
        out.push(n(
            if verified { Warning } else { Danger },
            tr!("Mette fretta su un account, un pagamento o un pacco e porta a {0}, dove chiunque può creare una pagina.", readable(h)),
        ));
    } else if !verified && !outside.is_empty() {
        out.push(n(Warning, tr!("Mette fretta su un account, un pagamento o un pacco, e i collegamenti non portano al sito di chi scrive. Meglio entrare dal sito che conosci.")));
    }
}

// ---- attachments ---------------------------------------------------------------------------------------------------------

const PROGRAMS: &[&str] = &[
    "exe",
    "scr",
    "com",
    "pif",
    "bat",
    "cmd",
    "ps1",
    "vbs",
    "vbe",
    "js",
    "jse",
    "wsf",
    "wsh",
    "hta",
    "msi",
    "msix",
    "appx",
    "jar",
    "lnk",
    "url",
    "reg",
    "cpl",
    "dll",
    "iso",
    "img",
    "vhd",
    "vhdx",
    "apk",
    "dmg",
    "pkg",
    "xll",
    "chm",
    "appinstaller",
    "library-ms",
    "search-ms",
];
const MACRO: &[&str] = &["docm", "dotm", "xlsm", "xltm", "xlam", "xlsb", "pptm", "potm", "ppam", "one"];
fn extension(name: &str) -> Option<String> {
    name.trim_end_matches(['.', ' '])
        .rsplit_once('.')
        .map(|x| x.1.to_lowercase())
        .filter(|e| !e.is_empty() && e.len() <= 12)
}
fn short(s: &str) -> String {
    let t: String = s
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(80)
        .collect();
    if s.chars().count() > 80 { t + "…" } else { t }
}
/// Names inside a ZIP, from the index at the end of the file; true if something is password protected.
fn inside_zip(b: &[u8]) -> Option<(Vec<String>, bool)> {
    let two = |i: usize| b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as usize);
    let from = b.len().saturating_sub(66_000);
    let end = from + b[from..].windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let mut i = u32::from_le_bytes(b.get(end + 16..end + 20)?.try_into().ok()?) as usize;
    let (mut names, mut closed) = (vec![], false);
    while names.len() < 10_000 && b.get(i..i + 4) == Some(&b"PK\x01\x02"[..]) {
        closed |= two(i + 8)? & 1 != 0;
        let (k, e, c) = (two(i + 28)?, two(i + 30)?, two(i + 32)?);
        names.push(String::from_utf8_lossy(b.get(i + 46..i + 46 + k)?).into_owned());
        i += 46 + k + e + c;
    }
    Some((names, closed))
}
/// A page with a password field, or one that hides what it does until it's opened.
fn asks_password(b: &[u8]) -> bool {
    static FIELD: LazyLock<regex::bytes::Regex> = LazyLock::new(|| {
        regex::bytes::Regex::new(r#"(?i)type\s*=\s*["']?password|document\.write\s*\(\s*(unescape|atob|decodeURIComponent)\s*\(|eval\s*\(\s*(unescape|atob)\s*\("#).unwrap()
    });
    FIELD.is_match(&b[..b.len().min(2 << 20)])
}
fn attachments(m: &Read, out: &mut Vec<Note>) {
    let before = out.len();
    for (i, a) in m.attachments.iter().enumerate() {
        // The name as written in the message: the one cleaned up for download would hide the tricks.
        let real = a.name.clone().unwrap_or_default();
        let whole_name = msg::attachment_name(a.name.as_deref(), &a.kind, i);
        let (name, first) = (short(&whole_name), out.len());
        let e = extension(&real).unwrap_or_default();
        if real.contains(['\u{202e}', '\u{202d}', '\u{2066}', '\u{2067}', '\u{2068}']) {
            out.push(n(Danger, tr!("Il nome di «{0}» contiene caratteri che ne nascondono il vero tipo.", name)))
        }
        if PROGRAMS.contains(&e.as_str()) {
            let double =
                extension(real.trim_end_matches(['.', ' ']).rsplit_once('.').map_or("", |x| x.0)).is_some_and(|x| {
                    ["pdf", "doc", "docx", "xls", "xlsx", "jpg", "jpeg", "png", "txt", "zip"].contains(&x.as_str())
                });
            out.push(n(
                Danger,
                if double {
                    tr!("«{0}» è un programma travestito da documento.", name)
                } else {
                    tr!("«{0}» è un programma o può avviarne uno: aprilo solo se sai per certo cos'è.", name)
                },
            ));
        } else if a.data.starts_with(b"MZ") || a.data.starts_with(b"\x7fELF") {
            out.push(n(Danger, tr!("«{0}» è un programma, anche se il nome non lo dice.", name)))
        } else if MACRO.contains(&e.as_str()) {
            out.push(n(
                Warning,
                tr!("«{0}» può contenere macro, cioè piccoli programmi: non attivarle se non lo aspettavi.", name),
            ))
        } else if ["html", "htm", "shtml", "xhtml", "svg", "mht", "mhtml"].contains(&e.as_str())
            && asks_password(&a.data)
        {
            out.push(n(Danger, tr!("«{0}» è una pagina che chiede una password: è un accesso finto.", name)))
        } else if ["html", "htm", "shtml", "xhtml", "svg", "mht", "mhtml"].contains(&e.as_str()) {
            out.push(n(
                Warning,
                tr!(
                    "«{0}» è una pagina web: le truffe la usano per mostrare un accesso finto. Non scriverci password.",
                    name
                ),
            ))
        }
        if a.data.starts_with(b"PK\x03\x04")
            && let Some((names, closed)) = inside_zip(&a.data)
        {
            if let Some(x) = names.iter().find(|x| extension(x).is_some_and(|e| PROGRAMS.contains(&e.as_str()))) {
                out.push(n(Danger, tr!("Dentro «{0}» c'è un programma: {1}.", name, short(x))))
            }
            if closed {
                out.push(n(
                    Warning,
                    tr!("«{0}» è protetto da password: è un modo comune per nascondere un virus all'antivirus.", name),
                ))
            }
        }
        if out.len() > first {
            about(
                &mut out[first..],
                About {
                    area: "attachments".into(),
                    what: e,
                    file: Some(whole_name),
                    print: Some(crypto::sha256_hex(&a.data)),
                    certain: false,
                },
            )
        }
    }
    if out.len() == before && !m.attachments.is_empty() {
        out.push(n(
            Good,
            if m.attachments.len() == 1 {
                tr!("L'allegato non è di un tipo pericoloso.")
            } else {
                tr!("Gli allegati non sono di tipi pericolosi.")
            },
        ))
    }
}

// ---- all together -------------------------------------------------------------------------------------------------------------

/// Changes when the rules do: messages already checked are checked again.
pub const VERSION: u32 = 6;
#[derive(Clone, Serialize, serde::Deserialize)]
pub struct Report {
    pub verdict: Level,
    pub notes: Vec<Note>,
    /** Attachments not to be opened without asking first, by name. */
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked: Vec<String>,
    /** Whether the user said its warnings are wrong. Nothing: there is no warning to say it of. */
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reported: Option<bool>,
    /** For `corrections`, which takes it away before anyone sees it. */
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub basis: Option<Basis>,
    /** Nothing was left out: it needn't be done again. */
    #[serde(skip)]
    pub full: bool,
}
/// Serious things first; the outcome is that of the worst.
fn report(mut l: Vec<Note>) -> Report {
    let mut seen = HashSet::new();
    l.retain(|x| seen.insert(x.text.clone()));
    l.sort_by_key(|x| std::cmp::Reverse(x.level));
    // The worst ones are enough: a thousand fake attachments must not become a thousand rows.
    l.truncate(40);
    // "Info" isn't a problem: just what couldn't be known.
    Report {
        verdict: l.first().map_or(Good, |x| if x.level >= Warning { x.level } else { Good }),
        notes: l,
        blocked: vec![],
        reported: None,
        basis: None,
        full: true,
    }
}
pub async fn check(socket: Option<&Path>, lists: Option<&Lists>, raw: Vec<u8>) -> Report {
    let m = msg::read(&raw);
    let p = match &m.html {
        Some(h) => crate::sanitize::clean_apart(h, &msg::sources(&m, None, false, Default::default())).await,
        None => None,
    };
    let mut l = vec![];
    let seen = m.html.is_none() || p.is_some();
    if !seen {
        l.push(n(Warning, tr!("Il messaggio è costruito in modo anomalo: non ho potuto controllarne i collegamenti.")))
    }
    let area = |l: &mut Vec<Note>, name: &str, from: usize| {
        about(&mut l[from..], About { area: name.into(), ..Default::default() });
        l.len()
    };
    let k = l.len();
    let verified = sender(&raw, &m, &mut l);
    let k = area(&mut l, "sender", k);
    requests(&m, p.as_ref(), verified, &mut l);
    let k = area(&mut l, "requests", k);
    hyperlinks(&m, p.as_ref(), lists, &mut l);
    area(&mut l, "links", k);
    attachments(&m, &mut l);
    let mut blocked = vec![];
    let looked_at = virus(socket, lists, &raw, &m, &mut l, &mut blocked).await;
    let print = crypto::sha256_hex(&raw);
    tracing::info!(fingerprint = &print[..12], "messaggio controllato");
    Report { full: seen && looked_at, blocked, basis: Some(Basis::new(print, verified, &m)), ..report(l) }
}
