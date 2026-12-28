//! Online calendars: CalDAV (read and write) and read-only iCal addresses. Events are never saved
//! to disk: they are requested when needed. The rules of network.rs apply: HTTPS only and public addresses only.
//! Google speaks CalDAV too, but you sign in with the token from oauth.rs and its API gives the list of calendars.
use crate::{calendar::{self as ical, Evento, Nuovo}, db::{Archivio, Calendario, Fonte}, error::{Errore, Esito}, oauth::{self, Chi, Cliente, Scopo}, network};
use futures::StreamExt;
use reqwest::{Method, StatusCode, header};
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::{Arc, Mutex}, time::{Duration, Instant}};
use url::Url;

const MAX: usize = 20 * 1024 * 1024;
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

pub struct Calendari { db: Arc<Archivio>, http: reqwest::Client, interni: bool, abbonati: Mutex<HashMap<String, (Instant, Arc<String>)>>, pronti: Mutex<HashMap<String, Pronto>> }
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
        Calendari { db, http, interni, abbonati: Default::default(), pronti: Default::default() }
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

    // ---- collegare ----------------------------------------------------------------------------------

    /// From the service address to the user's calendars (RFC 6764 and 4791).
    async fn trova(&self, base: &Url, chi: &Entra) -> Esito<Vec<Calendario>> {
        let mut da = vec![base.clone()];
        if let Ok(w) = base.join("/.well-known/caldav") { da.push(w) }
        let mut ultimo = Errore::Server(tr!("Qui non c'è un calendario CalDAV: controlla l'indirizzo"));
        for u in da {
            let r = match self.propfind(&u, chi, "0", "<d:resourcetype/><d:current-user-principal/><c:calendar-home-set/>").await { Ok(r) => r, Err(e @ Errore::Server(_)) => return Err(e), Err(e) => { ultimo = e; continue } };
            if r.stato != 207 { continue }
            let (casa, principale, calendario) = {
                let d = xml(&r.testo)?;
                let p: Vec<_> = risposte(&d).into_iter().flat_map(|x| x.1).collect();
                let href = |ns: &str, n: &str| p.iter().find(|x| x.has_tag_name((ns, n))).and_then(|x| figlio(*x, DAV, "href")).and_then(|h| h.text()).and_then(|h| r.url.join(h.trim()).ok());
                (href(CAL, "calendar-home-set"), href(DAV, "current-user-principal"), p.iter().any(|x| x.has_tag_name((DAV, "resourcetype")) && figlio(*x, CAL, "calendar").is_some()))
            };
            let casa = if calendario { Some(r.url.clone()) } else if casa.is_some() { casa } else if let Some(p) = principale {
                self.vicino(&r.url, &p)?;
                let r = self.propfind(&p, chi, "0", "<c:calendar-home-set/>").await?;
                let d = xml(&r.testo)?;
                risposte(&d).into_iter().flat_map(|x| x.1).find(|x| x.has_tag_name((CAL, "calendar-home-set"))).and_then(|x| figlio(x, DAV, "href")).and_then(|h| h.text()).and_then(|h| r.url.join(h.trim()).ok())
            } else { None };
            let Some(casa) = casa else { continue };
            self.vicino(&r.url, &casa)?;
            return self.elenca(&casa, chi, if calendario { "0" } else { "1" }).await;
        }
        Err(ultimo)
    }
    fn vicino(&self, a: &Url, b: &Url) -> Esito<()> { if stesso_servizio(a, b) { Ok(()) } else { Err(Errore::Server(tr!("il calendario rimanda a un altro servizio"))) } }
    async fn elenca(&self, casa: &Url, chi: &Entra, profondo: &str) -> Esito<Vec<Calendario>> {
        let r = self.propfind(casa, chi, profondo, "<d:resourcetype/><d:displayname/><d:current-user-privilege-set/><c:supported-calendar-component-set/><a:calendar-color/>").await?;
        if r.stato != 207 { return Err(Errore::Server(tr!("il servizio non dà l'elenco dei calendari"))) }
        let d = xml(&r.testo)?;
        let mut l = vec![];
        for (href, p) in risposte(&d) {
            let t = |ns: &str, n: &str| p.iter().find(|x| x.has_tag_name((ns, n))).copied();
            if !t(DAV, "resourcetype").is_some_and(|x| figlio(x, CAL, "calendar").is_some()) { continue }
            // To-do lists are calendars without events.
            if t(CAL, "supported-calendar-component-set").is_some_and(|s| { let mut c = s.children().filter(|c| c.is_element()).peekable(); c.peek().is_some() && !c.any(|c| c.attribute("name") == Some("VEVENT")) }) { continue }
            let url = r.url.join(&href).map_err(|_| Errore::Server(tr!("indirizzo di calendario non valido")))?;
            self.vicino(&r.url, &url)?;
            let scrive = t(DAV, "current-user-privilege-set").is_none_or(|s| s.descendants().any(|n| ["write", "write-content", "all"].iter().any(|k| n.has_tag_name((DAV, *k)))));
            let n = nome(t(DAV, "displayname").and_then(|x| x.text()).unwrap_or(""));
            let col = p.iter().find(|x| x.tag_name().name() == "calendar-color").and_then(|x| x.text()).and_then(colore).unwrap_or_else(|| COLORI[l.len() % COLORI.len()].into());
            l.push(Calendario { id: String::new(), fonte: String::new(), url: url.into(), nome: if n.is_empty() { tr!("Calendario") } else { n }, colore: col, visibile: true, scrive });
            if l.len() >= 100 { break }
        }
        if l.is_empty() { return Err(Errore::Server(tr!("Accesso riuscito, ma non c'è nessun calendario"))) }
        Ok(l)
    }
    pub async fn collega(&self, utente: &str, tipo: &str, titolo: &str, url: &str, nome_utente: &str, password: &str) -> Esito<()> {
        if self.db.fonti(utente)?.len() >= 20 { return no(&tr!("Al massimo 20 servizi di calendario")) }
        let u = self.indirizzo(url)?;
        let titolo = nome(titolo);
        let titolo = if titolo.is_empty() { u.host_str().map_or_else(|| tr!("Calendario"), str::to_string) } else { titolo };
        let mut f = Fonte { id: String::new(), tipo: tipo.into(), nome: titolo.clone(), url: u.to_string(), utente: nome_utente.trim().into(), password: password.into() };
        let l = match tipo {
            "caldav" => {
                if f.utente.is_empty() || password.is_empty() || f.utente.len() > 320 || password.len() > 1024 || f.utente.contains(':') { return no(&tr!("Servono nome utente e password")) }
                self.trova(&u, &Entra::Password(f.utente.clone(), password.into())).await?
            }
            "ics" => {
                (f.utente, f.password) = Default::default();
                let t = self.scarica(&u).await?;
                espandi(t, 0, 0, chrono_tz::UTC).await?;
                vec![Calendario { id: String::new(), fonte: String::new(), url: u.into(), nome: titolo, colore: COLORI[self.db.calendari(utente)?.len() % COLORI.len()].into(), visibile: true, scrive: false }]
            }
            _ => return no(&tr!("Tipo di calendario non valido")),
        };
        self.db.salva_fonte(utente, &f, &l)
    }
    /// With the permission just granted. The same account already connected keeps names and colours: only the access changes.
    pub async fn collega_google(&self, utente: &str, email: &str, rinnovo: &str) -> Esito<()> {
        let fonti = self.db.fonti(utente)?;
        let vecchia = fonti.iter().find(|f| f.tipo == "google" && f.utente.eq_ignore_ascii_case(email));
        if vecchia.is_none() && fonti.len() >= 20 { return no(&tr!("Al massimo 20 servizi di calendario")) }
        let c = self.db.cliente(Chi::Google)?.per(Scopo::Calendario);
        oauth::dimentica(&c, email);
        let f = Fonte { id: String::new(), tipo: "google".into(), nome: "Google".into(), url: oauth::calendari(&c).1.into(), utente: vecchia.map_or(email, |v| &v.utente).into(), password: rinnovo.into() };
        let l = self.elenca_google(&f).await?;
        let Some(v) = vecchia else { return self.db.salva_fonte(utente, &f, &l) };
        self.db.cambia_password_fonte(utente, &v.id, rinnovo)?;
        self.db.aggiorna_fonte(utente, &v.id, &l)
    }
    async fn entra(&self, f: &Fonte) -> Esito<Entra> {
        if f.tipo != "google" { return Ok(Entra::Password(f.utente.clone(), f.password.clone())) }
        let c = self.db.cliente(Chi::Google)?.per(Scopo::Calendario);
        let gettone = oauth::gettone(&c, &f.utente, &f.password).await?;
        Ok(Entra::Gettone { c, utente: f.utente.clone(), gettone })
    }
    /// Google's API knows names, colours and permissions; events go through CalDAV, and calendars missing there are left out.
    async fn elenca_google(&self, f: &Fonte) -> Esito<Vec<Calendario>> {
        let (chi, (api, radice)) = (self.entra(f).await?, oauth::calendari(&self.db.cliente(Chi::Google)?));
        let rifiutato = |r: &Risposta| rifiuto_google(r).unwrap_or_else(|| Errore::Server(tr!("il calendario ha risposto con un errore ({0})", r.stato.as_u16())));
        let (mut voci, mut pagina): (Vec<Value>, _) = (vec![], String::new());
        for _ in 0..5 {
            let mut u = api.clone();
            u.query_pairs_mut().append_pair("maxResults", "250");
            if !pagina.is_empty() { u.query_pairs_mut().append_pair("pageToken", &pagina); }
            let r = self.chiedi("GET", &u, Some(&chi), &[("accept", "application/json")], None).await?;
            if r.stato != 200 { return Err(rifiutato(&r)) }
            let v: Value = serde_json::from_str(&r.testo).map_err(|_| Errore::Server(tr!("il calendario ha dato una risposta che non si capisce")))?;
            // Some calendars of other people only show whether the person is busy: useless here.
            voci.extend(v["items"].as_array().into_iter().flatten().filter(|x| x["id"].is_string() && x["deleted"] != true && x["accessRole"] != "freeBusyReader").cloned());
            match v["nextPageToken"].as_str() { Some(p) if voci.len() < 100 => pagina = p.into(), _ => break }
        }
        voci.sort_by_key(|x| x["primary"] != true);
        voci.truncate(100);
        let uno = |(i, x): (usize, &Value)| {
            let (chi, mut u, x) = (&chi, radice.clone(), x.clone());
            async move {
                let t = |k: &str| x[k].as_str().unwrap_or_default();
                u.path_segments_mut().expect("indirizzo").pop_if_empty().extend([t("id"), "events"]);
                let r = self.propfind(&u, chi, "0", "<d:resourcetype/>").await?;
                if let Some(e) = rifiuto_google(&r) { return Err(e) }
                if r.stato != 207 { return Ok(None) }
                // The address as Google writes it: it's the one found again in the events.
                let Some(url) = risposte(&xml(&r.testo)?).into_iter().next().and_then(|x| r.url.join(&x.0).ok()).filter(|n| n.origin() == u.origin()) else { return Ok(None) };
                let n = [t("summaryOverride"), t("summary")].map(nome).into_iter().find(|n| !n.is_empty()).unwrap_or_else(|| tr!("Calendario"));
                Ok(Some(Calendario { id: String::new(), fonte: String::new(), url: url.into(), nome: n, colore: colore(t("backgroundColor")).unwrap_or_else(|| COLORI[i % COLORI.len()].into()), visibile: x["selected"] == true || x["primary"] == true, scrive: t("accessRole") == "owner" || t("accessRole").starts_with("writer") }))
            }
        };
        let trovati: Vec<Esito<Option<Calendario>>> = futures::stream::iter(voci.iter().enumerate().map(uno)).buffered(6).collect().await;
        let l: Vec<Calendario> = trovati.into_iter().collect::<Esito<Vec<_>>>()?.into_iter().flatten().collect();
        if l.is_empty() { return Err(Errore::Server(tr!("Accesso riuscito, ma non c'è nessun calendario"))) }
        Ok(l)
    }
    /// Reads the list again: calendars added and removed on the service.
    pub async fn aggiorna(&self, utente: &str, id: &str) -> Esito<()> {
        let f = self.db.fonte(utente, id)?;
        if f.tipo == "ics" { for c in self.db.calendari(utente)?.iter().filter(|c| c.0.fonte == f.id) { self.b().remove(&c.0.id); } return Ok(()) }
        let l = if f.tipo == "google" { self.elenca_google(&f).await? } else { self.trova(&self.indirizzo(&f.url)?, &self.entra(&f).await?).await? };
        self.db.aggiorna_fonte(utente, id, &l)
    }

    // ---- eventi -------------------------------------------------------------------------------------

    fn b(&self) -> std::sync::MutexGuard<'_, HashMap<String, (Instant, Arc<String>)>> { self.abbonati.lock().unwrap_or_else(|e| e.into_inner()) }
    async fn scarica(&self, u: &Url) -> Esito<Arc<String>> {
        let r = self.chiedi("GET", u, None, &[("accept", "text/calendar")], None).await?;
        if !r.stato.is_success() { return Err(Errore::Server(tr!("l'indirizzo iCal non funziona più ({0})", r.stato.as_u16()))) }
        if !r.testo.trim_start_matches('\u{feff}').trim_start().get(..15).is_some_and(|t| t.eq_ignore_ascii_case("BEGIN:VCALENDAR")) { return Err(Errore::Server(tr!("A questo indirizzo non c'è un calendario iCal"))) }
        Ok(Arc::new(r.testo))
    }
    async fn di_uno(&self, c: &Calendario, f: &Fonte, da: i64, a: i64, tz: chrono_tz::Tz) -> Esito<Vec<Voce>> {
        let voce = |href: &str, etag: Option<String>, e: Evento| Voce { calendar_id: c.id.clone(), href: href.into(), etag, editable: c.scrive, evento: e };
        let u = self.indirizzo(&c.url)?;
        if f.tipo == "ics" {
            let pronto = self.b().get(&c.id).filter(|x| x.0.elapsed() < FRESCO).map(|x| x.1.clone());
            let t = match pronto { Some(t) => t, None => { let t = self.scarica(&u).await?; let mut m = self.b(); m.retain(|_, x| x.0.elapsed() < FRESCO); m.insert(c.id.clone(), (Instant::now(), t.clone())); t } };
            return Ok(espandi(t, da, a, tz).await?.into_iter().map(|e| voce("", None, e)).collect());
        }
        let z = |s: i64| chrono::DateTime::from_timestamp(s, 0).unwrap_or_default().format("%Y%m%dT%H%M%SZ").to_string();
        // One extra day on each side: all-day events have no time zone.
        let corpo = format!(r#"<?xml version="1.0" encoding="utf-8"?><c:calendar-query xmlns:d="DAV:" xmlns:c="{CAL}"><d:prop><d:getetag/><c:calendar-data/></d:prop><c:filter><c:comp-filter name="VCALENDAR"><c:comp-filter name="VEVENT"><c:time-range start="{}" end="{}"/></c:comp-filter></c:comp-filter></c:filter></c:calendar-query>"#, z(da - 86_400), z(a + 86_400));
        let r = self.chiedi("REPORT", &u, Some(&self.entra(f).await?), &[("depth", "1"), ("content-type", "application/xml; charset=utf-8")], Some(corpo)).await?;
        if r.stato != 207 { return Err(rifiuto_google(&r).filter(|_| f.tipo == "google").unwrap_or_else(|| Errore::Server(tr!("il calendario ha risposto con un errore ({0})", r.stato.as_u16())))) }
        let trovati: Vec<(String, Option<String>, String)> = {
            let d = xml(&r.testo)?;
            risposte(&d).into_iter().filter_map(|(href, p)| {
                let t = |ns: &str, n: &str| p.iter().find(|x| x.has_tag_name((ns, n))).map(|x| x.children().filter_map(|c| c.text()).collect::<String>());
                Some((r.url.join(&href).ok()?.path().to_string(), t(DAV, "getetag"), t(CAL, "calendar-data").filter(|t| !t.is_empty())?))
            }).collect()
        };
        let mut out = vec![];
        let grezzi = crate::language::fuori(move || trovati.into_iter().map(|(h, e, t)| (h, e, ical::espandi(&t, da, a, tz))).collect::<Vec<_>>()).await.map_err(|_| Errore::Server(tr!("un evento non si riesce a leggere")))?;
        for (h, etag, e) in grezzi { match e { Ok(l) => out.extend(l.into_iter().map(|x| voce(&h, etag.clone(), x))), Err(e) => tracing::debug!(errore = %e, "evento saltato") } }
        Ok(out)
    }
    /// The events of all calendars (or one). If one doesn't answer the others are shown all the same.
    fn p(&self) -> std::sync::MutexGuard<'_, HashMap<String, Pronto>> { self.pronti.lock().unwrap_or_else(|e| e.into_inner()) }
    /// Which calendars are shown is part of the name: turning one off or removing it leaves the old copy unused.
    fn chiave(&self, utente: &str, da: i64, a: i64, tz: &str) -> Esito<String> {
        let c: Vec<String> = self.db.calendari(utente)?.into_iter().filter(|c| c.0.visibile).map(|c| c.0.id).collect();
        Ok(format!("{utente}\0{da}\0{a}\0{tz}\0{}", c.join(",")))
    }
    /// What is already known of a period, without waiting for anyone: whoever gets it asks again for the current one.
    pub fn eventi_pronti(&self, utente: &str, da: i64, a: i64, tz: &str) -> Esito<Option<Value>> {
        let k = self.chiave(utente, da, a, tz)?;
        Ok(self.p().get_mut(&k).map(|p| { p.chiesto = Instant::now(); let mut v = p.dati.clone(); v["stale"] = true.into(); v }))
    }
    /// As `eventi`, and keeps them for next time. Not if a calendar didn't answer.
    pub async fn eventi_tenuti(&self, utente: &str, da: i64, a: i64, tz: &str) -> Esito<Value> {
        let k = self.chiave(utente, da, a, tz)?;
        let v = self.eventi(utente, None, da, a, tz).await?;
        if v["errors"].as_array().is_some_and(|e| e.is_empty()) {
            let mut p = self.p();
            let ora = Instant::now();
            p.insert(k, Pronto { utente: utente.into(), da, a, tz: tz.into(), fatto: ora, chiesto: ora, dati: v.clone() });
            while p.values().filter(|x| x.utente == utente).count() > MAX_PERIODI {
                let Some(via) = p.iter().filter(|(_, x)| x.utente == utente).min_by_key(|(_, x)| x.chiesto).map(|(k, _)| k.clone()) else { break };
                p.remove(&via);
            }
        }
        Ok(v)
    }
    /// Refreshes the periods this user looks at, one at a time.
    pub async fn ripassa(&self, utente: &str) {
        let l: Vec<(String, i64, i64, String)> = {
            let mut p = self.p();
            p.retain(|_, x| x.chiesto.elapsed() < LASCIATO);
            p.iter().filter(|(_, x)| x.utente == utente && x.fatto.elapsed() >= DA_RIFARE).map(|(k, x)| (k.clone(), x.da, x.a, x.tz.clone())).collect()
        };
        for (k, da, a, tz) in l {
            // Calendars changed meanwhile: that copy can't be asked for any more.
            if self.chiave(utente, da, a, &tz).ok().as_ref() != Some(&k) { self.p().remove(&k); continue }
            match self.eventi(utente, None, da, a, &tz).await {
                Ok(v) if v["errors"].as_array().is_some_and(|e| e.is_empty()) => if let Some(p) = self.p().get_mut(&k) { p.dati = v; p.fatto = Instant::now() },
                Ok(_) => tracing::info!("calendario non preparato: non risponde"),
                Err(e) => tracing::info!(errore = %e, "calendario non preparato"),
            }
        }
    }
    pub async fn eventi(&self, utente: &str, solo: Option<&str>, da: i64, a: i64, tz: &str) -> Esito<Value> {
        if a <= da || a - da > 400 * 86_400 { return no(&tr!("Il periodo può essere al massimo di un anno")) }
        let tz = ical::fuso(tz)?;
        let l: Vec<_> = self.db.calendari(utente)?.into_iter().filter(|c| solo.map_or(c.0.visibile, |s| s == c.0.id)).collect();
        if solo.is_some() && l.is_empty() { return Err(Errore::Assente(tr!("Calendario non trovato"))) }
        let esiti = futures::future::join_all(l.iter().map(|(c, f)| async move { tokio::time::timeout(Duration::from_secs(25), self.di_uno(c, f, da, a, tz)).await.unwrap_or_else(|_| Err(Errore::Tempo(tr!("il calendario impiega troppo a rispondere")))) })).await;
        let (mut eventi, mut errori) = (vec![], vec![]);
        for ((c, _), e) in l.iter().zip(esiti) { match e { Ok(x) => eventi.extend(x), Err(e) => errori.push(json!({"calendarId": c.id, "name": c.nome, "error": if let Errore::Interno(m) = &e { tracing::error!(errore = %m, "calendario"); tr!("errore interno") } else { e.to_string() }})) } }
        eventi.sort_by(|x, y| x.evento.start.cmp(&y.evento.start));
        Ok(json!({"events": eventi, "errors": errori}))
    }
    fn scrivibile(&self, utente: &str, id: &str) -> Esito<(Calendario, Fonte, Url)> {
        let (c, f) = self.db.calendari(utente)?.into_iter().find(|c| c.0.id == id).ok_or_else(|| Errore::Assente(tr!("Calendario non trovato")))?;
        if !c.scrive || f.tipo == "ics" { return no(&tr!("Questo calendario si può solo leggere")) }
        let u = self.indirizzo(&c.url)?;
        Ok((c, f, u))
    }
    /// The event address comes from the browser: it must be right inside the given calendar.
    fn dentro(&self, base: &Url, href: &str) -> Esito<Url> {
        let u = base.join(href).map_err(|_| Errore::Dati(tr!("Evento non valido")))?;
        // Google writes the at sign of addresses sometimes as is and sometimes as "%40": it's the same place.
        let piano = |p: &str| p.replace("%40", "@");
        let dir = format!("{}/", piano(base.path()).trim_end_matches('/'));
        // "%2e%2e" is already resolved by the address parser; a hidden slash isn't.
        let ok = href.starts_with('/') && u.origin() == base.origin() && u.query().is_none() && u.fragment().is_none() && piano(u.path()).strip_prefix(&dir).is_some_and(|r| !r.is_empty() && !r.contains('/') && !r.to_lowercase().contains("%2f"));
        if ok { Ok(u) } else { no(&tr!("Evento non valido")) }
    }
    async fn metti(&self, f: &Fonte, u: &Url, condizione: Option<(&str, &str)>, contenuto: Option<String>) -> Esito<()> {
        let m = if contenuto.is_some() { "PUT" } else { "DELETE" };
        let i: Vec<_> = condizione.into_iter().chain([("content-type", "text/calendar; charset=utf-8")]).collect();
        let r = self.chiedi(m, u, Some(&self.entra(f).await?), &i, contenuto).await?;
        if f.tipo == "google" && let Some(e) = rifiuto_google(&r) { return Err(e) }
        match r.stato.as_u16() {
            200..=299 => Ok(()),
            412 => Err(Errore::Codice(409, tr!("L'evento è cambiato nel frattempo: ricarica e riprova"))),
            404 | 410 => Err(Errore::Assente(tr!("L'evento non c'è più"))),
            403 => no(&tr!("Il servizio non permette di cambiare questo calendario")),
            s => Err(Errore::Server(tr!("il calendario non ha accettato la modifica ({0})", s))),
        }
    }
    async fn leggi(&self, f: &Fonte, u: &Url, etag: Option<&str>) -> Esito<(String, String)> {
        let r = self.chiedi("GET", u, Some(&self.entra(f).await?), &[("accept", "text/calendar")], None).await?;
        if f.tipo == "google" && let Some(e) = rifiuto_google(&r) { return Err(e) }
        if !r.stato.is_success() { return Err(Errore::Assente(tr!("L'evento non c'è più"))) }
        // The person editing is looking at a given version: if it changed meanwhile nothing is touched.
        let debole = |s: &str| s.trim_start_matches("W/").trim().to_string();
        if let (Some(a), Some(b)) = (etag, &r.etag) && debole(a) != debole(b) { return Err(Errore::Codice(409, tr!("L'evento è cambiato nel frattempo: ricarica e riprova"))) }
        Ok((r.testo, r.etag.or(etag.map(String::from)).unwrap_or("*".into())))
    }
    pub async fn crea(&self, utente: &str, calendario: &str, n: &Nuovo) -> Esito<String> {
        let (_, f, base) = self.scrivibile(utente, calendario)?;
        let (uid, t) = ical::crea(n)?;
        let mut u = base;
        let p = format!("{}/{uid}.ics", u.path().trim_end_matches('/'));
        u.set_path(&p);
        // Google only accepts "if-match"; the name is new every time anyway.
        self.metti(&f, &u, (f.tipo != "google").then_some(("if-none-match", "*")), Some(t)).await?;
        Ok(uid)
    }
    pub async fn modifica(&self, utente: &str, q: &Quale, n: &Nuovo) -> Esito<()> {
        let (_, f, base) = self.scrivibile(utente, &q.calendar_id)?;
        let u = self.dentro(&base, &q.href)?;
        let (t, e) = self.leggi(&f, &u, q.etag.as_deref()).await?;
        self.metti(&f, &u, Some(("if-match", &e)), Some(ical::modifica(&t, q.recurrence_id.as_deref(), &q.occurrence, n)?)).await
    }
    /// `una`: only that occurrence, the others stay.
    pub async fn elimina(&self, utente: &str, q: &Quale, una: bool, tz: &str) -> Esito<()> {
        let (_, f, base) = self.scrivibile(utente, &q.calendar_id)?;
        let u = self.dentro(&base, &q.href)?;
        let (t, e) = self.leggi(&f, &u, q.etag.as_deref()).await?;
        self.metti(&f, &u, Some(("if-match", &e)), if una { Some(ical::togli_una(&t, q.recurrence_id.as_deref(), &q.occurrence, tz)?) } else { None }).await
    }
}
async fn espandi(t: Arc<String>, da: i64, a: i64, tz: chrono_tz::Tz) -> Esito<Vec<Evento>> {
    crate::language::fuori(move || ical::espandi(&t, da, a, tz)).await.map_err(|_| Errore::Server(tr!("il calendario non si riesce a leggere")))?
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::crypto;
    fn c(interni: bool) -> Calendari { Calendari::nuovi(Arc::new(Archivio::apri(std::path::Path::new(":memory:"), Arc::new(crypto::Chiavi::nuove("0123456789012345678901234567890123"))).unwrap()), interni) }
    fn u(s: &str) -> Url { Url::parse(s).unwrap() }
    #[test]
    fn indirizzi() {
        let x = c(false);
        assert_eq!(x.indirizzo("webcal://x.it/a.ics").unwrap().as_str(), "https://x.it/a.ics");
        assert_eq!(x.indirizzo(" sync.x.it ").unwrap().as_str(), "https://sync.x.it/");
        for s in ["http://x.it/", "https://192.168.1.1/", "https://127.1/", "https://0x7f000001/", "https://[::1]/", "file:///etc/passwd", "https://a:b@x.it/", ""] { assert!(x.indirizzo(s).is_err(), "{s}") }
    }
    #[tokio::test]
    async fn periodi_pronti() {
        let x = c(false);
        let u = x.db.crea_utente("anna", None).unwrap().unwrap();
        let (da, a, tz) = (1_780_000_000, 1_780_086_400, "Europe/Rome");
        assert!(x.eventi_pronti(&u, da, a, tz).unwrap().is_none(), "nothing is made up");
        assert!(x.eventi_tenuti(&u, da, a, tz).await.unwrap().get("stale").is_none());
        assert_eq!(x.eventi_pronti(&u, da, a, tz).unwrap().unwrap()["stale"], true);
        assert!(x.eventi_pronti("altro", da, a, tz).unwrap().is_none(), "each user has their own");
        for i in 1..20 { x.eventi_tenuti(&u, da + i, a, tz).await.unwrap(); }
        assert_eq!(x.p().len(), MAX_PERIODI);
        assert!(x.eventi_pronti(&u, da, a, tz).unwrap().is_none());
        for p in x.p().values_mut() { p.dati = Value::Null; p.fatto = Instant::now().checked_sub(DA_RIFARE).unwrap() }
        x.ripassa(&u).await;
        assert!(x.p().values().all(|p| p.dati["events"].is_array() && p.fatto.elapsed() < DA_RIFARE), "refreshed without anyone asking");
    }
    #[test]
    fn credenziali_solo_allo_stesso_servizio() {
        for (a, b, ok) in [("https://caldav.icloud.com/", "https://p42-caldav.icloud.com/1/", true), ("https://x.it/", "https://x.it/dav/", true), ("https://dav.x.it/", "https://x.it/", true), ("https://x.it/", "https://y.it/", false), ("https://dav.x.it/", "https://dav.y.it/", false), ("https://x.it/", "http://x.it/", false), ("https://x.it/", "https://x.it:8443/", false), ("https://dav.x.it/", "https://finto-x.it/", false)] { assert_eq!(stesso_servizio(&u(a), &u(b)), ok, "{a} {b}") }
    }
    #[test]
    fn evento_solo_dentro_il_calendario() {
        let (x, b) = (c(false), u("https://x.it/cal/anna/casa/"));
        assert!(x.dentro(&b, "/cal/anna/casa/1.ics").is_ok());
        for h in ["/cal/anna/lavoro/1.ics", "/cal/anna/casa/", "/cal/anna/casa/../lavoro/1.ics", "/cal/anna/casa/%2e%2e/lavoro/1.ics", "/cal/anna/casa/..%2flavoro%2f1.ics", "https://y.it/cal/anna/casa/1.ics", "//y.it/cal/anna/casa/1.ics", "1.ics", "/cal/anna/casa/1.ics?x", ""] { assert!(x.dentro(&b, h).is_err(), "{h}") }
        let g = u("https://apidata.googleusercontent.com/caldav/v2/anna%40example.com/events/");
        for h in ["/caldav/v2/anna%40example.com/events/1%40google.com.ics", "/caldav/v2/anna@example.com/events/1.ics"] { assert!(x.dentro(&g, h).is_ok(), "{h}") }
        for h in ["/caldav/v2/luca%40example.com/events/1.ics", "/caldav/v2/anna%40example.com/altro/1.ics"] { assert!(x.dentro(&g, h).is_err(), "{h}") }
    }
    #[tokio::test]
    async fn il_gettone_di_google_va_solo_a_google() {
        let g = Cliente { chi: Chi::Google, uso: Scopo::Calendario, id: "i".into(), segreto: "s".into(), finto: None, salva: None };
        let chi = Entra::Gettone { c: g, utente: "a@example.com".into(), gettone: "g".into() };
        for h in ["https://x.it/", "https://altro.googleusercontent.com/caldav/v2/", "http://apidata.googleusercontent.com/caldav/v2/", "https://apidata.googleusercontent.com:8443/"] { assert!(matches!(c(true).chiedi("GET", &u(h), Some(&chi), &[], None).await, Err(Errore::Interno(_))), "{h}") }
    }
}
