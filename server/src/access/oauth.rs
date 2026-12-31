//! Signing in to mailboxes on their provider's site, Google or Microsoft: OAuth 2.0 with PKCE, no password. With Google
//! to calendars too, with a separate permission. Mail stays IMAP and SMTP, calendars CalDAV. The server only keeps the refresh token, encrypted like passwords; the
//! access token lives an hour in memory. Each goes only to whoever issued it: these mailboxes' servers can't be changed.
//! The server's manager registers the app once (from the settings or as the README says); Posta users only see the button. Microsoft's
//! is "public" and has no secrets; Google wants one, which stays in the server's configuration.
use crate::{
    crypto::{b64u, from_b64u, random, sha256},
    error::{AppError, Outcome},
    types::*,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};
use url::Url;

const MS_IMAP: &str = "https://outlook.office.com/IMAP.AccessAsUser.All";
const MS_SMTP: &str = "https://outlook.office.com/SMTP.Send";
/// Google has no narrower permission that works for IMAP and SMTP.
const GOOGLE: &str = "https://mail.google.com/";
/// The only one that works for CalDAV.
const GOOGLE_CALENDARS: &str = "https://www.googleapis.com/auth/calendar";
/// Only the files Posta itself creates.
const GOOGLE_FILE: &str = "https://www.googleapis.com/auth/drive.file";
/// Microsoft has nothing narrower that also creates links.
const MS_FILE: &str = "https://graph.microsoft.com/Files.ReadWrite";
const LIFETIME: Duration = Duration::from_secs(15 * 60);
/// The organisation Microsoft puts personal accounts under.
const PERSONAL: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Google,
    Microsoft,
}
impl Provider {
    pub fn from(s: &str) -> Option<Provider> {
        match s {
            "google" => Some(Provider::Google),
            "microsoft" => Some(Provider::Microsoft),
            _ => None,
        }
    }
    /// How it's written in addresses and in the database.
    pub fn short_code(self) -> &'static str {
        match self {
            Provider::Google => "google",
            Provider::Microsoft => "microsoft",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Provider::Google => "Google",
            Provider::Microsoft => "Microsoft",
        }
    }
    /// Where the files go.
    pub fn disk(self) -> &'static str {
        match self {
            Provider::Google => "Google Drive",
            Provider::Microsoft => "OneDrive",
        }
    }
    /// Do the registered app's data have the right shape? Whether they really work only the first sign-in tells.
    pub fn validate(self, id: &str, secret: &str) -> bool {
        match self {
            Provider::Google => {
                id.ends_with(".apps.googleusercontent.com")
                    && !secret.is_empty()
                    && [id, secret].iter().all(|s| s.len() <= 300 && s.bytes().all(|b| b.is_ascii_graphic()))
            }
            Provider::Microsoft => {
                secret.is_empty()
                    && id.split('-').map(str::len).eq([8, 4, 4, 4, 12])
                    && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
            }
        }
    }
}
/// Each permission is requested on its own: connecting mail doesn't also grant calendars.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Purpose {
    Mail,
    Calendar,
    /** Drive or OneDrive, for files too big for a message. */
    File,
}

