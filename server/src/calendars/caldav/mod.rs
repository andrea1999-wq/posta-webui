//! Online calendars: CalDAV (read and write) and read-only iCal addresses. Events are never saved
//! to disk: they are requested when needed. The rules of network.rs apply: HTTPS only and public addresses only.
//! Google speaks CalDAV too, but you sign in with the token from oauth.rs and its API gives the list of calendars.
use crate::{
    calendar::{self as ical, Event, New},
    db::{Calendar, CalendarSource, Database},
    error::{AppError, Outcome},
    network,
    oauth::{self, Client, Provider, Purpose},
};
use futures::StreamExt;
use regex::Regex;
use reqwest::{Method, StatusCode, header};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};
use url::Url;

mod connect;
mod edit;
mod events;
mod invitations;
#[cfg(test)]
mod tests;

use events::*;

const MAX: usize = 20 * 1024 * 1024;
const NEW: [(&str, &str); 1] = [("if-none-match", "*")];
const FRESH: Duration = Duration::from_secs(15 * 60);
const DAV: &str = "DAV:";
const CAL: &str = "urn:ietf:params:xml:ns:caldav";
const COLORS: [&str; 8] = ["#1a73e8", "#0b8043", "#d50000", "#f4511e", "#8e24aa", "#039be5", "#616161", "#c0841a"];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub calendar_id: String,
    pub href: String,
    pub etag: Option<String>,
    pub editable: bool,
    #[serde(flatten)]
    pub event: Event,
}
/// What to change or remove, as the browser received it.
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventRef {
    pub calendar_id: String,
    pub href: String,
    pub etag: Option<String>,
    pub recurrence_id: Option<String>,
    #[serde(default)]
    pub occurrence: String,
}

pub struct Calendars {
    db: Arc<Database>,
    http: reqwest::Client,
    internal: bool,
    subscribers: Mutex<HashMap<String, (Instant, Arc<String>)>>,
    prepared: Mutex<HashMap<String, Ready>>,
    /** Whose events were just changed from here. */
    moved_users: Mutex<HashSet<String>>,
}
/// A period someone looked at, kept ready for the next click. Only in memory.
struct Ready {
    user: String,
    from: i64,
    to: i64,
    tz: String,
    done: Instant,
    asked: Instant,
    data: Value,
}
const MAX_PERIODS: usize = 6;
/// Nobody asked for it in this time: it's no longer refreshed.
const LEFT: Duration = Duration::from_secs(3 * 86_400);
/// Refreshed only if older than this: the round comes every ten minutes.
const REFRESH_AFTER: Duration = Duration::from_secs(8 * 60);
struct ApiResult {
    state: StatusCode,
    url: Url,
    etag: Option<String>,
    text: String,
}
/// What we sign in with. Google's token lasts an hour and only goes to Google.
enum SignInRequest {
    Password(String, String),
    Token { c: Client, user: String, token: String },
}

