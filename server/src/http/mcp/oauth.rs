//! Assistants that connect by themselves (OAuth 2.1, as the MCP specification asks): ChatGPT, Claude and the others
//! register here without anyone copying a key (RFC 7591), send the user to Posta to say what they may do, and get a
//! token that lasts an hour with a second one to renew it. Nothing is kept about who registers: the client id is what
//! they declared, sealed with a key of this server. What makes an assistant real is the user's yes, given with the
//! password on a page that shows which site will receive the permission.
use super::*;
use crate::db::ACCESS_LIFETIME;
use axum::extract::Query;
use serde::Serialize;
use url::Url;

/// How long the user's yes waits to be collected.
const CODE_LIFETIME: i64 = 2 * 60_000;
const MAX_ADDRESS: usize = 500;
/// The sites of the assistants everybody knows: for the others the page asks to look twice.
const KNOWN: [&str; 3] = ["chatgpt.com", "claude.ai", "claude.com"];

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/.well-known/oauth-protected-resource", get(resource))
        .route("/.well-known/oauth-protected-resource/mcp", get(resource))
        .route("/.well-known/oauth-authorization-server", get(server))
        .route("/oauth/register", post(register).layer(DefaultBodyLimit::max(16 * 1024)))
        .route("/oauth/token", post(token).layer(DefaultBodyLimit::max(16 * 1024)))
        .route("/api/assistants/request", get(request))
        .route("/api/assistants/grant", post(grant))
}

fn address(a: &App, path: &str) -> String {
    a.c.cfg.base.join(path).expect("indirizzo").into()
}
fn issuer(a: &App) -> String {
    a.c.cfg.base.origin().ascii_serialization()
}
/// Where the description of this door is: written in every refusal, so that an assistant finds how to ask.
pub(super) fn challenge(a: &App) -> HeaderValue {
    HeaderValue::from_str(&format!(
        "Bearer resource_metadata=\"{}\"",
        address(a, "/.well-known/oauth-protected-resource")
    ))
    .unwrap_or(HeaderValue::from_static("Bearer"))
}

async fn resource(State(a): State<App>) -> Json<Value> {
    Json(json!({
        "resource": address(&a, "/mcp"),
        "authorization_servers": [issuer(&a)],
        "scopes_supported": PERMISSIONS,
        "bearer_methods_supported": ["header"],
        "resource_name": "Posta",
    }))
}
async fn server(State(a): State<App>) -> Json<Value> {
    Json(json!({
        "issuer": issuer(&a),
        "authorization_endpoint": address(&a, "/oauth/authorize"),
        "token_endpoint": address(&a, "/oauth/token"),
        "registration_endpoint": address(&a, "/oauth/register"),
        "response_types_supported": ["code"],
        "response_modes_supported": ["query"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
        "scopes_supported": PERMISSIONS.iter().copied().chain(["offline_access"]).collect::<Vec<_>>(),
        "authorization_response_iss_parameter_supported": true,
    }))
}

/// An answer in the words of OAuth, for programs.
fn refusal(state: u16, error: &str, why: &str) -> Response {
    (
        StatusCode::from_u16(state).unwrap_or(StatusCode::BAD_REQUEST),
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({"error": error, "error_description": why})),
    )
        .into_response()
}

// ---- who asks ------------------------------------------------------------------------------------------

/// What an assistant declared when it registered.
#[derive(Serialize, Deserialize)]
struct Client {
    name: String,
    returns: Vec<String>,
    born: i64,
}
fn is_loopback(u: &Url) -> bool {
    matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
}
/// Where the user's yes may be sent: a site reached with https, or a program on the same computer.
fn return_address(s: &str) -> Option<Url> {
    let u = Url::parse(s).ok().filter(|_| s.len() <= MAX_ADDRESS)?;
    let safe = u.scheme() == "https" && matches!(u.host(), Some(url::Host::Domain(_)))
        || u.scheme() == "http" && is_loopback(&u);
    (safe && u.username().is_empty() && u.password().is_none() && u.fragment().is_none()).then_some(u)
}
/// The same address as one that was declared. A program on the computer listens on a port it only knows at the moment.
fn is_same(declared: &str, asked: &str) -> bool {
    if declared == asked {
        return true;
    }
    match (return_address(declared), return_address(asked)) {
        (Some(mut d), Some(mut a)) if is_loopback(&d) && is_loopback(&a) => {
            let _ = (d.set_port(None), a.set_port(None));
            d == a
        }
        _ => false,
    }
}
fn client_id(a: &App, c: &Client) -> String {
    let data = serde_json::to_vec(c).unwrap_or_default();
    crypto::b64u(&crypto::encrypt(a.c.db.challenges(), &data, "assistente-registrato"))
}
fn client(a: &App, id: &str) -> Option<Client> {
    let b = crypto::from_b64u(id).filter(|_| id.len() <= 8000)?;
    serde_json::from_slice(&crypto::decrypt(a.c.db.challenges(), &b, "assistente-registrato").ok()?).ok()
}

