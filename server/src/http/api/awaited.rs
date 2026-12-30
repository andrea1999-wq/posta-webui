//! The messages one is waiting an answer to (alerts/hub/awaited.rs). They are added by sending with `awaitUntil`.
use super::*;

pub(super) fn routes() -> Router<App> { Router::new().route("/api/awaited", get(list)).route("/api/awaited/{id}", put(later).delete(forget)).route("/api/awaited/{id}/open", get(open)) }

fn all(a: &App, user: &str) -> Risposta {
    Ok(Json(json!({"messages": a.c.db.awaited(user)?.into_iter().map(|w| json!({"id": w.id, "accountId": w.account, "messageId": w.message, "until": iso(w.due), "late": w.late, "subject": w.data["subject"], "to": w.data["to"], "sentAt": w.data["sentAt"]})).collect::<Vec<_>>()})))
}
fn one(a: &App, user: &str, id: &str) -> Esito<crate::db::Awaited> { a.c.db.awaited(user)?.into_iter().find(|w| w.id == id).ok_or_else(|| Errore::Assente(tr!("Questo messaggio non aspetta più una risposta"))) }
async fn list(State(a): State<App>, io: Io) -> Risposta { all(&a, &io.u.id) }
#[derive(Deserialize)]
struct Later { until: String }
async fn later(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(x): Corpo<Later>) -> Risposta {
    let t = ora_futura(&x.until)?;
    one(&a, &io.u.id, &id)?;
    a.c.await_until(&id, t)?;
    a.c.evento(&io.u.id, json!({"type": "awaited"}));
    all(&a, &io.u.id)
}
async fn forget(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    one(&a, &io.u.id, &id)?;
    a.c.db.stop_awaiting(&id)?;
    a.c.evento(&io.u.id, json!({"type": "awaited"}));
    all(&a, &io.u.id)
}
/// The page that shows it, among the sent ones.
async fn open(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    let w = one(&a, &io.u.id, &id)?;
    let r = a.c.posta.trova_inviato(&io.u.id, &w.account, &w.message).await?.ok_or_else(|| Errore::Assente(tr!("Questo messaggio non c'è più")))?;
    Ok(Json(json!({"url": pagina_di(&a.c.cfg.base, &r)})))
}