/// Credentials only go to the service they were given for: same server or its neighbours (p42-caldav.icloud.com).
fn same_service(a: &Url, b: &Url) -> bool {
    let (Some(x), Some(y)) = (a.host_str(), b.host_str()) else { return false };
    if a.scheme() != b.scheme() || a.port_or_known_default() != b.port_or_known_default() {
        return false;
    }
    let parent = |h: &str| {
        h.split_once('.')
            .map(|p| p.1.to_string())
            .filter(|p| p.contains('.') && p.bytes().any(|c| c.is_ascii_alphabetic()))
    };
    x == y || parent(x).is_some_and(|p| y == p || y.ends_with(&format!(".{p}")))
}
fn no<T>(m: &str) -> Outcome<T> {
    Err(AppError::Data(m.into()))
}
fn child<'a>(n: roxmltree::Node<'a, 'a>, ns: &str, name: &str) -> Option<roxmltree::Node<'a, 'a>> {
    n.children().find(|c| c.has_tag_name((ns, name)))
}
/// (href, properties found) of each response.
fn responses<'a>(d: &'a roxmltree::Document<'a>) -> Vec<(String, Vec<roxmltree::Node<'a, 'a>>)> {
    d.root_element()
        .children()
        .filter(|n| n.has_tag_name((DAV, "response")))
        .filter_map(|r| {
            let href = child(r, DAV, "href")?.text()?.trim().to_string();
            let p = r
                .children()
                .filter(|n| n.has_tag_name((DAV, "propstat")))
                .filter(|p| {
                    child(*p, DAV, "status")
                        .and_then(|s| s.text())
                        .is_none_or(|s| s.split(' ').nth(1).is_some_and(|c| c.starts_with('2')))
                })
                .filter_map(|p| child(p, DAV, "prop"))
                .flat_map(|p| p.children().filter(|n| n.is_element()))
                .collect();
            Some((href, p))
        })
        .collect()
}
fn xml(s: &str) -> Outcome<roxmltree::Document<'_>> {
    roxmltree::Document::parse(s.trim_start_matches('\u{feff}').trim_start())
        .map_err(|_| AppError::Server(tr!("il calendario ha dato una risposta che non si capisce")))
}
/// Google said no: if it depends on the server or the moment we explain it, otherwise `None`. Its text is never repeated.
fn google_refusal(r: &ApiResult) -> Option<AppError> {
    let c = |l: &[&str]| l.iter().any(|x| r.text.contains(x));
    if c(&["accessNotConfigured", "SERVICE_DISABLED", "has not been used in project"]) {
        let api = if r.url.path().starts_with("/caldav/") { "CalDAV API" } else { "Google Calendar API" };
        return Some(AppError::Server(tr!(
            "Su Google è spenta {0}. Per i calendari servono Google Calendar API e CalDAV API: chi gestisce questo server le accende seguendo i passi in Impostazioni, Accessi. Poi aspetta qualche minuto e riprova ({1})",
            api,
            "accessNotConfigured"
        )));
    }
    // The same limit is written "rateLimitExceeded", "User Rate Limit Exceeded" or "Calendar usage limits exceeded".
    let low = r.text.to_lowercase().replace(' ', "");
    if r.state == 429 || ["limitexceeded", "limitsexceeded", "quotaexceeded"].iter().any(|x| low.contains(x)) {
        return Some(AppError::Code(
            429,
            tr!("Troppe richieste a {0} in poco tempo: per ora non risponde. Riprova fra qualche minuto", "Google"),
        ));
    }
    if r.state.is_server_error() {
        return Some(AppError::Network(tr!("{0} in questo momento non risponde", "Google")));
    }
    None
}
/// Why the service refused, in its own words: a short code to show, and a line for the log without addresses.
fn reason(text: &str) -> (Option<String>, String) {
    static CODE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?:"reason"\s*:\s*"|<(?:\w+:)?(?:code|reason)>\s*)([A-Za-z]{3,40})\b"#).expect("regex")
    });
    static TAGS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<style.*?</style>|<[^>]*>").expect("regex"));
    let line = TAGS
        .replace_all(text, " ")
        .split_whitespace()
        .map(|w| if w.contains('@') || w.contains("%40") { "…" } else { w })
        .collect::<Vec<_>>()
        .join(" ");
    (CODE.captures(text).map(|c| c[1].to_string()), line.chars().take(300).collect())
}
fn color(s: &str) -> Option<String> {
    s.trim()
        .get(..7)
        .filter(|c| c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_lowercase)
}
fn name(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(100).collect::<String>().trim().to_string()
}

