//! The description of the API, who I am, preferences, searches, rules, categories, notifications, trusted domains.
use super::*;

#[derive(Deserialize)]
pub(super) struct InLanguage {
    lang: Option<String>,
}
/// This list of routes, explained (OpenAPI). Written by server/api-docs, which has only two languages: German reads the English one.
pub(super) async fn description(_: Me, QueryParams(d): QueryParams<InLanguage>) -> Response {
    let l = d.lang.as_deref().and_then(Language::from).unwrap_or_else(language::current);
    let text = if l == Language::It { include_str!("../openapi/it.json") } else { include_str!("../openapi/en.json") };
    (
        [(header::CONTENT_TYPE, "application/json")],
        text.replacen("\"version\": \"latest\"", concat!("\"version\": \"", env!("CARGO_PKG_VERSION"), "\""), 1),
    )
        .into_response()
}

pub(super) async fn me(State(a): State<App>, me: Me, h: HeaderMap) -> ApiResult {
    // Alerts speak the language of the last device Posta was opened on.
    if let Some(l) = Language::declared(&h).filter(|l| *l != me.u.language) {
        a.c.db.save_language(&me.u.id, l)?;
    }
    let (enabled, role) = (a.c.db.enabled(), a.c.db.role(&me.u.id)?);
    let s = |port: u16, tls: &str| json!({"host": "", "port": port, "tls": tls, "user": ""});
    Ok(Json(json!({
        "id": me.u.id,
        "name": me.u.username,
        "email": "",
        "preferences": me.u.preferences,
        "hasPassword": a.c.db.user_hash(&me.u.id)?.is_some(),
        "twoFactor": me.u.totp,
        "version": env!("CARGO_PKG_VERSION"),
        "oauth": Vec::from_iter([Provider::Google, Provider::Microsoft].into_iter().filter(|c| enabled.contains_key(c))),
        "manager": role >= crate::users::Role::Manager,
        "role": role,
        "accountDefaults": {
            "name": "",
            "displayName": "",
            "email": "",
            "imap": s(993, "tls"),
            "smtp": s(465, "tls"),
            "password": false,
        },
    })))
}
/// Preferences that stay as they were when missing: the apps older than them don't send them.
const REMAIN: [&str; 7] = [
    "mailAlerts",
    "calendarAlerts",
    "inviteTarget",
    "signatureUse",
    "accountSounds",
    "assistantDirect",
    "imagesEverywhere",
];
pub(super) async fn preferences(
    State(a): State<App>,
    me: Me,
    JsonBody(mut merged): JsonBody<serde_json::Map<String, Value>>,
) -> Outcome<Json<Preferences>> {
    let before = json!(me.u.preferences);
    let knows_signatures = merged.get("signatureUse").is_some_and(|x| !x.is_null());
    for name in REMAIN {
        if merged.get(name).is_none_or(Value::is_null) {
            merged.insert(name.into(), before[name].clone());
        }
    }
    let mut p: Preferences = serde_json::from_value(Value::Object(merged))
        .ok()
        .filter(Preferences::valid)
        .ok_or_else(|| AppError::Data(tr!("Preferenze non valide")))?;
    if knows_signatures {
        signatures::fill_texts(&a, &me.u.id, &mut p)?
    } else {
        signatures::from_app(&a, &me.u.id, &me.u.preferences, &mut p)?
    }
    a.c.db.save_preferences(&me.u.id, &p)?;
    if p.calendar_alerts != me.u.preferences.calendar_alerts {
        a.c.calendars.moved(&me.u.id)
    }
    Ok(Json(p))
}
#[derive(Deserialize)]
pub(super) struct Sound {
    /** Empty: the one of the device. */
    sound: String,
}
/// On its own, and not with all the preferences: it is also asked for by whoever has just added the mailbox.
pub(super) async fn account_sound(
    State(a): State<App>,
    me: Me,
    Path(id): Path<String>,
    JsonBody(x): JsonBody<Sound>,
) -> Outcome<Json<Preferences>> {
    a.c.db.must_own(&me.u.id, &id)?;
    let mut p = me.u.preferences.clone();
    if !crate::sounds::choose(&mut p.account_sounds, &id, &x.sound) {
        return Err(AppError::Data(tr!("Suono non valido")));
    }
    a.c.db.save_preferences(&me.u.id, &p)?;
    a.c.event(&me.u.id, json!({"type": "settings"}));
    Ok(Json(p))
}
#[derive(Deserialize)]
pub(super) struct Correction {
    address: String,
    category: Option<Category>,
    /** The message it was said of, to learn from that one too. */
    #[serde(default)]
    message: Option<Ref>,
}
pub(super) async fn category(State(a): State<App>, me: Me, JsonBody(c): JsonBody<Correction>) -> ApiResult {
    if !compose::valid_address(&c.address) {
        return Err(AppError::Data(tr!("Indirizzo non valido")));
    }
    if let Some(r) = &c.message {
        valid_reference(r)?;
        a.c.db.must_own(&me.u.id, &r.account_id)?
    }
    a.c.db.set_category(&me.u.id, &c.address.to_lowercase(), c.category)?;
    // The model learns by itself; a slow mailbox doesn't keep the user waiting.
    let job = tokio::spawn(learn_correction(a, me.u.id, c));
    let _ = tokio::time::timeout(Duration::from_secs(3), job).await;
    Ok(Json(json!({"ok": true})))
}
/// Teaches the model a correction, next to the mail that is there.
async fn learn_correction(a: App, user: String, c: Correction) {
    const HOW_MANY: usize = 150;
    let job = async {
        let mut mail = vec![];
        if c.category.is_some() {
            if let Some(r) = &c.message {
                mail.extend(a.c.mail.summaries(&user, r, &[r.uid]).await?)
            }
            let l = a.c.db.mailboxes(&user)?;
            let all = l.iter().map(|m| a.c.mail.examples(&user, &m.id, "INBOX", HOW_MANY, true));
            for x in futures::future::join_all(all).await {
                mail.extend(x.unwrap_or_default())
            }
        }
        crate::corrections::learn_sender(&a.c.db, &user, &c.address, c.category, &mail)
    };
    match tokio::time::timeout(Duration::from_secs(60), job).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => tracing::info!(error = %e, "correzione non imparata"),
        Err(_) => tracing::info!("correzione non imparata: casella troppo lenta"),
    }
}

