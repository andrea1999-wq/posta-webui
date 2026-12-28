//! Online calendars: CalDAV (read and write) and read-only iCal addresses. Events are never saved
//! to disk: they are requested when needed. The rules of network.rs apply: HTTPS only and public addresses only.
//! Google speaks CalDAV too, but you sign in with the token from oauth.rs and its API gives the list of calendars.
use crate::{calendar::{self as ical, Evento, Nuovo}, db::{Archivio, Calendario, Fonte}, error::{Errore, Esito}, oauth::{self, Chi, Cliente, Scopo}, network};
use futures::StreamExt;
use reqwest::{Method, StatusCode, header};
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, sync::{Arc, Mutex}, time::{Duration, Instant}};
use url::Url;

mod connect;
mod events;
mod edit;
mod invitations;
#[cfg(test)]
mod tests;

use events::*;

const MAX: usize = 20 * 1024 * 1024;
const NUOVO: [(&str, &str); 1] = [("if-none-match", "*")];
const FRESCO: Duration = Duration::from_secs(15 * 60);
const DAV: &str = "DAV:";
const CAL: &str = "urn:ietf:params:xml:ns:caldav";
const COLORI: [&str; 8] = ["#1a73e8", "#0b8043", "#d50000", "#f4511e", "#8e24aa", "#039be5", "#616161", "#c0841a"];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Voce { pub calendar_id: String, pub href: String, pub etag: Option<String>, pub editable: bool, #[serde(flatten)] pub evento: Evento }
/// What to change or remove, as the browser received it.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quale { pub calendar_id: String, pub href: String, pub etag: Option<String>, pub recurrence_id: Option<String>, #[serde(default)] pub occurrence: String }

pub struct Calendari { db: Arc<Archivio>, http: reqwest::Client, interni: bool, abbonati: Mutex<HashMap<String, (Instant, Arc<String>)>>, pronti: Mutex<HashMap<String, Pronto>>, /** Whose events were just changed from here. */ mossi: Mutex<HashSet<String>> }
/// A period someone looked at, kept ready for the next click. Only in memory.
struct Pronto { utente: String, da: i64, a: i64, tz: String, fatto: Instant, chiesto: Instant, dati: Value }
const MAX_PERIODI: usize = 6;
/// Nobody asked for it in this time: it's no longer refreshed.
const LASCIATO: Duration = Duration::from_secs(3 * 86_400);
/// Refreshed only if older than this: the round comes every ten minutes.
const DA_RIFARE: Duration = Duration::from_secs(8 * 60);
struct Risposta { stato: StatusCode, url: Url, etag: Option<String>, testo: String }
/// What we sign in with. Google's token lasts an hour and only goes to Google.
enum Entra { Password(String, String), Gettone { c: Cliente, utente: String, gettone: String } }

/// Credentials only go to the service they were given for: same server or its neighbours (p42-caldav.icloud.com).
fn stesso_servizio(a: &Url, b: &Url) -> bool {
    let (Some(x), Some(y)) = (a.host_str(), b.host_str()) else { return false };
    if a.scheme() != b.scheme() || a.port_or_known_default() != b.port_or_known_default() { return false }
    let genitore = |h: &str| h.split_once('.').map(|p| p.1.to_string()).filter(|p| p.contains('.') && p.bytes().any(|c| c.is_ascii_alphabetic()));
    x == y || genitore(x).is_some_and(|p| y == p || y.ends_with(&format!(".{p}")))
}
fn no<T>(m: &str) -> Esito<T> { Err(Errore::Dati(m.into())) }
fn figlio<'a>(n: roxmltree::Node<'a, 'a>, ns: &str, nome: &str) -> Option<roxmltree::Node<'a, 'a>> { n.children().find(|c| c.has_tag_name((ns, nome))) }
/// (href, properties found) of each response.
fn risposte<'a>(d: &'a roxmltree::Document<'a>) -> Vec<(String, Vec<roxmltree::Node<'a, 'a>>)> {
    d.root_element().children().filter(|n| n.has_tag_name((DAV, "response"))).filter_map(|r| {
        let href = figlio(r, DAV, "href")?.text()?.trim().to_string();
        let p = r.children().filter(|n| n.has_tag_name((DAV, "propstat")))
            .filter(|p| figlio(*p, DAV, "status").and_then(|s| s.text()).is_none_or(|s| s.split(' ').nth(1).is_some_and(|c| c.starts_with('2'))))
            .filter_map(|p| figlio(p, DAV, "prop")).flat_map(|p| p.children().filter(|n| n.is_element())).collect();
        Some((href, p))
    }).collect()
}
fn xml(s: &str) -> Esito<roxmltree::Document<'_>> { roxmltree::Document::parse(s.trim_start_matches('\u{feff}').trim_start()).map_err(|_| Errore::Server(tr!("il calendario ha dato una risposta che non si capisce"))) }
/// Google said no: if it depends on the server or the moment we explain it, otherwise `None`. Its text is never repeated.
fn rifiuto_google(r: &Risposta) -> Option<Errore> {
    let c = |l: &[&str]| l.iter().any(|x| r.testo.contains(x));
    if c(&["accessNotConfigured", "SERVICE_DISABLED", "has not been used in project"]) { 
        let api = if r.url.path().starts_with("/caldav/") { "CalDAV API" } else { "Google Calendar API" };
        return Some(Errore::Server(tr!("Su Google è spenta {0}. Per i calendari servono Google Calendar API e CalDAV API: chi gestisce questo server le accende seguendo i passi in Impostazioni, Accessi. Poi aspetta qualche minuto e riprova ({1})", api, "accessNotConfigured")));
    }
    if r.stato == 429 || r.stato.is_server_error() || c(&["ateLimitExceeded", "quotaExceeded"]) { return Some(Errore::Rete(tr!("{0} in questo momento non risponde", "Google"))) }
    None
}
fn colore(s: &str) -> Option<String> { s.trim().get(..7).filter(|c| c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())).map(str::to_lowercase) }
fn nome(s: &str) -> String { s.chars().filter(|c| !c.is_control()).take(100).collect::<String>().trim().to_string() }

