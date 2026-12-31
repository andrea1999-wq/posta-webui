//! Sign-in: password, second factor, revocable sessions.
use crate::{
    api::{App, Ip, JsonBody},
    attempts::waiting_text,
    config::Registration,
    crypto,
    db::{MAX_LIFETIME, User},
    error::{AppError, Outcome},
    language,
};
use axum::{
    Json, Router,
    extract::{FromRequestParts, Path, State},
    http::{HeaderMap, Method, StatusCode, header, request::Parts},
    response::{IntoResponse, Redirect, Response},
    routing::{delete, get, post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Instant;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/auth/methods", get(methods))
        .route("/auth/password/login", post(sign_in))
        .route("/auth/password/register", post(register))
        .route("/auth/logout", post(sign_out))
        .route("/auth/dev-login", get(dev_login))
        .route("/api/password", put(change_password))
        .route("/api/2fa", get(state_2fa))
        .route("/api/2fa/setup", post(prepare_2fa))
        .route("/api/2fa/enable", post(enable_2fa))
        .route("/api/2fa/disable", post(disable_2fa))
        .route("/api/security-events", get(event_log))
        .route("/api/sessions", get(sessions))
        .route("/api/sessions/{id}", delete(close_session))
        .route("/api/sessions/revoke-others", post(close_others))
}

/// Anyone with an IPv6 connection has billions of addresses: count the network (/64).
pub fn network_of(ip: &str) -> String {
    match ip.parse() {
        Ok(std::net::IpAddr::V6(a)) if a.to_ipv4_mapped().is_none() => {
            a.segments()[..4].iter().map(|s| format!("{s:x}:")).collect()
        }
        _ => ip.into(),
    }
}

/// scrypt uses 64 MB each time: at most two computations at once, off the threads serving requests.
pub async fn slow<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Outcome<T> {
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let _p = SLOTS.acquire().await;
    language::spawn_blocking(f).await.map_err(|e| AppError::Internal(e.to_string()))
}
async fn right_password(password: String, hash: Option<String>) -> Outcome<bool> {
    // The same work is done even for a user that doesn't exist: timing reveals nothing.
    static FAKE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| crypto::hash_password("nessuno"));
    slow(move || {
        let ok = crypto::verify_password(&password, hash.as_deref().unwrap_or(&FAKE));
        ok && hash.is_some()
    })
    .await
}
fn user_name(s: &str) -> Option<String> {
    let s = s.trim().to_lowercase();
    ((2..=64).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"._@-".contains(&c))).then_some(s)
}
pub fn new_name(s: &str) -> Outcome<String> {
    user_name(s).ok_or_else(|| {
        AppError::Data(tr!("Il nome utente può avere da 2 a 64 lettere senza accenti, numeri e . _ @ -"))
    })
}
pub fn new_password(s: &str, name: &str) -> Outcome<()> {
    if s.chars().count() < 8 {
        return Err(AppError::Data(tr!("La password deve avere almeno 8 caratteri")));
    }
    if s.len() > 1000 {
        return Err(AppError::Data(tr!("La password è troppo lunga")));
    }
    if trivial(s, name) {
        return Err(AppError::Data(tr!(
            "Questa password è fra le prime che si provano: usa per esempio quattro parole a caso"
        )));
    }
    Ok(())
}
/// Long but made only of pieces attackers try first: "Password1234", "qwertyuiop12", one's own name.
fn trivial(s: &str, name: &str) -> bool {
    let mut r: String = s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    if r.chars().collect::<std::collections::HashSet<_>>().len() < 5 {
        return true;
    }
    for n in name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|n| n.len() >= 3) {
        r = r.replace(n, "")
    }
    for n in [
        "password",
        "passwort",
        "qwertyuiop",
        "qwertzuiop",
        "asdfghjkl",
        "qwerty",
        "qwertz",
        "asdfgh",
        "zxcvbnm",
        "letmein",
        "welcome",
        "benvenuto",
        "iloveyou",
        "tiamo",
        "admin",
        "abcdef",
    ] {
        r = r.replace(n, "")
    }
    // Digits in a row, forwards, backwards or repeated.
    let c: Vec<char> = r.chars().collect();
    let varied = c
        .iter()
        .enumerate()
        .filter(|(i, x)| {
            !x.is_ascii_digit() || *i == 0 || !c[i - 1].is_ascii_digit() || (**x as i32 - c[i - 1] as i32).abs() > 1
        })
        .count();
    varied < 5
}

// ---- session ---------------------------------------------------------------------------------------