pub(super) async fn searches(State(a): State<App>, me: Me) -> ApiResult {
    Ok(Json(json!(a.c.db.searches(&me.u.id)?)))
}
#[derive(Deserialize)]
pub(super) struct SearchQuery {
    #[serde(default)]
    q: Option<String>,
}
pub(super) async fn remember_search(State(a): State<App>, me: Me, JsonBody(x): JsonBody<SearchQuery>) -> ApiResult {
    Ok(Json(json!(a.c.db.remember_search(&me.u.id, x.q.as_deref().unwrap_or_default())?)))
}
/// Without `q`, all of them.
pub(super) async fn remove_search(State(a): State<App>, me: Me, JsonBody(x): JsonBody<SearchQuery>) -> ApiResult {
    Ok(Json(json!(a.c.db.remove_search(&me.u.id, x.q.as_deref())?)))
}
pub(super) async fn rules(State(a): State<App>, me: Me) -> ApiResult {
    Ok(Json(json!(a.c.db.rules(&me.u.id)?)))
}
#[derive(Deserialize)]
pub(super) struct NewRule {
    #[serde(flatten)]
    rule: crate::rules::Rule,
    /** Also on the latest messages already there. */
    #[serde(default)]
    existing: bool,
}
pub(super) async fn add_rule(State(a): State<App>, me: Me, JsonBody(x): JsonBody<NewRule>) -> ApiResult {
    let mut r =
        x.rule.clean().ok_or_else(|| AppError::Data(tr!("Scrivi da 1 a 10 parole o frasi, di almeno 2 lettere")))?;
    if a.c.db.rules(&me.u.id)?.len() >= crate::rules::MAX_RULES {
        return Err(AppError::Data(tr!("Al massimo 100 regole")));
    }
    r.id = crypto::new_id();
    let (n, mute) = a.c.new_rule(&me.u.id, &r, x.existing).await?;
    Ok(Json(json!({"rules": a.c.db.rules(&me.u.id)?, "starred": n, "unreachable": mute})))
}
pub(super) async fn remove_rule(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    a.c.db.remove_rule(&me.u.id, &id)?;
    Ok(Json(json!(a.c.db.rules(&me.u.id)?)))
}
pub(super) async fn topics(State(a): State<App>, me: Me) -> ApiResult {
    Ok(Json(a.c.mail.topics_of(&me.u.id).await?))
}
#[derive(Deserialize)]
pub(super) struct WrittenTopic {
    name: String,
    #[serde(default)]
    rules: Vec<crate::rules::Rule>,
}
pub(super) async fn new_topic(State(a): State<App>, me: Me, JsonBody(x): JsonBody<WrittenTopic>) -> ApiResult {
    Ok(Json(a.c.mail.new_topic(&me.u.id, x.name, x.rules).await?))
}
pub(super) async fn changed_topic(
    State(a): State<App>,
    me: Me,
    Path(id): Path<String>,
    JsonBody(x): JsonBody<WrittenTopic>,
) -> ApiResult {
    Ok(Json(a.c.mail.changed_topic(&me.u.id, &id, x.name, x.rules).await?))
}
pub(super) async fn remove_topic(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    Ok(Json(a.c.mail.remove_topic(&me.u.id, &id).await?))
}
#[derive(Deserialize)]
pub(super) struct Enabled {
    on: bool,
}
/// `on`: whether the category shows in the menu.
pub(super) async fn topic_in_menu(
    State(a): State<App>,
    me: Me,
    Path(id): Path<String>,
    JsonBody(x): JsonBody<Enabled>,
) -> ApiResult {
    Ok(Json(a.c.mail.topic_in_menu(&me.u.id, &id, x.on).await?))
}
pub(super) async fn enabled_topics(State(a): State<App>, me: Me, JsonBody(x): JsonBody<Enabled>) -> ApiResult {
    Ok(Json(a.c.mail.enabled_topics(&me.u.id, x.on).await?))
}
pub(super) async fn default_topics(State(a): State<App>, me: Me) -> ApiResult {
    Ok(Json(a.c.mail.default_topics(&me.u.id).await?))
}
#[derive(Deserialize)]
pub(super) struct TopicChoice {
    messages: Vec<Ref>,
    topic: Option<String>,
    /** Everything from that sender, from now on. */
    #[serde(default)]
    sender: bool,
}
pub(super) async fn told_topic(State(a): State<App>, me: Me, JsonBody(x): JsonBody<TopicChoice>) -> ApiResult {
    Ok(Json(a.c.mail.told_topic(&me.u.id, &x.messages, x.topic, x.sender).await?))
}
pub(super) async fn unread_stars(State(a): State<App>, me: Me) -> ApiResult {
    let c: Vec<String> = a.c.db.mailboxes(&me.u.id)?.into_iter().map(|c| c.id).collect();
    Ok(Json(json!({"unread": a.c.mail.unread_stars(&me.u.id, &c).await})))
}