/// Saves the new refresh token in place of the old one: Microsoft changes it at every use.
pub type Save = Arc<dyn Fn(&str, &str) + Send + Sync>;
/// The app registered by the server's manager.
#[derive(Clone)]
pub struct Client {
    pub who: Provider,
    pub usage: Purpose,
    pub id: String,
    /** Empty with Microsoft. */
    pub secret: String,
    /** Development only: a fake service. */
    pub fake: Option<Url>,
    pub save: Option<Save>,
}
impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Cliente(…)")
    }
}
impl Client {
    pub fn new(who: Provider, id: String, secret: String) -> Self {
        Client { who, usage: Purpose::Mail, id, secret, fake: None, save: None }
    }
    pub fn for_purpose(self, usage: Purpose) -> Self {
        Client { usage, ..self }
    }
    fn scopes(&self) -> String {
        match (self.who, self.usage) {
            (Provider::Google, Purpose::Mail) => format!("openid email {GOOGLE}"),
            (Provider::Google, Purpose::Calendar) => format!("openid email {GOOGLE_CALENDARS}"),
            (Provider::Google, Purpose::File) => format!("openid email {GOOGLE_FILE}"),
            (Provider::Microsoft, Purpose::File) => format!("openid email profile offline_access {MS_FILE}"),
            (Provider::Microsoft, _) => format!("openid email profile offline_access {MS_IMAP} {MS_SMTP}"),
        }
    }
    /// Were all the needed permissions granted? Google and Microsoft let people untick some.
    fn grants_enough(&self, data: &str) -> bool {
        let data = data.to_lowercase();
        let has = |a: &str| {
            data.split(' ').any(|s| match self.who {
                Provider::Google => s == a,
                Provider::Microsoft => s.rsplit('/').next() == a.to_lowercase().rsplit('/').next(),
            })
        };
        match (self.who, self.usage) {
            (Provider::Google, Purpose::Mail) => has(GOOGLE),
            (Provider::Google, Purpose::Calendar) => has(GOOGLE_CALENDARS),
            (Provider::Google, Purpose::File) => has(GOOGLE_FILE),
            (Provider::Microsoft, Purpose::File) => has(MS_FILE),
            (Provider::Microsoft, _) => has(MS_IMAP) && has(MS_SMTP),
        }
    }
}

/// (incoming, outgoing). Microsoft personal accounts send from another server.
pub fn server(who: Provider, user: &str, personal: bool, fake: Option<&Url>) -> (Server, Server) {
    let s = |host: &str, port, tls| Server {
        host: host.into(),
        port,
        tls,
        user: user.into(),
        password: String::new(),
        oauth: None,
    };
    let Some(f) = fake else {
        return match who {
            Provider::Google => (s("imap.gmail.com", 993, Tls::Tls), s("smtp.gmail.com", 465, Tls::Tls)),
            Provider::Microsoft => (
                s("outlook.office365.com", 993, Tls::Tls),
                s(if personal { "smtp-mail.outlook.com" } else { "smtp.office365.com" }, 587, Tls::Starttls),
            ),
        };
    };
    let p = |n: &str| f.query_pairs().find(|q| q.0 == n).and_then(|q| q.1.parse().ok()).unwrap_or(1);
    (s("127.0.0.1", p("imap"), Tls::None), s("127.0.0.1", p("smtp"), Tls::None))
}
fn its_own_servers(s: &Server, c: &Client) -> bool {
    [true, false]
        .into_iter()
        .flat_map(|p| {
            let (i, u) = server(c.who, "", p, c.fake.as_ref());
            [i, u]
        })
        .any(|g| g.host == s.host && g.port == s.port && g.tls == s.tls)
}

/// Google calendars: the API listing them and the CalDAV root, where the events are.
pub fn calendars(c: &Client) -> (Url, Url) {
    let u =
        |real: &str, fake: &str| c.fake.as_ref().map_or_else(|| Url::parse(real), |f| f.join(fake)).expect("indirizzo");
    (
        u("https://www.googleapis.com/calendar/v3/users/me/calendarList", "/calendar/v3/users/me/calendarList"),
        u("https://apidata.googleusercontent.com/caldav/v2/", "/caldav/v2/"),
    )
}