fn cookie_name(a: &App) -> &'static str {
    if a.c.cfg.base.scheme() == "https" { "__Host-posta" } else { "posta" }
}
fn cookie(a: &App, v: &str, duration: i64) -> String {
    let s = if a.c.cfg.base.scheme() == "https" { "; Secure" } else { "" };
    format!("{}={v}; Path=/; HttpOnly; SameSite=Lax; Max-Age={duration}{s}", cookie_name(a))
}
fn token(a: &App, h: &HeaderMap) -> Option<String> {
    let n = cookie_name(a);
    h.get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|c| c.0 == n)
        .map(|c| c.1.to_string())
}
pub fn from_cookie(a: &App, h: &HeaderMap, ip: &str) -> Outcome<Option<(String, User)>> {
    let Some(g) = token(a, h) else { return Ok(None) };
    a.c.db.session(&g, ip)
}
/// Requests that change something must carry a header another site cannot add.
fn anti_csrf(p: &Method, h: &HeaderMap) -> Outcome<()> {
    if [Method::GET, Method::HEAD, Method::OPTIONS].contains(p) || h.get("x-posta").is_some_and(|v| v == "1") {
        return Ok(());
    }
    Err(AppError::Code(403, tr!("Richiesta rifiutata: manca l'intestazione di sicurezza")))
}
/// Who is making the request.
pub struct Me {
    pub u: User,
    pub session: String,
    ip: String,
    agent: String,
}
impl FromRequestParts<App> for Me {
    type Rejection = AppError;
    async fn from_request_parts(p: &mut Parts, a: &App) -> Outcome<Self> {
        let Ip(ip) = Ip::from_request_parts(p, a).await?;
        let (session, u) =
            from_cookie(a, &p.headers, &ip)?.ok_or_else(|| AppError::Code(401, tr!("Accesso non effettuato")))?;
        anti_csrf(&p.method, &p.headers)?;
        // Pages left open ask by themselves how things are, over and over: only reading, searching and doing something count.
        if p.method != Method::GET || ["/api/message", "/api/attachment"].iter().any(|x| p.uri.path().starts_with(x)) {
            a.c.mail.mark_used()
        }
        Ok(Me { u, session, ip, agent: user_agent(&p.headers) })
    }
}
/// Requests without sign-in that change something anyway.
pub struct OurPage;
impl FromRequestParts<App> for OurPage {
    type Rejection = AppError;
    async fn from_request_parts(p: &mut Parts, _: &App) -> Outcome<Self> {
        anti_csrf(&p.method, &p.headers).map(|_| OurPage)
    }
}
pub fn user_agent(h: &HeaderMap) -> String {
    h.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("").chars().take(300).collect()
}

