//! HTTP and WebSocket routes.
use crate::{
    attempts::Limits,
    auth::{self, Me},
    compose::{self, File},
    config::Registration,
    crypto,
    error::{AppError, Outcome},
    hub::{Envelope, Hub, PushMessage, future_time},
    imap::Imap,
    language::{self, Language},
    mailbox::{DRAFTS, Filter, ListSource, SENT, SPAM, STARS, TRASH},
    message as msg,
    oauth::{self, Provider, Purpose},
    openings, push,
    sanitize::outgoing_apart,
    types::*,
};
use axum::{
    Json, Router,
    body::Body,
    extract::{
        ConnectInfo, DefaultBodyLimit, FromRequest, FromRequestParts, Multipart, Path, Query, Request, State,
        WebSocketUpgrade,
        ws::{CloseFrame, Message, WebSocket},
    },
    http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts},
    middleware::{self, Next},
    response::{
        IntoResponse, Response, Sse,
        sse::{Event, KeepAlive},
    },
    routing::{delete, get, post, put},
};
use regex::Regex;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, LazyLock},
    time::Duration,
};
use tower_http::{
    compression::CompressionLayer,
    services::{ServeDir, ServeFile},
};

mod accounts;
mod actions;
mod awaited;
mod away;
mod calendars;
mod extractors;
mod invitations;
mod live;
mod messages;
mod office;
mod preferences;
mod replies;
mod settings;
mod signatures;
mod writing;
mod writing_help;

use accounts::*;
pub use actions::*;
pub use extractors::*;
use live::*;
pub use messages::*;
pub use office::sign;
use preferences::*;
pub use writing::*;
pub use writing_help::{MAX_WRITTEN, Task};

pub struct AppState {
    pub c: Arc<Hub>,
    pub limits: Limits,
    pub start_code: Option<String>,
    pub registration: tokio::sync::Mutex<()>,
    oauth: oauth::Requests,
    pub passkey: crate::passkey::Used,
    pub uploads: crate::drives::Uploads,
    pub transfers: crate::transfer::Transfers,
    pub helps: writing_help::Requests,
}
pub type App = Arc<AppState>;
type ApiResult = Outcome<Json<Value>>;

const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; frame-src 'self'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'; object-src 'none'";