#[derive(Deserialize)]
struct Registration {
    #[serde(default)]
    client_name: String,
    #[serde(default)]
    redirect_uris: Vec<String>,
}
async fn register(State(a): State<App>, Ip(ip): Ip, body: Bytes) -> Response {
    if a.limits.attempt(&[(&format!("oauth-registra:{}", auth::network_of(&ip)), 30)]).is_err() {
        return refusal(429, "temporarily_unavailable", "Too many registrations: try again later");
    }
    let Ok(d) = serde_json::from_slice::<Registration>(&body) else {
        return refusal(400, "invalid_client_metadata", "A JSON object with redirect_uris is needed");
    };
    if d.redirect_uris.is_empty()
        || d.redirect_uris.len() > 10
        || d.redirect_uris.iter().any(|u| return_address(u).is_none())
    {
        return refusal(
            400,
            "invalid_redirect_uri",
            "From 1 to 10 redirect_uris, each https (or http on localhost), without fragment or credentials",
        );
    }
    let name: String = d.client_name.chars().filter(|c| !c.is_control()).take(60).collect();
    let c = Client { name: name.trim().into(), returns: d.redirect_uris, born: right_now() };
    (
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "client_id": client_id(&a, &c),
            "client_id_issued_at": c.born / 1000,
            "client_name": c.name,
            "redirect_uris": c.returns,
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_method": "none",
        })),
    )
        .into_response()
}

// ---- the user's yes ------------------------------------------------------------------------------------

/// What the assistant writes in the address it sends the user to.
#[derive(Deserialize)]
struct Ask {
    #[serde(default)]
    response_type: String,
    #[serde(default)]
    client_id: String,
    #[serde(default)]
    redirect_uri: String,
    #[serde(default)]
    code_challenge: String,
    #[serde(default)]
    code_challenge_method: String,
    state: Option<String>,
    scope: Option<String>,
    resource: Option<String>,
}
struct Asked {
    name: String,
    site: String,
    back: Url,
    permissions: Vec<&'static str>,
}
impl Asked {
    /// The address to go back to, with what the assistant needs to recognise the answer.
    fn back_with(&self, a: &App, q: &Ask, what: (&str, &str)) -> String {
        let mut u = self.back.clone();
        {
            let mut p = u.query_pairs_mut();
            p.append_pair(what.0, what.1);
            if let Some(s) = &q.state {
                p.append_pair("state", s);
            }
            p.append_pair("iss", &issuer(a));
        }
        u.into()
    }
}
/// A request is good only if it comes from someone registered and goes back exactly where they said. Whoever reads
/// the message is the user, on the page: nothing is ever sent to an address that wasn't checked.
fn check(a: &App, q: &Ask) -> Outcome<Asked> {
    let no = |m: String| AppError::Data(m);
    let c =
        client(a, &q.client_id).ok_or_else(|| no(tr!("Questo collegamento non è valido: riprova dall'assistente")))?;
    let back = c
        .returns
        .iter()
        .find(|d| is_same(d, &q.redirect_uri))
        .and_then(|_| return_address(&q.redirect_uri))
        .ok_or_else(|| no(tr!("Questo collegamento non è valido: riprova dall'assistente")))?;
    let fingerprint = crypto::from_b64u(&q.code_challenge).is_some_and(|b| b.len() == 32);
    if q.response_type != "code" || q.code_challenge_method != "S256" || !fingerprint {
        return Err(no(tr!("L'assistente non chiede il permesso nel modo giusto (serve PKCE con S256)")));
    }
    if q.state.as_ref().is_some_and(|s| s.len() > 2000) {
        return Err(no(tr!("Questo collegamento non è valido: riprova dall'assistente")));
    }
    let ours = |r: &str| {
        let r = r.trim_end_matches('/');
        r == address(a, "/mcp") || r == issuer(a)
    };
    if q.resource.as_deref().is_some_and(|r| !ours(r)) {
        return Err(no(tr!("L'assistente chiede il permesso per un altro indirizzo, non per questa Posta")));
    }
    let wanted: Vec<&str> = q.scope.as_deref().unwrap_or("").split_whitespace().collect();
    let site = back.host_str().unwrap_or_default().trim_start_matches("www.").to_string();
    Ok(Asked {
        name: if c.name.is_empty() { site.clone() } else { c.name },
        site,
        back,
        permissions: PERMISSIONS.into_iter().filter(|p| wanted.contains(p)).collect(),
    })
}
/// What the page shows before asking: who asks, from which site, and for what.
async fn request(
    State(a): State<App>,
    _: Me,
    q: Result<Query<Ask>, axum::extract::rejection::QueryRejection>,
) -> Outcome<Json<Value>> {
    let Ok(Query(q)) = q else {
        return Err(AppError::Data(tr!("Questo collegamento non è valido: riprova dall'assistente")));
    };
    let r = check(&a, &q)?;
    Ok(Json(json!({
        "name": r.name,
        "site": r.site,
        "known": KNOWN.contains(&r.site.as_str()),
        "scopes": r.permissions,
        "refuse": r.back_with(&a, &q, ("error", "access_denied")),
    })))
}

