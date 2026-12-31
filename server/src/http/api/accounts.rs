//! Mailboxes, and signing in to them with Google and Microsoft.
use super::*;

pub(super) static COLOR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^#[0-9a-fA-F]{6}$").unwrap());
pub(super) fn check_mailbox(a: &mut Account) -> Outcome<()> {
    static HOST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9.\-:\[\]]{1,253}$").unwrap());
    let no = |m: &str| Err(AppError::Data(m.into()));
    for s in [&mut a.name, &mut a.display_name, &mut a.email, &mut a.imap.host, &mut a.smtp.host] {
        *s = s.trim().to_string()
    }
    if a.name.is_empty() || a.name.chars().count() > 100 {
        return no(&tr!("Dai un nome alla casella"));
    }
    if a.display_name.chars().count() > 200 || a.display_name.chars().any(char::is_control) {
        return no(&tr!("Nome del mittente non valido"));
    }
    if !compose::valid_address(&a.email) && !a.email.ends_with("@localhost") {
        return no(&tr!("Indirizzo email non valido"));
    }
    if !COLOR.is_match(&a.color) {
        return no(&tr!("Colore non valido"));
    }
    for s in [&a.imap, &a.smtp] {
        if !HOST.is_match(&s.host) {
            return no(&tr!("Nome del server non valido"));
        }
        if s.port == 0 || s.user.len() > 320 || s.password.len() > 1024 {
            return no(&tr!("Dati del server non validi"));
        }
    }
    Ok(())
}
pub(super) async fn verify(a: &App, n: &mut Account, old: Option<&Account>) -> Outcome<()> {
    check_mailbox(n)?;
    if n.imap.password.is_empty() {
        n.imap.password = old.map_or(String::new(), |v| v.imap.password.clone())
    }
    if n.smtp.password.is_empty() {
        n.smtp.password = old.map_or(n.imap.password.clone(), |v| v.smtp.password.clone())
    }
    if n.imap.password.is_empty() {
        return Err(AppError::Data(tr!("Serve la password IMAP")));
    }
    // A saved password must not end up on a server other than the one it was given for.
    Imap::connect(&n.imap, a.c.cfg.internal_hosts).await?.sign_out().await;
    // With Microsoft the company may have turned sending off: the connection reports it, it must not block the rest.
    if n.oauth == Some(Provider::Microsoft) {
        return Ok(());
    }
    compose::try_smtp(&n.smtp, a.c.cfg.internal_hosts).await
}
/// With Google and Microsoft you sign in on their site: server and user stay those.
pub(super) fn keep_oauth(n: &mut Account, v: &Account) {
    if v.oauth.is_some() {
        (n.oauth, n.imap, n.smtp) = (v.oauth, v.imap.clone(), v.smtp.clone())
    }
}
/// The saved password is reused only towards the same server: otherwise it must be typed again.
pub(super) fn same_destination(n: &Account, v: &Account) -> Outcome<()> {
    for (n, v) in [(&n.imap, &v.imap), (&n.smtp, &v.smtp)] {
        if n.password.is_empty() && !n.host.trim().eq_ignore_ascii_case(&v.host) {
            return Err(AppError::Data(tr!("Hai cambiato server: scrivi di nuovo la password")));
        }
        if n.password.is_empty() && v.tls != Tls::None && n.tls == Tls::None {
            return Err(AppError::Data(tr!("Senza cifratura la password va scritta di nuovo")));
        }
    }
    Ok(())
}
pub(super) async fn mailboxes(State(a): State<App>, me: Me) -> Outcome<Json<Vec<Account>>> {
    Ok(Json(a.c.db.mailboxes(&me.u.id)?))
}
#[derive(Deserialize)]
pub(super) struct Attempt {
    account: Account,
    id: Option<String>,
}
pub(super) async fn try_mailbox(State(a): State<App>, me: Me, JsonBody(mut p): JsonBody<Attempt>) -> ApiResult {
    let v = p.id.as_ref().map(|i| a.c.db.mailbox(&me.u.id, i)).transpose()?;
    if let Some(v) = &v {
        keep_oauth(&mut p.account, v);
        same_destination(&p.account, v)?
    }
    verify(&a, &mut p.account, v.as_ref()).await?;
    Ok(Json(json!({"ok": true})))
}
#[derive(Deserialize)]
pub(super) struct ToSearch {
    email: String,
}
/// Finds the servers from the address alone. The limit keeps our server from probing others.
pub(super) async fn search_mailbox(State(a): State<App>, me: Me, JsonBody(d): JsonBody<ToSearch>) -> ApiResult {
    if !compose::valid_address(d.email.trim()) || d.email.len() > 320 {
        return Err(AppError::Data(tr!("Indirizzo email non valido")));
    }
    a.limits.attempt(&[(&format!("cerca:{}", me.u.id), 40)]).map_err(|_| {
        AppError::Code(429, tr!("Troppe ricerche. Riprova fra qualche minuto o scrivi i server a mano."))
    })?;
    Ok(Json(json!({"found": crate::discover::search(&d.email, a.c.cfg.fake_search.as_ref()).await?})))
}
pub(super) async fn create_mailbox(
    State(a): State<App>,
    me: Me,
    JsonBody(mut n): JsonBody<Account>,
) -> Outcome<Json<Account>> {
    a.c.db.slot_per_mailbox(&me.u.id)?;
    verify(&a, &mut n, None).await?;
    let n = a.c.db.save_mailbox(&me.u.id, &n)?;
    a.c.guards(&me.u.id);
    Ok(Json(n))
}
pub(super) async fn change_mailbox(
    State(a): State<App>,
    me: Me,
    Path(id): Path<String>,
    JsonBody(mut n): JsonBody<Account>,
) -> Outcome<Json<Account>> {
    let v = a.c.db.mailbox(&me.u.id, &id)?;
    keep_oauth(&mut n, &v);
    same_destination(&n, &v)?;
    verify(&a, &mut n, Some(&v)).await?;
    n.id = id;
    let n = a.c.db.save_mailbox(&me.u.id, &n)?;
    // Another mailbox under the same name: what was kept isn't its mail.
    if (&n.imap.host, &n.imap.user) != (&v.imap.host, &v.imap.user) {
        a.c.mail.empty_mailbox(&n.id)
    }
    a.c.mailbox_changed(&me.u.id, &n.id);
    Ok(Json(n))
}

