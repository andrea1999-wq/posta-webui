//! HTTP and WebSocket routes.
use crate::{auth::{self, Io, Limiti}, hub::{Busta, Centro, Spinta, ora_futura}, crypto, config::Registrazione, error::{Errore, Esito}, imap::Imap, openings, language::{self, Lingua}, message as msg, oauth::{self, Chi, Scopo}, mailbox::{BOZZE, CESTINO, Filtro, INVIATI, SPAM, STELLE, Sorgente}, sanitize::uscita_a_parte, push, compose::{self, File}, types::*};
use axum::{Json, Router, body::Body, extract::{ConnectInfo, DefaultBodyLimit, FromRequest, FromRequestParts, Multipart, Path, Query, Request, State, WebSocketUpgrade, ws::{CloseFrame, Message, WebSocket}}, http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts}, middleware::{self, Next}, response::{IntoResponse, Response, Sse, sse::{Event, KeepAlive}}, routing::{delete, get, post, put}};
use regex::Regex;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{collections::HashMap, net::SocketAddr, sync::{Arc, LazyLock}, time::Duration};
use tower_http::{compression::CompressionLayer, services::{ServeDir, ServeFile}};

pub struct Stato { pub c: Arc<Centro>, pub limiti: Limiti, pub codice_avvio: Option<String>, pub registrazione: tokio::sync::Mutex<()>, oauth: oauth::Richieste, pub passkey: crate::passkey::Usate, pub carichi: crate::drives::Carichi }
pub type App = Arc<Stato>;
type Risposta = Esito<Json<Value>>;

const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; frame-src 'self'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'; object-src 'none'";

pub fn stato(c: Arc<Centro>) -> Esito<App> {
    // Open to the Internet, the first to arrive must not be able to become the owner.
    let codice_avvio = (c.cfg.registrazione == Registrazione::Primo && c.db.quanti_utenti()? == 0 && !c.cfg.sviluppo).then(|| crypto::b64u(&crypto::casuali::<9>()));
    if let Some(x) = &codice_avvio { tracing::warn!("codice di avvio per creare il primo utente: {x}") }
    if c.cfg.sviluppo { tracing::warn!("POSTA_SVILUPPO attivo: chiunque può entrare senza password. Mai su un server vero.") }
    Ok(Arc::new(Stato { c, limiti: Limiti::default(), codice_avvio, registrazione: Default::default(), oauth: Default::default(), passkey: Default::default(), carichi: Default::default() }))
}
pub fn rotte(a: App) -> Router {
    let grandi = DefaultBodyLimit::max(a.c.cfg.max_allegati + 12 * 1024 * 1024);
    let web = a.c.cfg.web.clone();
    let mut r = Router::new()
        .route("/healthz", get(|| async { Json(json!({"ok": true})) }))
        .merge(auth::rotte()).merge(crate::mcp::rotte()).merge(crate::passkey::rotte()).merge(openings::rotte()).merge(crate::users::rotte()).merge(crate::updates::rotte())
        .route("/api/me", get(io)).route("/api/preferences", put(preferenze))
        .route("/api/push", get(chiave_push)).route("/api/push/subscriptions", post(iscrivi).delete(disiscrivi)).route("/api/push/test", post(prova_push))
        .route("/api/image-domains", get(domini).post(aggiungi_dominio)).route("/api/image-domains/{dominio}", delete(togli_dominio))
        .route("/api/pixel-allowed", get(pixel_permessi).post(permetti_pixel)).route("/api/pixel-allowed/{chi}", delete(vieta_pixel))
        .route("/api/categories", post(categoria))
        .route("/api/searches", get(ricerche).post(ricorda_ricerca)).route("/api/searches/remove", post(togli_ricerca))
        .route("/api/star-rules", get(regole).post(aggiungi_regola)).route("/api/star-rules/{id}", delete(togli_regola)).route("/api/starred/unread", get(stelle_da_leggere))
        .route("/api/topics", get(argomenti).post(argomento_nuovo)).route("/api/topics/settings", put(argomenti_accesi)).route("/api/topics/defaults", post(argomenti_di_serie))
        .route("/api/topics/said", post(argomento_detto)).route("/api/topics/{id}", put(argomento_cambiato).delete(argomento_via)).route("/api/topics/{id}/menu", put(argomento_nel_menu))
        .route("/api/accounts", get(caselle).post(crea_casella)).route("/api/accounts/test", post(prova_casella)).route("/api/accounts/discover", post(cerca_casella)).route("/api/accounts/{id}", put(cambia_casella).delete(elimina_casella))
        .route("/api/server/oauth", get(accessi_server)).route("/api/server/oauth/{chi}", put(accendi_accesso).delete(spegni_accesso))
        .route("/api/oauth/{chi}/start", post(accesso_oauth)).route("/api/oauth/{chi}/start/{id}", get(stato_oauth))
        .merge(crate::pages::rotte()).route("/api/openapi.json", get(descrizione))
        .route("/api/folders", get(cartelle)).route("/api/messages", get(elenco)).route("/api/messages/actions", post(azioni)).route("/api/folders/read", post(tutto_letto))
        .route("/api/message", get(messaggio)).route("/api/message/check", post(controlla)).route("/api/message/unsubscribe", post(disdici)).route("/api/tracked", get(tracciati)).route("/api/tracked/forget", post(dimentica_tracciato)).route("/api/tracked/open", get(apri_tracciato)).route("/api/send-limit", get(limite_invio))
        .route("/api/drives", get(depositi)).route("/api/drives/check", get(controlla_depositi)).route("/api/drives/{id}", delete(scollega_deposito)).route("/api/uploads", post(comincia_carico))
        .route("/api/uploads/{id}", put(manda_pezzo).layer(DefaultBodyLimit::max(crate::drives::PEZZO + 1024)).delete(annulla_carico)).route("/api/subscriptions", get(liste)).route("/api/subscriptions/trash", post(cestina_lista)).route("/api/attachment", get(allegato)).route("/api/attachment/message", get(allegato_messaggio)).route("/api/attachment/invoice", get(allegato_fattura)).route("/api/attachments/zip", get(allegati_insieme)).route("/api/avatar", get(foto)).route("/api/recipients", get(destinatari))
        .route("/api/spam", get(spam_quanti).delete(spam_dimentica)).route("/api/spam/learn", post(spam_dalla_posta)).route("/api/not-spam", post(non_spam))
        .route("/api/send", post(invia).layer(grandi)).route("/api/drafts", post(bozza).layer(grandi))
        .route("/api/autosaves", get(a_meta)).route("/api/autosaves/{id}", get(uno_a_meta).put(salva_a_meta).layer(DefaultBodyLimit::max(MAX_A_META)).delete(togli_a_meta))
        .route("/api/outbox", get(uscita)).route("/api/outbox/{id}", delete(scarta_uscita)).route("/api/outbox/{id}/cancel", post(annulla_uscita)).route("/api/outbox/{id}/send-now", post(uscita_ora))
        .route("/api/calendars", get(calendari)).route("/api/calendars/{id}", put(cambia_calendario)).route("/api/calendar-sources", post(collega_calendario)).route("/api/calendar-sources/{id}", delete(scollega_calendario)).route("/api/calendar-sources/{id}/refresh", post(rileggi_calendario))
        .route("/api/events", get(eventi).post(crea_evento).put(cambia_evento)).route("/api/events/delete", post(elimina_evento))
        .route("/api/ws", get(ws)).route("/api/notifications", get(avvisi));
    for chi in [Chi::Google, Chi::Microsoft] {
        let torna = move |State(a): State<App>, Ip(ip): Ip, h: HeaderMap, Domanda(d): Domanda<RitornoOauth>| ritorno(a, chi, ip, h, d, false);
        let conferma = move |State(a): State<App>, Ip(ip): Ip, h: HeaderMap, axum::Form(d): axum::Form<RitornoOauth>| ritorno(a, chi, ip, h, d, true);
        r = r.route(&format!("/auth/{}/ritorno", chi.sigla()), get(torna).post(conferma));
    }
    for p in ["/api/{*resto}", "/auth/{*resto}"] { r = r.route(p, axum::routing::any(|| async { Errore::Assente(tr!("Non trovato")) })) }
    // The app's pages are all index.html; a missing file requested by a program stays a 404.
    let r = if web.join("index.html").exists() {
        let indice = ServeFile::new(web.join("index.html"));
        r.fallback_service(ServeDir::new(&web).append_index_html_on_directories(true).fallback(tower_fallback(indice)))
    } else { r.fallback(|| async { Errore::Assente(tr!("Non trovato")) }) };
    let https = a.c.cfg.base.scheme() == "https";
    r.layer(middleware::from_fn_with_state(a.clone(), pronto)).layer(middleware::from_fn(diario)).layer(middleware::from_fn(move |r, n| intestazioni(r, n, https))).layer(middleware::from_fn(language::richiesta)).layer(CompressionLayer::new()).with_state(a)
}
/// While an update is on trial it only answers health checks, and serves the pages.
/// One line per request in the log: what, how it went, how long. Never what comes after the first two pieces of the
/// address, nor the search: there are names in there. Pictures only when slow, there are dozens per page.
async fn diario(r: Request, avanti: Next) -> Response {
    let (metodo, p, ora) = (r.method().clone(), r.uri().path().to_string(), std::time::Instant::now());
    let x = avanti.run(r).await;
    let ms = ora.elapsed().as_millis() as u64;
    if (p.starts_with("/api/") || p.starts_with("/auth/")) && (p != "/api/avatar" || ms > 1000) {
        let dove = p.split('/').take(3).collect::<Vec<_>>().join("/");
        if x.status().is_server_error() || ms > 3000 { tracing::warn!(%metodo, dove, http = x.status().as_u16(), ms, "richiesta") } else { tracing::info!(%metodo, dove, http = x.status().as_u16(), ms, "richiesta") }
    }
    x
}
async fn pronto(State(a): State<App>, r: Request, avanti: Next) -> Response {
    let p = r.uri().path();
    if a.c.in_prova() && (p.starts_with("/api/") || p.starts_with("/auth/") || p == "/mcp") { return Errore::Codice(503, tr!("Posta si sta aggiornando: riprova fra qualche secondo")).into_response() }
    avanti.run(r).await
}
fn tower_fallback(indice: ServeFile) -> Router {
    Router::new().fallback(move |r: Request| {
        let mut indice = indice.clone();
        async move {
            let pagina = [Method::GET, Method::HEAD].contains(r.method()) && r.headers().get(header::ACCEPT).and_then(|v| v.to_str().ok()).is_some_and(|v| v.contains("text/html"));
            if !pagina { return Errore::Assente(tr!("Non trovato")).into_response() }
            match indice.try_call(r).await { Ok(x) => x.map(Body::new).into_response(), Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response() }
        }
    })
}
async fn intestazioni(r: Request, avanti: Next, https: bool) -> Response {
    let p = r.uri().path().to_string();
    // The browser tells where a request starts from. For another name of the same domain the SameSite cookie would still
    // apply: this is where it stops. Returns from Google and Microsoft necessarily come from outside; there `state` tells who started.
    let altrove = r.headers().get("sec-fetch-site").is_some_and(|v| v == "cross-site" || v == "same-site");
    let riservata = (p.starts_with("/api/") || p.starts_with("/auth/")) && !(r.method() == Method::GET && ["/auth/google/ritorno", "/auth/microsoft/ritorno"].contains(&p.as_str()));
    let mut x = if altrove && riservata { Errore::Codice(403, tr!("Richiesta rifiutata: arriva da un altro sito")).into_response() } else { avanti.run(r).await };
    let html = x.headers().get(header::CONTENT_TYPE).is_some_and(|v| v.as_bytes().starts_with(b"text/html"));
    let ok = x.status().is_success();
    let h = x.headers_mut();
    for (k, v) in [("x-content-type-options", "nosniff"), ("referrer-policy", "no-referrer"), ("permissions-policy", "camera=(), microphone=(), geolocation=(), display-capture=(), midi=(), payment=(), usb=(), serial=(), bluetooth=(), hid=()"), ("cross-origin-opener-policy", "same-origin"), ("cross-origin-resource-policy", "same-origin")] { h.insert(k, HeaderValue::from_static(v)); }
    h.entry(header::CONTENT_SECURITY_POLICY).or_insert(HeaderValue::from_static(CSP));
    // Only the PDF reader sets its own, to be shown inside our page.
    h.entry(header::X_FRAME_OPTIONS).or_insert(HeaderValue::from_static("DENY"));
    // Other webmails show it inside their own pages.
    if p.starts_with(openings::DOVE) { h.insert("cross-origin-resource-policy", HeaderValue::from_static("cross-origin")); }
    if https { h.insert(header::STRICT_TRANSPORT_SECURITY, HeaderValue::from_static("max-age=31536000")); }
    let cache = if p.starts_with("/api") || p.starts_with("/auth") || p == "/mcp" { "private, no-store" } else if p.starts_with("/assets/") && ok && !html { "public, max-age=31536000, immutable" } else { "no-cache" };
    h.entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static(cache));
    x
}

// ---- estrattori -------------------------------------------------------------------------------------

