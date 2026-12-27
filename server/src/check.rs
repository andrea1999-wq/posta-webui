//! Check of a message, when it's opened or the user asks: antivirus on attachments (`virus.rs`, and clamd) and signs of fraud. All on the
//! server, nothing goes to external services and no link is opened. It finds what is known or suspicious: a
//! "clean" message is no guarantee, and the interface says so.
use crate::{crypto, message::{self as msg, Letto}, sanitize::Pulito, types::Indirizzo, virus::{Cosa, Elenchi}};
use regex::Regex;
use serde::Serialize;
use std::{collections::HashSet, path::Path, sync::LazyLock, time::Duration};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::UnixStream};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Livello { #[serde(rename = "ok")] Bene, Info, Warning, Danger }
use Livello::*;
#[derive(Clone, Debug, Serialize, serde::Deserialize)]
pub struct Nota { pub level: Livello, pub text: String }
fn n(level: Livello, text: impl Into<String>) -> Nota { Nota { level, text: text.into() } }

// ---- antivirus ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Virus { Pulito, Trovato(String), Guasto }

/// Talks to clamd on its socket: data goes through memory, no temporary file of ours.
async fn chiedi(via: &Path, comando: &[u8], dati: Option<&[u8]>) -> std::io::Result<String> {
    let mut s = UnixStream::connect(via).await?;
    s.write_all(comando).await?;
    if let Some(d) = dati {
        let mut manda = async || -> std::io::Result<()> {
            for p in d.chunks(256 * 1024) { s.write_u32(p.len() as u32).await?; s.write_all(p).await?; }
            s.write_u32(0).await
        };
        // If it stops listening (too large) it still wrote why: read the answer.
        let _ = manda().await;
    }
    let mut r = vec![];
    s.take(4096).read_to_end(&mut r).await?;
    Ok(String::from_utf8_lossy(&r).trim_end_matches(['\0', '\n']).to_string())
}
fn risposta(r: &str) -> Virus {
    let r = r.strip_prefix("stream: ").unwrap_or(r);
    match r.strip_suffix(" FOUND") { Some(v) => Virus::Trovato(v.trim().into()), None if r == "OK" => Virus::Pulito, None => Virus::Guasto }
}
pub async fn antivirus(via: &Path, dati: &[u8]) -> Virus {
    match tokio::time::timeout(Duration::from_secs(60), chiedi(via, b"zINSTREAM\0", Some(dati))).await {
        Ok(Ok(r)) => { let v = risposta(&r); if v == Virus::Guasto { tracing::warn!(risposta = %r, "antivirus") } v }
        Ok(Err(e)) => { tracing::warn!(errore = %e, "antivirus"); Virus::Guasto }
        Err(_) => { tracing::warn!("antivirus: tempo scaduto"); Virus::Guasto }
    }
}
/// How many days old the virus signatures are ("ClamAV 1.4.6/27500/Tue Dec 22 10:21:03 2026").
fn eta_firme(r: &str, ora: i64) -> Option<i64> {
    let t = chrono::NaiveDateTime::parse_from_str(r.rsplit('/').next()?.trim(), "%a %b %e %H:%M:%S %Y").ok()?;
    Some((ora - t.and_utc().timestamp_millis()) / 86_400_000)
}
/// Reports that aren't known viruses but things the antivirus can't judge.
fn nota_virus(v: &str, dove: &str) -> Nota {
    if !v.starts_with("Heuristics.") { return n(Danger, tr!("Virus trovato in {0}: {1}. Non aprirlo.", dove, v)) }
    if v.contains("Encrypted") { return n(Warning, tr!("{0} è protetto da password: l'antivirus non può guardarci dentro.", dove)) }
    if v.contains("Macros") { return n(Warning, tr!("{0} contiene macro, cioè piccoli programmi: aprilo solo se lo aspettavi e non attivarle.", dove)) }
    if v.contains("Limits") { return n(Warning, tr!("{0} è troppo grande o troppo annidato: l'antivirus non lo ha guardato tutto.", dove)) }
    if v.contains("Phishing") { return n(Warning, tr!("L'antivirus riconosce i tratti di una truffa in {0}.", dove)) }
    n(Warning, tr!("L'antivirus trova qualcosa di strano in {0}: {1}.", dove, v))
}
/// What the built-in antivirus found. True if it's certain enough that the attachment shouldn't be opened.
fn nota_trovato(c: &Cosa, dove: &str) -> (Nota, bool) {
    match c {
        Cosa::Virus(v) => (n(Danger, tr!("Virus trovato in {0}: {1}. Non aprirlo.", dove, corto(v))), true),
        Cosa::MacroCheParte => (n(Danger, tr!("{0} contiene macro che partono da sole e avviano altri programmi: è così che si infetta un computer. Non aprirlo.", dove)), true),
        Cosa::PdfAvvia => (n(Danger, tr!("{0} prova ad avviare un programma quando lo apri. Non aprirlo.", dove)), true),
        Cosa::Programma => (n(Danger, tr!("{0} è un programma o può avviarne uno: aprilo solo se sai per certo cos'è.", dove)), false),
        Cosa::Sospetto(v) => (n(Warning, tr!("{0} somiglia a un file pericoloso ({1}): aprilo solo se sai per certo cos'è.", dove, corto(v))), false),
        Cosa::Macro => (n(Warning, tr!("{0} contiene macro, cioè piccoli programmi: aprilo solo se lo aspettavi e non attivarle.", dove)), false),
        Cosa::PdfCheParte => (n(Warning, tr!("{0} esegue uno script appena lo apri: aprilo solo se lo aspettavi.", dove)), false),
    }
}
/// The one built in and, if there is one, clamd. False if one of them couldn't answer.
async fn virus(via: Option<&Path>, elenchi: Option<&Elenchi>, crudo: &[u8], m: &Letto, out: &mut Vec<Nota>, bloccati: &mut Vec<String>) -> bool {
    if via.is_none() && elenchi.is_none() { out.push(n(Info, tr!("Su questo server non c'è un antivirus: ho fatto solo gli altri controlli."))); return true }
    let nome = |i: usize| m.allegati.get(i).map_or(String::new(), |a| msg::nome_allegato(a.nome.as_deref(), &a.tipo, i));
    let (mut trovati, mut nomi, mut guasto, mut giorni) = (vec![], HashSet::new(), false, None);
    let mut blocca = |i: usize| { let x = nome(i); if !bloccati.contains(&x) { bloccati.push(x) } };
    // First the attachments one by one, to tell which; then the whole message, for what isn't an attachment.
    // A message built on purpose can have thousands: past the first ones checking the whole message is enough.
    if let Some(e) = elenchi {
        let file: Vec<(String, &[u8])> = m.allegati.iter().enumerate().take(30).map(|(i, a)| (nome(i), &a.dati[..])).collect();
        match e.guarda(&file).await {
            Ok(l) => for t in l {
                let fuori = tr!("«{0}»", corto(&nome(t.file)));
                let (x, grave) = nota_trovato(&t.cosa, &t.dentro.map_or(fuori.clone(), |d| tr!("«{0}», dentro {1}", corto(&d), fuori)));
                trovati.push(x);
                if grave { blocca(t.file) }
            },
            Err(e) => { tracing::warn!(errore = %e, "antivirus"); guasto = true }
        }
        giorni = e.eta();
    }
    if let Some(via) = via {
        for (i, a) in m.allegati.iter().enumerate().take(30) {
            match antivirus(via, &a.dati).await {
                Virus::Trovato(v) => { let x = nota_virus(&v, &tr!("«{0}»", corto(&nome(i)))); if x.level == Danger { blocca(i) } trovati.push(x); nomi.insert(v); }
                Virus::Guasto => { guasto = true; break }
                Virus::Pulito => {}
            }
        }
        if !guasto { match antivirus(via, crudo).await { Virus::Trovato(v) if !nomi.contains(&v) => trovati.push(nota_virus(&v, &tr!("questo messaggio"))), Virus::Guasto => guasto = true, _ => {} } }
        let v = tokio::time::timeout(Duration::from_secs(5), chiedi(via, b"zVERSION\0", None)).await;
        if !guasto && let Ok(Ok(r)) = v { giorni = giorni.max(eta_firme(&r, crate::types::adesso())) }
    }
    if guasto { out.push(n(Warning, tr!("L'antivirus non risponde: gli allegati non sono stati controllati del tutto."))) }
    else {
        if trovati.is_empty() { out.push(n(Bene, match m.allegati.len() { 0 => tr!("Nessun virus noto nel messaggio."), 1 => tr!("Nessun virus noto nel messaggio e nell'allegato."), k => tr!("Nessun virus noto nel messaggio e nei {0} allegati.", k) })) }
        if let Some(g) = giorni.filter(|g| *g > 7) { out.push(n(Warning, tr!("L'elenco dei virus noti è fermo da {0} giorni: il controllo vale meno.", g))) }
    }
    out.append(&mut trovati);
    !guasto
}

// ---- domini --------------------------------------------------------------------------------------------------

/// The part you buy: "a.b.example.co.uk" → "example.co.uk". An approximation is enough.
fn proprietario(d: &str) -> &str {
    let l: Vec<&str> = d.split('.').collect();
    let k = if l.len() > 2 && l[l.len() - 1].len() == 2 && ["co", "com", "org", "net", "gov", "gob", "edu", "ac", "or", "ne"].contains(&l[l.len() - 2]) { 3 } else { 2 };
    if l.len() <= k { return d }
    &d[l[..l.len() - k].iter().map(|x| x.len() + 1).sum::<usize>()..]
}
fn etichetta(d: &str) -> &str { proprietario(d).split('.').next().unwrap_or("") }
fn leggibile(d: &str) -> String { idna::domain_to_unicode(d).0 }
/// Greek or Cyrillic letters that look Latin.
fn imitazione(d: &str) -> bool {
    d.contains("xn--") && leggibile(d).split('.').any(|l| l.chars().any(|c| matches!(c, '\u{370}'..='\u{52f}' | '\u{250}'..='\u{2af}' | '\u{1d00}'..='\u{1dbf}')))
}
/// The names most imitated in fraud: (how it reads, word in the domain, real domains).
const MARCHI: &[(&str, &str, &[&str])] = &[
    ("PayPal", "paypal", &["paypal", "paypal-communication", "paypalobjects"]), ("Amazon", "amazon", &["amazon", "amazonses", "amazonaws", "media-amazon", "amazonbusiness", "amazonpay"]),
    ("Microsoft", "microsoft", &["microsoft", "microsoftonline", "microsoftemail", "outlook", "office", "live", "office365", "onmicrosoft", "sharepoint", "azure"]),
    ("Google", "google", &["google", "googlemail", "googleapis", "googleusercontent", "youtube", "goo", "withgoogle", "googlegroups"]), ("Apple", "apple", &["apple", "icloud", "me"]),
    ("Netflix", "netflix", &["netflix"]), ("Facebook", "facebook", &["facebook", "facebookmail", "meta", "fb"]), ("Instagram", "instagram", &["instagram", "facebookmail", "meta"]), ("WhatsApp", "whatsapp", &["whatsapp", "meta"]),
    ("Poste Italiane", "posteitaliane", &["poste", "posteitaliane", "postepay"]), ("PostePay", "postepay", &["poste", "posteitaliane", "postepay"]), ("Intesa Sanpaolo", "intesasanpaolo", &["intesasanpaolo"]), ("UniCredit", "unicredit", &["unicredit", "unicreditgroup"]),
    ("Agenzia delle Entrate", "agenziaentrate", &["agenziaentrate", "gov"]), ("Commerzbank", "commerzbank", &["commerzbank"]), ("Deutsche Bank", "deutschebank", &["deutsche-bank", "deutschebank", "db"]), ("Booking.com", "booking", &["booking"]), ("eBay", "ebay", &["ebay", "ebay-kleinanzeigen"]),
    ("INPS", "inps", &["inps"]), ("PagoPA", "pagopa", &["pagopa"]), ("Nexi", "nexi", &["nexi", "nexigroup", "nexipayments"]), ("Aruba", "aruba", &["aruba", "arubapec"]), ("Fineco", "fineco", &["fineco", "finecobank"]),
    ("Banco BPM", "bancobpm", &["bancobpm"]), ("BPER", "bper", &["bper", "bperbanca"]), ("BNL", "bnl", &["bnl", "bnpparibas"]), ("Mediolanum", "mediolanum", &["mediolanum", "bancamediolanum"]), ("Revolut", "revolut", &["revolut"]), ("N26", "n26", &["n26"]), ("Satispay", "satispay", &["satispay"]),
    ("DHL", "dhl", &["dhl", "dhl-news", "dhlparcel", "dhlecommerce"]), ("FedEx", "fedex", &["fedex"]), ("Telepass", "telepass", &["telepass"]), ("Enel", "enel", &["enel", "enelenergia", "enelx"]),
    ("LinkedIn", "linkedin", &["linkedin"]), ("Spotify", "spotify", &["spotify"]), ("DocuSign", "docusign", &["docusign"]), ("Coinbase", "coinbase", &["coinbase"]), ("Binance", "binance", &["binance"]),
];
/// Also common words, or places.
const COMUNI: &[&str] = &["booking", "apple", "aruba"];
/// One letter wrong, missing or swapped with the next: "microsfot". Only for long names, short ones look like too many words.
fn quasi(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if b.len() < 8 || a.len() + 1 < b.len() || a.len() > b.len() + 1 || a == b { return false }
    let i = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[i..], &b[i..]);
    match a.len().cmp(&b.len()) {
        std::cmp::Ordering::Less => x == &y[1..],
        std::cmp::Ordering::Greater => &x[1..] == y,
        std::cmp::Ordering::Equal => x[1..] == y[1..] || x.len() > 1 && x[0] == y[1] && x[1] == y[0] && x[2..] == y[2..],
    }
}
/// "paypal" counts as PayPal only with a suffix brands use: anyone can buy "paypal.support".
fn vero(d: &str, veri: &[&str]) -> bool {
    let fine = d.rsplit('.').next().unwrap_or("");
    let seria = ["com", "net", "org", "gov", "dev", "jobs", "news"].contains(&fine) || fine.len() == 2 && !["tk", "ml", "ga", "cf", "gq", "cc", "ws", "pw", "su", "to"].contains(&fine);
    seria && veri.contains(&etichetta(d))
}
/// A domain dressed up as another, explained.
fn travestito(d: &str) -> Option<String> {
    let (e, chi, r) = (etichetta(d), proprietario(d), leggibile(d));
    if imitazione(d) { return Some(tr!("{0} usa lettere di un altro alfabeto che sembrano uguali alle nostre", r)) }
    for (nome, parola, veri) in MARCHI {
        if vero(d, veri) { continue }
        let simile: String = e.replace("rn", "m").replace("vv", "w").chars().filter(|c| *c != '-').map(|c| match c { '0' => 'o', '1' => 'l', '3' => 'e', '5' => 's', c => c }).collect();
        // "apple" and "booking" with other suffixes really exist; the other names don't.
        if e == *parola && COMUNI.contains(parola) { continue }
        if simile == *parola || quasi(&simile, parola) { return Some(tr!("{0} imita il nome di {1}", r, nome)) }
        let sotto = &d[..d.len() - chi.len()];
        if ["com", "it", "de"].iter().any(|t| sotto.starts_with(&format!("{parola}.{t}.")) || sotto.contains(&format!(".{parola}.{t}."))) { return Some(tr!("{0} finge di essere {1}, ma appartiene a {2}", r, nome, chi)) }
        // "booking" and "apple" are also common words.
        if !COMUNI.contains(parola) && e.split('-').any(|p| p == *parola) { return Some(tr!("{0} contiene il nome di {1}, ma non è un suo indirizzo", r, nome)) }
    }
    None
}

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
    vera
}
pub fn calendario_google(da: &str) -> bool { ["calendar-notification@google.com", "calendar-invite@google.com"].contains(&da.trim().to_lowercase().as_str()) }
/// Signs of a sender posing as another, from what it declares. `d`: the domain of `da`.
pub fn inganni(da: &Indirizzo, d: &str, rispondi_a: Option<&Indirizzo>) -> Vec<(Livello, String)> {
    let (nome, chi, mut out) = (da.name.trim(), leggibile(d), vec![]);
    if let Some(t) = travestito(d) { out.push((Danger, tr!("L'indirizzo del mittente è sospetto: {0}.", t))) }
    static INDIRIZZO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[a-z0-9._%+-]+@([a-z0-9.-]+\.[a-z]{2,})").unwrap());
    if let Some(x) = INDIRIZZO.captures(nome).and_then(|c| msg::norma_dominio(&c[1])) && proprietario(&x) != proprietario(d) {
        out.push((Danger, tr!("Il nome mostra un indirizzo di {0}, ma il messaggio parte da {1}.", leggibile(&x), chi)));
    } else if let Some(marchio) = si_spaccia(nome, d) {
        out.push((Warning, tr!("Si presenta come {0}, ma scrive da {1}.", marchio, chi)));
    }
    if let Some((a, r)) = rispondi_a.and_then(|a| Some((a, msg::norma_dominio(&a.address)?))) && proprietario(&r) != proprietario(d) && LIBERE.contains(&etichetta(&r)) && !LIBERE.contains(&etichetta(d)) {
        out.push((Warning, tr!("Le risposte non vanno a {0} ma a una casella gratuita: {1}.", chi, corto(&a.address))));
    }
    out
}
/// The known name someone uses without writing from its domain.
fn si_spaccia(nome: &str, d: &str) -> Option<&'static str> { MARCHI.iter().find(|(x, _, veri)| !vero(d, veri) && parola_intera(nome, x)).map(|x| x.0) }
const LIBERE: &[&str] = &["gmail", "googlemail", "outlook", "hotmail", "live", "yahoo", "gmx", "web", "libero", "virgilio", "aol", "proton", "protonmail", "mail", "tutanota", "yandex"];
fn parola_intera(testo: &str, parola: &str) -> bool {
    let (t, p) = (testo.to_lowercase(), parola.to_lowercase());
    t.match_indices(&p).any(|(i, _)| !t[..i].chars().next_back().is_some_and(char::is_alphanumeric) && !t[i + p.len()..].chars().next().is_some_and(char::is_alphanumeric))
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
pub const VERSIONE: u32 = 4;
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

#[cfg(test)]
mod prove {
    use super::*;
    fn note(crudo: &str) -> Vec<Nota> {
        let c = crudo.replace('\n', "\r\n");
        let m = msg::leggi(c.as_bytes());
        // The real sanitizing runs in a separate process: here the HTML as is will do.
        let p = m.html.as_ref().map(|h| Pulito { html: h.clone(), css: String::new(), bloccate: 0, elaborato: false, cid: Default::default(), remote: vec![], pixel: 0, traccia: vec![], passati: vec![] });
        let mut l = vec![];
        let verificato = mittente(c.as_bytes(), &m, &mut l);
        richieste(&m, p.as_ref(), verificato, &mut l);
        collegamenti(&m, p.as_ref(), None, &mut l);
        allegati(&m, &mut l);
        l
    }
    fn html(da: &str, verifica: &str, corpo: &str) -> Vec<Nota> { note(&format!("Authentication-Results: mx.x.it; {verifica}\nFrom: {da}\nSubject: x\nContent-Type: text/html; charset=utf-8\n\n{corpo}")) }
    fn ha(l: &[Nota], livello: Livello, t: &str) -> bool { l.iter().any(|x| x.level == livello && x.text.contains(t)) }

    #[test]
    fn domini() {
        for (d, p) in [("a.b.example.com", "example.com"), ("mail.bbc.co.uk", "bbc.co.uk"), ("example.de", "example.de"), ("co.uk", "co.uk"), ("x.y.it", "y.it")] { assert_eq!(proprietario(d), p) }
        for d in ["paypa1.com", "paypal-sicurezza.com", "paypal.com.accesso.ru", "arnazon.de", "login.microsoft-365.net", "xn--pypal-4ve.com", "g00gle.it"] { assert!(travestito(d).is_some(), "{d}") }
        for d in ["paypal.support", "secure.amazon.shop", "microsoft.tk"] { assert!(travestito(d).is_some_and(|t| t.contains("imita")), "{d}") }
        for d in ["amazon.co.uk", "google.dev", "apple.example", "paypal.com", "mail.paypal.it", "email.amazon.de", "accounts.google.com", "pineapple.com", "müller.de", "xn--mller-kva.de", "sparkasse-berlin.de", "email.apple.com", "facebookmail.com", "example.org", "meta.stackexchange.com", "hotel-booking.com"] { assert!(travestito(d).is_none(), "{d}: {:?}", travestito(d)) }
    }
    #[test]
    fn mittenti() {
        let l = html("Google <no-reply@accounts.google.com>", "dmarc=pass header.from=accounts.google.com", "<a href=\"https://myaccount.google.com/x\">Controlla</a>");
        assert!(l.iter().all(|x| x.level == Bene), "{l:?}");
        assert!(ha(&html("Banca <a@banca.it>", "dmarc=fail header.from=banca.it", ""), Danger, "fallito"));
        assert!(ha(&html("PayPal Servizio <x@offerte.example>", "dmarc=pass header.from=offerte.example", ""), Warning, "Si presenta come PayPal"));
        assert!(ha(&html("\"info@banca.it\" <x@offerte.example>", "dmarc=none", ""), Danger, "Il nome mostra"));
        assert!(!html("Mela Rossi <m@applicando.it>", "dmarc=pass", "").iter().any(|x| x.level > Info));
        assert!(ha(&note("From: Ditta <a@ditta.it>\nReply-To: b@gmail.com\n\nx"), Warning, "casella gratuita"));
        // Google Calendar: replies go to the organiser. Only if it's really Google.
        let evento = |esito: &str| note(&format!("Authentication-Results: mx.x.it; dmarc={esito} header.from=google.com\nFrom: Google Calendar <calendar-notification@google.com>\nReply-To: anna@gmail.com\n\nx"));
        assert!(!evento("pass").iter().any(|x| x.level > Info) && ha(&evento("pass"), Info, "anna@gmail.com") && ha(&evento("none"), Warning, "casella gratuita"));
        // A genuine signature from another domain doesn't vouch for this sender.
        assert!(!ha(&html("A <a@banca.it>", "dmarc=pass header.from=altro.it", ""), Bene, "verificato"));
    }
    #[test]
    fn verifica_inventata() {
        let v = |sopra: &str| note(&format!("{sopra}\nFrom: Banca <a@banca.it>\n\nx"));
        let buona = |l: Vec<Nota>| ha(&l, Bene, "è verificato");
        let esiti = "dkim=pass header.d=banca.it; dmarc=pass header.from=banca.it";
        assert!(buona(v(&format!("Received: from x (x [192.0.2.1])\n\tby mx.casella.it with ESMTPS id 1; Tue, 1 Dec 2026\nAuthentication-Results: mx.casella.it; {esiti}"))));
        assert!(buona(v(&format!("Received: from x by AM1.eurprd01.prod.outlook.com; x\nAuthentication-Results: spf=pass smtp.mailfrom=banca.it; {esiti}"))));
        assert!(buona(v(&format!("Authentication-Results: casella; {esiti}\nReceived: from x by mx.casella.it; x"))));
        // The mailbox does no checks and the line was written by the sender.
        for falso in ["mx.ladro.example", "spf=pass", ""] {
            let l = v(&format!("Received: from x by mx.casella.it; x\nAuthentication-Results: {falso}; {esiti}"));
            assert!(!buona(l.clone()) && ha(&l, Info, "non è una prova"), "{falso}: {l:?}");
        }
    }
    #[test]
    fn messaggi_costruiti_per_bloccare() {
        let t = std::time::Instant::now();
        let mut corpo = "<a href=\"https://a.example/\">".repeat(60_000);
        corpo += &"<a href=\"https://a.example/\">https://b.example</a>".repeat(20_000);
        corpo += &format!("<a href=\"https://{}@x.example/\">{}</a>", "a".repeat(500_000), "<".repeat(500_000));
        html("A <a@ditta.it>", &format!("dmarc=pass {}", "(".repeat(200_000)), &corpo);
        let mut m = String::from("From: a@b.it\nContent-Type: multipart/mixed; boundary=B\n\n");
        for i in 0..5000 { m += &format!("--B\nContent-Disposition: attachment; filename=\"{i}.exe\"\n\nMZ\n") }
        let r = referto(note(&(m + "--B--\n")));
        assert!(r.verdict == Danger && r.notes.len() <= 40);
        let mut z = b"PK\x01\x02".repeat(2_000_000);
        z.extend(b"PK\x05\x06"); z.extend([0; 18]);
        dentro_zip(&z);
        assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
    }
    #[test]
    fn collegamenti_ingannevoli() {
        let c = |h: &str| html("A <a@ditta.it>", "dmarc=pass header.from=ditta.it", h);
        assert!(ha(&c("<a href=\"https://evil.example/x\"><b>www.banca.it</b></a>"), Warning, "mostra banca.it ma porta a evil.example"));
        assert!(ha(&c("<a href=\"http://192.0.2.7/login\">Entra</a>"), Danger, "numerico"));
        assert!(ha(&c("<a href=\"https://banca.it@evil.example/\">Entra</a>"), Danger, "ingannare"));
        assert!(ha(&c("<a href=\"https://x.example/fattura.exe?a=1\">Fattura</a>"), Warning, "scarica un programma"));
        for buono in ["<a href=\"https://clic.ditta.it/1\">www.ditta.com</a>", "<a href=\"https://nodejs.org/x\">Node.js</a>", "<a href=\"https://shop.example.com/\">https://example.com/a</a>"] { assert!(!c(buono).iter().any(|x| x.level > Info), "{buono}") }
    }
    #[test]
    fn nomi_quasi_uguali() {
        for d in ["microsfot.com", "mcrosoft.com", "instagramm.com", "faceboook.com", "nexi-sicurezza.com", "inps-rimborsi.com", "dhl-consegna.top"] { assert!(travestito(d).is_some(), "{d}") }
        for d in ["paypay.ne.jp", "inps.it", "servizi.inps.gov.it", "aruba.it", "hotel-aruba.com", "nexi.it", "dhl.com", "unicredit.it", "post.ch", "n26.com"] { assert!(travestito(d).is_none(), "{d}: {:?}", travestito(d)) }
        assert!(!quasi("microsoft", "microsoft") && !quasi("micro", "microsoft") && !quasi("", "microsoft"));
    }
    #[test]
    fn che_cosa_chiede() {
        let (no, si) = ("dmarc=none", "dmarc=pass header.from=ditta.it");
        let c = |da: &str, v: &str, h: &str| html(da, v, h);
        let blocco = "Il tuo account è stato sospeso, <a href=\"https://accedi.example/x\">verifica i tuoi dati</a>";
        assert!(ha(&c("Nexi <x@ditta.it>", si, blocco), Danger, "Entra dal sito o dall'app di Nexi"));
        assert!(ha(&c("Ufficio <x@ditta.it>", no, blocco), Warning, "Mette fretta"));
        // Verified, or with links to its own site: every service writes like this.
        for (v, h) in [(si, blocco), (no, "Conferma il tuo account: <a href=\"https://www.ditta.it/x\">apri</a>"), (no, "Ci vediamo <a href=\"https://altro.example/\">qui</a>")] { assert!(!c("Ufficio <x@ditta.it>", v, h).iter().any(|x| x.level > Info), "{h}") }
        assert!(ha(&c("Corriere <x@ditta.it>", no, "Il tuo pacco è in giacenza: <a href=\"https://paga.pages.dev/\">paga</a>"), Danger, "paga.pages.dev"));
        assert!(ha(&c("X <x@ditta.it>", no, "Ti ho ripreso con la webcam. Paga a bc1qxy2kgdygjrsqtzq2n0yrf2493p83kkfjhx0wlh"), Danger, "ricatto"));
        assert!(!c("X <x@ditta.it>", no, "Vendo una webcam usata").iter().any(|x| x.level > Info));
        assert!(ha(&c("X <x@ditta.it>", si, "Vi comunichiamo che il nostro IBAN è cambiato"), Warning, "IBAN nuovo"));
        assert!(!c("X <x@ditta.it>", si, "Il nostro IBAN è IT00X").iter().any(|x| x.level > Info));
        for t in ["Your account has been suspended", "Ihr Konto wurde gesperrt", "Please verify your identity", "Aggiorna il metodo di pagamento"] { assert!(mette_fretta(t), "{t}") }
        for t in ["Verbale della riunione", "Il conto della cena", "Your order has shipped", ""] { assert!(!mette_fretta(t), "{t}") }
    }
    #[test]
    fn allegati_pericolosi() {
        let a = |nome: &str, dati: &[u8]| { use base64::Engine; note(&format!("From: a@b.it\nContent-Type: multipart/mixed; boundary=B\n\n--B\nContent-Type: text/plain\n\nx\n--B\nContent-Type: application/octet-stream\nContent-Disposition: attachment; filename*=utf-8''{}\nContent-Transfer-Encoding: base64\n\n{}\n--B--\n", percent_encoding::utf8_percent_encode(nome, percent_encoding::NON_ALPHANUMERIC), base64::engine::general_purpose::STANDARD.encode(dati))) };
        assert!(ha(&a("fattura.pdf.exe", b"x"), Danger, "travestito"));
        assert!(ha(&a("foto.jpg", b"MZ\x90"), Danger, "anche se il nome"));
        assert!(ha(&a("fattura\u{202e}fdp.js", b"x"), Danger, "nascondono"));
        assert!(ha(&a("ordine.html", b"<x>"), Warning, "pagina web"));
        assert!(ha(&a("accesso.html", b"<input name=p type='password'>"), Danger, "accesso finto"));
        assert!(ha(&a("listino.xlsm", b"x"), Warning, "macro"));
        assert!(ha(&a("contratto.pdf", b"%PDF-1.7"), Bene, "tipo pericoloso"));
        let mut z = b"PK\x03\x04".to_vec();
        let da = z.len() as u32;
        z.extend(b"PK\x01\x02"); z.extend([0; 4]); z.extend([1, 0]); z.extend([0; 18]); z.extend([5, 0]); z.extend([0; 16]); z.extend(b"a.exe");
        z.extend(b"PK\x05\x06"); z.extend([0; 12]); z.extend(da.to_le_bytes()); z.extend([0; 2]);
        let l = a("foto.zip", &z);
        assert!(ha(&l, Danger, "c'è un programma: a.exe") && ha(&l, Warning, "protetto da password"), "{l:?}");
        for i in 0..z.len() { dentro_zip(&z[..i]); }
    }
    #[test]
    fn risposte_di_clamd() {
        assert_eq!(risposta("stream: OK"), Virus::Pulito);
        assert_eq!(risposta("stream: Eicar-Signature FOUND"), Virus::Trovato("Eicar-Signature".into()));
        for r in ["", "INSTREAM size limit exceeded. ERROR", "stream: x ERROR"] { assert_eq!(risposta(r), Virus::Guasto) }
        assert_eq!(nota_virus("Heuristics.Encrypted.Zip", "x").level, Warning);
        assert_eq!(nota_virus("Win.Trojan.A", "x").level, Danger);
        let t = 1_798_000_000_000;
        assert_eq!(eta_firme("ClamAV 1.4.6/27500/Tue Dec  1 10:21:03 2026", t).map(|g| g > 7), Some(true));
        assert_eq!(eta_firme("ClamAV 1.4.6", t), None);
    }
}