impl Calendars {
    pub fn fresh(db: Arc<Database>, internal: bool) -> Self {
        let http = if internal {
            reqwest::Client::builder()
                .tls_backend_preconfigured(network::config_tls())
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(20))
                .no_proxy()
                .build()
                .expect("client HTTP")
        } else {
            network::client_http()
        };
        Calendars {
            db,
            http,
            internal,
            subscribers: Default::default(),
            prepared: Default::default(),
            moved_users: Default::default(),
        }
    }
    /// `webcal://` is HTTPS under another name. A numeric address would skip the DNS check.
    pub fn address(&self, s: &str) -> Outcome<Url> {
        let s = s.trim();
        let s = ["webcals://", "webcal://"].iter().find_map(|p| s.strip_prefix(p)).map_or_else(
            || if s.contains("://") { s.to_string() } else { format!("https://{s}") },
            |r| format!("https://{r}"),
        );
        let u = Url::parse(&s).map_err(|_| AppError::Data(tr!("Indirizzo del calendario non valido")))?;
        self.allowed(&u)?;
        if !u.username().is_empty() || u.password().is_some() {
            return no(&tr!("Nome e password vanno nei loro campi, non nell'indirizzo"));
        }
        Ok(u)
    }
    fn allowed(&self, u: &Url) -> Outcome<()> {
        if u.as_str().len() > 2000 {
            return no(&tr!("L'indirizzo è troppo lungo"));
        }
        if self.internal && ["http", "https"].contains(&u.scheme()) {
            return Ok(());
        }
        if u.scheme() != "https" {
            return no(&tr!("Il calendario deve avere un indirizzo https"));
        }
        if !matches!(u.host(), Some(url::Host::Domain(_))) {
            return no(&tr!("Serve il nome del server, non un numero"));
        }
        Ok(())
    }
    /// One request, following a few redirects by hand. With credentials we stay within the same service.
    async fn ask(
        &self,
        m: &str,
        u: &Url,
        who: Option<&SignInRequest>,
        headers: &[(&str, &str)],
        body: Option<String>,
    ) -> Outcome<ApiResult> {
        let mut u = u.clone();
        // Extra safeguard: a Google token must never end up on another server.
        if let Some(SignInRequest::Token { c, .. }) = who {
            let (a, b) = oauth::calendars(c);
            if ![a, b].iter().any(|x| x.origin() == u.origin()) {
                return Err(AppError::Internal("calendario di Google su un altro server".into()));
            }
        }
        let mute = |u: &Url| {
            AppError::Network(match u.host_str() {
                Some(h) => tr!("{0} non risponde", h),
                None => tr!("il calendario non risponde"),
            })
        };
        for _ in 0..5 {
            self.allowed(&u)?;
            let mut r = self
                .http
                .request(Method::from_bytes(m.as_bytes()).expect("metodo"), u.as_str())
                .header(header::USER_AGENT, "Posta");
            match who {
                Some(SignInRequest::Password(n, p)) => r = r.basic_auth(n, Some(p)),
                Some(SignInRequest::Token { token, .. }) => r = r.bearer_auth(token),
                None => {}
            }
            for (k, v) in headers {
                r = r.header(*k, *v)
            }
            if let Some(c) = &body {
                r = r.body(c.clone())
            }
            let mut r = r.send().await.map_err(|_| mute(&u))?;
            if [301, 302, 303, 307, 308].contains(&r.status().as_u16()) {
                let n = r
                    .headers()
                    .get(header::LOCATION)
                    .and_then(|l| l.to_str().ok())
                    .and_then(|l| u.join(l).ok())
                    .ok_or_else(|| mute(&u))?;
                if match who {
                    None => false,
                    Some(SignInRequest::Password(..)) => !same_service(&u, &n),
                    Some(SignInRequest::Token { .. }) => u.origin() != n.origin(),
                } {
                    return Err(AppError::Server(tr!(
                        "{0} rimanda a un altro servizio ({1}): usa direttamente quell'indirizzo",
                        u.host_str().unwrap_or(""),
                        n.host_str().unwrap_or("")
                    )));
                }
                u = n;
                continue;
            }
            let (state, etag) =
                (r.status(), r.headers().get(header::ETAG).and_then(|e| e.to_str().ok()).map(String::from));
            let mut data = vec![];
            while let Some(p) = r.chunk().await.map_err(|_| mute(&u))? {
                data.extend_from_slice(&p);
                if data.len() > MAX {
                    return Err(AppError::Server(tr!("il calendario è troppo grande")));
                }
            }
            if let Some(SignInRequest::Token { c, user, .. }) = who {
                if state == 401 {
                    oauth::forget(c, user);
                    return Err(AppError::Server(oauth::explain(c.who, c.usage, "invalid_grant", "")));
                }
            } else if state == 401 || state == 403 && who.is_some() && m == "PROPFIND" {
                return Err(AppError::Server(tr!(
                    "{0}: nome utente o password non accettati. Molti servizi vogliono una password per le app.",
                    u.host_str().unwrap_or("")
                )));
            }
            return Ok(ApiResult { state, url: u, etag, text: String::from_utf8_lossy(&data).into_owned() });
        }
        Err(AppError::Server(tr!("il calendario continua a rimandare altrove")))
    }
    async fn propfind(&self, u: &Url, who: &SignInRequest, deep: &str, prop: &str) -> Outcome<ApiResult> {
        let body = format!(
            r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:" xmlns:c="{CAL}" xmlns:a="http://apple.com/ns/ical/"><d:prop>{prop}</d:prop></d:propfind>"#
        );
        self.ask(
            "PROPFIND",
            u,
            Some(who),
            &[("depth", deep), ("content-type", "application/xml; charset=utf-8")],
            Some(body),
        )
        .await
    }
}