#[derive(Clone, Debug)]
pub enum Status {
    Wait,
    /** Mailbox connected, and possibly a warning. */
    Done(String, Option<String>),
    AppError(String),
}
struct Request {
    who: Provider,
    usage: Purpose,
    user: String,
    verify: String,
    color: String,
    name: String,
    born: Instant,
    state: Status,
    used: bool,
}
/// Sign-ins started and not yet finished. Each is valid only once, for a few minutes and for a single service.
#[derive(Default)]
pub struct Requests(Mutex<HashMap<String, Request>>);
pub struct Callback {
    pub usage: Purpose,
    pub user: String,
    pub verify: String,
    pub color: String,
    pub name: String,
}
impl Requests {
    pub fn begin(&self, who: Provider, usage: Purpose, user: &str, color: &str, name: &str) -> (String, String) {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|_, r| r.born.elapsed() < LIFETIME);
        while m.values().filter(|r| r.user == user).count() >= 10 {
            let Some(k) = m.iter().filter(|r| r.1.user == user).min_by_key(|r| r.1.born).map(|r| r.0.clone()) else {
                break;
            };
            m.remove(&k);
        }
        let (id, verify) = (b64u(&random::<32>()), b64u(&random::<48>()));
        m.insert(
            id.clone(),
            Request {
                who,
                usage,
                user: user.into(),
                verify: verify.clone(),
                color: color.into(),
                name: name.into(),
                born: Instant::now(),
                state: Status::Wait,
                used: false,
            },
        );
        (id, verify)
    }
    /// Whose a still valid sign-in is and what it's for, without consuming it.
    pub fn peek(&self, who: Provider, id: &str) -> Option<(String, Purpose)> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .filter(|r| r.who == who && !r.used && r.born.elapsed() < LIFETIME)
            .map(|r| (r.user.clone(), r.usage))
    }
    /// The return from the site: the second time it's no longer valid.
    pub fn consume(&self, who: Provider, id: &str) -> Option<Callback> {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let r = m.get_mut(id).filter(|r| r.who == who && !r.used && r.born.elapsed() < LIFETIME)?;
        r.used = true;
        Some(Callback {
            usage: r.usage,
            user: r.user.clone(),
            verify: std::mem::take(&mut r.verify),
            color: r.color.clone(),
            name: r.name.clone(),
        })
    }
    pub fn set_status(&self, id: &str, s: Status) {
        if let Some(r) = self.0.lock().unwrap_or_else(|e| e.into_inner()).get_mut(id) {
            r.state = s
        }
    }
    pub fn state(&self, who: Provider, id: &str, user: &str) -> Option<Status> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .filter(|r| r.who == who && r.user == user && r.born.elapsed() < LIFETIME)
            .map(|r| r.state.clone())
    }
}