/// The yes, sealed: who said it, to whom, for what. It's worth once, for two minutes, and only to whoever knows the
/// secret the request came with.
#[derive(Serialize, Deserialize)]
struct Yes {
    expires: i64,
    user: String,
    session: String,
    client: String,
    back: String,
    fingerprint: String,
    name: String,
    site: String,
    permissions: String,
    mailboxes: Option<String>,
    until: Option<i64>,
}
#[derive(Deserialize)]
struct Grant {
    request: Ask,
    scopes: Vec<String>,
    accounts: Option<Vec<String>>,
    days: Option<u32>,
    #[serde(default)]
    password: String,
}
async fn grant(State(a): State<App>, me: Me, JsonBody(d): JsonBody<Grant>) -> Outcome<Json<Value>> {
    let r = check(&a, &d.request)?;
    let (permissions, mailboxes, until) = chosen(&a, &me, &d.scopes, d.accounts, d.days)?;
    auth::confirm(&a, &me, d.password).await?;
    let yes = Yes {
        expires: right_now() + CODE_LIFETIME,
        user: me.u.id.clone(),
        session: me.session.clone(),
        client: crypto::b64u(&crypto::sha256(d.request.client_id.as_bytes())),
        back: d.request.redirect_uri.clone(),
        fingerprint: d.request.code_challenge.clone(),
        name: r.name.clone(),
        site: r.site.clone(),
        permissions,
        mailboxes,
        until,
    };
    let code = crypto::b64u(&crypto::encrypt(
        a.c.db.challenges(),
        &serde_json::to_vec(&yes).unwrap_or_default(),
        "assistente-permesso",
    ));
    me.mark(&a, "assistant-added", &r.name);
    Ok(Json(json!({"redirect": r.back_with(&a, &d.request, ("code", &code))})))
}

