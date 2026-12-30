//! HTTP and WebSocket routes.
use crate::{auth::{self, Io, Limiti}, hub::{Busta, Centro, Spinta, ora_futura}, crypto, config::Registrazione, error::{Errore, Esito}, imap::Imap, openings, language::{self, Lingua}, message as msg, oauth::{self, Chi, Scopo}, mailbox::{BOZZE, CESTINO, Filtro, INVIATI, SPAM, STELLE, Sorgente}, sanitize::uscita_a_parte, push, compose::{self, File}, types::*};
use axum::{Json, Router, body::Body, extract::{ConnectInfo, DefaultBodyLimit, FromRequest, FromRequestParts, Multipart, Path, Query, Request, State, WebSocketUpgrade, ws::{CloseFrame, Message, WebSocket}}, http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts}, middleware::{self, Next}, response::{IntoResponse, Response, Sse, sse::{Event, KeepAlive}}, routing::{delete, get, post, put}};
use regex::Regex;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{collections::HashMap, net::SocketAddr, sync::{Arc, LazyLock}, time::Duration};
use tower_http::{compression::CompressionLayer, services::{ServeDir, ServeFile}};

mod extractors;
mod preferences;
mod accounts;
mod messages;
mod actions;
mod writing;
mod calendars;
mod invitations;
mod signatures;
mod office;
mod replies;
mod away;
mod awaited;
mod settings;
mod writing_help;
mod live;

pub use extractors::*;
use preferences::*;
use accounts::*;
pub use messages::*;
pub use actions::*;
pub use writing::*;
pub use office::sign;
pub use writing_help::{MAX_WRITTEN, Task};
use live::*;

pub struct Stato { pub c: Arc<Centro>, pub limiti: Limiti, pub codice_avvio: Option<String>, pub registrazione: tokio::sync::Mutex<()>, oauth: oauth::Richieste, pub passkey: crate::passkey::Usate, pub carichi: crate::drives::Carichi, pub trasferimenti: crate::transfer::Trasferimenti, pub helps: writing_help::Requests }
pub type App = Arc<Stato>;
type Risposta = Esito<Json<Value>>;

const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; frame-src 'self'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'; object-src 'none'";