pub fn state(c: Arc<Hub>) -> Outcome<App> {
    // Open to the Internet, the first to arrive must not be able to become the owner.
    let start_code = (c.cfg.registration == Registration::First && c.db.how_many_users()? == 0 && !c.cfg.development)
        .then(|| crypto::b64u(&crypto::random::<9>()));
    if let Some(x) = &start_code {
        tracing::warn!("codice di avvio per creare il primo utente: {x}")
    }
    if c.cfg.development {
        tracing::warn!("POSTA_DEVELOPMENT attivo: chiunque può entrare senza password. Mai su un server vero.")
    }
    let transfers = crate::transfer::Transfers::at_startup(&c.cfg.data);
    Ok(Arc::new(AppState {
        c,
        transfers,
        limits: Limits::default(),
        start_code,
        registration: Default::default(),
        oauth: Default::default(),
        passkey: Default::default(),
        uploads: Default::default(),
        helps: Default::default(),
    }))
}
pub fn routes(a: App) -> Router {
    let large = DefaultBodyLimit::max(a.c.cfg.max_attachments + 12 * 1024 * 1024);
    let web = a.c.cfg.web.clone();
    let mut r = Router::new()
        .route("/healthz", get(|| async { Json(json!({"ok": true})) }))
        .merge(auth::routes())
        .merge(crate::mcp::routes())
        .merge(crate::passkey::routes())
        .merge(openings::routes())
        .merge(crate::users::routes())
        .merge(crate::transfer::routes())
        .merge(crate::updates::routes())
        .route("/api/me", get(me))
        .route("/api/preferences", put(preferences))
        .route("/api/push", get(push_key))
        .route("/api/push/subscriptions", post(subscribe).delete(unsubscribe_from))
        .route("/api/push/test", post(try_push))
        .route("/api/image-domains", get(domains).post(add_domain))
        .route("/api/image-domains/{dominio}", delete(remove_domain))
        .route("/api/pixel-allowed", get(allowed_pixels).post(allow_pixels))
        .route("/api/pixel-allowed/{address}", delete(forbid_pixels))
        .route("/api/categories", post(category))
        .route("/api/searches", get(searches).post(remember_search))
        .route("/api/searches/remove", post(remove_search))
        .route("/api/star-rules", get(rules).post(add_rule))
        .route("/api/star-rules/{id}", delete(remove_rule))
        .route("/api/starred/unread", get(unread_stars))
        .route("/api/topics", get(topics).post(new_topic))
        .route("/api/topics/settings", put(enabled_topics))
        .route("/api/topics/defaults", post(default_topics))
        .route("/api/topics/said", post(told_topic))
        .route("/api/topics/{id}", put(changed_topic).delete(remove_topic))
        .route("/api/topics/{id}/menu", put(topic_in_menu))
        .route("/api/accounts", get(mailboxes).post(create_mailbox))
        .route("/api/accounts/test", post(try_mailbox))
        .route("/api/accounts/discover", post(search_mailbox))
        .route("/api/accounts/{id}", put(change_mailbox).delete(delete_mailbox))
        .route("/api/accounts/{id}/sound", put(account_sound))
        .route("/api/server/oauth", get(server_sign_ins))
        .route("/api/server/oauth/{provider}", put(enable_sign_in).delete(disable_sign_in))
        .route("/api/oauth/{provider}/start", post(oauth_sign_in))
        .route("/api/oauth/{provider}/start/{id}", get(oauth_state))
        .merge(crate::pages::routes())
        .route("/api/openapi.json", get(description))
        .route("/api/folders", get(folders))
        .route("/api/messages", get(listing))
        .route("/api/messages/actions", post(actions))
        .route("/api/folders/read", post(all_read))
        .route("/api/message", get(message))
        .route("/api/offline/message", get(to_keep))
        .route("/api/message/check", post(check))
        .route("/api/message/check/wrong", post(wrong_check))
        .route("/api/message/unsubscribe", post(unsubscribe))
        .route("/api/tracked", get(tracked))
        .route("/api/tracked/forget", post(forget_tracked))
        .route("/api/tracked/open", get(open_tracked))
        .route("/api/send-limit", get(send_limit))
        .route("/api/drives", get(storages))
        .route("/api/drives/check", get(check_storages))
        .route("/api/drives/{id}", delete(disconnect_storage))
        .route("/api/uploads", post(begin_upload))
        .route(
            "/api/uploads/{id}",
            put(send_piece).layer(DefaultBodyLimit::max(crate::drives::PIECE + 1024)).delete(cancel_upload),
        )
        .route("/api/subscriptions", get(mailing_lists))
        .route("/api/subscriptions/trash", post(trash_list))
        .route("/api/attachment", get(attachment))
        .route("/api/attachment/message", get(message_attachment))
        // The apps up to 0.39 ask for it here.
        .route("/api/eml", get(message_attachment))
        .route("/api/attachment/invoice", get(invoice_attachment))
        .route("/api/attachments/zip", get(attachments_together))
        .route("/api/avatar", get(photo))
        .route("/api/recipients", get(recipients))
        .route("/api/spam", get(spam_counts).delete(spam_forget))
        .route("/api/spam/learn", post(spam_from_mail))
        .route("/api/not-spam", post(not_spam))
        .route("/api/send", post(send).layer(large))
        .route("/api/drafts", post(draft).layer(large))
        .route("/api/autosaves", get(half_done))
        .route(
            "/api/autosaves/{id}",
            get(one_half_done).put(save_half_done).layer(DefaultBodyLimit::max(MAX_HALF_DONE)).delete(remove_half_done),
        )
        .route("/api/outbox", get(outgoing))
        .route("/api/outbox/{id}", delete(discard_outgoing))
        .route("/api/outbox/{id}/cancel", post(cancel_outgoing))
        .route("/api/outbox/{id}/send-now", post(outgoing_now))
        .merge(calendars::routes())
        .merge(signatures::routes())
        .merge(office::routes())
        .merge(replies::routes())
        .merge(away::routes())
        .merge(awaited::routes())
        .merge(settings::routes())
        .merge(crate::clicks::routes())
        .merge(writing_help::routes())
        .route("/api/ws", get(ws))
        .route("/api/notifications", get(notices));
    for who in [Provider::Google, Provider::Microsoft] {
        let come_back =
            move |State(a): State<App>, Ip(ip): Ip, h: HeaderMap, QueryParams(d): QueryParams<OauthCallback>| {
                return_url(a, who, ip, h, d, false)
            };
        let confirm =
            move |State(a): State<App>, Ip(ip): Ip, h: HeaderMap, axum::Form(d): axum::Form<OauthCallback>| {
                return_url(a, who, ip, h, d, true)
            };
        r = r.route(&format!("/auth/{}/ritorno", who.short_code()), get(come_back).post(confirm));
    }
    for p in ["/api/{*resto}", "/auth/{*resto}"] {
        r = r.route(p, axum::routing::any(|| async { AppError::Missing(tr!("Non trovato")) }))
    }
    // The app's pages are all index.html; a missing file requested by a program stays a 404.
    let r = if web.join("index.html").exists() {
        // The build leaves the compressed copies next to the files: nothing is compressed again at every request.
        let index = ServeFile::new(web.join("index.html")).precompressed_br().precompressed_gzip();
        r.fallback_service(
            ServeDir::new(&web)
                .append_index_html_on_directories(true)
                .precompressed_br()
                .precompressed_gzip()
                .fallback(tower_fallback(index)),
        )
    } else {
        r.fallback(|| async { AppError::Missing(tr!("Non trovato")) })
    };
    let https = a.c.cfg.base.scheme() == "https";
    r.layer(middleware::from_fn_with_state(a.clone(), ready))
        .layer(middleware::from_fn(journal))
        .layer(middleware::from_fn(move |r, n| headers(r, n, https)))
        .layer(middleware::from_fn(language::request))
        .layer(CompressionLayer::new())
        .with_state(a)
}
/// While an update is on trial it only answers health checks, and serves the pages.
/// One line per request in the log: what, how it went, how long. Never what comes after the first two pieces of the
/// address, nor the search: there are names in there. Pictures only when slow, there are dozens per page.
async fn journal(r: Request, forward: Next) -> Response {
    let (method, p, now) = (r.method().clone(), r.uri().path().to_string(), std::time::Instant::now());
    let x = forward.run(r).await;
    let ms = now.elapsed().as_millis() as u64;
    if (p.starts_with("/api/") || p.starts_with("/auth/")) && (p != "/api/avatar" || ms > 1000) {
        let target = p.split('/').take(3).collect::<Vec<_>>().join("/");
        if x.status().is_server_error() || ms > 3000 {
            tracing::warn!(%method, target, http = x.status().as_u16(), ms, "richiesta")
        } else {
            tracing::info!(%method, target, http = x.status().as_u16(), ms, "richiesta")
        }
    }
    x
}
async fn ready(State(a): State<App>, r: Request, forward: Next) -> Response {
    let p = r.uri().path();
    if a.c.on_trial() && (p.starts_with("/api/") || p.starts_with("/auth/") || p == "/mcp") {
        return AppError::Code(503, tr!("Posta si sta aggiornando: riprova fra qualche secondo")).into_response();
    }
    forward.run(r).await
}
fn tower_fallback(index: ServeFile) -> Router {
    Router::new().fallback(move |r: Request| {
        let mut index = index.clone();
        async move {
            let page = [Method::GET, Method::HEAD].contains(r.method())
                && r.headers()
                    .get(header::ACCEPT)
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|v| v.contains("text/html"));
            if !page {
                return AppError::Missing(tr!("Non trovato")).into_response();
            }
            match index.try_call(r).await {
                Ok(x) => x.map(Body::new).into_response(),
                Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
            }
        }
    })
}
async fn headers(r: Request, forward: Next, https: bool) -> Response {
    let p = r.uri().path().to_string();
    // The browser tells where a request starts from. For another name of the same domain the SameSite cookie would still
    // apply: this is where it stops. Returns from Google and Microsoft necessarily come from outside; there `state` tells who started.
    let elsewhere = r.headers().get("sec-fetch-site").is_some_and(|v| v == "cross-site" || v == "same-site");
    let confidential = (p.starts_with("/api/") || p.starts_with("/auth/"))
        && !(r.method() == Method::GET && ["/auth/google/ritorno", "/auth/microsoft/ritorno"].contains(&p.as_str()));
    let mut x = if elsewhere && confidential {
        AppError::Code(403, tr!("Richiesta rifiutata: arriva da un altro sito")).into_response()
    } else {
        forward.run(r).await
    };
    let html = x.headers().get(header::CONTENT_TYPE).is_some_and(|v| v.as_bytes().starts_with(b"text/html"));
    let ok = x.status().is_success();
    let h = x.headers_mut();
    for (k, v) in [
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        (
            "permissions-policy",
            "camera=(), microphone=(), geolocation=(), display-capture=(), midi=(), payment=(), usb=(), serial=(), bluetooth=(), hid=()",
        ),
        ("cross-origin-opener-policy", "same-origin"),
        ("cross-origin-resource-policy", "same-origin"),
    ] {
        h.insert(k, HeaderValue::from_static(v));
    }
    h.entry(header::CONTENT_SECURITY_POLICY).or_insert(HeaderValue::from_static(CSP));
    // Only the PDF reader sets its own, to be shown inside our page.
    h.entry(header::X_FRAME_OPTIONS).or_insert(HeaderValue::from_static("DENY"));
    // Other webmails show it inside their own pages.
    if p.starts_with(openings::WHERE) {
        h.insert("cross-origin-resource-policy", HeaderValue::from_static("cross-origin"));
    }
    if https {
        h.insert(header::STRICT_TRANSPORT_SECURITY, HeaderValue::from_static("max-age=31536000"));
    }
    let cache = if p.starts_with("/api") || p.starts_with("/auth") || p == "/mcp" {
        "private, no-store"
    } else if p.starts_with("/assets/") && ok && !html {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    h.entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static(cache));
    x
}