// ---- tokens --------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct Exchange {
    #[serde(default)]
    grant_type: String,
    #[serde(default)]
    client_id: String,
    code: Option<String>,
    redirect_uri: Option<String>,
    code_verifier: Option<String>,
    refresh_token: Option<String>,
}
async fn token(
    State(a): State<App>,
    Ip(ip): Ip,
    d: Result<axum::Form<Exchange>, axum::extract::rejection::FormRejection>,
) -> Response {
    let Ok(axum::Form(d)) = d else {
        return refusal(400, "invalid_request", "A form with grant_type is needed");
    };
    let k = format!("oauth-gettone:{}", auth::network_of(&ip));
    if a.limits.attempt(&[(&k, 60)]).is_err() {
        return refusal(429, "temporarily_unavailable", "Too many attempts: try again later");
    }
    if client(&a, &d.client_id).is_none() {
        return refusal(401, "invalid_client", "Unknown client_id: register again");
    }
    let who = crypto::sha256(d.client_id.as_bytes());
    let made = match d.grant_type.as_str() {
        "authorization_code" => collect(&a, &d, &who),
        "refresh_token" => {
            a.c.db.renew_grant(d.refresh_token.as_deref().unwrap_or_default(), &who).map_err(|e| e.to_string())
        }
        _ => return refusal(400, "unsupported_grant_type", "Only authorization_code and refresh_token"),
    };
    match made {
        Ok(Some((access, renewal, permissions))) => {
            a.limits.give_back(&[(&k, 60)]);
            (
                [(header::CACHE_CONTROL, "no-store")],
                Json(json!({
                    "access_token": access,
                    "token_type": "Bearer",
                    "expires_in": ACCESS_LIFETIME / 1000,
                    "refresh_token": renewal,
                    "scope": permissions,
                })),
            )
                .into_response()
        }
        Ok(None) => refusal(400, "invalid_grant", "Expired, already used or revoked: ask the user again"),
        Err(e) => {
            tracing::error!(error = %e, "gettone per un assistente");
            refusal(500, "server_error", "Try again later")
        }
    }
}
/// Turns the user's yes into the two tokens. None if it isn't good, for whatever reason: the program is told no more.
fn collect(a: &App, d: &Exchange, who: &[u8]) -> Result<Option<(String, String, String)>, String> {
    let yes = (|| {
        let code = d.code.as_deref().filter(|c| c.len() <= 8000)?;
        let y: Yes = serde_json::from_slice(
            &crypto::decrypt(a.c.db.challenges(), &crypto::from_b64u(code)?, "assistente-permesso").ok()?,
        )
        .ok()?;
        // The secret first: whoever doesn't know it must not be able to burn someone else's yes.
        let secret = crypto::sha256(d.code_verifier.as_deref()?.as_bytes());
        (y.expires > right_now()
            && crypto::from_b64u(&y.fingerprint)? == secret
            && crypto::from_b64u(&y.client)? == who
            && d.redirect_uri.as_ref().is_none_or(|r| *r == y.back))
        .then_some(())?;
        // Whoever said yes and was disconnected meanwhile (or changed password) has taken it back.
        a.c.db.sessions(&y.user).ok()?.iter().any(|s| s["id"] == y.session.as_str()).then_some(())?;
        a.passkey.consume(code, y.expires).then_some(y)
    })();
    let Some(y) = yes else { return Ok(None) };
    if a.c.db.tokens(&y.user).map_err(|e| e.to_string())?.len() >= MAX_ASSISTANTS {
        return Ok(None);
    }
    let (access, renewal) =
        a.c.db
            .create_grant(&y.user, &y.name, &y.permissions, y.mailboxes.as_deref(), y.until, who, &y.site)
            .map_err(|e| e.to_string())?;
    Ok(Some((access, renewal, y.permissions)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn where_a_yes_may_go() {
        for u in [
            "https://chatgpt.com/connector_platform_oauth_redirect",
            "https://chatgpt.com/connector/oauth/abc123",
            "https://claude.ai/api/mcp/auth_callback",
            "http://localhost:8123/callback",
            "http://127.0.0.1/callback",
        ] {
            assert!(return_address(u).is_some(), "{u}")
        }
        for u in [
            "http://chatgpt.com/ritorno",
            "https://192.168.1.1/ritorno",
            "https://io:segreto@chatgpt.com/ritorno",
            "https://chatgpt.com/ritorno#pezzo",
            "javascript:alert(1)",
            "posta://ritorno",
            "chatgpt.com/ritorno",
            "",
        ] {
            assert!(return_address(u).is_none(), "{u}")
        }
        assert!(return_address(&format!("https://chatgpt.com/{}", "a".repeat(MAX_ADDRESS))).is_none());
        assert!(is_same("https://chatgpt.com/a", "https://chatgpt.com/a"));
        assert!(is_same("http://localhost/callback", "http://localhost:53124/callback"));
        for (declared, asked) in [
            ("https://chatgpt.com/a", "https://chatgpt.com/a/b"),
            ("https://chatgpt.com/a", "https://chatgpt.com:8443/a"),
            ("https://chatgpt.com/a", "https://chatgpt.com.ladro.example/a"),
            ("http://localhost/callback", "http://localhost:53124/altro"),
            ("http://localhost/callback", "https://ladro.example/callback"),
        ] {
            assert!(!is_same(declared, asked), "{declared} {asked}")
        }
    }
}