impl Calendari {
    pub fn nuovi(db: Arc<Archivio>, interni: bool) -> Self {
        let http = if interni { reqwest::Client::builder().tls_backend_preconfigured(network::config_tls()).redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(20)).no_proxy().build().expect("client HTTP") } else { network::client_http() };
        Calendari { db, http, interni, abbonati: Default::default(), pronti: Default::default(), mossi: Default::default() }
    }
    /// `webcal://` is HTTPS under another name. A numeric address would skip the DNS check.
    pub fn indirizzo(&self, s: &str) -> Esito<Url> {
        let s = s.trim();
        let s = ["webcals://", "webcal://"].iter().find_map(|p| s.strip_prefix(p)).map_or_else(|| if s.contains("://") { s.to_string() } else { format!("https://{s}") }, |r| format!("https://{r}"));
        let u = Url::parse(&s).map_err(|_| Errore::Dati(tr!("Indirizzo del calendario non valido")))?;
        self.ammesso(&u)?;
        if !u.username().is_empty() || u.password().is_some() { return no(&tr!("Nome e password vanno nei loro campi, non nell'indirizzo")) }
        Ok(u)
    }
    fn ammesso(&self, u: &Url) -> Esito<()> {
        if u.as_str().len() > 2000 { return no(&tr!("L'indirizzo è troppo lungo")) }
        if self.interni && ["http", "https"].contains(&u.scheme()) { return Ok(()) }
        if u.scheme() != "https" { return no(&tr!("Il calendario deve avere un indirizzo https")) }
        if !matches!(u.host(), Some(url::Host::Domain(_))) { return no(&tr!("Serve il nome del server, non un numero")) }
        Ok(())
    }
    /// One request, following a few redirects by hand. With credentials we stay within the same service.
    async fn chiedi(&self, m: &str, u: &Url, chi: Option<&Entra>, intestazioni: &[(&str, &str)], corpo: Option<String>) -> Esito<Risposta> {
        let mut u = u.clone();
        // Extra safeguard: a Google token must never end up on another server.
        if let Some(Entra::Gettone { c, .. }) = chi { let (a, b) = oauth::calendari(c); if ![a, b].iter().any(|x| x.origin() == u.origin()) { return Err(Errore::Interno("calendario di Google su un altro server".into())) } }
        let muto = |u: &Url| Errore::Rete(match u.host_str() { Some(h) => tr!("{0} non risponde", h), None => tr!("il calendario non risponde") });
        for _ in 0..5 {
            self.ammesso(&u)?;
            let mut r = self.http.request(Method::from_bytes(m.as_bytes()).expect("metodo"), u.as_str()).header(header::USER_AGENT, "Posta");
            match chi { Some(Entra::Password(n, p)) => r = r.basic_auth(n, Some(p)), Some(Entra::Gettone { gettone, .. }) => r = r.bearer_auth(gettone), None => {} }
            for (k, v) in intestazioni { r = r.header(*k, *v) }
            if let Some(c) = &corpo { r = r.body(c.clone()) }
            let mut r = r.send().await.map_err(|_| muto(&u))?;
            if [301, 302, 303, 307, 308].contains(&r.status().as_u16()) {
                let n = r.headers().get(header::LOCATION).and_then(|l| l.to_str().ok()).and_then(|l| u.join(l).ok()).ok_or_else(|| muto(&u))?;
                if match chi { None => false, Some(Entra::Password(..)) => !stesso_servizio(&u, &n), Some(Entra::Gettone { .. }) => u.origin() != n.origin() } { return Err(Errore::Server(tr!("{0} rimanda a un altro servizio ({1}): usa direttamente quell'indirizzo", u.host_str().unwrap_or(""), n.host_str().unwrap_or("")))) }
                u = n;
                continue;
            }
            let (stato, etag) = (r.status(), r.headers().get(header::ETAG).and_then(|e| e.to_str().ok()).map(String::from));
            let mut dati = vec![];
            while let Some(p) = r.chunk().await.map_err(|_| muto(&u))? { dati.extend_from_slice(&p); if dati.len() > MAX { return Err(Errore::Server(tr!("il calendario è troppo grande"))) } }
            if let Some(Entra::Gettone { c, utente, .. }) = chi { if stato == 401 { oauth::dimentica(c, utente); return Err(Errore::Server(oauth::spiega(c.chi, c.uso, "invalid_grant", ""))) } }
            else if stato == 401 || stato == 403 && chi.is_some() && m == "PROPFIND" { return Err(Errore::Server(tr!("{0}: nome utente o password non accettati. Molti servizi vogliono una password per le app.", u.host_str().unwrap_or("")))) }
            return Ok(Risposta { stato, url: u, etag, testo: String::from_utf8_lossy(&dati).into_owned() });
        }
        Err(Errore::Server(tr!("il calendario continua a rimandare altrove")))
    }
    async fn propfind(&self, u: &Url, chi: &Entra, profondo: &str, prop: &str) -> Esito<Risposta> {
        let corpo = format!(r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:" xmlns:c="{CAL}" xmlns:a="http://apple.com/ns/ical/"><d:prop>{prop}</d:prop></d:propfind>"#);
        self.chiedi("PROPFIND", u, Some(chi), &[("depth", profondo), ("content-type", "application/xml; charset=utf-8")], Some(corpo)).await
    }
}