pub struct Ip(pub String);
impl FromRequestParts<App> for Ip {
    type Rejection = Errore;
    async fn from_request_parts(p: &mut Parts, a: &App) -> Esito<Self> {
        let vero = p.extensions.get::<ConnectInfo<SocketAddr>>().map_or(String::new(), |c| c.0.ip().to_string());
        // Our proxy wrote the last address; anyone can make up the earlier ones.
        let da_proxy = || p.headers.get_all("x-forwarded-for").iter().next_back()?.to_str().ok()?.rsplit(',').next()?.trim().parse::<std::net::IpAddr>().ok().map(|i| i.to_string());
        Ok(Ip(if a.c.cfg.proxy { da_proxy().unwrap_or(vero) } else { vero }))
    }
}
pub struct Corpo<T>(pub T);
impl<T: DeserializeOwned> FromRequest<App> for Corpo<T> {
    type Rejection = Errore;
    async fn from_request(r: Request, a: &App) -> Esito<Self> {
        Json::<T>::from_request(r, a).await.map(|j| Corpo(j.0)).map_err(|e| Errore::Dati(tr!("Richiesta non valida: {0}", e.body_text())))
    }
}
struct Domanda<T>(T);
impl<T: DeserializeOwned> FromRequestParts<App> for Domanda<T> {
    type Rejection = Errore;
    async fn from_request_parts(p: &mut Parts, a: &App) -> Esito<Self> {
        Query::<T>::from_request_parts(p, a).await.map(|q| Domanda(q.0)).map_err(|e| Errore::Dati(tr!("Richiesta non valida: {0}", e.body_text())))
    }
}
pub fn rif_valido(r: &Rif) -> Esito<()> {
    let ok = r.uid > 0 && !r.folder.is_empty() && r.folder.len() <= 1000 && !r.uid_validity.is_empty() && r.uid_validity.bytes().all(|c| c.is_ascii_digit());
    ok.then_some(()).ok_or_else(|| Errore::Dati(tr!("Messaggio non valido")))
}

// ---- what the API is made of ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct InLingua { lang: Option<String> }
/// This list of routes, explained (OpenAPI). Written by server/api-docs, which has only two languages: German reads the English one.
async fn descrizione(_: Io, Domanda(d): Domanda<InLingua>) -> Response {
    let l = d.lang.as_deref().and_then(Lingua::da).unwrap_or_else(language::adesso);
    let testo = if l == Lingua::It { include_str!("openapi/it.json") } else { include_str!("openapi/en.json") };
    ([(header::CONTENT_TYPE, "application/json")], testo.replacen("\"version\": \"latest\"", concat!("\"version\": \"", env!("CARGO_PKG_VERSION"), "\""), 1)).into_response()
}

// ---- me and preferences -------------------------------------------------------------------------------