enum ServiceUrl {
    SignIn,
    Tokens,
    Revocation,
}
fn address(c: &Client, target: ServiceUrl) -> Url {
    if let Some(f) = &c.fake {
        return f
            .join(match target {
                ServiceUrl::SignIn => "authorize",
                ServiceUrl::Tokens => "token",
                ServiceUrl::Revocation => "revoke",
            })
            .expect("indirizzo");
    }
    Url::parse(match (c.who, target) {
        (Provider::Google, ServiceUrl::SignIn) => "https://accounts.google.com/o/oauth2/v2/auth",
        (Provider::Google, ServiceUrl::Tokens) => "https://oauth2.googleapis.com/token",
        (Provider::Google, ServiceUrl::Revocation) => "https://oauth2.googleapis.com/revoke",
        (Provider::Microsoft, ServiceUrl::SignIn) => "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
        (Provider::Microsoft, _) => "https://login.microsoftonline.com/common/oauth2/v2.0/token",
    })
    .expect("indirizzo")
}
pub fn sign_in_address(c: &Client, return_url: &str, state: &str, verify: &str, email: &str) -> String {
    let mut u = address(c, ServiceUrl::SignIn);
    u.query_pairs_mut().clear().extend_pairs([
        ("client_id", c.id.as_str()),
        ("redirect_uri", return_url),
        ("response_type", "code"),
        ("scope", &c.scopes()),
        ("state", state),
        ("code_challenge", &b64u(&sha256(verify.as_bytes()))),
        ("code_challenge_method", "S256"),
    ]);
    u.query_pairs_mut().extend_pairs(match c.who {
        // Without "consent" Google only gives the refresh token the first time.
        Provider::Google => [("access_type", "offline"), ("prompt", "consent select_account")],
        Provider::Microsoft => [("response_mode", "query"), ("prompt", "select_account")],
    });
    if !email.is_empty() {
        u.query_pairs_mut().append_pair("login_hint", email);
    }
    u.into()
}
/// "AADSTS65001" and the like: it's the code to look up when something goes wrong with Microsoft.
fn code(description: &str) -> Option<String> {
    let c: String =
        description[description.find("AADSTS")?..].chars().take_while(char::is_ascii_alphanumeric).take(16).collect();
    Some(c)
}
/// Explains a refusal without ever repeating its text as is.
pub fn explain(who: Provider, usage: Purpose, error: &str, description: &str) -> String {
    let c = if who == Provider::Microsoft { code(description).unwrap_or_default() } else { String::new() };
    let n = who.name();
    match (who, error, c.as_str()) {
        (_, _, "AADSTS65001" | "AADSTS90094" | "AADSTS90095" | "AADSTS900941") => {
            tr!("Serve l'approvazione dell'amministratore dell'organizzazione ({0})", c)
        }
        // The app is badly registered: Posta users can't do anything about it, the server's manager finds the code in the README.
        (Provider::Microsoft, _, "AADSTS7000218" | "AADSTS50011" | "AADSTS700016")
        | (_, "invalid_client" | "unauthorized_client" | "deleted_client" | "redirect_uri_mismatch", _) => {
            tr!(
                "Su questo server l'accesso con {0} non è impostato bene: avvisa chi lo gestisce ({1})",
                n,
                if c.is_empty() { error } else { &c }
            )
        }
        (Provider::Google, "admin_policy_enforced", _) => {
            tr!("L'amministratore dell'organizzazione non permette a Posta di entrare")
        }
        (_, "access_denied", "") => tr!("Hai annullato l'accesso con {0}", n),
        (_, "invalid_grant" | "interaction_required" | "consent_required", _) if usage == Purpose::Calendar => {
            tr!("{0} ha chiuso l'accesso ai calendari: ricollegali da Calendari con \"Continua con {0}\"", n)
        }
        (_, "invalid_grant" | "interaction_required" | "consent_required", _) if usage == Purpose::File => {
            tr!("{0} ha chiuso l'accesso: scollegalo e ricollegalo da Impostazioni, Scrittura", who.disk())
        }
        (_, "invalid_grant" | "interaction_required" | "consent_required", _) => tr!(
            "{0} ha chiuso l'accesso a questa casella: ricollegala da Caselle con \"Continua con {0}\"{1}",
            n,
            if c.is_empty() { String::new() } else { format!(" ({c})") }
        ),
        (_, e, _) => tr!(
            "{0} ha rifiutato la richiesta ({1})",
            n,
            if c.is_empty() {
                e.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(40).collect()
            } else {
                c
            }
        ),
    }
}
/// The mail server didn't accept the token.
pub fn imap_refusal(who: Provider) -> String {
    match who {
        Provider::Google => tr!("Google ha rifiutato l'accesso IMAP: ricollega la casella con \"Continua con Google\""),
        Provider::Microsoft => tr!(
            "Microsoft ha rifiutato l'accesso IMAP: ricollega la casella con \"Continua con Microsoft\" oppure chiedi all'amministratore se IMAP è acceso"
        ),
    }
}
async fn send_out(c: &Client, target: ServiceUrl, fields: &[(&str, &str)]) -> Outcome<(reqwest::StatusCode, Value)> {
    static HTTP: LazyLock<reqwest::Client> = LazyLock::new(crate::network::client_http);
    let http = if c.fake.is_some() {
        reqwest::Client::builder()
            .tls_backend_preconfigured(crate::network::config_tls())
            .no_proxy()
            .build()
            .expect("client HTTP")
    } else {
        HTTP.clone()
    };
    let mute = || AppError::Network(tr!("{0} in questo momento non risponde", c.who.name()));
    let body = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(fields).finish();
    let r = http
        .post(address(c, target))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|_| mute())?;
    let (state, text) = (r.status(), r.text().await.map_err(|_| mute())?);
    if state.is_server_error() || state.as_u16() == 429 {
        return Err(mute());
    }
    Ok((state, serde_json::from_str(&text).unwrap_or_default()))
}
async fn ask(c: &Client, fields: &[(&str, &str)]) -> Outcome<Value> {
    let scopes = c.scopes();
    let extra = match c.who {
        Provider::Google => ("client_secret", c.secret.as_str()),
        Provider::Microsoft => ("scope", scopes.as_str()),
    };
    let (state, v) =
        send_out(c, ServiceUrl::Tokens, &[fields, &[("client_id", c.id.as_str()), extra]].concat()).await?;
    if state.is_success() {
        return Ok(v);
    }
    Err(AppError::Server(explain(
        c.who,
        c.usage,
        v["error"].as_str().unwrap_or_default(),
        v["error_description"].as_str().unwrap_or_default(),
    )))
}
pub struct SignIn {
    /** Name used to sign in. */
    pub user: String,
    pub email: String,
    /** Outlook.com and the like. */
    pub personal: bool,
    pub renewal: String,
}
/// Exchanges the returned code for the tokens and reads whose mailbox it is.
pub async fn exchange_code(c: &Client, code: &str, verify: &str, return_url: &str) -> Outcome<SignIn> {
    let n = c.who.name();
    let v = ask(
        c,
        &[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", verify),
            ("redirect_uri", return_url),
        ],
    )
    .await?;
    if !c.grants_enough(v["scope"].as_str().unwrap_or_default()) {
        return Err(AppError::Data(match c.usage {
            Purpose::Mail => {
                tr!("Non hai dato a Posta il permesso di leggere e inviare la posta: riprova e lascia tutte le spunte")
            }
            Purpose::Calendar => tr!(
                "Non hai dato a Posta il permesso di vedere e cambiare i calendari: riprova e lascia tutte le spunte"
            ),
            Purpose::File => tr!("Non hai dato a Posta il permesso di caricare file: riprova e lascia tutte le spunte"),
        }));
    }
    // It comes straight from Google or Microsoft over TLS: the token's signature adds nothing.
    let id: Value = v["id_token"]
        .as_str()
        .and_then(|t| t.split('.').nth(1))
        .and_then(from_b64u)
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let field = |k: &str| {
        id[k].as_str().filter(|e| id["aud"] == c.id.as_str() && crate::compose::valid_address(e)).map(String::from)
    };
    let unknown = || AppError::Server(tr!("{0} non ha detto di chi è la casella", n));
    let (user, email) = match c.who {
        Provider::Google => {
            let e = field("email").filter(|_| id["email_verified"] == true).ok_or_else(unknown)?;
            (e.clone(), e)
        }
        // With Microsoft "email" can be written by the administrator of another organisation: we show it, but sign in with the other name.
        Provider::Microsoft => {
            let u = field("preferred_username").or_else(|| field("email")).ok_or_else(unknown)?;
            (u.clone(), field("email").unwrap_or(u))
        }
    };
    let renewal = v["refresh_token"].as_str().unwrap_or_default().to_string();
    if renewal.is_empty() {
        return Err(AppError::Server(tr!("{0} non ha dato un accesso duraturo: riprova", n)));
    }
    Ok(SignIn { user, email, personal: id["tid"] == PERSONAL, renewal })
}
/// Closes the access on Google's side too. Microsoft doesn't allow it: the token expires by itself if unused.
pub async fn revoke(c: &Client, renewal: &str) -> Outcome<()> {
    if c.who != Provider::Google {
        return Ok(());
    }
    let (state, v) = send_out(c, ServiceUrl::Revocation, &[("token", renewal)]).await?;
    // "invalid_token": it was already closed.
    if state.is_success() || v["error"] == "invalid_token" {
        Ok(())
    } else {
        Err(AppError::Server(explain(c.who, c.usage, v["error"].as_str().unwrap_or_default(), "")))
    }
}

