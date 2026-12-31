//! Calendars and their events.
use super::{invitations::*, *};

/// An .ics as large as the calendars read (`format/received.rs`), plus what writing it in JSON adds.
const MAX_FILE: usize = 3 * 1024 * 1024;

pub(super) fn routes() -> Router<App> {
    let files = Router::new()
        .route("/api/invite/file", post(read_file))
        .route("/api/invite/file/keep", post(keep_file))
        .layer(DefaultBodyLimit::max(MAX_FILE));
    Router::new()
        .merge(files)
        .route("/api/calendars", get(calendars))
        .route("/api/calendars/{id}", put(change_calendar))
        .route("/api/calendar-sources", post(connect_calendar))
        .route("/api/calendar-sources/{id}", delete(disconnect_calendar))
        .route("/api/calendar-sources/{id}/refresh", post(reread_calendar))
        .route("/api/events", get(events).post(create_event).put(change_event))
        .route("/api/events/delete", post(delete_event))
        .route("/api/events/search", get(search_events))
        .route("/api/places", get(search_places))
        .route("/api/invite", get(read_invite).post(keep_invite))
        .route("/api/invite/answer", post(answer_invite))
        .route("/api/message/event", get(propose_event))
}

pub(super) async fn calendars(State(a): State<App>, me: Me) -> ApiResult {
    list_calendars(&a, &me.u.id)
}
pub(super) fn list_calendars(a: &App, u: &str) -> ApiResult {
    let l = a.c.db.calendars(u)?;
    Ok(Json(
        a.c.db
            .sources(u)?
            .iter()
            .map(|f| {
                // The iCal address is a secret: we only tell which server it comes from.
                let host = url::Url::parse(&f.url).ok().and_then(|u| u.host_str().map(String::from));
                json!({
                    "id": f.id,
                    "kind": f.kind,
                    "name": f.name,
                    "host": host,
                    "user": f.user,
                    "calendars": l.iter().filter(|c| c.0.source == f.id).map(|(c, _)| json!({
                        "id": c.id,
                        "name": c.name,
                        "color": c.color,
                        "visible": c.visible,
                        "writable": c.writes,
                    })).collect::<Vec<_>>(),
                })
            })
            .collect(),
    ))
}
#[derive(Deserialize)]
pub(super) struct NewCalendarSource {
    kind: String,
    #[serde(default)]
    name: String,
    url: String,
    #[serde(default)]
    user: String,
    #[serde(default)]
    password: String,
}
pub(super) async fn connect_calendar(
    State(a): State<App>,
    me: Me,
    JsonBody(d): JsonBody<NewCalendarSource>,
) -> ApiResult {
    a.limits
        .attempt(&[(&format!("calendario:{}", me.u.id), 40)])
        .map_err(|_| AppError::Code(429, tr!("Troppi tentativi. Riprova fra qualche minuto.")))?;
    a.c.calendars.connect(&me.u.id, &d.kind, &d.name, &d.url, &d.user, &d.password).await?;
    list_calendars(&a, &me.u.id)
}
pub(super) async fn disconnect_calendar(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    let f = a.c.db.source(&me.u.id, &id)?;
    a.c.db.delete_source(&me.u.id, &id)?;
    // As with mailboxes: the permission doesn't survive, unless something else still needs it.
    if f.kind == Provider::Google.short_code()
        && let Ok(c) = a.c.db.client(Provider::Google).map(|c| c.for_purpose(Purpose::Calendar))
    {
        oauth::forget(&c, &f.user);
        if !a.c.db.same_sign_in(&id, c.who, &f.user)?
            && let Err(e) = oauth::revoke(&c, &f.password).await
        {
            tracing::warn!(error = %e, "accesso ai calendari di Google non revocato")
        }
    }
    list_calendars(&a, &me.u.id)
}
pub(super) async fn reread_calendar(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    a.c.calendars.update(&me.u.id, &id).await?;
    list_calendars(&a, &me.u.id)
}
#[derive(Deserialize)]
pub(super) struct Look {
    name: String,
    color: String,
    visible: bool,
}
pub(super) async fn change_calendar(
    State(a): State<App>,
    me: Me,
    Path(id): Path<String>,
    JsonBody(d): JsonBody<Look>,
) -> ApiResult {
    let n = d.name.trim();
    if n.is_empty() || n.chars().count() > 100 || n.chars().any(char::is_control) {
        return Err(AppError::Data(tr!("Dai un nome al calendario")));
    }
    if d.color.len() != 7 || !d.color.starts_with('#') || !d.color[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(AppError::Data(tr!("Colore non valido")));
    }
    if !a.c.db.change_calendar(&me.u.id, &id, n, &d.color, d.visible)? {
        return Err(AppError::Missing(tr!("Calendario non trovato")));
    }
    list_calendars(&a, &me.u.id)
}
#[derive(Deserialize)]
pub(super) struct Period {
    from: String,
    to: String,
    tz: String,
    /** Nothing on screen yet: what is already known, right away, with `stale`. */
    fast: Option<String>,
}
pub(super) async fn events(State(a): State<App>, me: Me, QueryParams(q): QueryParams<Period>) -> ApiResult {
    let t = |s: &str| from_iso(s).map(|t| t / 1000).ok_or_else(|| AppError::Data(tr!("Periodo non valido")));
    let (from, al) = (t(&q.from)?, t(&q.to)?);
    a.c.db.mark_zone(&me.u.id, &q.tz)?;
    if q.fast.as_deref() == Some("1")
        && let Some(v) = a.c.calendars.ready_events(&me.u.id, from, al, &q.tz)?
    {
        return Ok(Json(v));
    }
    Ok(Json(a.c.calendars.kept_events(&me.u.id, from, al, &q.tz).await?))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct NewEvent {
    calendar_id: String,
    event: crate::calendar::New,
}
pub(super) async fn create_event(State(a): State<App>, me: Me, JsonBody(d): JsonBody<NewEvent>) -> ApiResult {
    Ok(Json(json!({"uid": a.c.create_event(&me.u.id, &d.calendar_id, d.event).await?})))
}
#[derive(Deserialize)]
pub(super) struct EventChange {
    target: crate::caldav::EventRef,
    event: crate::calendar::New,
}
pub(super) async fn change_event(State(a): State<App>, me: Me, JsonBody(d): JsonBody<EventChange>) -> ApiResult {
    a.c.change_event(&me.u.id, &d.target, d.event).await?;
    Ok(Json(json!({"ok": true})))
}
#[derive(Deserialize)]
pub(super) struct EventRemoval {
    target: crate::caldav::EventRef,
    #[serde(default)]
    single: bool,
    tz: String,
}
pub(super) async fn delete_event(State(a): State<App>, me: Me, JsonBody(d): JsonBody<EventRemoval>) -> ApiResult {
    a.c.remove_event(&me.u.id, &d.target, d.single, &d.tz).await?;
    Ok(Json(json!({"ok": true})))
}
#[derive(Deserialize)]
pub(super) struct Words {
    q: String,
    tz: String,
}
pub(super) async fn search_events(State(a): State<App>, me: Me, QueryParams(d): QueryParams<Words>) -> ApiResult {
    if d.q.chars().count() > 200 {
        return Err(AppError::Data(tr!("Richiesta non valida")));
    }
    Ok(Json(a.c.calendars.search(&me.u.id, &d.q, &d.tz).await?))
}
#[derive(Deserialize)]
pub(super) struct Where {
    q: String,
}
/// Places and addresses with these words. `available`: false if the server's manager turned the search off.
pub(super) async fn search_places(State(a): State<App>, me: Me, QueryParams(d): QueryParams<Where>) -> ApiResult {
    a.limits
        .attempt(&[(&format!("luoghi:{}", me.u.id), 300)])
        .map_err(|_| AppError::Code(429, tr!("Troppe richieste. Riprova fra qualche minuto.")))?;
    let places = a.c.places.search(&d.q, crate::language::current().short_code()).await?;
    Ok(Json(json!({"available": a.c.places.available(), "places": places})))
}
