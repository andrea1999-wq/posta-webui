//! Check of a message, when it's opened or the user asks: antivirus on attachments (`virus.rs`, and clamd) and signs of fraud. All on the
//! server, nothing goes to external services and no link is opened. It finds what is known or suspicious: a
//! "clean" message is no guarantee, and the interface says so.
use crate::{crypto, message::{self as msg, Letto}, sanitize::Pulito, types::Indirizzo, virus::{Cosa, Elenchi}};
use regex::Regex;
use serde::Serialize;
use std::{collections::HashSet, path::Path, sync::LazyLock, time::Duration};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::UnixStream};

mod antivirus;
mod names;
#[cfg(test)]
mod tests;

pub use antivirus::*;
use names::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Livello { #[serde(rename = "ok")] Bene, Info, Warning, Danger }
use Livello::*;
#[derive(Clone, Debug, Serialize, serde::Deserialize)]
pub struct Nota { pub level: Livello, pub text: String }
fn n(level: Livello, text: impl Into<String>) -> Nota { Nota { level, text: text.into() } }

// ---- mittente ---------------------------------------------------------------------------------------------------

/// Did the mailbox write the check results? If it does no checks, the sender may have added the line: it would sit below
/// the mailbox's "Received" and would have to guess its name. This reduces deception, it doesn't rule it out: see the README.
fn scritto_dalla_casella(intestazioni: &str) -> bool {
    let mut campi: Vec<String> = vec![];
    for r in intestazioni.lines() {
        if r.starts_with([' ', '\t']) { if let Some(u) = campi.last_mut() { u.push(' '); u.push_str(r.trim()) } } else { campi.push(r.to_lowercase()) }
    }
    let Some(k) = campi.iter().position(|c| c.starts_with("authentication-results:")) else { return false };
    let da: Vec<&str> = campi[..k].iter().filter(|c| c.starts_with("received:")).filter_map(|c| c.split_whitespace().skip_while(|p| *p != "by").nth(1)).map(|h| h.trim_end_matches([';', '.'])).collect();
    // Only the last receiver can write at the very top.
    if !campi[..k].iter().any(|c| c.starts_with("received:")) { return true }
    let chi = campi[k]["authentication-results:".len()..].split(';').next().unwrap_or("").split_whitespace().next().unwrap_or("").to_string();
    // Microsoft doesn't write its own name and starts right away with the results.
    if chi.is_empty() || chi.contains('=') { return da.iter().any(|h| proprietario(h) == "outlook.com") }
    da.iter().any(|h| h.contains('.') && proprietario(h) == proprietario(&chi))
}
/// True if the mailbox says the sender is genuine.
fn mittente(crudo: &[u8], m: &Letto, out: &mut Vec<Nota>) -> bool {
    let Some(d) = msg::dominio_mittente(m) else { out.push(n(Warning, tr!("Il mittente non ha un indirizzo valido."))); return false };
    let chi = leggibile(&d);
    if m.da.len() > 1 { out.push(n(Warning, tr!("Il messaggio dichiara più di un mittente: è insolito, e serve anche a confondere i controlli."))) }
    let intestazioni = &crudo[..crudo.windows(4).position(|w| w == b"\r\n\r\n").unwrap_or(crudo.len()).min(256 * 1024)];
    // Mail passing through a mailing list often fails the check through no fault of its own.
    let nostra = scritto_dalla_casella(&String::from_utf8_lossy(intestazioni));
    let lista = intestazioni.to_ascii_lowercase().windows(10).any(|w| w == b"\r\nlist-id:");
    let dmarc = msg::esito_verifica(m, "dmarc", &d);
    match dmarc.as_deref() {
        Some("pass") if !nostra => out.push(n(Info, tr!("Il messaggio dice di essere verificato, ma non risulta che l'abbia scritto la tua casella: non è una prova che arrivi da {0}.", chi))),
        Some("pass") => out.push(n(Bene, tr!("Il mittente è verificato: secondo la tua casella arriva davvero da {0}.", chi))),
        Some("fail") if lista => out.push(n(Warning, tr!("Il controllo del mittente è fallito. Può capitare con le liste di discussione, ma non è sicuro che arrivi da {0}.", chi))),
        Some("fail") => out.push(n(Danger, tr!("Il controllo del mittente è fallito: probabilmente non arriva da {0}.", chi))),
        _ if nostra && msg::esito_verifica(m, "dkim", &d).as_deref() == Some("pass") => out.push(n(Info, tr!("Il messaggio è firmato, ma il dominio del mittente non dice come riconoscere i falsi."))),
        _ => out.push(n(Info, tr!("Non si può dire se arrivi davvero da {0}: la casella non riporta il controllo del mittente.", chi))),
    }
    // Google Calendar writes for whoever organises the event, and replies go to them: it's how it works. But anyone can send an
    // invitation this way, so we say who it comes from.
    let vera = nostra && dmarc.as_deref() == Some("pass");
    let invito = m.rispondi_a.first().filter(|_| vera && calendario_google(&m.da[0].address));
    if let Some(r) = invito { out.push(n(Info, tr!("È un avviso di Google Calendar per un evento di {0}: Google garantisce l'invio, non chi ha organizzato l'evento.", corto(&r.address)))) }
    out.extend(inganni(&m.da[0], &d, m.rispondi_a.first().filter(|_| invito.is_none())).into_iter().map(|(l, t)| n(l, t)));
    if let Some(x) = msg::per_conto_di(&m.da[0]) { out.push(n(if vera { Info } else { Warning }, tr!("È una busta PEC che {0} dice di aver scritto per conto di {1}. La firma del gestore non è verificata.", chi, corto(x)))) }
    vera
}
pub fn calendario_google(da: &str) -> bool { ["calendar-notification@google.com", "calendar-invite@google.com"].contains(&da.trim().to_lowercase().as_str()) }
/// Signs of a sender posing as another, from what it declares. `d`: the domain of `da`.
pub fn inganni(da: &Indirizzo, d: &str, rispondi_a: Option<&Indirizzo>) -> Vec<(Livello, String)> {
    let (nome, chi, mut out) = (da.name.trim(), leggibile(d), vec![]);
    if let Some(t) = travestito(d) { out.push((Danger, tr!("L'indirizzo del mittente è sospetto: {0}.", t))) }
    static INDIRIZZO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[a-z0-9._%+-]+@([a-z0-9.-]+\.[a-z]{2,})").unwrap());
    // A certified envelope carries two addresses by design: `mittente` says so.
    if msg::per_conto_di(da).is_some() {
    } else if let Some(x) = INDIRIZZO.captures(nome).and_then(|c| msg::norma_dominio(&c[1])) && proprietario(&x) != proprietario(d) {
        out.push((Danger, tr!("Il nome mostra un indirizzo di {0}, ma il messaggio parte da {1}.", leggibile(&x), chi)));
    } else if let Some(marchio) = si_spaccia(nome, d) {
        out.push((Warning, tr!("Si presenta come {0}, ma scrive da {1}.", marchio, chi)));
    }
    if let Some((a, r)) = rispondi_a.and_then(|a| Some((a, msg::norma_dominio(&a.address)?))) && proprietario(&r) != proprietario(d) && LIBERE.contains(&etichetta(&r)) && !LIBERE.contains(&etichetta(d)) {
        out.push((Warning, tr!("Le risposte non vanno a {0} ma a una casella gratuita: {1}.", chi, corto(&a.address))));
    }
    out
}

// ---- collegamenti ---------------------------------------------------------------------------------------------------

static A: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?is)<a\b[^>]*?\shref="(https?:[^"]*)"[^>]*>(.*?)</a>"#).unwrap());
static NUDO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)https?://[^\s<>"')\]]+"#).unwrap());
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<[^>]*>").unwrap());
fn collegamenti(m: &Letto, p: Option<&Pulito>, elenchi: Option<&Elenchi>, out: &mut Vec<Nota>) {
    static VISTO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(https?://|www\.)?((?:[a-z0-9-]+\.)+([a-z]{2,}))(?::\d+)?([/?#]\S*)?$").unwrap());
    let da = msg::dominio_mittente(m).unwrap_or_default();
    let mut l: Vec<(String, String)> = p.iter().flat_map(|p| A.captures_iter(&p.html).take(3000)).map(|c| (c[1].replace("&amp;", "&"), TAG.replace_all(&c[2], "").replace("&nbsp;", " ").trim().to_string())).collect();
    if l.is_empty() && let Some(t) = &m.testo { l = NUDO.find_iter(t).take(3000).map(|x| (x.as_str().into(), String::new())).collect() }
    let (mut dette, mut quanti) = (HashSet::new(), HashSet::new());
    let mut di = |livello, t: String| if dette.len() < 8 && dette.insert(t.clone()) { out.push(n(livello, t)) };
    for (u, visto) in &l {
        let Ok(x) = url::Url::parse(u) else { continue };
        let Some(h) = x.host_str().map(|h| h.trim_end_matches('.').to_lowercase()) else { continue };
        quanti.insert(h.clone());
        if !x.username().is_empty() { di(Danger, tr!("Un collegamento è scritto per ingannare: sembra portare a {0}, ma porta a {1}.", corto(x.username()), leggibile(&h))) }
        if matches!(x.host(), Some(url::Host::Ipv4(_) | url::Host::Ipv6(_))) { di(Danger, tr!("Un collegamento porta a un indirizzo numerico ({0}) invece che a un sito con un nome.", h)); continue }
        if let Some(t) = travestito(&h) { di(Danger, tr!("Un collegamento è sospetto: {0}.", t)) }
        if let Some(c) = VISTO.captures(visto) && let Some(v) = msg::norma_dominio(&c[2])
            && (c.get(1).is_some() || c.get(4).is_some() || ["com", "net", "org", "it", "de", "eu", "info", "fr", "es", "ch", "at", "uk"].contains(&c[3].to_lowercase().as_str()))
            // Senders often count clicks through an address of their own: it's common and not a deception.
            && proprietario(&v) != proprietario(&h) && proprietario(&h) != proprietario(&da) { di(Warning, tr!("Un collegamento mostra {0} ma porta a {1}.", leggibile(&v), leggibile(&h))) }
        if let Some(e) = estensione(x.path()) && PROGRAMMI.contains(&e.as_str()) { di(Warning, tr!("Un collegamento scarica un programma (.{0}) da {1}.", e, leggibile(&h))) }
    }
    // The lists of whoever collects the addresses that spread viruses.
    let noti: Vec<url::Url> = l.iter().filter_map(|x| url::Url::parse(&x.0).ok()).collect();
    for (u, pagina) in elenchi.map(|e| e.pericolosi(&noti)).unwrap_or_default() {
        let h = leggibile(u.host_str().unwrap_or_default());
        if pagina { di(Danger, tr!("Un collegamento porta a una pagina nota perché diffonde virus, su {0}. Non aprirlo.", h)) } else { di(Warning, tr!("Un collegamento porta a {0}, un sito dove sono stati trovati dei virus.", h)) }
    }
    let k = quanti.len();
    if k > 0 && dette.is_empty() { out.push(n(Bene, if k == 1 { tr!("Nessun inganno nei collegamenti: portano a un solo sito.") } else { tr!("Nessun inganno nei collegamenti: portano a {0} siti.", k) })) }
}

// ---- che cosa chiede ---------------------------------------------------------------------------------------------------

/// "Your account is blocked, confirm your data": what almost every phishing message says, in our three languages. Genuine
/// messages say it too, so on its own it proves nothing: see who calls it.
pub fn mette_fretta(testo: &str) -> bool {
    static FRETTA: LazyLock<Regex> = LazyLock::new(|| Regex::new(concat!(r"(?i)",
        r"\b(account|conto|profilo|carta|casella|utenza|accesso|spid|abbonamento)\W+(?:\w+\W+){0,4}(sospes|bloccat|limitat|disattivat|scadut|in scadenza)",
        r"|\b(verific|conferm|aggiorn)\w*\W+(?:\w+\W+){0,3}(dati|identità|account|conto|password|credenziali|informazioni|metodo di pagamento)\b",
        r"|\b(pacco|spedizione|consegna)\W+(?:\w+\W+){0,5}(giacenza|bloccat|sospes|in attesa|non riuscita|spese|dogan)",
        r"|\b(account|mailbox|card|access|subscription)\W+(?:\w+\W+){0,4}(suspended|locked|limited|restricted|disabled|deactivated|expire)",
        r"|\b(verify|confirm|update|validate)\W+(?:\w+\W+){0,3}(account|identity|password|payment|billing|information|details)\b",
        r"|\b(package|parcel|delivery)\W+(?:\w+\W+){0,5}(on hold|pending|failed|customs|fee)\b",
        r"|\b(konto|karte|postfach|zugang)\W+(?:\w+\W+){0,4}(gesperrt|eingeschränkt|deaktiviert|läuft ab)",
        r"|\b(bestätigen|aktualisieren|verifizieren) sie\b")).unwrap());
    FRETTA.is_match(testo)
}
/// Where anyone can put up a page in a minute, and where addresses are hidden behind a short one.
const OSPITI: &[&str] = &["weebly.com", "web.app", "firebaseapp.com", "pages.dev", "workers.dev", "r2.dev", "github.io", "blogspot.com", "glitch.me", "000webhostapp.com", "wixsite.com", "vercel.app", "netlify.app", "forms.gle", "jotform.com", "bit.ly", "tinyurl.com", "is.gd", "cutt.ly", "t.ly", "rb.gy", "ow.ly", "shorturl.at", "tiny.cc"];
fn ospite(h: &str) -> bool { OSPITI.iter().any(|o| h == *o || h.strip_suffix(o).is_some_and(|x| x.ends_with('.'))) }

/// Frauds without a false address or an attachment: they are recognised by what they ask.
fn richieste(m: &Letto, p: Option<&Pulito>, verificato: bool, out: &mut Vec<Nota>) {
    static RICATTO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(webcam|telecamera|masturb\w*|siti? (porno|per adulti)|porn\w*|adult (web)?sites?|kamera)\b").unwrap());
    static MONETA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(bc1[a-z0-9]{25,60}|[13][a-km-zA-HJ-NP-Z1-9]{25,34}|0x[0-9a-fA-F]{40})\b").unwrap());
    static IBAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b((nuov[oe]|cambi\w+|modific\w+|aggiornat\w+|variazion\w+)\W+(?:\w+\W+){0,4}(iban|coordinate bancarie)|(iban|coordinate bancarie)\W+(?:\w+\W+){0,4}(cambiat\w|modificat\w|aggiornat\w|variat\w)|(new|changed|updated) (bank (account|details)|iban)|neue (iban|bankverbindung))\b").unwrap());
    let Some(d) = msg::dominio_mittente(m) else { return };
    let testo: String = match (&m.testo, p) { (Some(t), _) if !t.trim().is_empty() => t.chars().take(60_000).collect(), (_, Some(p)) => TAG.replace_all(&p.html, " ").replace("&nbsp;", " ").chars().take(60_000).collect(), _ => String::new() };
    if MONETA.is_match(&testo) && RICATTO.is_match(&testo) { out.push(n(Danger, tr!("È un ricatto molto diffuso: dice di averti ripreso e chiede criptovaluta. Lo mandano a caso a migliaia di persone: non pagare e non rispondere."))) }
    if IBAN.is_match(&testo) { out.push(n(Warning, tr!("Parla di un IBAN nuovo o cambiato: è una truffa frequente anche da caselle vere rubate. Prima di pagare chiedi conferma al telefono, a un numero che conosci già."))) }
    if !mette_fretta(&format!("{}\n{testo}", m.oggetto)) { return }
    let siti: HashSet<String> = p.iter().flat_map(|p| A.captures_iter(&p.html).take(3000).map(|c| c[1].replace("&amp;", "&"))).chain(m.testo.iter().flat_map(|t| NUDO.find_iter(t).take(3000).map(|x| x.as_str().to_string())))
        .filter_map(|u| Some(url::Url::parse(&u).ok()?.host_str()?.trim_end_matches('.').to_lowercase())).collect();
    let fuori: Vec<&String> = siti.iter().filter(|h| proprietario(h) != proprietario(&d)).collect();
    if let Some(marchio) = m.da.first().and_then(|a| si_spaccia(&a.name, &d)).filter(|_| !siti.is_empty()) {
        out.push(n(Danger, tr!("Si presenta come {0}, mette fretta e chiede di aprire un collegamento: è così che si rubano password e carte. Entra dal sito o dall'app di {0}, non da qui.", marchio)));
    } else if let Some(h) = fuori.iter().filter(|h| ospite(h)).min() {
        out.push(n(if verificato { Warning } else { Danger }, tr!("Mette fretta su un account, un pagamento o un pacco e porta a {0}, dove chiunque può creare una pagina.", leggibile(h))));
    } else if !verificato && !fuori.is_empty() {
        out.push(n(Warning, tr!("Mette fretta su un account, un pagamento o un pacco, e i collegamenti non portano al sito di chi scrive. Meglio entrare dal sito che conosci.")));
    }
}

// ---- allegati ------------------------------------------------------------------------------------------------------------

const PROGRAMMI: &[&str] = &["exe", "scr", "com", "pif", "bat", "cmd", "ps1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "msi", "msix", "appx", "jar", "lnk", "url", "reg", "cpl", "dll", "iso", "img", "vhd", "vhdx", "apk", "dmg", "pkg", "xll", "chm", "appinstaller", "library-ms", "search-ms"];
const MACRO: &[&str] = &["docm", "dotm", "xlsm", "xltm", "xlam", "xlsb", "pptm", "potm", "ppam", "one"];
fn estensione(nome: &str) -> Option<String> { nome.trim_end_matches(['.', ' ']).rsplit_once('.').map(|x| x.1.to_lowercase()).filter(|e| !e.is_empty() && e.len() <= 12) }
fn corto(s: &str) -> String {
    let t: String = s.chars().filter(|c| !c.is_control() && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).take(80).collect();
    if s.chars().count() > 80 { t + "…" } else { t }
}
/// Names inside a ZIP, from the index at the end of the file; true if something is password protected.
fn dentro_zip(b: &[u8]) -> Option<(Vec<String>, bool)> {
    let due = |i: usize| b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as usize);
    let da = b.len().saturating_sub(66_000);
    let fine = da + b[da..].windows(4).rposition(|w| w == b"PK\x05\x06")?;
    let mut i = u32::from_le_bytes(b.get(fine + 16..fine + 20)?.try_into().ok()?) as usize;
    let (mut nomi, mut chiuso) = (vec![], false);
    while nomi.len() < 10_000 && b.get(i..i + 4) == Some(&b"PK\x01\x02"[..]) {
        chiuso |= due(i + 8)? & 1 != 0;
        let (k, e, c) = (due(i + 28)?, due(i + 30)?, due(i + 32)?);
        nomi.push(String::from_utf8_lossy(b.get(i + 46..i + 46 + k)?).into_owned());
        i += 46 + k + e + c;
    }
    Some((nomi, chiuso))
}
/// A page with a password field, or one that hides what it does until it's opened.
fn chiede_password(b: &[u8]) -> bool {
    static CAMPO: LazyLock<regex::bytes::Regex> = LazyLock::new(|| regex::bytes::Regex::new(r#"(?i)type\s*=\s*["']?password|document\.write\s*\(\s*(unescape|atob|decodeURIComponent)\s*\(|eval\s*\(\s*(unescape|atob)\s*\("#).unwrap());
    CAMPO.is_match(&b[..b.len().min(2 << 20)])
}
fn allegati(m: &Letto, out: &mut Vec<Nota>) {
    let prima = out.len();
    for (i, a) in m.allegati.iter().enumerate() {
        // The name as written in the message: the one cleaned up for download would hide the tricks.
        let vero = a.nome.clone().unwrap_or_default();
        let nome = corto(&msg::nome_allegato(a.nome.as_deref(), &a.tipo, i));
        let e = estensione(&vero).unwrap_or_default();
        if vero.contains(['\u{202e}', '\u{202d}', '\u{2066}', '\u{2067}', '\u{2068}']) { out.push(n(Danger, tr!("Il nome di «{0}» contiene caratteri che ne nascondono il vero tipo.", nome))) }
        if PROGRAMMI.contains(&e.as_str()) {
            let doppia = estensione(vero.trim_end_matches(['.', ' ']).rsplit_once('.').map_or("", |x| x.0)).is_some_and(|x| ["pdf", "doc", "docx", "xls", "xlsx", "jpg", "jpeg", "png", "txt", "zip"].contains(&x.as_str()));
            out.push(n(Danger, if doppia { tr!("«{0}» è un programma travestito da documento.", nome) } else { tr!("«{0}» è un programma o può avviarne uno: aprilo solo se sai per certo cos'è.", nome) }));
        } else if a.dati.starts_with(b"MZ") || a.dati.starts_with(b"\x7fELF") { out.push(n(Danger, tr!("«{0}» è un programma, anche se il nome non lo dice.", nome))) }
        else if MACRO.contains(&e.as_str()) { out.push(n(Warning, tr!("«{0}» può contenere macro, cioè piccoli programmi: non attivarle se non lo aspettavi.", nome))) }
        else if ["html", "htm", "shtml", "xhtml", "svg", "mht", "mhtml"].contains(&e.as_str()) && chiede_password(&a.dati) { out.push(n(Danger, tr!("«{0}» è una pagina che chiede una password: è un accesso finto.", nome))) }
        else if ["html", "htm", "shtml", "xhtml", "svg", "mht", "mhtml"].contains(&e.as_str()) { out.push(n(Warning, tr!("«{0}» è una pagina web: le truffe la usano per mostrare un accesso finto. Non scriverci password.", nome))) }
        if a.dati.starts_with(b"PK\x03\x04") && let Some((nomi, chiuso)) = dentro_zip(&a.dati) {
            if let Some(x) = nomi.iter().find(|x| estensione(x).is_some_and(|e| PROGRAMMI.contains(&e.as_str()))) { out.push(n(Danger, tr!("Dentro «{0}» c'è un programma: {1}.", nome, corto(x)))) }
            if chiuso { out.push(n(Warning, tr!("«{0}» è protetto da password: è un modo comune per nascondere un virus all'antivirus.", nome))) }
        }
    }
    if out.len() == prima && !m.allegati.is_empty() { out.push(n(Bene, if m.allegati.len() == 1 { tr!("L'allegato non è di un tipo pericoloso.") } else { tr!("Gli allegati non sono di tipi pericolosi.") })) }
}

// ---- insieme ------------------------------------------------------------------------------------------------------------------

/// Changes when the rules do: messages already checked are checked again.
pub const VERSIONE: u32 = 5;
#[derive(Serialize, serde::Deserialize)]
pub struct Referto { pub verdict: Livello, pub notes: Vec<Nota>, /** Attachments not to be opened without asking first, by name. */ #[serde(default, skip_serializing_if = "Vec::is_empty")] pub blocked: Vec<String>, /** Nothing was left out: it needn't be done again. */ #[serde(skip)] pub completo: bool }
/// Serious things first; the outcome is that of the worst.
fn referto(mut l: Vec<Nota>) -> Referto {
    let mut visti = HashSet::new();
    l.retain(|x| visti.insert(x.text.clone()));
    l.sort_by_key(|x| std::cmp::Reverse(x.level));
    // The worst ones are enough: a thousand fake attachments must not become a thousand rows.
    l.truncate(40);
    // "Info" isn't a problem: just what couldn't be known.
    Referto { verdict: l.first().map_or(Bene, |x| if x.level >= Warning { x.level } else { Bene }), notes: l, blocked: vec![], completo: true }
}
pub async fn controlla(via: Option<&Path>, elenchi: Option<&Elenchi>, crudo: Vec<u8>) -> Referto {
    let m = msg::leggi(&crudo);
    let p = match &m.html { Some(h) => crate::sanitize::pulisci_a_parte(h, &msg::fonti(&m, None, false, Default::default())).await, None => None };
    let mut l = vec![];
    let letto = m.html.is_none() || p.is_some();
    if !letto { l.push(n(Warning, tr!("Il messaggio è costruito in modo anomalo: non ho potuto controllarne i collegamenti."))) }
    let verificato = mittente(&crudo, &m, &mut l);
    richieste(&m, p.as_ref(), verificato, &mut l);
    collegamenti(&m, p.as_ref(), elenchi, &mut l);
    allegati(&m, &mut l);
    let mut blocked = vec![];
    let guardato = virus(via, elenchi, &crudo, &m, &mut l, &mut blocked).await;
    tracing::info!(impronta = &crypto::sha256_hex(&crudo)[..12], "messaggio controllato");
    Referto { completo: letto && guardato, blocked, ..referto(l) }
}