pub fn stato(c: Arc<Centro>) -> Esito<App> {
    // Open to the Internet, the first to arrive must not be able to become the owner.
    let codice_avvio = (c.cfg.registrazione == Registrazione::Primo && c.db.quanti_utenti()? == 0 && !c.cfg.sviluppo).then(|| crypto::b64u(&crypto::casuali::<9>()));
    if let Some(x) = &codice_avvio { tracing::warn!("codice di avvio per creare il primo utente: {x}") }
    if c.cfg.sviluppo { tracing::warn!("POSTA_SVILUPPO attivo: chiunque può entrare senza password. Mai su un server vero.") }
    let trasferimenti = crate::transfer::Trasferimenti::nuovi(&c.cfg.dati);
    Ok(Arc::new(Stato { c, trasferimenti, limiti: Limiti::default(), codice_avvio, registrazione: Default::default(), oauth: Default::default(), passkey: Default::default(), carichi: Default::default(), helps: Default::default() }))
}
pub fn rotte(a: App) -> Router {
    let grandi = DefaultBodyLimit::max(a.c.cfg.max_allegati + 12 * 1024 * 1024);
    let web = a.c.cfg.web.clone();
    let mut r = Router::new()
        .route("/healthz", get(|| async { Json(json!({"ok": true})) }))
        .merge(auth::rotte()).merge(crate::mcp::rotte()).merge(crate::passkey::rotte()).merge(openings::rotte()).merge(crate::users::rotte()).merge(crate::transfer::rotte()).merge(crate::updates::rotte())
        .route("/api/me", get(io)).route("/api/preferences", put(preferenze))
        .route("/api/push", get(chiave_push)).route("/api/push/subscriptions", post(iscrivi).delete(disiscrivi)).route("/api/push/test", post(prova_push))
        .route("/api/image-domains", get(domini).post(aggiungi_dominio)).route("/api/image-domains/{dominio}", delete(togli_dominio))
        .route("/api/pixel-allowed", get(pixel_permessi).post(permetti_pixel)).route("/api/pixel-allowed/{chi}", delete(vieta_pixel))
        .route("/api/categories", post(categoria))
        .route("/api/searches", get(ricerche).post(ricorda_ricerca)).route("/api/searches/remove", post(togli_ricerca))
        .route("/api/star-rules", get(regole).post(aggiungi_regola)).route("/api/star-rules/{id}", delete(togli_regola)).route("/api/starred/unread", get(stelle_da_leggere))
        .route("/api/topics", get(argomenti).post(argomento_nuovo)).route("/api/topics/settings", put(argomenti_accesi)).route("/api/topics/defaults", post(argomenti_di_serie))
        .route("/api/topics/said", post(argomento_detto)).route("/api/topics/{id}", put(argomento_cambiato).delete(argomento_via)).route("/api/topics/{id}/menu", put(argomento_nel_menu))
        .route("/api/accounts", get(caselle).post(crea_casella)).route("/api/accounts/test", post(prova_casella)).route("/api/accounts/discover", post(cerca_casella)).route("/api/accounts/{id}", put(cambia_casella).delete(elimina_casella)).route("/api/accounts/{id}/sound", put(account_sound))
        .route("/api/server/oauth", get(accessi_server)).route("/api/server/oauth/{chi}", put(accendi_accesso).delete(spegni_accesso))
        .route("/api/oauth/{chi}/start", post(accesso_oauth)).route("/api/oauth/{chi}/start/{id}", get(stato_oauth))
        .merge(crate::pages::rotte()).route("/api/openapi.json", get(descrizione))
        .route("/api/folders", get(cartelle)).route("/api/messages", get(elenco)).route("/api/messages/actions", post(azioni)).route("/api/folders/read", post(tutto_letto))
        .route("/api/message", get(messaggio)).route("/api/offline/message", get(da_tenere)).route("/api/message/check", post(controlla)).route("/api/message/unsubscribe", post(disdici)).route("/api/tracked", get(tracciati)).route("/api/tracked/forget", post(dimentica_tracciato)).route("/api/tracked/open", get(apri_tracciato)).route("/api/send-limit", get(limite_invio))
        .route("/api/drives", get(depositi)).route("/api/drives/check", get(controlla_depositi)).route("/api/drives/{id}", delete(scollega_deposito)).route("/api/uploads", post(comincia_carico))
        .route("/api/uploads/{id}", put(manda_pezzo).layer(DefaultBodyLimit::max(crate::drives::PEZZO + 1024)).delete(annulla_carico)).route("/api/subscriptions", get(liste)).route("/api/subscriptions/trash", post(cestina_lista)).route("/api/attachment", get(allegato)).route("/api/attachment/message", get(allegato_messaggio))
        // The apps up to 0.39 ask for it here.
        .route("/api/eml", get(allegato_messaggio)).route("/api/attachment/invoice", get(allegato_fattura)).route("/api/attachments/zip", get(allegati_insieme)).route("/api/avatar", get(foto)).route("/api/recipients", get(destinatari))
        .route("/api/spam", get(spam_quanti).delete(spam_dimentica)).route("/api/spam/learn", post(spam_dalla_posta)).route("/api/not-spam", post(non_spam))
        .route("/api/send", post(invia).layer(grandi)).route("/api/drafts", post(bozza).layer(grandi))
        .route("/api/autosaves", get(a_meta)).route("/api/autosaves/{id}", get(uno_a_meta).put(salva_a_meta).layer(DefaultBodyLimit::max(MAX_A_META)).delete(togli_a_meta))
        .route("/api/outbox", get(uscita)).route("/api/outbox/{id}", delete(scarta_uscita)).route("/api/outbox/{id}/cancel", post(annulla_uscita)).route("/api/outbox/{id}/send-now", post(uscita_ora))
        .merge(calendars::routes()).merge(signatures::routes()).merge(office::routes()).merge(replies::routes()).merge(away::routes()).merge(awaited::routes()).merge(settings::routes()).merge(crate::clicks::routes()).merge(writing_help::routes())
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