pub(super) async fn push_key(State(a): State<App>, _: Me) -> Json<Value> {
    Json(json!({"publicKey": a.c.push.publish}))
}
pub(super) async fn subscribe(State(a): State<App>, me: Me, JsonBody(i): JsonBody<PushSubscription>) -> ApiResult {
    let u = push::address(&i.endpoint)?;
    if i.endpoint.len() > 2000 || !push::valid_keys(&i.keys) {
        return Err(AppError::Data(tr!("Iscrizione alle notifiche non valida")));
    }
    if a.c.cfg.fake_push.is_none() {
        crate::network::resolve(u.host_str().unwrap_or(""), 443, false)
            .await
            .map_err(|_| AppError::Data(tr!("Servizio di notifiche non raggiungibile")))?;
    }
    // The first subscription starts from now: no alerts for mail that already arrived.
    if a.c.db.subscriptions(&me.u.id)?.is_empty() {
        a.c.db.forget_marks(&me.u.id)?
    }
    a.c.db.add_subscription(&me.u.id, &me.session, &i)?;
    // Starting over: every watcher sets its mark right away.
    for c in a.c.db.mailboxes(&me.u.id)? {
        if a.c.db.arrivals_marker(&c.id)?.is_none() {
            a.c.mailbox_changed(&me.u.id, &c.id)
        }
    }
    Ok(Json(json!({"ok": true})))
}
#[derive(Deserialize)]
pub(super) struct Endpoint {
    endpoint: String,
}
pub(super) async fn unsubscribe_from(State(a): State<App>, me: Me, JsonBody(p): JsonBody<Endpoint>) -> ApiResult {
    a.c.db.remove_subscription(&me.u.id, &p.endpoint)?;
    a.c.guards(&me.u.id);
    Ok(Json(json!({"ok": true})))
}
pub(super) async fn try_push(State(a): State<App>, me: Me) -> Json<Value> {
    Json(json!({
        "delivered": a.c.push_to(&me.u.id, &json!({
            "title": "Posta",
            "body": tr!("Le notifiche funzionano su questo dispositivo."),
            "tag": "test",
            "url": "/",
        }), 300, true).await,
    }))
}

