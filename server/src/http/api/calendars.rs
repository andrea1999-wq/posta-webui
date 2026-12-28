//! Calendars and their events.
use super::{invitations::*, *};

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/api/calendars", get(calendari)).route("/api/calendars/{id}", put(cambia_calendario))
        .route("/api/calendar-sources", post(collega_calendario)).route("/api/calendar-sources/{id}", delete(scollega_calendario)).route("/api/calendar-sources/{id}/refresh", post(rileggi_calendario))
        .route("/api/events", get(eventi).post(crea_evento).put(cambia_evento)).route("/api/events/delete", post(elimina_evento)).route("/api/events/search", get(search_events))
        .route("/api/places", get(search_places))
        .route("/api/invite", get(read_invite).post(keep_invite)).route("/api/invite/answer", post(answer_invite)).route("/api/message/event", get(propose_event))
}

pub(super) async fn calendari(State(a): State<App>, io: Io) -> Risposta { elenco_calendari(&a, &io.u.id) }
pub(super) fn elenco_calendari(a: &App, u: &str) -> Risposta {
    let l = a.c.db.calendari(u)?;
    Ok(Json(a.c.db.fonti(u)?.iter().map(|f| {
        // The iCal address is a secret: we only tell which server it comes from.
        let host = url::Url::parse(&f.url).ok().and_then(|u| u.host_str().map(String::from));
        json!({"id": f.id, "kind": f.tipo, "name": f.nome, "host": host, "user": f.utente, "calendars": l.iter().filter(|c| c.0.fonte == f.id).map(|(c, _)| json!({"id": c.id, "name": c.nome, "color": c.colore, "visible": c.visibile, "writable": c.scrive})).collect::<Vec<_>>()})
    }).collect()))
}
#[derive(Deserialize)]
pub(super) struct NuovaFonte { kind: String, #[serde(default)] name: String, url: String, #[serde(default)] user: String, #[serde(default)] password: String }
pub(super) async fn collega_calendario(State(a): State<App>, io: Io, Corpo(d): Corpo<NuovaFonte>) -> Risposta {
    a.limiti.prova(&[(&format!("calendario:{}", io.u.id), 40)]).map_err(|_| Errore::Codice(429, tr!("Troppi tentativi. Riprova fra qualche minuto.")))?;
    a.c.calendari.collega(&io.u.id, &d.kind, &d.name, &d.url, &d.user, &d.password).await?;
    elenco_calendari(&a, &io.u.id)
}
pub(super) async fn scollega_calendario(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    let f = a.c.db.fonte(&io.u.id, &id)?;
    a.c.db.elimina_fonte(&io.u.id, &id)?;
    // As with mailboxes: the permission doesn't survive, unless something else still needs it.
    if f.tipo == Chi::Google.sigla() && let Ok(c) = a.c.db.cliente(Chi::Google).map(|c| c.per(Scopo::Calendario)) {
        oauth::dimentica(&c, &f.utente);
        if !a.c.db.stesso_accesso(&id, c.chi, &f.utente)? && let Err(e) = oauth::revoca(&c, &f.password).await { tracing::warn!(errore = %e, "accesso ai calendari di Google non revocato") }
    }
    elenco_calendari(&a, &io.u.id)
}
pub(super) async fn rileggi_calendario(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta { a.c.calendari.aggiorna(&io.u.id, &id).await?; elenco_calendari(&a, &io.u.id) }
#[derive(Deserialize)]
pub(super) struct Aspetto { name: String, color: String, visible: bool }
pub(super) async fn cambia_calendario(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(d): Corpo<Aspetto>) -> Risposta {
    let n = d.name.trim();
    if n.is_empty() || n.chars().count() > 100 || n.chars().any(char::is_control) { return Err(Errore::Dati(tr!("Dai un nome al calendario"))) }
    if d.color.len() != 7 || !d.color.starts_with('#') || !d.color[1..].bytes().all(|b| b.is_ascii_hexdigit()) { return Err(Errore::Dati(tr!("Colore non valido"))) }
    if !a.c.db.cambia_calendario(&io.u.id, &id, n, &d.color, d.visible)? { return Err(Errore::Assente(tr!("Calendario non trovato"))) }
    elenco_calendari(&a, &io.u.id)
}
#[derive(Deserialize)]
pub(super) struct Periodo { from: String, to: String, tz: String, /** Nothing on screen yet: what is already known, right away, with `stale`. */ fast: Option<String> }
pub(super) async fn eventi(State(a): State<App>, io: Io, Domanda(q): Domanda<Periodo>) -> Risposta {
    let t = |s: &str| da_iso(s).map(|t| t / 1000).ok_or_else(|| Errore::Dati(tr!("Periodo non valido")));
    let (da, al) = (t(&q.from)?, t(&q.to)?);
    a.c.db.segna_fuso(&io.u.id, &q.tz)?;
    if q.fast.as_deref() == Some("1") && let Some(v) = a.c.calendari.eventi_pronti(&io.u.id, da, al, &q.tz)? { return Ok(Json(v)) }
    Ok(Json(a.c.calendari.eventi_tenuti(&io.u.id, da, al, &q.tz).await?))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CreaEvento { calendar_id: String, event: crate::calendar::Nuovo }
pub(super) async fn crea_evento(State(a): State<App>, io: Io, Corpo(d): Corpo<CreaEvento>) -> Risposta { Ok(Json(json!({"uid": a.c.crea_evento(&io.u.id, &d.calendar_id, d.event).await?}))) }
#[derive(Deserialize)]
pub(super) struct CambiaEvento { target: crate::caldav::Quale, event: crate::calendar::Nuovo }
pub(super) async fn cambia_evento(State(a): State<App>, io: Io, Corpo(d): Corpo<CambiaEvento>) -> Risposta { a.c.cambia_evento(&io.u.id, &d.target, d.event).await?; Ok(Json(json!({"ok": true}))) }
#[derive(Deserialize)]
pub(super) struct EliminaEvento { target: crate::caldav::Quale, #[serde(default)] single: bool, tz: String }
pub(super) async fn elimina_evento(State(a): State<App>, io: Io, Corpo(d): Corpo<EliminaEvento>) -> Risposta { a.c.togli_evento(&io.u.id, &d.target, d.single, &d.tz).await?; Ok(Json(json!({"ok": true}))) }
#[derive(Deserialize)]
pub(super) struct Words { q: String, tz: String }
pub(super) async fn search_events(State(a): State<App>, io: Io, Domanda(d): Domanda<Words>) -> Risposta {
    if d.q.chars().count() > 200 { return Err(Errore::Dati(tr!("Richiesta non valida"))) }
    Ok(Json(a.c.calendari.cerca(&io.u.id, &d.q, &d.tz).await?))
}
#[derive(Deserialize)]
pub(super) struct Where { q: String }
/// Places and addresses with these words. `available`: false if the server's manager turned the search off.
pub(super) async fn search_places(State(a): State<App>, io: Io, Domanda(d): Domanda<Where>) -> Risposta {
    a.limiti.prova(&[(&format!("luoghi:{}", io.u.id), 300)]).map_err(|_| Errore::Codice(429, tr!("Troppe richieste. Riprova fra qualche minuto.")))?;
    let places = a.c.places.search(&d.q, crate::language::adesso().sigla()).await?;
    Ok(Json(json!({"available": a.c.places.available(), "places": places})))
}