pub(super) fn service(s: &str) -> Outcome<Provider> {
    Provider::from(s).ok_or_else(|| AppError::Missing(tr!("Non trovato")))
}
pub(super) fn return_address(a: &App, who: Provider) -> String {
    a.c.cfg.base.join(&format!("/auth/{}/ritorno", who.short_code())).expect("indirizzo").into()
}
/// Which apps are used to sign in with Google and Microsoft: only those who manage the server set them. The secret never comes back.
pub(super) async fn server_sign_ins(State(a): State<App>, me: Me) -> ApiResult {
    crate::users::managers_only(&a, &me)?;
    let enabled = a.c.db.enabled();
    Ok(Json(json!([Provider::Google, Provider::Microsoft].map(|c| {
        let x = enabled.get(&c);
        json!({
            "provider": c,
            "clientId": x.map(|x| &x.0),
            "fixed": x.is_some_and(|x| x.1),
            "redirect": return_address(&a, c),
        })
    }))))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct NewSignIn {
    client_id: String,
    #[serde(default)]
    secret: String,
}
pub(super) async fn enable_sign_in(
    State(a): State<App>,
    me: Me,
    Path(who): Path<String>,
    JsonBody(d): JsonBody<NewSignIn>,
) -> ApiResult {
    crate::users::managers_only(&a, &me)?;
    let who = service(&who)?;
    let (mut id, secret) = (d.client_id.trim().to_string(), d.secret.trim());
    if who == Provider::Microsoft {
        id = id.to_lowercase()
    }
    if !who.validate(&id, secret) {
        return Err(AppError::Data(match who {
            Provider::Google => {
                tr!("ID client o segreto non validi: prendili dal file JSON di un client \"Applicazione web\"")
            }
            Provider::Microsoft => tr!("L'ID applicazione ha questa forma: 00000000-0000-0000-0000-000000000000"),
        }));
    }
    a.c.db.set_sign_in(who, Some((&id, secret)))?;
    tracing::info!("accesso con {} acceso dalle impostazioni", who.name());
    server_sign_ins(State(a), me).await
}
pub(super) async fn disable_sign_in(State(a): State<App>, me: Me, Path(who): Path<String>) -> ApiResult {
    crate::users::managers_only(&a, &me)?;
    a.c.db.set_sign_in(service(&who)?, None)?;
    server_sign_ins(State(a), me).await
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OauthStart {
    #[serde(default)]
    email: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    color: String,
    /** The calendars instead of the mail. */
    #[serde(default)]
    calendar: bool,
    /** Drive or OneDrive. */
    #[serde(default)]
    files: bool,
}
pub(super) async fn oauth_sign_in(
    State(a): State<App>,
    me: Me,
    Path(who): Path<String>,
    JsonBody(d): JsonBody<OauthStart>,
) -> ApiResult {
    let who = service(&who)?;
    let usage = if d.files {
        Purpose::File
    } else if d.calendar {
        Purpose::Calendar
    } else {
        Purpose::Mail
    };
    if d.calendar && who != Provider::Google {
        return Err(AppError::Data(tr!("Tipo di calendario non valido")));
    }
    let c = a.c.db.client(who)?.for_purpose(usage);
    if d.email.len() > 320 {
        return Err(AppError::Data(tr!("Indirizzo email non valido")));
    }
    if usage == Purpose::Mail && (d.display_name.len() > 400 || !COLOR.is_match(&d.color)) {
        return Err(AppError::Data(tr!("Nome o colore non validi")));
    }
    let (id, verify) = if usage != Purpose::Mail {
        a.oauth.begin(who, usage, &me.u.id, "", "")
    } else {
        a.oauth.begin(who, usage, &me.u.id, &d.color, d.display_name.trim())
    };
    Ok(Json(
        json!({"id": id, "url": oauth::sign_in_address(&c, &return_address(&a, who), &id, &verify, d.email.trim())}),
    ))
}
pub(super) async fn oauth_state(State(a): State<App>, me: Me, Path((who, id)): Path<(String, String)>) -> ApiResult {
    Ok(Json(match a.oauth.state(service(&who)?, &id, &me.u.id) {
        Some(oauth::Status::Wait) => json!({"state": "wait"}),
        Some(oauth::Status::Done(c, notice)) => json!({"state": "done", "accountId": c, "warning": notice}),
        Some(oauth::Status::AppError(e)) => json!({"state": "error", "error": e}),
        None => json!({"state": "error", "error": tr!("È passato troppo tempo: ricomincia")}),
    }))
}
/// `body` is already HTML: text coming from outside must be escaped first.
pub(super) fn small_page(title: &str, body: &str, code: StatusCode) -> Response {
    (
        code,
        axum::response::Html(format!(
            "<!doctype html><html lang=\"{}\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><meta name=\"color-scheme\" content=\"light dark\"><title>Posta</title><body style=\"font:17px/1.5 system-ui;max-width:26em;margin:18vh auto;padding:0 1.5em\"><h1 style=\"font-size:1.5em\">{title}</h1>{body}</body></html>",
            language::current().short_code()
        )),
    )
        .into_response()
}
#[derive(Deserialize)]
pub(super) struct OauthCallback {
    #[serde(default)]
    state: String,
    #[serde(default)]
    code: String,
    #[serde(default)]
    error: String,
    #[serde(default)]
    error_description: String,
}
/// The browser returns from Google or Microsoft. It may not be the browser running Posta (the apps open the system
/// one): `state` tells who started; it is random, tied to the user, valid once and for a few minutes.
/// `confirmed`: already answered the question "whose Posta is this?".
pub(super) async fn return_url(
    a: App,
    who: Provider,
    ip: String,
    h: HeaderMap,
    d: OauthCallback,
    confirmed: bool,
) -> Response {
    let text = |t: &str| format!("<p>{}</p>", crate::sanitize::escape_text(t));
    let Some((user, usage)) = a.oauth.peek(who, &d.state) else {
        return small_page(
            &tr!("Accesso non valido"),
            &text(&tr!("È scaduto o è già stato usato. Torna in Posta e ricomincia.")),
            StatusCode::BAD_REQUEST,
        );
    };
    let here = match auth::from_cookie(&a, &h, &ip) {
        Ok(q) => q.map(|q| q.1.id),
        Err(e) => return e.into_response(),
    };
    // Another Posta user could have sent their link to someone to grab that person's mailbox. If the
    // browser doesn't say who it is, and the server has more than one person, we ask before using the code.
    if here.is_none() && !confirmed && d.error.is_empty() && !d.code.is_empty() {
        let name = match a.c.db.how_many_users() {
            Ok(1) => None,
            Ok(_) => match a.c.db.user(&user) {
                Ok(u) => Some(u.map_or(String::new(), |u| u.username)),
                Err(e) => return e.into_response(),
            },
            Err(e) => return e.into_response(),
        };
        if let Some(name) = name {
            let s = crate::sanitize::escape_text;
            let of = format!("<b>{}</b>", s(&name));
            let question = match usage {
                Purpose::Mail => tr!(
                    "Stai per dare la tua casella {0} alla Posta di {1}, che potrà leggere e inviare al posto tuo. Continua solo se sei tu.",
                    who.name(),
                    of
                ),
                Purpose::Calendar => tr!(
                    "Stai per dare i tuoi calendari {0} alla Posta di {1}, che potrà leggerli e cambiarli al posto tuo. Continua solo se sei tu.",
                    who.name(),
                    of
                ),
                Purpose::File => tr!(
                    "Stai per collegare il tuo {0} alla Posta di {1}, che potrà caricarci file al posto tuo. Continua solo se sei tu.",
                    who.disk(),
                    of
                ),
            };
            return small_page(
                &tr!("Di chi è questa Posta?"),
                &format!(
                    "<p>{}</p><form method=\"post\" action=\"/auth/{}/ritorno\"><input type=\"hidden\" name=\"state\" value=\"{}\"><input type=\"hidden\" name=\"code\" value=\"{}\"><button style=\"font:inherit;padding:.6em 1.2em\">{}</button></form><p>{}</p>",
                    question,
                    who.short_code(),
                    s(&d.state),
                    s(&d.code),
                    tr!("Sono io, collega"),
                    tr!("Se non sei tu, chiudi questa pagina.")
                ),
                StatusCode::OK,
            );
        }
    }
    let Some(r) = a.oauth.consume(who, &d.state) else {
        return small_page(
            &tr!("Accesso non valido"),
            &text(&tr!("È già stato usato. Torna in Posta e ricomincia.")),
            StatusCode::BAD_REQUEST,
        );
    };
    let outcome = async {
        if here.is_some_and(|q| q != r.user) {
            return Err(AppError::Data(tr!("In questo browser è entrato un altro utente di Posta")));
        }
        if !d.error.is_empty() || d.code.is_empty() || d.code.len() > 8192 {
            return Err(AppError::Data(oauth::explain(
                who,
                usage,
                if d.error.is_empty() { "access_denied" } else { &d.error },
                &d.error_description,
            )));
        }
        match r.usage {
            Purpose::Mail => connect_oauth(&a, who, &r, &d.code).await,
            Purpose::Calendar => connect_calendars(&a, who, &r, &d.code).await,
            Purpose::File => {
                crate::drives::connect(&a.c.db, &r.user, who, &d.code, &r.verify, &return_address(&a, who))
                    .await
                    .map(|email| (String::new(), email, None))
            }
        }
    }
    .await;
    match outcome {
        Ok((id, email, notice)) => {
            let t = match &notice {
                _ if usage == Purpose::File => {
                    tr!("{0} di {1} è collegato a Posta. Puoi chiudere questa pagina.", who.disk(), email)
                }
                _ if usage == Purpose::Calendar => {
                    tr!("I calendari di {0} sono in Posta. Puoi chiudere questa pagina.", email)
                }
                None => tr!("{0} è in Posta. Puoi chiudere questa pagina.", email),
                Some(x) => tr!("{0} è in Posta. Puoi chiudere questa pagina. Attenzione: {1}.", email, x),
            };
            a.oauth.set_status(&d.state, oauth::Status::Done(id, notice));
            small_page(
                &if usage == Purpose::File {
                    tr!("Spazio collegato")
                } else if usage == Purpose::Calendar {
                    tr!("Calendari collegati")
                } else {
                    tr!("Casella collegata")
                },
                &text(&t),
                StatusCode::OK,
            )
        }
        Err(e) => {
            let m = if let AppError::Internal(m) = &e {
                tracing::error!(error = %m, "accesso con {}", who.name());
                tr!("Errore interno")
            } else {
                e.to_string()
            };
            a.oauth.set_status(&d.state, oauth::Status::AppError(m.clone()));
            small_page(&tr!("Non è andata"), &text(&tr!("{0}. Torna in Posta e riprova.", m)), StatusCode::BAD_REQUEST)
        }
    }
}
pub(super) async fn connect_calendars(
    a: &App,
    who: Provider,
    r: &oauth::Callback,
    code: &str,
) -> Outcome<(String, String, Option<String>)> {
    let g = oauth::exchange_code(&a.c.db.client(who)?.for_purpose(r.usage), code, &r.verify, &return_address(a, who))
        .await?;
    a.c.calendars.connect_google(&r.user, &g.email, &g.renewal).await?;
    Ok((String::new(), g.email, None))
}
/// (mailbox, address, warning)
pub(super) async fn connect_oauth(
    a: &App,
    who: Provider,
    r: &oauth::Callback,
    code: &str,
) -> Outcome<(String, String, Option<String>)> {
    let c = a.c.db.client(who)?;
    let g = oauth::exchange_code(&c, code, &r.verify, &return_address(a, who)).await?;
    let (mut imap, mut smtp) = oauth::server(who, &g.user, g.personal, c.fake.as_ref());
    for s in [&mut imap, &mut smtp] {
        (s.password, s.oauth) = (g.renewal.clone(), Some(c.clone()))
    }
    oauth::forget_token(&imap);
    let mailboxes = a.c.db.mailboxes(&r.user)?;
    // The same mailbox already connected, even with a password, keeps name, colour and settings. The same address isn't
    // enough: a Microsoft account can be opened with a Gmail address, and those are two different mailboxes.
    let old = mailboxes
        .iter()
        .find(|x| x.oauth == Some(who) && x.imap.user.eq_ignore_ascii_case(&g.user))
        .or(mailboxes.iter().find(|x| {
            x.oauth.is_none()
                && x.imap.host.eq_ignore_ascii_case(&imap.host)
                && [&g.email, &g.user].iter().any(|e| x.email.eq_ignore_ascii_case(e))
        }))
        .cloned();
    if old.is_none() {
        a.c.db.slot_per_mailbox(&r.user)?
    }
    let already = old.as_ref().is_some_and(|v| v.oauth == Some(who));
    let before = old.as_ref().map(|v| (v.imap.host.clone(), v.imap.user.clone()));
    let mut n = old.unwrap_or(Account {
        id: String::new(),
        name: g.email.clone(),
        display_name: r.name.clone(),
        email: g.email.clone(),
        color: r.color.clone(),
        imap: imap.clone(),
        smtp: smtp.clone(),
        append_sent: false,
        oauth: Some(who),
    });
    // Gmail and Outlook.com put sent messages in Sent by themselves, Microsoft 365 doesn't.
    if !already {
        n.append_sent = who == Provider::Microsoft && !g.personal
    }
    (n.imap, n.smtp, n.oauth) = (imap, smtp, Some(who));
    check_mailbox(&mut n)?;
    Imap::connect(&n.imap, a.c.cfg.internal_hosts).await?.sign_out().await;
    // In companies sending from mail programs is often off: the mailbox can be read all the same.
    let notice = match compose::try_smtp(&n.smtp, a.c.cfg.internal_hosts).await {
        Ok(()) => None,
        Err(e @ AppError::Internal(_)) => return Err(e),
        Err(e) => Some(tr!("per ora si può solo leggere, l'invio non funziona ({0})", e)),
    };
    let new = n.id.is_empty();
    let n = a.c.db.save_mailbox(&r.user, &n)?;
    if before.is_some_and(|p| p != (n.imap.host.clone(), n.imap.user.clone())) {
        a.c.mail.empty_mailbox(&n.id)
    }
    if new {
        a.c.guards(&r.user)
    } else {
        a.c.mailbox_changed(&r.user, &n.id)
    }
    Ok((n.id, n.email, notice))
}

pub(super) async fn delete_mailbox(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    // If the server is no longer connected to Google the token can't be revoked: the mailbox is removed all the same.
    let v = a.c.db.mailbox(&me.u.id, &id).ok();
    if !a.c.db.delete_mailbox(&me.u.id, &id)? {
        return Err(match a.c.db.how_many_outgoing(&me.u.id, &id)? {
            0 => AppError::Missing(tr!("Casella non trovata")),
            n => AppError::Code(
                409,
                if n == 1 {
                    tr!(
                        "Questa casella ha ancora un messaggio in uscita. Apri \"In uscita\" e spedisci, riporta in Bozze o elimina, poi riprova."
                    )
                } else {
                    tr!(
                        "Questa casella ha ancora {0} messaggi in uscita. Apri \"In uscita\" e spedisci, riporta in Bozze o elimina, poi riprova.",
                        n
                    )
                },
            ),
        });
    }
    a.c.mailbox_changed(&me.u.id, &id);
    a.c.mail.empty_mailbox(&id);
    let mut p = me.u.preferences.clone();
    if p.account_sounds.remove(&id).is_some() {
        a.c.db.save_preferences(&me.u.id, &p)?
    }
    // The permission must not outlive the mailbox. If Google doesn't answer it is removed on its site: the token is gone from here.
    if let Some((v, c)) = v.as_ref().and_then(|v| Some((v, v.imap.oauth.as_ref()?))) {
        oauth::forget_token(&v.imap);
        if !a.c.db.same_sign_in(&id, c.who, &v.email)? {
            if let Err(e) = oauth::revoke(c, &v.imap.password).await {
                tracing::warn!(error = %e, "accesso con {} non revocato", c.who.name())
            }
        }
    }
    Ok(Json(json!({"ok": true})))
}