/// Writes to the user's log and tells their devices about what would be an intrusion, if it wasn't them.
/// Outside the request: whoever tries a password must not be able to measure whether the user exists, nor wait for notifications.
pub fn mark(a: &App, user: &str, what: &'static str, ip: &str, agent: &str, detail: &str) {
    let failed = what.starts_with("wrong-") || what == "login-blocked";
    let notice = || {
        Some(match what {
            "login" | "passkey-login" | "app-login" | "recovery-login" => tr!("Nuovo accesso a Posta"),
            "wrong-code" => tr!("Qualcuno conosce la tua password"),
            "login-blocked" => tr!("Troppi tentativi di entrare in Posta: accesso bloccato per un po'"),
            "password-changed" => tr!("Password di Posta cambiata"),
            "2fa-on" => tr!("Verifica in due passaggi attivata"),
            "2fa-off" => tr!("Verifica in due passaggi disattivata"),
            "passkey-added" => tr!("Nuova passkey per Posta"),
            "assistant-added" => tr!("Nuovo assistente collegato a Posta"),
            "access-link" => tr!("Chi gestisce il server ha creato un collegamento per entrare nel tuo utente"),
            "user-joined" => tr!("Un invitato si è iscritto a Posta"),
            "manager-on" => tr!("Ora gestisci anche tu il server di Posta"),
            "manager-off" => tr!("Non gestisci più il server di Posta"),
            "owner-received" => tr!("Il server di Posta ora è tuo"),
            "owner-given" => tr!("Hai ceduto il server di Posta"),
            _ => return None,
        })
    };
    // Recipients are chosen now: whoever steals the access and disconnects the others must not be able to keep them in the dark.
    // In the user's language, not that of whoever is trying to get in.
    let envelope =
        language::sync_scope(a.c.db.language(user), || {
            notice().map(|title| {
                let explanation = if detail.is_empty() { String::new() } else { format!("“{detail}”, ") };
                a.c.wrap(user, &json!({
            "title": title,
            "body": format!("{explanation}{} · {ip}\n{}", device(agent), tr!("Se non sei tu, apri Sicurezza.")),
            "tag": format!("sicurezza:{what}"),
            "url": "/?settings=sicurezza",
        }))
            })
        });
    let (c, u, ip, agent, detail) =
        (a.c.clone(), user.to_string(), ip.to_string(), agent.to_string(), detail.to_string());
    tokio::spawn(async move {
        if let Err(e) = c.db.mark(&u, what, failed, &ip, &agent, &detail) {
            tracing::error!(error = %e, "registro degli accessi")
        }
        if let Some(b) = envelope {
            c.send_out(&u, b, 86_400, true).await;
        }
    });
}
/// "Chrome on Windows": like `deviceName` in the interface.
fn device(ua: &str) -> String {
    let c = |l: &[(&str, &'static str)]| l.iter().find(|x| ua.contains(x.0)).map(|x| x.1);
    let b = c(&[
        ("PostaApp/", "App"),
        ("Edg/", "Edge"),
        ("OPR/", "Opera"),
        ("Firefox/", "Firefox"),
        ("FxiOS", "Firefox"),
        ("Chrome/", "Chrome"),
        ("CriOS", "Chrome"),
        ("Safari/", "Safari"),
    ]);
    let s = c(&[
        ("Android", "Android"),
        ("iPhone", "iPhone"),
        ("iPad", "iPad"),
        ("Windows", "Windows"),
        ("Mac OS X", "Mac"),
        ("Linux", "Linux"),
    ]);
    match (b, s) {
        (Some(b), Some(s)) => tr!("{0} su {1}", b, s),
        (Some(x), _) | (_, Some(x)) => x.into(),
        _ => tr!("Dispositivo sconosciuto"),
    }
}
impl Me {
    pub fn mark(&self, a: &App, what: &'static str, detail: &str) {
        mark(a, &self.u.id, what, &self.ip, &self.agent, detail)
    }
}

pub fn open(a: &App, id: &str, h: &HeaderMap, ip: &str, body: Value) -> Outcome<Response> {
    let g = a.c.db.open_session(id, &user_agent(h), ip)?;
    Ok(([(header::SET_COOKIE, cookie(a, &g, MAX_LIFETIME / 1000))], Json(body)).into_response())
}
fn open_registration(a: &App) -> Outcome<bool> {
    Ok(match a.c.cfg.registration {
        Registration::Open => true,
        Registration::First => a.c.db.how_many_users()? == 0,
        Registration::Closed => false,
    })
}

// ---- routes ------------------------------------------------------------------------------------------

async fn methods(State(a): State<App>) -> Outcome<Json<Value>> {
    let r = open_registration(&a)?;
    Ok(Json(json!({
        "password": true,
        "registration": r,
        "registrationCode": r && a.start_code.is_some(),
        "passkey": crate::passkey::site(&a).is_some() && a.c.db.has_passkeys()?,
        "oidc": null,
        "dev": a.c.cfg.development,
    })))
}
#[derive(Deserialize)]
struct Credentials {
    username: String,
    password: String,
    #[serde(default)]
    code: String,
}

async fn sign_in(
    State(a): State<App>,
    _: OurPage,
    Ip(ip): Ip,
    h: HeaderMap,
    JsonBody(c): JsonBody<Credentials>,
) -> Outcome<Response> {
    let name = user_name(&c.username);
    let n = name.clone().unwrap_or_else(|| crypto::sha256_hex(c.username.as_bytes()));
    let wrong = |m: &str| AppError::Code(401, m.into());
    let r = network_of(&ip);
    let (ki, kui, ku) = (format!("ip:{r}"), format!("ui:{r}:{n}"), format!("u:{n}"));
    // The strict limit applies to name and address together. The one on the name alone stops attacks from many
    // addresses, but doesn't lock the owner out: it doesn't apply where they have already signed in from.
    let mut keys = vec![(ki.as_str(), 30), (kui.as_str(), 10)];
    if !a.c.db.known_address(&n, &ip)? {
        keys.push((&ku, 50))
    }
    if let Err(f) = a.limits.count(&keys, Instant::now()) {
        // The owner must know that someone is insisting, but an attack from many addresses must not flood them with alerts.
        if f.new
            && let Some((id, _)) = name.as_deref().map(|x| a.c.db.user_by_name(x)).transpose()?.flatten()
            && a.limits.attempt(&[(&format!("avviso:{id}"), 1)]).is_ok()
        {
            mark(&a, &id, "login-blocked", &ip, &user_agent(&h), "");
        }
        return Err(AppError::Code(429, waiting_text(f.wait)));
    }
    let found = match &name {
        Some(n) => a.c.db.user_by_name(n)?,
        None => None,
    };
    let (id, hash) = found.map_or((None, None), |(i, h)| (Some(i), h));
    if c.password.len() > 1000 || !right_password(c.password, hash).await? {
        if let Some(id) = &id {
            mark(&a, id, "wrong-password", &ip, &user_agent(&h), "")
        }
        return Err(wrong(&tr!("Nome utente o password errati")));
    }
    let u =
        a.c.db
            .user(&id.unwrap_or_default())?
            .ok_or_else(|| AppError::Code(401, tr!("Nome utente o password errati")))?;
    let mut how = "login";
    if u.totp {
        if c.code.trim().is_empty() {
            a.limits.give_back(&keys);
            return Ok((
                StatusCode::UNAUTHORIZED,
                Json(json!({"error": tr!("Serve il codice di verifica"), "totpRequired": true})),
            )
                .into_response());
        }
        // Here the password is already right: whoever stole it gets very few attempts, from any address.
        let kc = format!("codice:{}", u.id);
        a.limits.attempt(&[(&kc, 10)])?;
        if right_code(&a, &u.id, &c.code, true)? {
            a.limits.give_back(&[(&kc, 10)]);
            if c.code.chars().filter(|x| x.is_ascii_alphanumeric()).count() > 6 {
                how = "recovery-login"
            }
        } else {
            // Slips happen: we warn from the third in a row. The log has them all.
            mark(
                &a,
                &u.id,
                if a.limits.failed(&kc) == 3 { "wrong-code" } else { "wrong-code-once" },
                &ip,
                &user_agent(&h),
                "",
            );
            return Ok((
                StatusCode::UNAUTHORIZED,
                Json(json!({"error": tr!("Codice di verifica errato o già usato"), "totpRequired": true})),
            )
                .into_response());
        }
    }
    a.limits.give_back(&keys);
    a.limits.forget(&kui);
    let r = open(&a, &u.id, &h, &ip, json!({"ok": true}))?;
    mark(&a, &u.id, how, &ip, &user_agent(&h), "");
    Ok(r)
}
/// Code from the app or, if allowed, one of the recovery codes (valid only once).
fn right_code(a: &App, id: &str, code: &str, recovery: bool) -> Outcome<bool> {
    let Some((s, last)) = a.c.db.totp(id)? else { return Ok(false) };
    if let Some(p) = crypto::verify_totp(&s, code, crate::types::right_now() / 1000, last) {
        return a.c.db.use_totp(id, p);
    }
    if !recovery {
        return Ok(false);
    }
    let n: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    Ok(n.len() == 16 && a.c.db.use_recovery(id, &crypto::sha256(n.as_bytes()))?)
}
async fn register(
    State(a): State<App>,
    _: OurPage,
    Ip(ip): Ip,
    h: HeaderMap,
    JsonBody(c): JsonBody<Credentials>,
) -> Outcome<Response> {
    let closed = || AppError::Code(403, tr!("La registrazione è chiusa"));
    if !open_registration(&a)? {
        return Err(closed());
    }
    a.limits.attempt(&[(&format!("reg:{}", network_of(&ip)), 10)])?;
    if a.start_code.as_ref().is_some_and(|x| crypto::sha256(x.as_bytes()) != crypto::sha256(c.code.trim().as_bytes())) {
        return Err(AppError::Code(403, tr!("Codice di avvio errato: è scritto nel registro del server")));
    }
    let name = new_name(&c.username)?;
    new_password(&c.password, &name)?;
    let hash = slow(move || crypto::hash_password(&c.password)).await?;
    // Again after the slow computation: two simultaneous first users must not both get through.
    let _only = a.registration.lock().await;
    if !open_registration(&a)? {
        return Err(closed());
    }
    let id =
        a.c.db
            .create_user(&name, Some(&hash))?
            .ok_or_else(|| AppError::Code(409, tr!("Questo nome utente è già preso")))?;
    mark(&a, &id, "registered", &ip, &user_agent(&h), "");
    open(&a, &id, &h, &ip, json!({"ok": true}))
}
async fn sign_out(State(a): State<App>, _: OurPage, Ip(ip): Ip, h: HeaderMap) -> Outcome<Response> {
    if let Some((s, u)) = from_cookie(&a, &h, &ip)? {
        a.c.db.close_session(&u.id, &s)?;
        a.c.disconnect(&u.id, |x| x == s)
    }
    Ok(([(header::SET_COOKIE, cookie(&a, "", 0))], Json(json!({"redirect": "/"}))).into_response())
}
#[derive(Deserialize)]
struct DevUser {
    user: Option<String>,
}
async fn dev_login(
    State(a): State<App>,
    Ip(ip): Ip,
    h: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<DevUser>,
) -> Outcome<Response> {
    if !a.c.cfg.development {
        return Err(AppError::Missing(tr!("Non trovato")));
    }
    let name = user_name(q.user.as_deref().unwrap_or("prova")).ok_or_else(|| AppError::Data(tr!("Nome non valido")))?;
    a.c.db.create_user(&name, None)?;
    let (id, hash) = a.c.db.user_by_name(&name)?.ok_or_else(|| AppError::Internal("utente di prova".into()))?;
    if hash.is_some() {
        return Err(AppError::Code(403, tr!("Questo utente ha una password")));
    }
    let mut r = Redirect::to("/").into_response();
    r.headers_mut().extend(
        open(&a, &id, &h, &ip, json!({}))?.headers().get(header::SET_COOKIE).cloned().map(|v| (header::SET_COOKIE, v)),
    );
    Ok(r)
}

/// Sensitive operations ask for the password again, with the same limit on attempts.
pub async fn confirm(a: &App, me: &Me, password: String) -> Outcome<()> {
    let k = format!("pw:{}", me.u.id);
    a.limits.attempt(&[(&k, 10)])?;
    let h = a.c.db.user_hash(&me.u.id)?.ok_or_else(|| AppError::Data(tr!("Questo utente non ha una password")))?;
    if !right_password(password, Some(h)).await? {
        me.mark(a, "wrong-password", "");
        return Err(AppError::Code(403, tr!("La password attuale è errata")));
    }
    a.limits.give_back(&[(&k, 10)]);
    Ok(())
}
/// With two-step on, the password alone is not enough for what replaces or removes the two steps.
pub fn confirm_code(a: &App, me: &Me, code: &str) -> Outcome<()> {
    let k = format!("codice:{}", me.u.id);
    a.limits.attempt(&[(&k, 10)])?;
    if !right_code(a, &me.u.id, code, true)? {
        return Err(AppError::Code(403, tr!("Codice di verifica errato o già usato")));
    }
    a.limits.give_back(&[(&k, 10)]);
    Ok(())
}
#[derive(Deserialize)]
struct PasswordChange {
    current: String,
    next: String,
}
async fn change_password(State(a): State<App>, me: Me, JsonBody(c): JsonBody<PasswordChange>) -> Outcome<Json<Value>> {
    new_password(&c.next, &me.u.username)?;
    confirm(&a, &me, c.current).await?;
    let h = slow(move || crypto::hash_password(&c.next)).await?;
    a.c.db.change_password(&me.u.id, &h)?;
    me.mark(&a, "password-changed", "");
    remove_others(&a, &me)?;
    // Whoever changes the password wants a fresh start: assistants and passkeys must be set up again too.
    a.c.db.remove_tokens(&me.u.id)?;
    a.c.db.remove_all_passkeys(&me.u.id)?;
    Ok(Json(json!({"ok": true})))
}
async fn state_2fa(State(a): State<App>, me: Me) -> Outcome<Json<Value>> {
    Ok(Json(json!({"enabled": me.u.totp, "recoveryCodes": a.c.db.recoveries_left(&me.u.id)?})))
}
#[derive(Deserialize)]
struct Confirmation {
    #[serde(default)]
    password: String,
    #[serde(default)]
    code: String,
}
async fn prepare_2fa(State(a): State<App>, me: Me, JsonBody(c): JsonBody<Confirmation>) -> Outcome<Json<Value>> {
    if me.u.totp {
        return Err(AppError::Data(tr!("La verifica in due passaggi è già attiva")));
    }
    confirm(&a, &me, c.password).await?;
    let s = crypto::random::<20>();
    a.c.db.prepare_totp(&me.u.id, &s)?;
    let secret = crypto::base32(&s);
    let uri = format!(
        "otpauth://totp/Posta:{}?secret={secret}&issuer=Posta",
        percent_encoding::utf8_percent_encode(&me.u.username, percent_encoding::NON_ALPHANUMERIC)
    );
    let qr = qrcode::QrCode::new(&uri)
        .map_err(|e| AppError::Internal(e.to_string()))?
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(220, 220)
        .build();
    Ok(Json(json!({
        "secret": secret,
        "uri": uri,
        "qr": format!("data:image/svg+xml;base64,{}", crypto::b64(qr.as_bytes())),
    })))
}
async fn enable_2fa(State(a): State<App>, me: Me, JsonBody(c): JsonBody<Confirmation>) -> Outcome<Json<Value>> {
    if me.u.totp {
        return Err(AppError::Data(tr!("La verifica in due passaggi è già attiva")));
    }
    let k = format!("pw:{}", me.u.id);
    a.limits.attempt(&[(&k, 10)])?;
    if !right_code(&a, &me.u.id, &c.code, false)? {
        return Err(AppError::Data(tr!("Codice errato: controlla che l'ora del telefono sia giusta")));
    }
    a.limits.give_back(&[(&k, 10)]);
    let codes: Vec<String> =
        (0..10).map(|_| crypto::random::<8>().iter().map(|b| format!("{b:02x}")).collect()).collect();
    a.c.db.enable_totp(&me.u.id, &codes.iter().map(|c| crypto::sha256(c.as_bytes())).collect::<Vec<_>>())?;
    me.mark(&a, "2fa-on", "");
    // Sessions opened without the second factor are no longer valid.
    remove_others(&a, &me)?;
    Ok(Json(json!({
        "recoveryCodes": codes.iter().map(|c| format!("{}-{}-{}-{}", &c[..4], &c[4..8], &c[8..12], &c[12..])).collect::<Vec<_>>(),
    })))
}
async fn disable_2fa(State(a): State<App>, me: Me, JsonBody(c): JsonBody<Confirmation>) -> Outcome<Json<Value>> {
    confirm(&a, &me, c.password).await?;
    confirm_code(&a, &me, &c.code)?;
    a.c.db.disable_totp(&me.u.id)?;
    me.mark(&a, "2fa-off", "");
    Ok(Json(json!({"ok": true})))
}
async fn event_log(State(a): State<App>, me: Me) -> Outcome<Json<Value>> {
    Ok(Json(a.c.db.marked(&me.u.id)?.into()))
}
async fn sessions(State(a): State<App>, me: Me) -> Outcome<Json<Value>> {
    let mut l = a.c.db.sessions(&me.u.id)?;
    for s in &mut l {
        s["current"] = (s["id"] == me.session.as_str()).into()
    }
    Ok(Json(l.into()))
}
async fn close_session(State(a): State<App>, me: Me, Path(id): Path<String>) -> Outcome<Json<Value>> {
    if !a.c.db.close_session(&me.u.id, &id)? {
        return Err(AppError::Missing(tr!("Sessione non trovata")));
    }
    a.c.disconnect(&me.u.id, |s| s == id);
    Ok(Json(json!({"ok": true})))
}
fn remove_others(a: &App, me: &Me) -> Outcome<usize> {
    let n = a.c.db.close_others(&me.u.id, &me.session)?;
    a.c.disconnect(&me.u.id, |s| s != me.session);
    Ok(n)
}
async fn close_others(State(a): State<App>, me: Me) -> Outcome<Json<Value>> {
    let n = remove_others(&a, &me)?;
    me.mark(&a, "sessions-closed", "");
    Ok(Json(json!({"closed": n})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trivial_passwords() {
        for p in [
            "Password1234",
            "password123456!",
            "123456789012",
            "aaaaaaaaaaaaa",
            "qwertyuiop12",
            "Qwertz123456",
            "anna.rossi-1985",
            "abababababab",
            "987654321098",
        ] {
            assert!(trivial(p, "anna.rossi"), "{p}")
        }
        for p in [
            "cavallo batteria graffetta",
            "la posta di casa mia",
            "xK9$mPq2vL7z",
            "7319-8264-0573",
            "correct horse battery",
        ] {
            assert!(!trivial(p, "anna.rossi"), "{p}")
        }
    }
    #[test]
    fn device_names() {
        assert_eq!(
            device(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36 Edg/140.0"
            ),
            "Edge su Windows"
        );
        assert_eq!(
            device("Mozilla/5.0 (Linux; Android 16) Chrome/140.0 Mobile Safari/537.36 PostaApp/0.6.0"),
            "App su Android"
        );
        assert_eq!(device("curl"), "Dispositivo sconosciuto");
    }
}