pub(super) fn list_domains(a: &App, u: &str) -> ApiResult {
    Ok(Json(a.c.db.domains(u)?.iter().map(|d| msg::domain_seen(d)).collect()))
}
pub(super) fn good_domain(s: &str) -> Outcome<String> {
    msg::normal_domain(s).ok_or_else(|| AppError::Data(tr!("Dominio non valido")))
}
pub(super) async fn domains(State(a): State<App>, me: Me) -> ApiResult {
    list_domains(&a, &me.u.id)
}
#[derive(Deserialize)]
pub(super) struct Domain {
    domain: String,
}
pub(super) async fn add_domain(State(a): State<App>, me: Me, JsonBody(d): JsonBody<Domain>) -> ApiResult {
    let d = good_domain(&d.domain)?;
    if a.c.db.domains(&me.u.id)?.len() >= 500 {
        return Err(AppError::Data(tr!("Al massimo 500 domini")));
    }
    a.c.db.add_domain(&me.u.id, &d)?;
    list_domains(&a, &me.u.id)
}
pub(super) async fn remove_domain(State(a): State<App>, me: Me, Path(d): Path<String>) -> ApiResult {
    if !a.c.db.remove_domain(&me.u.id, &good_domain(&d)?)? {
        return Err(AppError::Missing(tr!("Dominio non in elenco")));
    }
    list_domains(&a, &me.u.id)
}
/// Who may know when their messages are opened: addresses or domains.
pub(super) fn pixel_list(a: &App, u: &str) -> ApiResult {
    Ok(Json(a.c.db.allowed_pixels(u)?.into()))
}
pub(super) fn good_sender(s: &str) -> Outcome<String> {
    msg::normal_sender(s).ok_or_else(|| AppError::Data(tr!("Indirizzo o dominio non valido")))
}
pub(super) async fn allowed_pixels(State(a): State<App>, me: Me) -> ApiResult {
    pixel_list(&a, &me.u.id)
}
#[derive(Deserialize)]
pub(super) struct SenderOnly {
    who: String,
}
pub(super) async fn allow_pixels(State(a): State<App>, me: Me, JsonBody(d): JsonBody<SenderOnly>) -> ApiResult {
    let who = good_sender(&d.who)?;
    if a.c.db.allowed_pixels(&me.u.id)?.len() >= 500 {
        return Err(AppError::Data(tr!("Al massimo 500 domini")));
    }
    a.c.db.allow_pixels(&me.u.id, &who)?;
    pixel_list(&a, &me.u.id)
}
pub(super) async fn forbid_pixels(State(a): State<App>, me: Me, Path(d): Path<String>) -> ApiResult {
    a.c.db.forbid_pixels(&me.u.id, &good_sender(&d)?)?;
    pixel_list(&a, &me.u.id)
}