static TOKENS: LazyLock<Mutex<HashMap<Vec<u8>, (String, Instant)>>> = LazyLock::new(Default::default);
/// One refresh at a time per mailbox: with Microsoft two at once would steal each other's token.
static TURNS: LazyLock<Mutex<HashMap<Vec<u8>, Arc<tokio::sync::Mutex<()>>>>> = LazyLock::new(Default::default);
/// The mailbox, not the refresh token: Microsoft's changes at every use.
fn key(c: &Client, user: &str) -> Vec<u8> {
    sha256(format!("{}\0{:?}\0{}\0{user}", c.who.short_code(), c.usage, c.id).as_bytes())
}
/// The access token of `user`, valid for an hour: obtained from the refresh token if there isn't a good one yet.
pub async fn token(c: &Client, user: &str, renewal: &str) -> Outcome<String> {
    let k = key(c, user);
    let read = || {
        TOKENS.lock().unwrap_or_else(|e| e.into_inner()).get(&k).filter(|g| g.1 > Instant::now()).map(|g| g.0.clone())
    };
    if let Some(g) = read() {
        return Ok(g);
    }
    let turn = TURNS.lock().unwrap_or_else(|e| e.into_inner()).entry(k.clone()).or_default().clone();
    let _turn = turn.lock().await;
    if let Some(g) = read() {
        return Ok(g);
    }
    let v = ask(c, &[("grant_type", "refresh_token"), ("refresh_token", renewal)]).await?;
    let g = v["access_token"]
        .as_str()
        .filter(|g| !g.is_empty() && g.bytes().all(|b| b.is_ascii_graphic()))
        .ok_or_else(|| AppError::Server(tr!("{0} non ha dato l'accesso", c.who.name())))?
        .to_string();
    if let (Some(n), Some(save)) = (v["refresh_token"].as_str().filter(|n| !n.is_empty() && *n != renewal), &c.save) {
        save(renewal, n)
    }
    let lifetime = Duration::from_secs(v["expires_in"].as_u64().unwrap_or(300).clamp(120, 86_400) - 90);
    let mut m = TOKENS.lock().unwrap_or_else(|e| e.into_inner());
    m.retain(|_, g| g.1 > Instant::now());
    m.insert(k, (g.clone(), Instant::now() + lifetime));
    Ok(g)
}
/// Puts the access token in place of the refresh token; mailboxes with a password stay as they are.
pub async fn ready(s: &Server) -> Outcome<Server> {
    let Some(c) = &s.oauth else { return Ok(s.clone()) };
    // Extra safeguard: a token must never end up on another server.
    if !its_own_servers(s, c) {
        return Err(AppError::Internal(format!("casella {} con un server diverso", c.who.name())));
    }
    let g = token(c, &s.user, &s.password).await?;
    Ok(Server { password: g, ..s.clone() })
}
/// The sign-in was refused or the mailbox was reconnected or removed: next time a new one is requested.
pub fn forget_token(s: &Server) {
    if let Some(c) = &s.oauth {
        forget(c, &s.user)
    }
}
pub fn forget(c: &Client, user: &str) {
    TOKENS.lock().unwrap_or_else(|e| e.into_inner()).remove(&key(c, user));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn client(who: Provider) -> Client {
        Client { who, usage: Purpose::Mail, id: "i".into(), secret: "sss".into(), fake: None, save: None }
    }
    #[test]
    fn asked_only_once() {
        let r = Requests::default();
        let (id, v) = r.begin(Provider::Google, Purpose::Calendar, "u", "#112233", "Anna");
        assert!(
            v.len() >= 43
                && r.state(Provider::Google, &id, "altro").is_none()
                && matches!(r.state(Provider::Google, &id, "u"), Some(Status::Wait))
        );
        // One service's return isn't valid for the other.
        assert!(
            r.consume(Provider::Microsoft, &id).is_none()
                && r.peek(Provider::Microsoft, &id).is_none()
                && r.state(Provider::Microsoft, &id, "u").is_none()
        );
        assert_eq!(r.peek(Provider::Google, &id), Some(("u".into(), Purpose::Calendar)));
        assert_eq!(r.consume(Provider::Google, &id).unwrap().verify, v);
        assert!(
            r.consume(Provider::Google, &id).is_none()
                && r.peek(Provider::Google, &id).is_none()
                && r.consume(Provider::Google, "inventato").is_none()
        );
        for _ in 0..15 {
            r.begin(Provider::Google, Purpose::Mail, "u", "", "");
        }
        assert!(r.0.lock().unwrap().len() == 10);
    }
    #[tokio::test]
    async fn each_token_only_to_its_service() {
        let gmail = [
            ("imap.altro.it", 993, Tls::Tls),
            ("imap.gmail.com", 143, Tls::Tls),
            ("imap.gmail.com", 993, Tls::None),
            ("outlook.office365.com", 993, Tls::Tls),
        ];
        let outlook = [
            ("imap.altro.it", 993, Tls::Tls),
            ("outlook.office365.com", 143, Tls::Tls),
            ("outlook.office365.com", 993, Tls::None),
            ("imap.gmail.com", 993, Tls::Tls),
        ];
        for (who, wrong) in [(Provider::Google, gmail), (Provider::Microsoft, outlook)] {
            let (mut i, _) = server(who, "a@x.it", true, None);
            (i.password, i.oauth) = ("rinnovo".into(), Some(client(who)));
            for (h, p, t) in wrong {
                assert!(
                    matches!(
                        ready(&Server { host: h.into(), port: p, tls: t, ..i.clone() }).await,
                        Err(AppError::Internal(_))
                    ),
                    "{h}"
                )
            }
            assert_eq!(ready(&Server { oauth: None, ..i }).await.unwrap().password, "rinnovo");
        }
        assert_eq!(
            [true, false].map(|p| server(Provider::Microsoft, "a@x.it", p, None).1.host),
            ["smtp-mail.outlook.com", "smtp.office365.com"]
        );
    }
    #[test]
    fn addresses_without_secrets() {
        for (who, start) in [
            (Provider::Google, "https://accounts.google.com/"),
            (Provider::Microsoft, "https://login.microsoftonline.com/common/"),
        ] {
            let u = sign_in_address(&client(who), "https://p.it/auth/x/ritorno", "st", "vv", "a@x.it");
            assert!(
                u.starts_with(start)
                    && u.contains("code_challenge_method=S256")
                    && !u.contains("secret")
                    && !u.contains("sss")
                    && !u.contains("=vv"),
                "{u}"
            );
        }
        assert!(format!("{:?}", client(Provider::Google)) == "Cliente(…)");
    }
    #[test]
    fn permissions_all_or_nothing() {
        let (g, m) = (client(Provider::Google), client(Provider::Microsoft));
        assert!(
            g.grants_enough("openid https://mail.google.com/ email")
                && !g.grants_enough("openid email https://www.googleapis.com/auth/gmail.readonly")
        );
        assert!(
            m.grants_enough("IMAP.AccessAsUser.All https://outlook.office.com/SMTP.Send")
                && !m.grants_enough(MS_IMAP)
                && !m.grants_enough("")
        );
        // Mail and calendars are two permissions: one can't do the other's work.
        let c = client(Provider::Google).for_purpose(Purpose::Calendar);
        assert!(
            !c.scopes().contains(GOOGLE)
                && !g.scopes().contains(GOOGLE_CALENDARS)
                && !c.grants_enough(&g.scopes())
                && !g.grants_enough(&c.scopes())
                && c.grants_enough(&c.scopes())
        );
        for who in [Provider::Google, Provider::Microsoft] {
            let (f, p) = (client(who).for_purpose(Purpose::File), client(who));
            assert!(
                f.grants_enough(&f.scopes())
                    && !f.grants_enough(&p.scopes())
                    && !p.grants_enough(&f.scopes())
                    && key(&f, "a@example.com") != key(&p, "a@example.com")
            );
        }
        assert!(
            !c.grants_enough("openid email https://www.googleapis.com/auth/calendar.readonly")
                && key(&c, "a@example.com") != key(&g, "a@example.com")
        );
    }
    #[test]
    fn errors_explained() {
        assert!(
            explain(
                Provider::Microsoft,
                Purpose::Mail,
                "invalid_request",
                "AADSTS7000218: The request body must contain"
            )
            .contains("avvisa chi lo gestisce (AADSTS7000218)")
        );
        assert!(
            explain(Provider::Google, Purpose::Mail, "invalid_client", "The OAuth client was not found.")
                .contains("avvisa chi lo gestisce (invalid_client)")
        );
        assert!(
            explain(Provider::Microsoft, Purpose::Mail, "access_denied", "AADSTS90094: admin")
                .contains("amministratore")
        );
        assert!(
            explain(Provider::Google, Purpose::Mail, "invalid_grant", "Token has been expired or revoked.")
                .contains("Continua con Google")
        );
        assert!(explain(Provider::Google, Purpose::Calendar, "invalid_grant", "").contains("ai calendari"));
        for who in [Provider::Google, Provider::Microsoft] {
            assert!(explain(who, Purpose::Mail, "<b>x</b>", "<script>").ends_with("ha rifiutato la richiesta (bxb)"))
        }
    }
}