async fn io(State(a): State<App>, io: Io, h: HeaderMap) -> Risposta {
    // Alerts speak the language of the last device Posta was opened on.
    if let Some(l) = Lingua::detta(&h).filter(|l| *l != io.u.lingua) { a.c.db.salva_lingua(&io.u.id, l)?; }
    let (accesi, ruolo) = (a.c.db.accesi(), a.c.db.ruolo(&io.u.id)?);
    let s = |porta: u16, tls: &str| json!({"host": "", "port": porta, "tls": tls, "user": ""});
    Ok(Json(json!({"id": io.u.id, "name": io.u.username, "email": "", "preferences": io.u.preferenze, "hasPassword": a.c.db.hash_utente(&io.u.id)?.is_some(), "twoFactor": io.u.totp, "version": concat!(env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR")),
        "oauth": Vec::from_iter([Chi::Google, Chi::Microsoft].into_iter().filter(|c| accesi.contains_key(c))), "manager": ruolo >= crate::users::Ruolo::Manager, "role": ruolo,
        "accountDefaults": {"name": "", "displayName": "", "email": "", "imap": s(993, "tls"), "smtp": s(465, "tls"), "password": false}})))
}
async fn preferenze(State(a): State<App>, io: Io, Corpo(p): Corpo<Preferenze>) -> Esito<Json<Preferenze>> {
    if !p.valide() { return Err(Errore::Dati(tr!("Preferenze non valide"))) }
    a.c.db.salva_preferenze(&io.u.id, &p)?;
    Ok(Json(p))
}
#[derive(Deserialize)]
struct Correzione { address: String, category: Option<Categoria> }
async fn categoria(State(a): State<App>, io: Io, Corpo(c): Corpo<Correzione>) -> Risposta {
    if !compose::indirizzo_valido(&c.address) { return Err(Errore::Dati(tr!("Indirizzo non valido"))) }
    a.c.db.imposta_categoria(&io.u.id, &c.address.to_lowercase(), c.category)?;
    Ok(Json(json!({"ok": true})))
}

// ---- starred messages ---------------------------------------------------------------------------------------

async fn ricerche(State(a): State<App>, io: Io) -> Risposta { Ok(Json(json!(a.c.db.ricerche(&io.u.id)?))) }
#[derive(Deserialize)]
struct Ricerca { #[serde(default)] q: Option<String> }
async fn ricorda_ricerca(State(a): State<App>, io: Io, Corpo(x): Corpo<Ricerca>) -> Risposta { Ok(Json(json!(a.c.db.ricorda_ricerca(&io.u.id, x.q.as_deref().unwrap_or_default())?))) }
/// Without `q`, all of them.
async fn togli_ricerca(State(a): State<App>, io: Io, Corpo(x): Corpo<Ricerca>) -> Risposta { Ok(Json(json!(a.c.db.togli_ricerca(&io.u.id, x.q.as_deref())?))) }
async fn regole(State(a): State<App>, io: Io) -> Risposta { Ok(Json(json!(a.c.db.regole(&io.u.id)?))) }
#[derive(Deserialize)]
struct RegolaNuova { #[serde(flatten)] regola: crate::rules::Regola, /** Also on the latest messages already there. */ #[serde(default)] existing: bool }
async fn aggiungi_regola(State(a): State<App>, io: Io, Corpo(x): Corpo<RegolaNuova>) -> Risposta {
    let mut r = x.regola.pulita().ok_or_else(|| Errore::Dati(tr!("Scrivi da 1 a 10 parole o frasi, di almeno 2 lettere")))?;
    if a.c.db.regole(&io.u.id)?.len() >= crate::rules::MAX_REGOLE { return Err(Errore::Dati(tr!("Al massimo 100 regole"))) }
    r.id = crypto::nuovo_id();
    let (n, mute) = a.c.regola_nuova(&io.u.id, &r, x.existing).await?;
    Ok(Json(json!({"rules": a.c.db.regole(&io.u.id)?, "starred": n, "unreachable": mute})))
}
async fn togli_regola(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    a.c.db.togli_regola(&io.u.id, &id)?;
    Ok(Json(json!(a.c.db.regole(&io.u.id)?)))
}
async fn argomenti(State(a): State<App>, io: Io) -> Risposta { Ok(Json(a.c.posta.argomenti_di(&io.u.id).await?)) }
#[derive(Deserialize)]
struct ArgomentoScritto { name: String, #[serde(default)] rules: Vec<crate::rules::Regola> }
async fn argomento_nuovo(State(a): State<App>, io: Io, Corpo(x): Corpo<ArgomentoScritto>) -> Risposta { Ok(Json(a.c.posta.argomento_nuovo(&io.u.id, x.name, x.rules).await?)) }
async fn argomento_cambiato(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(x): Corpo<ArgomentoScritto>) -> Risposta { Ok(Json(a.c.posta.argomento_cambiato(&io.u.id, &id, x.name, x.rules).await?)) }
async fn argomento_via(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta { Ok(Json(a.c.posta.argomento_via(&io.u.id, &id).await?)) }
#[derive(Deserialize)]
struct Accesi { on: bool }
/// `on`: whether the category shows in the menu.
async fn argomento_nel_menu(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(x): Corpo<Accesi>) -> Risposta { Ok(Json(a.c.posta.argomento_nel_menu(&io.u.id, &id, x.on).await?)) }
async fn argomenti_accesi(State(a): State<App>, io: Io, Corpo(x): Corpo<Accesi>) -> Risposta { Ok(Json(a.c.posta.argomenti_accesi(&io.u.id, x.on).await?)) }
async fn argomenti_di_serie(State(a): State<App>, io: Io) -> Risposta { Ok(Json(a.c.posta.argomenti_di_serie(&io.u.id).await?)) }
#[derive(Deserialize)]
struct Detto { messages: Vec<Rif>, topic: Option<String>, /** Everything from that sender, from now on. */ #[serde(default)] sender: bool }
async fn argomento_detto(State(a): State<App>, io: Io, Corpo(x): Corpo<Detto>) -> Risposta { Ok(Json(a.c.posta.argomento_detto(&io.u.id, &x.messages, x.topic, x.sender).await?)) }
async fn stelle_da_leggere(State(a): State<App>, io: Io) -> Risposta {
    let c: Vec<String> = a.c.db.caselle(&io.u.id)?.into_iter().map(|c| c.id).collect();
    Ok(Json(json!({"unread": a.c.posta.stelle_da_leggere(&io.u.id, &c).await})))
}

// ---- push notifications -------------------------------------------------------------------------------------

async fn chiave_push(State(a): State<App>, _: Io) -> Json<Value> { Json(json!({"publicKey": a.c.push.pubblica})) }
async fn iscrivi(State(a): State<App>, io: Io, Corpo(i): Corpo<Iscrizione>) -> Risposta {
    let u = push::indirizzo(&i.endpoint)?;
    if i.endpoint.len() > 2000 || !push::chiavi_valide(&i.keys) { return Err(Errore::Dati(tr!("Iscrizione alle notifiche non valida"))) }
    if a.c.cfg.push_finto.is_none() { crate::network::risolvi(u.host_str().unwrap_or(""), 443, false).await.map_err(|_| Errore::Dati(tr!("Servizio di notifiche non raggiungibile")))?; }
    // The first subscription starts from now: no alerts for mail that already arrived.
    if a.c.db.iscrizioni(&io.u.id)?.is_empty() { a.c.db.dimentica_segni(&io.u.id)? }
    a.c.db.aggiungi_iscrizione(&io.u.id, &io.sessione, &i)?;
    // Starting over: every watcher sets its mark right away.
    for c in a.c.db.caselle(&io.u.id)? { if a.c.db.segno_arrivi(&c.id)?.is_none() { a.c.casella_cambiata(&io.u.id, &c.id) } }
    Ok(Json(json!({"ok": true})))
}
#[derive(Deserialize)]
struct Punto { endpoint: String }
async fn disiscrivi(State(a): State<App>, io: Io, Corpo(p): Corpo<Punto>) -> Risposta {
    a.c.db.togli_iscrizione(&io.u.id, &p.endpoint)?;
    a.c.guardie(&io.u.id);
    Ok(Json(json!({"ok": true})))
}
async fn prova_push(State(a): State<App>, io: Io) -> Json<Value> {
    Json(json!({"delivered": a.c.spingi(&io.u.id, &json!({"title": "Posta", "body": tr!("Le notifiche funzionano su questo dispositivo."), "tag": "test", "url": "/"}), 300, true).await}))
}

// ---- domains trusted for images --------------------------------------------------------------------------

fn elenco_domini(a: &App, u: &str) -> Risposta { Ok(Json(a.c.db.domini(u)?.iter().map(|d| msg::vista_dominio(d)).collect())) }
fn dominio_buono(s: &str) -> Esito<String> { msg::norma_dominio(s).ok_or_else(|| Errore::Dati(tr!("Dominio non valido"))) }
async fn domini(State(a): State<App>, io: Io) -> Risposta { elenco_domini(&a, &io.u.id) }
#[derive(Deserialize)]
struct Dominio { domain: String }
async fn aggiungi_dominio(State(a): State<App>, io: Io, Corpo(d): Corpo<Dominio>) -> Risposta {
    let d = dominio_buono(&d.domain)?;
    if a.c.db.domini(&io.u.id)?.len() >= 500 { return Err(Errore::Dati(tr!("Al massimo 500 domini"))) }
    a.c.db.aggiungi_dominio(&io.u.id, &d)?;
    elenco_domini(&a, &io.u.id)
}
async fn togli_dominio(State(a): State<App>, io: Io, Path(d): Path<String>) -> Risposta {
    if !a.c.db.togli_dominio(&io.u.id, &dominio_buono(&d)?)? { return Err(Errore::Assente(tr!("Dominio non in elenco"))) }
    elenco_domini(&a, &io.u.id)
}
/// Who may know when their messages are opened: addresses or domains.
fn elenco_pixel(a: &App, u: &str) -> Risposta { Ok(Json(a.c.db.pixel_permessi(u)?.into())) }
fn mittente_buono(s: &str) -> Esito<String> { msg::norma_mittente(s).ok_or_else(|| Errore::Dati(tr!("Indirizzo o dominio non valido"))) }
async fn pixel_permessi(State(a): State<App>, io: Io) -> Risposta { elenco_pixel(&a, &io.u.id) }
#[derive(Deserialize)]
struct Chi1 { who: String }
async fn permetti_pixel(State(a): State<App>, io: Io, Corpo(d): Corpo<Chi1>) -> Risposta {
    let chi = mittente_buono(&d.who)?;
    if a.c.db.pixel_permessi(&io.u.id)?.len() >= 500 { return Err(Errore::Dati(tr!("Al massimo 500 domini"))) }
    a.c.db.permetti_pixel(&io.u.id, &chi)?;
    elenco_pixel(&a, &io.u.id)
}
async fn vieta_pixel(State(a): State<App>, io: Io, Path(d): Path<String>) -> Risposta {
    a.c.db.vieta_pixel(&io.u.id, &mittente_buono(&d)?)?;
    elenco_pixel(&a, &io.u.id)
}

// ---- caselle -------------------------------------------------------------------------------------------------

static COLORE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^#[0-9a-fA-F]{6}$").unwrap());
fn controlla_casella(a: &mut Account) -> Esito<()> {
    static HOST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9.\-:\[\]]{1,253}$").unwrap());
    let no = |m: &str| Err(Errore::Dati(m.into()));
    for s in [&mut a.name, &mut a.display_name, &mut a.email, &mut a.imap.host, &mut a.smtp.host] { *s = s.trim().to_string() }
    if a.name.is_empty() || a.name.chars().count() > 100 { return no(&tr!("Dai un nome alla casella")) }
    if a.display_name.chars().count() > 200 || a.display_name.chars().any(char::is_control) { return no(&tr!("Nome del mittente non valido")) }
    if !compose::indirizzo_valido(&a.email) && !a.email.ends_with("@localhost") { return no(&tr!("Indirizzo email non valido")) }
    if !COLORE.is_match(&a.color) { return no(&tr!("Colore non valido")) }
    for s in [&a.imap, &a.smtp] {
        if !HOST.is_match(&s.host) { return no(&tr!("Nome del server non valido")) }
        if s.port == 0 || s.user.len() > 320 || s.password.len() > 1024 { return no(&tr!("Dati del server non validi")) }
    }
    Ok(())
}
async fn verifica(a: &App, n: &mut Account, vecchia: Option<&Account>) -> Esito<()> {
    controlla_casella(n)?;
    if n.imap.password.is_empty() { n.imap.password = vecchia.map_or(String::new(), |v| v.imap.password.clone()) }
    if n.smtp.password.is_empty() { n.smtp.password = vecchia.map_or(n.imap.password.clone(), |v| v.smtp.password.clone()) }
    if n.imap.password.is_empty() { return Err(Errore::Dati(tr!("Serve la password IMAP"))) }
    // A saved password must not end up on a server other than the one it was given for.
    Imap::collega(&n.imap, a.c.cfg.host_interni).await?.esci().await;
    // With Microsoft the company may have turned sending off: the connection reports it, it must not block the rest.
    if n.oauth == Some(Chi::Microsoft) { return Ok(()) }
    compose::prova_smtp(&n.smtp, a.c.cfg.host_interni).await
}
/// With Google and Microsoft you sign in on their site: server and user stay those.
fn tieni_oauth(n: &mut Account, v: &Account) {
    if v.oauth.is_some() { (n.oauth, n.imap, n.smtp) = (v.oauth, v.imap.clone(), v.smtp.clone()) }
}
/// The saved password is reused only towards the same server: otherwise it must be typed again.
fn stessa_destinazione(n: &Account, v: &Account) -> Esito<()> {
    for (n, v) in [(&n.imap, &v.imap), (&n.smtp, &v.smtp)] {
        if n.password.is_empty() && !n.host.trim().eq_ignore_ascii_case(&v.host) { return Err(Errore::Dati(tr!("Hai cambiato server: scrivi di nuovo la password"))) }
        if n.password.is_empty() && v.tls != Tls::None && n.tls == Tls::None { return Err(Errore::Dati(tr!("Senza cifratura la password va scritta di nuovo"))) }
    }
    Ok(())
}
async fn caselle(State(a): State<App>, io: Io) -> Esito<Json<Vec<Account>>> { Ok(Json(a.c.db.caselle(&io.u.id)?)) }
#[derive(Deserialize)]
struct Prova { account: Account, id: Option<String> }
async fn prova_casella(State(a): State<App>, io: Io, Corpo(mut p): Corpo<Prova>) -> Risposta {
    let v = p.id.as_ref().map(|i| a.c.db.casella(&io.u.id, i)).transpose()?;
    if let Some(v) = &v { tieni_oauth(&mut p.account, v); stessa_destinazione(&p.account, v)? }
    verifica(&a, &mut p.account, v.as_ref()).await?;
    Ok(Json(json!({"ok": true})))
}
#[derive(Deserialize)]
struct DaCercare { email: String }
/// Finds the servers from the address alone. The limit keeps our server from probing others.
async fn cerca_casella(State(a): State<App>, io: Io, Corpo(d): Corpo<DaCercare>) -> Risposta {
    if !compose::indirizzo_valido(d.email.trim()) || d.email.len() > 320 { return Err(Errore::Dati(tr!("Indirizzo email non valido"))) }
    a.limiti.prova(&[(&format!("cerca:{}", io.u.id), 40)]).map_err(|_| Errore::Codice(429, tr!("Troppe ricerche. Riprova fra qualche minuto o scrivi i server a mano.")))?;
    Ok(Json(json!({"found": crate::discover::cerca(&d.email, a.c.cfg.ricerca_finta.as_ref()).await?})))
}
async fn crea_casella(State(a): State<App>, io: Io, Corpo(mut n): Corpo<Account>) -> Esito<Json<Account>> {
    a.c.db.posto_per_casella(&io.u.id)?;
    verifica(&a, &mut n, None).await?;
    let n = a.c.db.salva_casella(&io.u.id, &n)?;
    a.c.guardie(&io.u.id);
    Ok(Json(n))
}
async fn cambia_casella(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(mut n): Corpo<Account>) -> Esito<Json<Account>> {
    let v = a.c.db.casella(&io.u.id, &id)?;
    tieni_oauth(&mut n, &v);
    stessa_destinazione(&n, &v)?;
    verifica(&a, &mut n, Some(&v)).await?;
    n.id = id;
    let n = a.c.db.salva_casella(&io.u.id, &n)?;
    // Another mailbox under the same name: what was kept isn't its mail.
    if (&n.imap.host, &n.imap.user) != (&v.imap.host, &v.imap.user) { a.c.posta.svuota_casella(&n.id) }
    a.c.casella_cambiata(&io.u.id, &n.id);
    Ok(Json(n))
}

// ---- Google and Microsoft mailboxes --------------------------------------------------------------------------

fn servizio(s: &str) -> Esito<Chi> { Chi::da(s).ok_or_else(|| Errore::Assente(tr!("Non trovato"))) }
fn indirizzo_ritorno(a: &App, chi: Chi) -> String { a.c.cfg.base.join(&format!("/auth/{}/ritorno", chi.sigla())).expect("indirizzo").into() }
/// Which apps are used to sign in with Google and Microsoft: only those who manage the server set them. The secret never comes back.
async fn accessi_server(State(a): State<App>, io: Io) -> Risposta {
    crate::users::solo_gestore(&a, &io)?;
    let accesi = a.c.db.accesi();
    Ok(Json(json!([Chi::Google, Chi::Microsoft].map(|c| { let x = accesi.get(&c); json!({"provider": c, "clientId": x.map(|x| &x.0), "fixed": x.is_some_and(|x| x.1), "redirect": indirizzo_ritorno(&a, c)}) }))))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NuovoAccesso { client_id: String, #[serde(default)] secret: String }
async fn accendi_accesso(State(a): State<App>, io: Io, Path(chi): Path<String>, Corpo(d): Corpo<NuovoAccesso>) -> Risposta {
    crate::users::solo_gestore(&a, &io)?;
    let chi = servizio(&chi)?;
    let (mut id, segreto) = (d.client_id.trim().to_string(), d.secret.trim());
    if chi == Chi::Microsoft { id = id.to_lowercase() }
    if !chi.valida(&id, segreto) { return Err(Errore::Dati(match chi { Chi::Google => tr!("ID client o segreto non validi: prendili dal file JSON di un client \"Applicazione web\""), Chi::Microsoft => tr!("L'ID applicazione ha questa forma: 00000000-0000-0000-0000-000000000000") })) }
    a.c.db.imposta_accesso(chi, Some((&id, segreto)))?;
    tracing::info!("accesso con {} acceso dalle impostazioni", chi.nome());
    accessi_server(State(a), io).await
}
async fn spegni_accesso(State(a): State<App>, io: Io, Path(chi): Path<String>) -> Risposta {
    crate::users::solo_gestore(&a, &io)?;
    a.c.db.imposta_accesso(servizio(&chi)?, None)?;
    accessi_server(State(a), io).await
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InizioOauth { #[serde(default)] email: String, #[serde(default)] display_name: String, #[serde(default)] color: String, /** The calendars instead of the mail. */ #[serde(default)] calendar: bool, /** Drive or OneDrive. */ #[serde(default)] files: bool }
async fn accesso_oauth(State(a): State<App>, io: Io, Path(chi): Path<String>, Corpo(d): Corpo<InizioOauth>) -> Risposta {
    let chi = servizio(&chi)?;
    let uso = if d.files { Scopo::File } else if d.calendar { Scopo::Calendario } else { Scopo::Posta };
    if d.calendar && chi != Chi::Google { return Err(Errore::Dati(tr!("Tipo di calendario non valido"))) }
    let c = a.c.db.cliente(chi)?.per(uso);
    if d.email.len() > 320 { return Err(Errore::Dati(tr!("Indirizzo email non valido"))) }
    if uso == Scopo::Posta && (d.display_name.len() > 400 || !COLORE.is_match(&d.color)) { return Err(Errore::Dati(tr!("Nome o colore non validi"))) }
    let (id, verifica) = if uso != Scopo::Posta { a.oauth.nuova(chi, uso, &io.u.id, "", "") } else { a.oauth.nuova(chi, uso, &io.u.id, &d.color, d.display_name.trim()) };
    Ok(Json(json!({"id": id, "url": oauth::indirizzo_accesso(&c, &indirizzo_ritorno(&a, chi), &id, &verifica, d.email.trim())})))
}
async fn stato_oauth(State(a): State<App>, io: Io, Path((chi, id)): Path<(String, String)>) -> Risposta {
    Ok(Json(match a.oauth.stato(servizio(&chi)?, &id, &io.u.id) {
        Some(oauth::Stato::Attesa) => json!({"state": "wait"}),
        Some(oauth::Stato::Fatto(c, avviso)) => json!({"state": "done", "accountId": c, "warning": avviso}),
        Some(oauth::Stato::Errore(e)) => json!({"state": "error", "error": e}),
        None => json!({"state": "error", "error": tr!("È passato troppo tempo: ricomincia")}),
    }))
}
/// `corpo` is already HTML: text coming from outside must be escaped first.
fn paginetta(titolo: &str, corpo: &str, codice: StatusCode) -> Response {
    (codice, axum::response::Html(format!("<!doctype html><html lang=\"{}\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><meta name=\"color-scheme\" content=\"light dark\"><title>Posta</title><body style=\"font:17px/1.5 system-ui;max-width:26em;margin:18vh auto;padding:0 1.5em\"><h1 style=\"font-size:1.5em\">{titolo}</h1>{corpo}</body></html>", language::adesso().sigla()))).into_response()
}
#[derive(Deserialize)]
struct RitornoOauth { #[serde(default)] state: String, #[serde(default)] code: String, #[serde(default)] error: String, #[serde(default)] error_description: String }
/// The browser returns from Google or Microsoft. It may not be the browser running Posta (the apps open the system
/// one): `state` tells who started; it is random, tied to the user, valid once and for a few minutes.
/// `confermato`: already answered the question "whose Posta is this?".
async fn ritorno(a: App, chi: Chi, ip: String, h: HeaderMap, d: RitornoOauth, confermato: bool) -> Response {
    let testo = |t: &str| format!("<p>{}</p>", crate::sanitize::scappa(t));
    let Some((utente, uso)) = a.oauth.di(chi, &d.state) else { return paginetta(&tr!("Accesso non valido"), &testo(&tr!("È scaduto o è già stato usato. Torna in Posta e ricomincia.")), StatusCode::BAD_REQUEST) };
    let qui = match auth::da_cookie(&a, &h, &ip) { Ok(q) => q.map(|q| q.1.id), Err(e) => return e.into_response() };
    // Another Posta user could have sent their link to someone to grab that person's mailbox. If the
    // browser doesn't say who it is, and the server has more than one person, we ask before using the code.
    if qui.is_none() && !confermato && d.error.is_empty() && !d.code.is_empty() {
        let nome = match a.c.db.quanti_utenti() { Ok(1) => None, Ok(_) => match a.c.db.utente(&utente) { Ok(u) => Some(u.map_or(String::new(), |u| u.username)), Err(e) => return e.into_response() }, Err(e) => return e.into_response() };
        if let Some(nome) = nome {
            let s = crate::sanitize::scappa;
            let di = format!("<b>{}</b>", s(&nome));
            let domanda = match uso { Scopo::Posta => tr!("Stai per dare la tua casella {0} alla Posta di {1}, che potrà leggere e inviare al posto tuo. Continua solo se sei tu.", chi.nome(), di), Scopo::Calendario => tr!("Stai per dare i tuoi calendari {0} alla Posta di {1}, che potrà leggerli e cambiarli al posto tuo. Continua solo se sei tu.", chi.nome(), di), Scopo::File => tr!("Stai per collegare il tuo {0} alla Posta di {1}, che potrà caricarci file al posto tuo. Continua solo se sei tu.", chi.disco(), di) };
            return paginetta(&tr!("Di chi è questa Posta?"), &format!("<p>{}</p><form method=\"post\" action=\"/auth/{}/ritorno\"><input type=\"hidden\" name=\"state\" value=\"{}\"><input type=\"hidden\" name=\"code\" value=\"{}\"><button style=\"font:inherit;padding:.6em 1.2em\">{}</button></form><p>{}</p>", domanda, chi.sigla(), s(&d.state), s(&d.code), tr!("Sono io, collega"), tr!("Se non sei tu, chiudi questa pagina.")), StatusCode::OK)
        }
    }
    let Some(r) = a.oauth.consuma(chi, &d.state) else { return paginetta(&tr!("Accesso non valido"), &testo(&tr!("È già stato usato. Torna in Posta e ricomincia.")), StatusCode::BAD_REQUEST) };
    let esito = async {
        if qui.is_some_and(|q| q != r.utente) { return Err(Errore::Dati(tr!("In questo browser è entrato un altro utente di Posta"))) }
        if !d.error.is_empty() || d.code.is_empty() || d.code.len() > 8192 { return Err(Errore::Dati(oauth::spiega(chi, uso, if d.error.is_empty() { "access_denied" } else { &d.error }, &d.error_description))) }
        match r.uso { Scopo::Posta => collega_oauth(&a, chi, &r, &d.code).await, Scopo::Calendario => collega_calendari(&a, chi, &r, &d.code).await,
            Scopo::File => crate::drives::collega(&a.c.db, &r.utente, chi, &d.code, &r.verifica, &indirizzo_ritorno(&a, chi)).await.map(|email| (String::new(), email, None)) }
    }.await;
    match esito {
        Ok((id, email, avviso)) => {
            let t = match &avviso { _ if uso == Scopo::File => tr!("{0} di {1} è collegato a Posta. Puoi chiudere questa pagina.", chi.disco(), email), _ if uso == Scopo::Calendario => tr!("I calendari di {0} sono in Posta. Puoi chiudere questa pagina.", email), None => tr!("{0} è in Posta. Puoi chiudere questa pagina.", email), Some(x) => tr!("{0} è in Posta. Puoi chiudere questa pagina. Attenzione: {1}.", email, x) };
            a.oauth.esito(&d.state, oauth::Stato::Fatto(id, avviso));
            paginetta(&if uso == Scopo::File { tr!("Spazio collegato") } else if uso == Scopo::Calendario { tr!("Calendari collegati") } else { tr!("Casella collegata") }, &testo(&t), StatusCode::OK)
        }
        Err(e) => {
            let m = if let Errore::Interno(m) = &e { tracing::error!(errore = %m, "accesso con {}", chi.nome()); tr!("Errore interno") } else { e.to_string() };
            a.oauth.esito(&d.state, oauth::Stato::Errore(m.clone()));
            paginetta(&tr!("Non è andata"), &testo(&tr!("{0}. Torna in Posta e riprova.", m)), StatusCode::BAD_REQUEST)
        }
    }
}
async fn collega_calendari(a: &App, chi: Chi, r: &oauth::Ritorno, codice: &str) -> Esito<(String, String, Option<String>)> {
    let g = oauth::scambia(&a.c.db.cliente(chi)?.per(r.uso), codice, &r.verifica, &indirizzo_ritorno(a, chi)).await?;
    a.c.calendari.collega_google(&r.utente, &g.email, &g.rinnovo).await?;
    Ok((String::new(), g.email, None))
}
/// (mailbox, address, warning)
async fn collega_oauth(a: &App, chi: Chi, r: &oauth::Ritorno, codice: &str) -> Esito<(String, String, Option<String>)> {
    let c = a.c.db.cliente(chi)?;
    let g = oauth::scambia(&c, codice, &r.verifica, &indirizzo_ritorno(a, chi)).await?;
    let (mut imap, mut smtp) = oauth::server(chi, &g.utente, g.personale, c.finto.as_ref());
    for s in [&mut imap, &mut smtp] { (s.password, s.oauth) = (g.rinnovo.clone(), Some(c.clone())) }
    oauth::scorda(&imap);
    let caselle = a.c.db.caselle(&r.utente)?;
    // The same mailbox already connected, even with a password, keeps name, colour and settings. The same address isn't
    // enough: a Microsoft account can be opened with a Gmail address, and those are two different mailboxes.
    let vecchia = caselle.iter().find(|x| x.oauth == Some(chi) && x.imap.user.eq_ignore_ascii_case(&g.utente))
        .or(caselle.iter().find(|x| x.oauth.is_none() && x.imap.host.eq_ignore_ascii_case(&imap.host) && [&g.email, &g.utente].iter().any(|e| x.email.eq_ignore_ascii_case(e)))).cloned();
    if vecchia.is_none() { a.c.db.posto_per_casella(&r.utente)? }
    let gia = vecchia.as_ref().is_some_and(|v| v.oauth == Some(chi));
    let prima = vecchia.as_ref().map(|v| (v.imap.host.clone(), v.imap.user.clone()));
    let mut n = vecchia.unwrap_or(Account { id: String::new(), name: g.email.clone(), display_name: r.nome.clone(), email: g.email.clone(), color: r.colore.clone(), imap: imap.clone(), smtp: smtp.clone(), append_sent: false, oauth: Some(chi) });
    // Gmail and Outlook.com put sent messages in Sent by themselves, Microsoft 365 doesn't.
    if !gia { n.append_sent = chi == Chi::Microsoft && !g.personale }
    (n.imap, n.smtp, n.oauth) = (imap, smtp, Some(chi));
    controlla_casella(&mut n)?;
    Imap::collega(&n.imap, a.c.cfg.host_interni).await?.esci().await;
    // In companies sending from mail programs is often off: the mailbox can be read all the same.
    let avviso = match compose::prova_smtp(&n.smtp, a.c.cfg.host_interni).await { Ok(()) => None, Err(e @ Errore::Interno(_)) => return Err(e), Err(e) => Some(tr!("per ora si può solo leggere, l'invio non funziona ({0})", e)) };
    let nuova = n.id.is_empty();
    let n = a.c.db.salva_casella(&r.utente, &n)?;
    if prima.is_some_and(|p| p != (n.imap.host.clone(), n.imap.user.clone())) { a.c.posta.svuota_casella(&n.id) }
    if nuova { a.c.guardie(&r.utente) } else { a.c.casella_cambiata(&r.utente, &n.id) }
    Ok((n.id, n.email, avviso))
}

async fn elimina_casella(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    // If the server is no longer connected to Google the token can't be revoked: the mailbox is removed all the same.
    let v = a.c.db.casella(&io.u.id, &id).ok();
    if !a.c.db.elimina_casella(&io.u.id, &id)? {
        return Err(match a.c.db.quanti_in_uscita(&io.u.id, &id)? {
            0 => Errore::Assente(tr!("Casella non trovata")),
            n => Errore::Codice(409, if n == 1 { tr!("Questa casella ha ancora un messaggio in uscita. Apri \"In uscita\" e spedisci, riporta in Bozze o elimina, poi riprova.") } else { tr!("Questa casella ha ancora {0} messaggi in uscita. Apri \"In uscita\" e spedisci, riporta in Bozze o elimina, poi riprova.", n) }),
        })
    }
    a.c.casella_cambiata(&io.u.id, &id);
    a.c.posta.svuota_casella(&id);
    // The permission must not outlive the mailbox. If Google doesn't answer it is removed on its site: the token is gone from here.
    if let Some((v, c)) = v.as_ref().and_then(|v| Some((v, v.imap.oauth.as_ref()?))) {
        oauth::scorda(&v.imap);
        if !a.c.db.stesso_accesso(&id, c.chi, &v.email)? { if let Err(e) = oauth::revoca(c, &v.imap.password).await { tracing::warn!(errore = %e, "accesso con {} non revocato", c.chi.nome()) } }
    }
    Ok(Json(json!({"ok": true})))
}

// ---- posta -----------------------------------------------------------------------------------------------------

async fn cartelle(State(a): State<App>, io: Io) -> Risposta {
    let l = a.c.db.caselle(&io.u.id)?;
    Ok(Json(futures::future::join_all(l.iter().map(|x| a.c.posta.cartelle(&io.u.id, &x.id))).await.into()))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Elenco { account_id: Option<String>, folder: Option<String>, cursor: Option<String>, q: Option<String>, unread: Option<String>, limit: Option<usize>, quick: Option<String>, fast: Option<String> }
/// Unified views: the inbox of all mailboxes, their sent mail, drafts, spam, trash or starred messages.
async fn tutte(a: &App, u: &str, cartella: Option<&str>) -> Esito<Vec<Sorgente>> {
    let c: Vec<String> = a.c.db.caselle(u)?.into_iter().map(|c| c.id).collect();
    if cartella == Some(INVIATI) { return Ok(a.c.posta.inviati(u, &c).await) }
    if cartella == Some(SPAM) { return Ok(a.c.posta.spam(u, &c).await) }
    if cartella == Some(BOZZE) { return Ok(a.c.posta.bozze(u, &c).await) }
    if cartella == Some(CESTINO) { return Ok(a.c.posta.cestino(u, &c).await) }
    if cartella == Some(STELLE) { return Ok(a.c.posta.stellate(u, &c).await) }
    Ok(c.into_iter().map(|casella| Sorgente::nuova(casella, "INBOX")).collect())
}
async fn elenco(State(a): State<App>, io: Io, Domanda(q): Domanda<Elenco>) -> Risposta {
    let u = &io.u.id;
    let testo = q.q.unwrap_or_default().trim().to_string();
    if testo.len() > 500 || q.folder.as_ref().is_some_and(|f| f.len() > 1000) || q.limit.is_some_and(|l| !(1..=200).contains(&l)) { return Err(Errore::Dati(tr!("Richiesta non valida"))) }
    // "casella:lavoro" chooses which mailboxes to ask: the mail servers never see it.
    let (nomi, testo) = crate::query::caselle(&testo);
    let solo = if nomi.is_empty() { None } else { Some(a.c.db.solo_caselle(u, &nomi)?) };
    if let Some(t) = q.folder.as_deref().and_then(|f| f.strip_prefix(crate::topics::CARTELLA)) {
        let v = a.c.posta.di_argomento(u, t, q.cursor.as_deref().filter(|c| !c.is_empty()), q.limit.unwrap_or(io.u.preferenze.page_size as usize), q.unread.as_deref() == Some("1"), &testo, solo.as_ref()).await?;
        return con_letture(&a, u, v)
    }
    let mut s = match q.account_id.filter(|x| !x.is_empty()) {
        Some(c) => { a.c.db.possiede(u, &c)?; vec![Sorgente::nuova(c, q.folder.filter(|f| !f.is_empty()).unwrap_or("INBOX".into()))] }
        None => tutte(&a, u, q.folder.as_deref()).await?,
    };
    if let Some(l) = &solo { s.retain(|s| l.contains(&s.casella)) }
    let f = Filtro { testo, non_letti: q.unread.as_deref() == Some("1"), ..Default::default() };
    let (cursore, limite) = (q.cursor.as_deref().filter(|c| !c.is_empty()), q.limit.unwrap_or(io.u.preferenze.page_size as usize));
    if q.quick.as_deref() == Some("1") && cursore.is_none() {
        // Searching: what the same search found last time, while the mail servers look everywhere.
        let v = if f.testo.is_empty() { a.c.posta.pronto(u, &s, limite, f.non_letti)? } else { a.c.posta.ricerca_di_prima(u, &s, &f)? };
        if let Some(v) = v { return con_letture(&a, u, v) }
    }
    let v = a.c.posta.elenca(u, &s, cursore, limite, &f, true, q.fast.as_deref() == Some("1")).await?;
    if !f.testo.is_empty() { a.c.posta.tieni_ricerca(u, &s, &f, cursore.is_none(), &v) }
    // Not when searching, which costs the mail server a lot, nor with late mailboxes: there the next page is asked for right away.
    if f.testo.is_empty() && v["pending"].as_array().is_none_or(Vec::is_empty) && let Some(c) = v["cursor"].as_str() { a.c.posta.anticipa(u, &s, c, limite, f.non_letti) }
    con_letture(&a, u, v)
}
/// Next to messages sent asking to know it, whether and when they were opened.
fn con_letture(a: &App, u: &str, mut v: Value) -> Risposta {
    for k in ["messages", "related"] {
        for m in v[k].as_array_mut().into_iter().flatten() {
            // The picture goes with the message: the page asks only for those that exist, and once.
            for chi in ["from", "to"] {
                if let Some(x) = m[chi].get_mut(0) && let Some(f) = x["address"].as_str().and_then(|i| a.c.immagini.versione(u, i)) { x["photo"] = f.into() }
            }
            if let (Some(c), Some(id)) = (m["accountId"].as_str(), m["messageId"].as_str()) && let Some(l) = a.c.db.lettura(u, c, id)? { m["reads"] = l }
        }
    }
    Ok(Json(v))
}
/// How long to look in Sent for messages followed before subject and recipients were kept: the rest next time.
/// Messages sent asking to know whether they get opened, newest first.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Tracciato { account_id: String, message_id: String }
/// Where that very message is in Sent, as an address of the page: the apps open the same ones from notifications.
async fn apri_tracciato(State(a): State<App>, io: Io, Domanda(d): Domanda<Tracciato>) -> Risposta {
    if a.c.db.lettura(&io.u.id, &d.account_id, &d.message_id)?.is_none() { return Err(Errore::Assente(tr!("Questo messaggio non c'è più"))) }
    let r = a.c.posta.trova_inviato(&io.u.id, &d.account_id, &d.message_id).await?.ok_or_else(|| Errore::Assente(tr!("Questo messaggio non c'è più")))?;
    Ok(Json(json!({"url": pagina_di(&a.c.cfg.base, &r)})))
}
fn pagina_di(base: &url::Url, r: &Rif) -> String {
    let mut u = base.clone();
    if let Ok(mut p) = u.path_segments_mut() { p.clear().extend(["mail", &r.account_id, &r.folder]); }
    format!("{}?open={}.{}.{}", u.path(), r.account_id, r.uid_validity, r.uid)
}
/// The user no longer cares whether this message gets opened.
async fn dimentica_tracciato(State(a): State<App>, io: Io, Corpo(d): Corpo<Tracciato>) -> Risposta {
    if !a.c.db.dimentica_tracciato(&io.u.id, &d.account_id, &d.message_id)? { return Err(Errore::Assente(tr!("Questo messaggio non c'è più"))) }
    Ok(Json(json!({"ok": true})))
}
async fn tracciati(State(a): State<App>, io: Io) -> Risposta {
    let u = &io.u.id;
    a.c.posta.completa_tracciati(u).await?;
    let l = a.c.db.tracciati(u)?;
    let messaggi: Vec<Value> = l.into_iter().map(|(c, m, scritto, d, letture)| {
        let d = d.unwrap_or_else(|| json!({"subject": "", "to": []}));
        json!({"accountId": c, "messageId": m, "subject": d["subject"], "to": d["to"], "sentAt": d["sentAt"].as_str().map_or_else(|| iso(scritto), String::from), "reads": letture})
    }).collect();
    Ok(Json(json!({"messages": messaggi})))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Quale { account_id: String, folder: String, uid: u32, uid_validity: String, remote: Option<String>, pixel: Option<String>, index: Option<usize>, part: Option<String>, inside: Option<String>, view: Option<String>, all: Option<String>, name: Option<String> }
impl Quale { fn rif(&self) -> Esito<Rif> { let r = Rif { account_id: self.account_id.clone(), folder: self.folder.clone(), uid: self.uid, uid_validity: self.uid_validity.clone() }; rif_valido(&r).map(|_| r) } }
async fn messaggio(State(a): State<App>, io: Io, Domanda(q): Domanda<Quale>) -> Risposta {
    let remoto = match q.remote.as_deref() { None => None, Some("1") => Some(true), Some("0") => Some(false), _ => return Err(Errore::Dati(tr!("Richiesta non valida"))) };
    let r = q.rif()?;
    let mut v = tokio::time::timeout(Duration::from_secs(60), a.c.posta.messaggio(&io.u.id, &r, remoto, io.u.preferenze.always_show_images, io.u.preferenze.block_trackers, q.pixel.as_deref() == Some("1"), &a.c.immagini)).await
        .map_err(|_| Errore::Tempo(tr!("Il server di posta impiega troppo a mandare questo messaggio. Riprova fra poco.")))??;
    if let Some(id) = v["messageId"].as_str() && let Some(l) = a.c.db.lettura(&io.u.id, &r.account_id, id)? { v["reads"] = l }
    if let Some(m) = a.c.posta.riga_nota(&io.u.id, &r) && let Err(e) = crate::habits::impara(&a.c.db, &io.u.id, &m, true) { tracing::warn!(errore = %e, "abitudini: non imparato") }
    if let Some(l) = a.c.posta.sembra_spam(&io.u.id, &r).await { v["spam"] = l.into() }
    Ok(Json(v))
}
#[derive(Deserialize)]
struct Controllo { #[serde(flatten)] rif: Rif, /** Opening a message: the outcome of last time is enough. */ #[serde(default)] once: bool }
async fn controlla(State(a): State<App>, io: Io, Corpo(x): Corpo<Controllo>) -> Esito<Json<crate::check::Referto>> {
    rif_valido(&x.rif)?;
    a.c.db.possiede(&io.u.id, &x.rif.account_id)?;
    if x.once && let Some(s) = a.c.db.controllo(&x.rif.account_id, &impronta_controllo(&a, &x.rif))? && let Ok(r) = serde_json::from_str(&s) { return Ok(Json(r)) }
    controlla_messaggio(&a, &io.u.id, &x.rif).await.map(Json)
}
/// Which message, and what it was checked with. Not by sender or Message-ID: whoever writes chooses those, and a dangerous
/// message would pass for one already seen.
fn impronta_controllo(a: &App, r: &Rif) -> String {
    let con = (crate::check::VERSIONE, a.c.cfg.antivirus.is_some(), a.c.cfg.virus && crate::virus::Elenchi::del_server(&a.c.cfg).pronti(), language::adesso().sigla());
    crypto::sha256_hex(json!([r.account_id, r.folder, r.uid_validity, r.uid, con]).to_string().as_bytes())
}
/// Antivirus and signs of fraud. The outcome is remembered. One at a time: it needs the whole message in memory.
pub async fn controlla_messaggio(a: &App, u: &str, r: &Rif) -> Esito<crate::check::Referto> {
    static POSTO: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    rif_valido(r)?;
    a.c.db.possiede(u, &r.account_id)?;
    tokio::time::timeout(Duration::from_secs(80), async {
        let _p = POSTO.acquire().await;
        let crudo = a.c.posta.crudo_con_calma(u, r).await?;
        let e = crate::check::controlla(a.c.cfg.antivirus.as_deref(), Some(crate::virus::Elenchi::del_server(&a.c.cfg)).filter(|e| a.c.cfg.virus && e.pronti()).as_ref(), crudo).await;
        if e.completo { a.c.db.segna_controllo(&r.account_id, &impronta_controllo(a, r), &serde_json::to_string(&e).unwrap_or_default())? }
        Ok(e)
    }).await.map_err(|_| Errore::Tempo(tr!("Il controllo impiega troppo: il messaggio è molto grande o il server è occupato. Riprova fra poco.")))?
}
/// One-click unsubscribe (RFC 8058). The address is read again from the message: the caller can't choose it.
async fn disdici(State(a): State<App>, io: Io, Corpo(r): Corpo<Rif>) -> Risposta {
    rif_valido(&r)?;
    a.limiti.prova(&[(&format!("disdici:{}", io.u.id), 60)]).map_err(|_| Errore::Codice(429, tr!("Troppe richieste. Riprova fra qualche minuto.")))?;
    let Some((msg::Disdetta::Clic { url, host }, da)) = a.c.posta.disdetta(&io.u.id, &r).await? else { return Err(Errore::Dati(tr!("Questo messaggio non permette la disiscrizione con un clic"))) };
    crate::network::disdici(&url, a.c.cfg.disdette_finte.as_ref()).await?;
    if !da.is_empty() { a.c.db.segna_disdetta(&io.u.id, &r.account_id, &da)? }
    Ok(Json(json!({"ok": true, "host": host})))
}
/// Who sends newsletters and lists, across all mailboxes.
async fn liste(State(a): State<App>, io: Io) -> Risposta {
    let c: Vec<String> = a.c.db.caselle(&io.u.id)?.into_iter().map(|c| c.id).collect();
    Ok(Json(a.c.posta.mittenti_liste(&io.u.id, &c).await?))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Lista { account_id: String, address: String }
/// Moves a sender's list mail to the trash, a bit at a time: with thousands of messages a single request would take
/// too long. The caller goes on until `remaining` is zero, and keeps what is needed to undo.
async fn cestina_lista(State(a): State<App>, io: Io, Corpo(x): Corpo<Lista>) -> Risposta {
    let mut l = a.c.posta.messaggi_lista(&io.u.id, &x.account_id, &x.address)?;
    let restano = l.len().saturating_sub(500);
    l.truncate(500);
    let n = l.len();
    let undo = if n == 0 { json!([]) } else { esegui_azioni(&a, &io.u.id, l, &Azione::Delete).await?["undo"].take() };
    Ok(Json(json!({"undo": undo, "moved": n, "remaining": restano})))
}
/// The attachment asked for: also one inside an attached message (`inside`: the way down, "0" or "0.2").
async fn trova_allegato(a: &App, u: &str, q: &Quale) -> Esito<compose::File> {
    let r = q.rif()?;
    let mut f = match (q.index, &q.part) {
        (Some(i), None) => a.c.posta.allegato(u, &r, i).await?,
        (None, Some(p)) => a.c.posta.allegato_parte(u, &r, p).await?,
        _ => return Err(Errore::Dati(tr!("Indica l'allegato"))),
    };
    let passi = q.inside.as_deref().unwrap_or("").split('.').filter(|s| !s.is_empty()).map(str::parse::<usize>).collect::<Result<Vec<_>, _>>().map_err(|_| Errore::Dati(tr!("Allegato non valido")))?;
    if passi.len() > 8 { return Err(Errore::Dati(tr!("Allegato non valido"))) }
    for i in passi {
        if !msg::e_messaggio(&f.nome, &f.tipo) { return Err(Errore::Dati(tr!("Allegato non valido"))) }
        let x = msg::leggi(&f.dati).allegati.into_iter().nth(i).ok_or_else(|| Errore::Assente(tr!("Allegato non trovato")))?;
        f = compose::File { nome: msg::nome_allegato(x.nome.as_deref(), &x.tipo, i), tipo: x.tipo, dati: x.dati };
    }
    Ok(f)
}
/// An electronic invoice, already divided into labelled rows.
async fn allegato_fattura(State(a): State<App>, io: Io, Domanda(q): Domanda<Quale>) -> Risposta {
    let l = crate::sanitize::fatture_a_parte(&trova_allegato(&a, &io.u.id, &q).await?.dati).await;
    if l.is_empty() { return Err(Errore::Dati(tr!("Questo allegato non è una fattura elettronica che so leggere: scaricalo."))) }
    Ok(Json(crate::invoices::vista(&l)))
}
/// Several attachments in one .zip. `all`: indexes ("0,2") or parts ("p2,p3.1") as in the message; `name`: the folder inside.
async fn allegati_insieme(State(a): State<App>, io: Io, Domanda(q): Domanda<Quale>) -> Esito<Response> {
    let sbagliato = || Errore::Dati(tr!("Allegato non valido"));
    let scelti: Vec<&str> = q.all.as_deref().unwrap_or("").split(',').filter(|s| !s.is_empty()).collect();
    if scelti.is_empty() || scelti.len() > 200 { return Err(sbagliato()) }
    let (mut file, mut pesa) = (vec![], 0);
    for s in scelti {
        let (index, part) = match s.strip_prefix('p') { Some(p) => (None, Some(p.to_string())), None => (Some(s.parse().map_err(|_| sbagliato())?), None) };
        let f = trova_allegato(&a, &io.u.id, &Quale { account_id: q.account_id.clone(), folder: q.folder.clone(), uid_validity: q.uid_validity.clone(), index, part, inside: None, remote: None, pixel: None, view: None, all: None, name: None, ..q }).await?;
        pesa += f.dati.len() as u64;
        a.c.posta.troppo_grande(pesa)?;
        file.push(f);
    }
    let z = tokio::task::spawn_blocking(move || crate::zip::archivio(q.name.as_deref().unwrap_or(""), &file)).await.map_err(|e| Errore::Interno(e.to_string()))?;
    Ok(([(header::CONTENT_TYPE, "application/zip"), (header::CONTENT_DISPOSITION, "attachment; filename=\"allegati.zip\""), (header::CONTENT_SECURITY_POLICY, "default-src 'none'; sandbox")], z).into_response())
}
async fn allegato(State(a): State<App>, io: Io, Domanda(q): Domanda<Quale>) -> Esito<Response> {
    if q.view.as_deref() == Some("pdf") { return Ok(mostra_pdf(trova_allegato(&a, &io.u.id, &q).await)) }
    let f = trova_allegato(&a, &io.u.id, &q).await?;
    let semplice: String = f.nome.chars().map(|c| if c.is_ascii_graphic() && !"\"\\".contains(c) || c == ' ' { c } else { '_' }).collect();
    let nome = percent_encoding::utf8_percent_encode(&f.nome, percent_encoding::NON_ALPHANUMERIC);
    // Always as a download: apart from a PDF asked for as such, an attachment never opens as a page of this site.
    Ok(([(header::CONTENT_TYPE, "application/octet-stream".to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{semplice}\"; filename*=UTF-8''{nome}")), (header::CONTENT_SECURITY_POLICY, "default-src 'none'; sandbox".into())], f.dati).into_response())
}
/// A PDF to show in the browser's own reader, inside our page. Only what really is a PDF, whatever its name says; anything
/// else, errors included, comes out as plain text: never as a page.
fn mostra_pdf(f: Esito<compose::File>) -> Response {
    let (stato, tipo, dati) = match f {
        Ok(f) if f.dati[..f.dati.len().min(1024)].windows(5).any(|w| w == b"%PDF-") => (StatusCode::OK, "application/pdf", f.dati),
        Ok(_) => (StatusCode::UNSUPPORTED_MEDIA_TYPE, "text/plain; charset=utf-8", tr!("Questo file non è un PDF leggibile. Puoi comunque scaricarlo.").into_bytes()),
        Err(e) => { let t = e.to_string(); (e.into_response().status(), "text/plain; charset=utf-8", t.into_bytes()) }
    };
    // No `sandbox` here: the browsers' readers don't start with it.
    (stato, [(header::CONTENT_TYPE, tipo), (header::CONTENT_DISPOSITION, "inline"), (header::CONTENT_SECURITY_POLICY, "frame-ancestors 'self'"), (header::X_FRAME_OPTIONS, "SAMEORIGIN")], dati).into_response()
}
/// An attached message, to read without downloading it. Its remote images load only when asked.
async fn allegato_messaggio(State(a): State<App>, io: Io, Domanda(q): Domanda<Quale>) -> Risposta {
    let f = trova_allegato(&a, &io.u.id, &q).await?;
    if !msg::e_messaggio(&f.nome, &f.tipo) { return Err(Errore::Dati(tr!("Questo allegato non è un messaggio"))) }
    let v = a.c.posta.messaggio_allegato(&io.u.id, &f.dati, q.remote.as_deref() == Some("1"), &a.c.immagini);
    Ok(Json(tokio::time::timeout(Duration::from_secs(60), v).await.map_err(|_| Errore::Tempo(tr!("Il server di posta impiega troppo a mandare questo messaggio. Riprova fra poco.")))?))
}
#[derive(Deserialize)]
struct Indirizzo1 { email: String, /** The version written in the list: with it the picture can be kept for long. */ v: Option<String> }
async fn foto(State(a): State<App>, io: Io, Domanda(q): Domanda<Indirizzo1>) -> Esito<Response> {
    if !compose::indirizzo_valido(q.email.trim()) || q.email.len() > 320 { return Err(Errore::Dati(tr!("Indirizzo non valido"))) }
    if !io.u.preferenze.contact_photos { return Err(Errore::Assente(tr!("Le foto dei contatti sono disattivate"))) }
    let mut r = match a.c.immagini.foto(&io.u.id, &q.email).await {
        Some(i) => ([(header::CONTENT_TYPE, i.tipo), (header::CONTENT_SECURITY_POLICY, "default-src 'none'; sandbox".into()), (header::CACHE_CONTROL, if q.v.is_some() { "private, max-age=2592000, immutable" } else { "private, max-age=86400" }.into())], i.dati).into_response(),
        None => Errore::Assente(tr!("Nessuna foto")).into_response(),
    };
    // The browser remembers "there isn't one" too, so it doesn't ask for every row.
    r.headers_mut().entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("private, max-age=3600"));
    Ok(r)
}
#[derive(Deserialize)]
struct Azioni { messages: Vec<Rif>, action: Azione }
async fn azioni(State(a): State<App>, io: Io, Corpo(x): Corpo<Azioni>) -> Risposta {
    let v = esegui_azioni(&a, &io.u.id, x.messages, &x.action).await?;
    if io.u.preferenze.spam_filter && matches!(x.action, Azione::Move { .. } | Azione::Archive) { impara_da(&a, io.u.id, &v["undo"], matches!(x.action, Azione::Archive)) }
    Ok(Json(v))
}
/// The filter learns from what the user moves: into Spam, out of Spam and, as an example of good mail, into Archive.
/// What assistants move doesn't count: a message written on purpose could convince them. Done after answering,
/// one at a time and in order: if the message was put back meanwhile, it is no longer there and nothing is learnt.
fn impara_da(a: &App, u: String, undo: &Value, archivio: bool) {
    static FILA: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let spostati: Vec<(Rif, Vec<u32>, String)> = undo.as_array().into_iter().flatten().filter_map(|x| {
        let t = |k: &str| x[k].as_str().map(str::to_string);
        let uids: Vec<u32> = x["uids"].as_array()?.iter().filter_map(|n| n.as_u64().map(|n| n as u32)).take(200).collect();
        Some((Rif { account_id: t("accountId")?, folder: t("folder")?, uid: 0, uid_validity: t("uidValidity")? }, uids, t("restoreTo")?))
    }).collect();
    if spostati.is_empty() { return }
    let a = a.clone();
    tokio::spawn(async move {
        let _f = FILA.lock().await;
        for (r, uids, prima) in spostati {
            let p = &a.c.posta;
            let (da, dove) = (p.uso(&u, &r.account_id, &prima).await, p.uso(&u, &r.account_id, &r.folder).await);
            let (spam, di_mano) = match (da, dove) {
                (Some(Uso::Junk), Some(Uso::Junk | Uso::Trash)) => continue,
                (_, Some(Uso::Junk)) => (true, true),
                (Some(Uso::Junk), _) => (false, true),
                _ if archivio && prima == "INBOX" => (false, false),
                _ => continue,
            };
            match tokio::time::timeout(Duration::from_secs(60), p.riepiloghi(&u, &r, &uids)).await {
                Ok(Ok(l)) => { if let Err(e) = crate::spam::impara(&a.c.db, &u, &l, spam, di_mano) { tracing::warn!(errore = %e, "spam: non imparato") } else if di_mano && !l.is_empty() { a.c.evento(&u, json!({"type": "changed"})) } }
                Ok(Err(e)) => tracing::info!(errore = %e, "spam: messaggi non riletti"),
                Err(_) => tracing::info!("spam: casella troppo lenta"),
            }
        }
    });
}
#[derive(Deserialize)]
struct Buoni { messages: Vec<Rif> }
/// "Not spam" on messages that are already in their place.
async fn non_spam(State(a): State<App>, io: Io, Corpo(x): Corpo<Buoni>) -> Risposta {
    if x.messages.is_empty() || x.messages.len() > 200 { return Err(Errore::Dati(tr!("Richiesta non valida"))) }
    for r in &x.messages {
        rif_valido(r)?;
        a.c.db.possiede(&io.u.id, &r.account_id)?;
        crate::spam::impara(&a.c.db, &io.u.id, &a.c.posta.riepiloghi(&io.u.id, r, &[r.uid]).await?, false, true)?;
    }
    Ok(Json(json!({"ok": true})))
}
async fn spam_quanti(State(a): State<App>, io: Io) -> Risposta { let (s, b) = a.c.db.spam_quanti(&io.u.id)?; Ok(Json(json!({"spam": s, "ham": b}))) }
async fn spam_dimentica(State(a): State<App>, io: Io) -> Risposta { a.c.db.spam_dimentica(&io.u.id)?; Ok(Json(json!({"spam": 0, "ham": 0}))) }
/// Learns from the mail already there: what is in Spam and what is in the inbox, read and not looking like spam. Only if the user asks.
async fn spam_dalla_posta(State(a): State<App>, io: Io) -> Risposta {
    const QUANTI: usize = 200;
    let u = &io.u.id;
    a.limiti.prova(&[(&format!("spam:{u}"), 10)]).map_err(|_| Errore::Codice(429, tr!("Troppe richieste. Riprova fra qualche minuto.")))?;
    let errori = futures::future::join_all(a.c.db.caselle(u)?.into_iter().map(|c| { let a = &a; async move {
        let lavoro = async {
            if let Some(s) = a.c.posta.speciale(u, &c.id, Uso::Junk).await? { crate::spam::impara(&a.c.db, u, &a.c.posta.esempi(u, &c.id, &s, QUANTI, true).await?, true, false)?; }
            let mut l = a.c.posta.esempi(u, &c.id, "INBOX", QUANTI, false).await?;
            crate::spam::segna(&a.c.db, u, &mut l)?;
            crate::spam::impara(&a.c.db, u, l.iter().filter(|r| r.spam.is_none()), false, false).map(drop)
        };
        match tokio::time::timeout(Duration::from_secs(90), lavoro).await { Ok(Ok(())) => None, Ok(Err(e)) => Some(json!({"accountId": c.id, "error": e.to_string()})), Err(_) => Some(json!({"accountId": c.id, "error": tr!("Il server di posta impiega troppo. Riprova fra poco.")})) }
    }})).await.into_iter().flatten().collect::<Vec<_>>();
    let (s, b) = a.c.db.spam_quanti(u)?;
    Ok(Json(json!({"spam": s, "ham": b, "errors": errori})))
}
/// An assistant did it: open windows don't know and get refreshed.
pub fn dopo_azioni(a: &App, u: &str) { a.c.evento(u, json!({"type": "changed"})) }
pub async fn esegui_azioni(a: &App, u: &str, messages: Vec<Rif>, action: &Azione) -> Esito<Value> {
    if messages.is_empty() || messages.len() > 1000 { return Err(Errore::Dati(tr!("Da 1 a 1000 messaggi per volta"))) }
    let mut gruppi: Vec<(Rif, Vec<u32>)> = vec![];
    for m in messages {
        rif_valido(&m)?;
        a.c.db.possiede(u, &m.account_id)?;
        match gruppi.iter_mut().find(|g| g.0.account_id == m.account_id && g.0.folder == m.folder && g.0.uid_validity == m.uid_validity) { Some(g) => g.1.push(m.uid), None => { let i = m.uid; gruppi.push((m, vec![i])) } }
    }
    let (mut undo, mut permanent, mut create) = (vec![], false, vec![]);
    for (r, mut uids) in gruppi {
        uids.sort_unstable();
        uids.dedup();
        let e = match action {
            Azione::Snooze { until } => a.c.posticipa(u, &r, &uids, until).await?,
            Azione::Unsnooze => a.c.ridesta(u, &r, &uids).await?,
            z => {
                if let Azione::Move { destination } = z && (destination.is_empty() || destination.len() > 1000) { return Err(Errore::Dati(tr!("Cartella non valida"))) }
                let e = a.c.posta.azione(u, &r, &uids, z).await?;
                // A snoozed message moved by hand no longer comes back by itself.
                if !matches!(z, Azione::Seen { .. } | Azione::Flagged { .. }) { a.c.db.togli_posticipati(&r.account_id, &r.folder, &r.uid_validity, &uids)? }
                e
            }
        };
        if r.folder == "INBOX" && !matches!(action, Azione::Flagged { .. }) { a.c.arrivo_cambiato(u, &r.account_id) }
        undo.extend(e.undo);
        permanent |= e.permanente;
        create.extend(e.creata);
    }
    Ok(json!({"undo": undo, "permanent": permanent, "createdFolders": create}))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TuttoLetto { account_id: Option<String>, folder: String }
/// A folder, or the inbox of all mailboxes. If one mailbox doesn't answer the others are done all the same.
async fn tutto_letto(State(a): State<App>, io: Io, Corpo(x): Corpo<TuttoLetto>) -> Risposta {
    let u = &io.u.id;
    if x.folder.is_empty() || x.folder.len() > 1000 { return Err(Errore::Dati(tr!("Cartella non valida"))) }
    if let Some(t) = x.folder.strip_prefix(crate::topics::CARTELLA) {
        let l = a.c.posta.da_leggere_di(u, t)?;
        if l.is_empty() { return Ok(Json(json!({"marked": [], "errors": []}))) }
        let mut fatti: Vec<Value> = vec![];
        for r in &l {
            match fatti.iter_mut().find(|f| f["accountId"] == r.account_id && f["folder"] == r.folder && f["uidValidity"] == r.uid_validity) {
                Some(f) => if let Some(u) = f["uids"].as_array_mut() { u.push(json!(r.uid)) },
                None => fatti.push(json!({"accountId": r.account_id, "folder": r.folder, "uidValidity": r.uid_validity, "uids": [r.uid]})),
            }
        }
        esegui_azioni(&a, u, l, &Azione::Seen { value: true }).await?;
        return Ok(Json(json!({"marked": fatti, "errors": []})));
    }
    let dove: Vec<Sorgente> = match x.account_id {
        Some(c) => { a.c.db.possiede(u, &c)?; vec![Sorgente::nuova(c, x.folder)] }
        None => tutte(&a, u, Some(&x.folder)).await?,
    };
    // With tens of thousands of messages it takes minutes: more than browsers wait, and it must finish even if the page is closed.
    let (fatto, pronto) = tokio::sync::oneshot::channel();
    let (a, u) = (a.clone(), u.clone());
    crate::language::avvia(async move {
        let r = segna_tutto(&a, &u, dove).await;
        if let Err(r) = fatto.send(r) {
            let (quanti, errori) = match r {
                Ok(v) => (v["marked"].as_array().into_iter().flatten().map(|m| m["uids"].as_array().map_or(0, Vec::len)).sum::<usize>(), v["errors"].clone()),
                Err(e) => (0, json!([{"accountId": "", "error": e.to_string()}])),
            };
            a.c.evento(&u, json!({"type": "readAll", "marked": quanti, "errors": errori}));
        }
    });
    match tokio::time::timeout(ATTESA_LETTI, pronto).await {
        Ok(Ok(r)) => r.map(Json),
        Ok(Err(_)) => Err(Errore::Interno("segna tutto come letto interrotto".into())),
        Err(_) => Ok(Json(json!({"marked": [], "errors": [], "pending": true}))),
    }
}
/// After this the page stops waiting, and gets a notice at the end.
const ATTESA_LETTI: Duration = Duration::from_secs(8);
async fn segna_tutto(a: &App, u: &str, dove: Vec<Sorgente>) -> Esito<Value> {
    let sola = dove.len() == 1;
    let esiti = futures::future::join_all(dove.iter().map(|s| a.c.posta.tutto_letto(u, s))).await;
    let (mut fatti, mut errori) = (vec![], vec![]);
    for (Sorgente { casella: c, cartella: f, .. }, e) in dove.into_iter().zip(esiti) {
        match e {
            Err(e) if sola => return Err(e),
            Err(e) => errori.push(json!({"accountId": c, "error": e.to_string()})),
            Ok((_, uids)) if uids.is_empty() => {}
            Ok((v, uids)) => {
                if f == "INBOX" { a.c.arrivo_cambiato(u, &c) }
                fatti.push(json!({"accountId": c, "folder": f, "uidValidity": v, "uids": uids}));
            }
        }
    }
    for m in &fatti { a.c.evento(u, json!({"type": "mailbox", "accountId": m["accountId"], "folder": m["folder"]})) }
    Ok(json!({"marked": fatti, "errors": errori}))
}
#[derive(Deserialize)]
struct Cerca { #[serde(default)] q: String }
async fn destinatari(State(a): State<App>, io: Io, Domanda(q): Domanda<Cerca>) -> Esito<Json<Vec<Indirizzo>>> { Ok(Json(a.c.posta.suggerimenti(&io.u.id, q.q.chars().take(200).collect::<String>().trim())?)) }

// ---- scrittura ----------------------------------------------------------------------------------------------------

async fn leggi_bozza(a: &App, u: &str, mut m: Multipart) -> Esito<(Bozza, Vec<File>)> {
    let guasto = |e: axum::extract::multipart::MultipartError| if e.status() == StatusCode::PAYLOAD_TOO_LARGE { Errore::Codice(413, tr!("Gli allegati sono troppo grandi")) } else { Errore::Dati(tr!("Richiesta non valida: {0}", e.body_text())) };
    let (mut b, mut file, mut totale): (Option<Bozza>, Vec<File>, usize) = (None, vec![], 0);
    while let Some(p) = m.next_field().await.map_err(guasto)? {
        if let Some(nome) = p.file_name().map(String::from) {
            let tipo = p.content_type().unwrap_or("application/octet-stream").to_string();
            let dati = p.bytes().await.map_err(guasto)?.to_vec();
            totale += dati.len();
            if totale > a.c.cfg.max_allegati || file.len() >= 100 { return Err(Errore::Dati(tr!("Gli allegati sono troppo grandi (al massimo {0} MB)", a.c.cfg.max_allegati / 1048576))) }
            file.push(File { nome: if nome.is_empty() { "allegato".into() } else { nome }, tipo, dati });
        } else if p.name() == Some("payload") {
            b = Some(serde_json::from_slice(&p.bytes().await.map_err(guasto)?).map_err(|e| Errore::Dati(tr!("Richiesta non valida: {0}", e)))?);
        }
    }
    let b = b.ok_or_else(|| Errore::Dati(tr!("Richiesta non valida: manca il messaggio")))?;
    if b.html.len() > 12_000_000 || b.subject.chars().count() > 1000 || [&b.to, &b.cc, &b.bcc].iter().any(|s| s.len() > 20_000) { return Err(Errore::Dati(tr!("Il messaggio è troppo lungo"))) }
    a.c.db.possiede(u, &b.account_id)?;
    for r in [b.forward_from.as_ref().map(|f| &f.rif), b.replace_draft.as_ref(), b.answering.as_ref()].into_iter().flatten() { rif_valido(r)?; a.c.db.possiede(u, &r.account_id)? }
    // Attachments of a message already in the mailbox (forward or resumed draft).
    if let Some(f) = &b.forward_from {
        for p in &f.parts { file.push(a.c.posta.allegato_parte(u, &f.rif, p).await?) }
        if !f.indices.is_empty() {
            let l = msg::leggi(&a.c.posta.crudo(u, &f.rif).await?).allegati;
            for &i in &f.indices { if let Some(x) = l.get(i) { file.push(File { nome: msg::nome_allegato(x.nome.as_deref(), &x.tipo, i), tipo: x.tipo.clone(), dati: x.dati.clone() }) } }
        }
    }
    Ok((b, file))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DiCasella { account_id: String }
/// How many bytes of attachments fit in a message sent from this mailbox.
async fn limite_invio(State(a): State<App>, io: Io, Domanda(q): Domanda<DiCasella>) -> Risposta {
    let c = a.c.db.casella(&io.u.id, &q.account_id)?;
    Ok(Json(json!({"files": compose::limite_allegati(&c.smtp, a.c.cfg.max_allegati, a.c.posta.interni).await})))
}
// ---- files too big for a message (see drives.rs) ----------------------------------------------------------------
async fn depositi(State(a): State<App>, io: Io) -> Risposta {
    let l: Vec<Value> = a.c.db.depositi(&io.u.id)?.into_iter().map(|(id, kind, email)| json!({"id": id, "kind": kind, "email": email})).collect();
    let accesi: Vec<&str> = [Chi::Google, Chi::Microsoft].into_iter().filter(|c| a.c.db.cliente(*c).is_ok()).map(Chi::sigla).collect();
    Ok(Json(json!({"drives": l, "available": accesi})))
}
/// For the notice in the sign-ins: "ok", "off" (Drive API not enabled), "missing" (nobody connected Drive) or "unknown".
async fn controlla_depositi(State(a): State<App>, io: Io) -> Risposta {
    let mut stato = "missing";
    for (id, kind, _) in a.c.db.depositi(&io.u.id)? {
        if kind != Chi::Google.sigla() { continue }
        match crate::drives::api_accesa(&a.c.db, &io.u.id, &id).await { Some(true) => { stato = "ok"; break } Some(false) => stato = "off", None if stato != "off" => stato = "unknown", None => {} }
    }
    Ok(Json(json!({"google": stato})))
}
async fn scollega_deposito(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    let v = a.c.db.deposito(&io.u.id, &id);
    if !a.c.db.elimina_deposito(&io.u.id, &id)? { return Err(Errore::Assente(tr!("Spazio per i file non trovato"))) }
    // As with mailboxes: the permission doesn't survive, unless something else still needs it.
    if let Ok((d, c)) = v {
        oauth::dimentica(&c, &d.email);
        if !a.c.db.stesso_accesso(&id, c.chi, &d.email)? && let Err(e) = oauth::revoca(&c, &d.rinnovo).await { tracing::warn!(errore = %e, "accesso ai file non revocato") }
    }
    depositi(State(a), io).await
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NuovoCarico { drive_id: String, name: String, #[serde(default, rename = "type")] tipo: String, size: u64 }
async fn comincia_carico(State(a): State<App>, io: Io, Corpo(d): Corpo<NuovoCarico>) -> Risposta {
    Ok(Json(a.carichi.comincia(&a.c.db, &io.u.id, &d.drive_id, &d.name, &d.tipo, d.size).await?))
}
#[derive(Deserialize)]
struct Da { from: u64 }
async fn manda_pezzo(State(a): State<App>, io: Io, Path(id): Path<String>, Domanda(q): Domanda<Da>, dati: axum::body::Bytes) -> Risposta {
    // Goes on even if whoever sent it drops: sent again, the piece isn't uploaded twice.
    let lavoro = crate::language::avvia(async move { a.carichi.pezzo(&a.c.db, &io.u.id, &id, q.from, dati.to_vec()).await });
    Ok(Json(lavoro.await.map_err(|e| Errore::Interno(e.to_string()))??))
}
async fn annulla_carico(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta { a.carichi.annulla(&a.c.db, &io.u.id, &id).await?; Ok(Json(json!({"ok": true}))) }
/// Below this every mail server is fine with it: no need to ask.
const LEGGERI: usize = 5 * 1024 * 1024;
async fn invia(State(a): State<App>, io: Io, m: Multipart) -> Risposta {
    let u = &io.u.id;
    let (b, file) = leggi_bozza(&a, u, m).await?;
    let quando = b.send_at.as_deref().map(ora_futura).transpose()?;
    let casella = a.c.db.casella(u, &b.account_id)?;
    let peso: usize = file.iter().map(|f| f.dati.len()).sum();
    if peso > LEGGERI {
        let max = compose::limite_allegati(&casella.smtp, a.c.cfg.max_allegati, a.c.posta.interni).await;
        let mb = |n: usize| format!("{:.1}", n as f64 / 1048576.0);
        if peso > max { return Err(Errore::Dati(tr!("Gli allegati pesano {0} MB: con questa casella possono pesare al massimo {1} MB in tutto", mb(peso), mb(max)))) }
    }
    let (mut html, testo) = uscita_a_parte(&b.html).await?;
    let segno = b.track.then(openings::nuovo_segno);
    if segno.is_some() && b.track_notice { html += &openings::avviso() }
    if let Some(s) = &segno { html += &openings::immagine(&openings::prefisso(&a.c.cfg.base), s) }
    let (p, dest) = compose::componi(&casella, &b, (html, testo), &file)?;
    if dest.is_empty() { return Err(Errore::Dati(tr!("Aggiungi almeno un destinatario"))) }
    let attesa = b.undo_seconds.min(MAX_ATTESA);
    let parte = quando.unwrap_or(adesso() + attesa as i64 * 1000);
    if let Some(s) = &segno {
        a.c.db.traccia(u, &casella.id, s, &p.id, parte)?;
        a.c.db.descrivi_traccia(u, &casella.id, &p.id, &json!({"subject": b.subject, "to": dest.iter().take(20).collect::<Vec<_>>(), "sentAt": iso(parte)}))?;
    }
    let mut out = json!({"messageId": p.id, "savedToSent": false, "warning": null});
    if quando.is_some() || attesa > 0 {
        let t = parte;
        let id = a.c.accoda(u, &casella.id, t, quando.is_some(), &Busta { crudo: crypto::b64(&p.crudo), answering: b.answering.clone(), assistente: None })?;
        out["queued"] = json!({"id": id, "sendAt": iso(t), "scheduled": quando.is_some()});
    } else {
        let busta = Busta { crudo: crypto::b64(&p.crudo), answering: b.answering.clone(), assistente: None };
        let c = casella.id.clone();
        let (salvato, avviso) = match a.c.spedisci_ora(u, casella, busta, p.crudo).await {
            Ok(x) => x,
            Err(e) => { if segno.is_some() { a.c.db.ritira_traccia(u, &c, &p.id)? } return Err(e) }
        };
        out["savedToSent"] = salvato.into();
        out["warning"] = avviso.into();
    }
    if let Some(r) = &b.replace_draft { let _ = a.c.posta.togli_bozza(u, r).await; }
    if let Some(x) = &b.autosave { a.c.db.togli_a_meta(u, x)? }
    a.c.db.ricorda_destinatari(u, &dest)?;
    Ok(Json(out))
}
pub async fn in_bozze(a: &App, u: &str, casella: &str, crudo: &[u8]) -> Esito<Value> {
    let c = a.c.posta.speciale(u, casella, Uso::Drafts).await?.ok_or_else(|| Errore::Server(tr!("In questa casella non c'è una cartella Bozze")))?;
    let n = a.c.posta.aggiungi(u, casella, &c, crudo, "\\Draft \\Seen").await?;
    Ok(json!({"draft": n.map(|(v, uid)| Rif { account_id: casella.into(), folder: c, uid, uid_validity: v })}))
}
async fn bozza(State(a): State<App>, io: Io, m: Multipart) -> Risposta {
    let (b, file) = leggi_bozza(&a, &io.u.id, m).await?;
    let casella = a.c.db.casella(&io.u.id, &b.account_id)?;
    let (p, _) = compose::componi(&casella, &b, uscita_a_parte(&b.html).await?, &file)?;
    let r = in_bozze(&a, &io.u.id, &casella.id, &p.crudo).await?;
    if let Some(v) = &b.replace_draft { let _ = a.c.posta.togli_bozza(&io.u.id, v).await; }
    if let Some(x) = &b.autosave { a.c.db.togli_a_meta(&io.u.id, x)? }
    Ok(Json(r))
}
/// Text and quoted part of an unfinished message, with the pictures of the original (images.rs keeps them within 15 MB); the attachments aren't there.
const MAX_A_META: usize = 24 * 1024 * 1024;
async fn a_meta(State(a): State<App>, io: Io) -> Risposta {
    let mut l = vec![];
    for (id, t, c) in a.c.db.a_meta(&io.u.id)? { if let Ok(m) = serde_json::from_slice::<AMeta>(&c) { l.push(json!({"id": id, "updatedAt": iso(t), "subject": m.subject, "to": m.to})) } }
    Ok(Json(l.into()))
}
async fn uno_a_meta(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    let (_, _, c) = a.c.db.a_meta(&io.u.id)?.into_iter().find(|x| x.0 == id).ok_or_else(|| Errore::Assente(tr!("Questo messaggio non c'è più")))?;
    let mut m: AMeta = serde_json::from_slice(&c).map_err(|e| Errore::Interno(e.to_string()))?;
    // It goes back into a page: it passes through the same filters as what is sent.
    m.html = uscita_a_parte(&m.html).await?.0;
    Ok(Json(json!(m)))
}
async fn salva_a_meta(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(m): Corpo<AMeta>) -> Risposta {
    if !(8..=64).contains(&id.len()) || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') { return Err(Errore::Dati(tr!("Identificativo non valido"))) }
    a.c.db.salva_a_meta(&io.u.id, &id, &serde_json::to_vec(&m).map_err(|e| Errore::Interno(e.to_string()))?)?;
    Ok(Json(json!({"updatedAt": iso(adesso())})))
}
async fn togli_a_meta(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta { a.c.db.togli_a_meta(&io.u.id, &id)?; Ok(Json(json!({"ok": true}))) }
async fn uscita(State(a): State<App>, io: Io) -> Risposta {
    let mut l = vec![];
    for x in a.c.db.uscita(&io.u.id)? {
        let (crudo, busta) = a.c.busta(&x)?;
        let r = msg::riepilogo(&crudo[..crudo.windows(4).position(|w| w == b"\r\n\r\n").map_or(crudo.len(), |p| p + 4)], None, 0, None);
        l.push(json!({"id": x.id, "accountId": x.account_id, "sendAt": iso(x.due), "scheduled": x.scheduled, "state": x.state, "attempts": x.attempts, "error": x.error, "subject": r.subject, "to": r.to, "assistant": busta.assistente}));
    }
    Ok(Json(l.into()))
}
fn mio(a: &App, u: &str, id: &str) -> Esito<crate::db::InUscita> { a.c.db.una_uscita(id)?.filter(|x| x.user_id == u).ok_or_else(|| Errore::Codice(410, tr!("Il messaggio è già partito"))) }
fn via_avviso(a: &App, u: &str, id: &str) { let (c, u, id) = (a.c.clone(), u.to_string(), id.to_string()); tokio::spawn(async move { c.togli_avviso_uscita(&u, &id).await }); }
/// Stops the send and puts the message back in Drafts.
/// Cancelled or thrown away: if it was to be followed, there will be no openings.
fn mai_partito(a: &App, u: &str, x: &crate::db::InUscita) -> Esito<()> {
    let Some(id) = a.c.busta(x).ok().and_then(|(crudo, _)| msg::riepilogo(&crudo, None, 0, None).filo.message_id) else { return Ok(()) };
    a.c.db.ritira_traccia(u, &x.account_id, &id)
}
async fn annulla_uscita(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    let x = mio(&a, &io.u.id, &id)?;
    if ["sent", "saving"].contains(&x.state.as_str()) { return Err(Errore::Codice(410, tr!("Il messaggio è già partito: manca solo la copia in Inviati"))) }
    if x.state == "sending" || !a.c.db.stato_uscita(&id, &x.state, "sending", None, None)? { return Err(Errore::Codice(410, tr!("Il messaggio sta già partendo"))) }
    let esito = async { let (crudo, _) = a.c.busta(&x)?; in_bozze(&a, &io.u.id, &x.account_id, &crudo).await }.await;
    match esito {
        Ok(v) => { mai_partito(&a, &io.u.id, &x)?; a.c.db.ritira_uscita(&id)?; a.c.evento(&io.u.id, json!({"type": "outbox"})); via_avviso(&a, &io.u.id, &id); Ok(Json(v)) }
        // It neither leaves nor gets lost: it waits for a decision.
        Err(e) => { a.c.db.stato_uscita(&id, "sending", "failed", None, Some(&tr!("Invio annullato, ma non è stato possibile salvarlo in Bozze")))?; Err(e) }
    }
}
async fn uscita_ora(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    let x = mio(&a, &io.u.id, &id)?;
    // A message already sent never leaves again: only the copy in Sent is retried.
    let poi = if x.state == "sent" { "sent" } else { "waiting" };
    if ["sending", "saving"].contains(&x.state.as_str()) || !a.c.db.stato_uscita(&id, &x.state, poi, Some(adesso()), None)? { return Err(Errore::Codice(410, tr!("Il messaggio sta già partendo"))) }
    a.c.sveglia();
    Ok(Json(json!({"ok": true})))
}
async fn scarta_uscita(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    let x = mio(&a, &io.u.id, &id)?;
    let intanto = if x.state == "sent" { "saving" } else { "sending" };
    if ["sending", "saving"].contains(&x.state.as_str()) || !a.c.db.stato_uscita(&id, &x.state, intanto, None, None)? { return Err(Errore::Codice(410, tr!("Il messaggio sta già partendo"))) }
    if x.state != "sent" { mai_partito(&a, &io.u.id, &x)?; a.c.db.ritira_uscita(&id)? } else { a.c.db.togli_uscita(&id)? }
    a.c.evento(&io.u.id, json!({"type": "outbox"}));
    via_avviso(&a, &io.u.id, &id);
    Ok(Json(json!({"ok": true})))
}

// ---- calendari -----------------------------------------------------------------------------------------------------

async fn calendari(State(a): State<App>, io: Io) -> Risposta { elenco_calendari(&a, &io.u.id) }
fn elenco_calendari(a: &App, u: &str) -> Risposta {
    let l = a.c.db.calendari(u)?;
    Ok(Json(a.c.db.fonti(u)?.iter().map(|f| {
        // The iCal address is a secret: we only tell which server it comes from.
        let host = url::Url::parse(&f.url).ok().and_then(|u| u.host_str().map(String::from));
        json!({"id": f.id, "kind": f.tipo, "name": f.nome, "host": host, "user": f.utente, "calendars": l.iter().filter(|c| c.0.fonte == f.id).map(|(c, _)| json!({"id": c.id, "name": c.nome, "color": c.colore, "visible": c.visibile, "writable": c.scrive})).collect::<Vec<_>>()})
    }).collect()))
}
#[derive(Deserialize)]
struct NuovaFonte { kind: String, #[serde(default)] name: String, url: String, #[serde(default)] user: String, #[serde(default)] password: String }
async fn collega_calendario(State(a): State<App>, io: Io, Corpo(d): Corpo<NuovaFonte>) -> Risposta {
    a.limiti.prova(&[(&format!("calendario:{}", io.u.id), 40)]).map_err(|_| Errore::Codice(429, tr!("Troppi tentativi. Riprova fra qualche minuto.")))?;
    a.c.calendari.collega(&io.u.id, &d.kind, &d.name, &d.url, &d.user, &d.password).await?;
    elenco_calendari(&a, &io.u.id)
}
async fn scollega_calendario(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    let f = a.c.db.fonte(&io.u.id, &id)?;
    a.c.db.elimina_fonte(&io.u.id, &id)?;
    // As with mailboxes: the permission doesn't survive, unless something else still needs it.
    if f.tipo == Chi::Google.sigla() && let Ok(c) = a.c.db.cliente(Chi::Google).map(|c| c.per(Scopo::Calendario)) {
        oauth::dimentica(&c, &f.utente);
        if !a.c.db.stesso_accesso(&id, c.chi, &f.utente)? && let Err(e) = oauth::revoca(&c, &f.password).await { tracing::warn!(errore = %e, "accesso ai calendari di Google non revocato") }
    }
    elenco_calendari(&a, &io.u.id)
}
async fn rileggi_calendario(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta { a.c.calendari.aggiorna(&io.u.id, &id).await?; elenco_calendari(&a, &io.u.id) }
#[derive(Deserialize)]
struct Aspetto { name: String, color: String, visible: bool }
async fn cambia_calendario(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(d): Corpo<Aspetto>) -> Risposta {
    let n = d.name.trim();
    if n.is_empty() || n.chars().count() > 100 || n.chars().any(char::is_control) { return Err(Errore::Dati(tr!("Dai un nome al calendario"))) }
    if d.color.len() != 7 || !d.color.starts_with('#') || !d.color[1..].bytes().all(|b| b.is_ascii_hexdigit()) { return Err(Errore::Dati(tr!("Colore non valido"))) }
    if !a.c.db.cambia_calendario(&io.u.id, &id, n, &d.color, d.visible)? { return Err(Errore::Assente(tr!("Calendario non trovato"))) }
    elenco_calendari(&a, &io.u.id)
}
#[derive(Deserialize)]
struct Periodo { from: String, to: String, tz: String, /** Nothing on screen yet: what is already known, right away, with `stale`. */ fast: Option<String> }
async fn eventi(State(a): State<App>, io: Io, Domanda(q): Domanda<Periodo>) -> Risposta {
    let t = |s: &str| da_iso(s).map(|t| t / 1000).ok_or_else(|| Errore::Dati(tr!("Periodo non valido")));
    let (da, al) = (t(&q.from)?, t(&q.to)?);
    if q.fast.as_deref() == Some("1") && let Some(v) = a.c.calendari.eventi_pronti(&io.u.id, da, al, &q.tz)? { return Ok(Json(v)) }
    Ok(Json(a.c.calendari.eventi_tenuti(&io.u.id, da, al, &q.tz).await?))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreaEvento { calendar_id: String, event: crate::calendar::Nuovo }
async fn crea_evento(State(a): State<App>, io: Io, Corpo(d): Corpo<CreaEvento>) -> Risposta { Ok(Json(json!({"uid": a.c.calendari.crea(&io.u.id, &d.calendar_id, &d.event).await?}))) }
#[derive(Deserialize)]
struct CambiaEvento { target: crate::caldav::Quale, event: crate::calendar::Nuovo }
async fn cambia_evento(State(a): State<App>, io: Io, Corpo(d): Corpo<CambiaEvento>) -> Risposta { a.c.calendari.modifica(&io.u.id, &d.target, &d.event).await?; Ok(Json(json!({"ok": true}))) }
#[derive(Deserialize)]
struct EliminaEvento { target: crate::caldav::Quale, #[serde(default)] single: bool, tz: String }
async fn elimina_evento(State(a): State<App>, io: Io, Corpo(d): Corpo<EliminaEvento>) -> Risposta { a.c.calendari.elimina(&io.u.id, &d.target, d.single, &d.tz).await?; Ok(Json(json!({"ok": true}))) }

// ---- WebSocket ------------------------------------------------------------------------------------------------------

/// The browser always sends Origin: another site can't open this channel with the user's cookies.
fn origine_nostra(a: &App, h: &HeaderMap) -> bool {
    let Some(o) = h.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else { return false };
    o == a.c.cfg.base.origin().ascii_serialization() || a.c.cfg.sviluppo && url::Url::parse(o).is_ok_and(|u| matches!(u.host_str(), Some("localhost" | "127.0.0.1")))
}
async fn ws(State(a): State<App>, Ip(ip): Ip, h: HeaderMap, su: WebSocketUpgrade) -> Esito<Response> {
    let chi = if origine_nostra(&a, &h) { auth::da_cookie(&a, &h, &ip)? } else { None };
    Ok(su.max_message_size(16 * 1024).on_upgrade(move |s| canale(a, s, chi)))
}
async fn canale(a: App, mut s: WebSocket, chi: Option<(String, crate::db::Utente)>) {
    let chiudi = || Message::Close(Some(CloseFrame { code: 4401, reason: "unauthorized".into() }));
    let Some((sessione, u)) = chi else { let _ = s.send(chiudi()).await; return };
    let (n, mut ricevi) = a.c.entra(&u.id, &sessione);
    let mut battito = tokio::time::interval(Duration::from_secs(30));
    let _ = s.send(Message::Text(json!({"type": "hello"}).to_string().into())).await;
    loop {
        let m = tokio::select! {
            x = ricevi.recv() => match x { Some(Spinta::Evento(v)) => Message::Text(v.to_string().into()), Some(Spinta::Chiudi) | None => { let _ = s.send(chiudi()).await; break } },
            _ = battito.tick() => Message::Ping(Default::default()),
            x = s.recv() => match x {
                Some(Ok(Message::Text(t))) => { if let Ok(v) = serde_json::from_str::<HashMap<String, Value>>(&t) && v.get("type").is_some_and(|t| t == "presence") && let Some(p) = v.get("active").and_then(Value::as_bool) { a.c.presenza(&u.id, n, p) } continue }
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => continue,
            },
        };
        if !matches!(tokio::time::timeout(Duration::from_secs(20), s.send(m)).await, Ok(Ok(()))) { break }
    }
    a.c.esce(&u.id, n);
}

// ---- alerts for the apps -------------------------------------------------------------------------------------------

/// Open channel for the PC and Android apps, where browser notifications don't exist. It only goes through our
/// own server: no Google or Microsoft service knows that mail arrived.
struct Collegata { c: Arc<Centro>, utente: String, n: u64 }
impl Drop for Collegata { fn drop(&mut self) { self.c.esce(&self.utente, self.n) } }
#[derive(Deserialize)]
struct DaDove { da: Option<i64>, battito: Option<u64> }
async fn avvisi(State(a): State<App>, io: Io, h: HeaderMap, Domanda(d): Domanda<DaDove>) -> Esito<Response> {
    // Another site must not be able to open channels with the user's cookies.
    if h.get("x-posta").is_none_or(|v| v != "1") { return Err(Errore::Codice(403, tr!("Richiesta rifiutata: manca l'intestazione di sicurezza"))) }
    let (n, ricevi) = a.c.entra_dispositivo(&io.u.id, &io.sessione, d.da)?;
    let qui = Collegata { c: a.c.clone(), utente: io.u.id, n };
    let primo = futures::stream::once(async { Ok::<_, std::convert::Infallible>(Event::default().event("pronto").data(adesso().to_string())) });
    let poi = futures::stream::unfold((ricevi, qui), |(mut ricevi, qui)| async move {
        // Session closed: the channel ends and on the next attempt the app gets a 401.
        match ricevi.recv().await { Some(Spinta::Evento(v)) => Some((Ok(Event::default().event("avviso").data(v.to_string())), (ricevi, qui))), _ => None }
    });
    Ok(Sse::new(futures::StreamExt::chain(primo, poi)).keep_alive(KeepAlive::new().interval(Duration::from_secs(d.battito.unwrap_or(55).clamp(55, 300)))).into_response())
}
