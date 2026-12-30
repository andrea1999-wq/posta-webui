//! Ready-made replies (mail/replies.rs): one's own, and those shared by whoever manages the server.
use super::*;
use crate::{replies::{self, MAX_HTML, MAX_REPLIES, ReadyReply}, users::solo_gestore};

pub(super) fn routes() -> Router<App> {
    Router::new().route("/api/replies", get(list).post(add)).route("/api/replies/{id}", put(change).delete(remove)).route("/api/replies/{id}/text", post(text))
        .route("/api/office/replies", get(shared).post(share)).route("/api/office/replies/{id}", put(change_shared).delete(unshare)).layer(DefaultBodyLimit::max(2 * MAX_HTML))
}
fn gone() -> Errore { Errore::Assente(tr!("Questa risposta pronta non c'è più")) }

/// Without saying whom else the shared ones are for.
async fn list(State(a): State<App>, io: Io) -> Risposta {
    let boxes = a.c.db.caselle(&io.u.id)?;
    let shared: Vec<_> = a.c.db.office_replies()?.into_iter().filter(|r| boxes.iter().any(|b| r.is_for(&b.email))).map(|r| json!({"id": r.id, "name": r.name, "html": r.html, "accounts": boxes.iter().filter(|b| r.is_for(&b.email)).map(|b| &b.id).collect::<Vec<_>>()})).collect();
    let own: Vec<_> = a.c.db.replies(&io.u.id)?.into_iter().map(|r| json!({"id": r.id, "name": r.name, "html": r.html})).collect();
    Ok(Json(json!({"own": own, "shared": shared})))
}
/// `id` empty: a new one.
async fn save(a: &App, user: Option<&str>, r: ReadyReply, id: String) -> Risposta {
    let fresh = id.is_empty();
    let mut r = r.clean(if fresh { crypto::nuovo_id() } else { id }).await?;
    if user.is_some() { r.senders.clear() }
    a.c.db.change_replies(user, |l| {
        match l.iter().position(|x| x.id == r.id) {
            Some(i) => l[i] = r.clone(),
            None if !fresh => return Err(gone()),
            None if l.len() >= MAX_REPLIES => return Err(Errore::Dati(tr!("Al massimo {0} risposte pronte", MAX_REPLIES))),
            None => l.push(r.clone()),
        }
        l.sort_by_key(|x| x.name.to_lowercase());
        Ok(())
    })?;
    Ok(Json(json!(r)))
}
fn delete_one(a: &App, user: Option<&str>, id: &str) -> Risposta {
    a.c.db.change_replies(user, |l| { let n = l.len(); l.retain(|x| x.id != id); if l.len() == n { Err(gone()) } else { Ok(()) } })?;
    Ok(Json(json!({"ok": true})))
}
async fn add(State(a): State<App>, io: Io, Corpo(r): Corpo<ReadyReply>) -> Risposta { save(&a, Some(&io.u.id), r, String::new()).await }
async fn change(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(r): Corpo<ReadyReply>) -> Risposta { save(&a, Some(&io.u.id), r, id).await }
async fn remove(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta { delete_one(&a, Some(&io.u.id), &id) }

async fn shared(State(a): State<App>, io: Io) -> Risposta {
    solo_gestore(&a, &io)?;
    Ok(Json(json!({"replies": a.c.db.office_replies()?})))
}
async fn share(State(a): State<App>, io: Io, Corpo(r): Corpo<ReadyReply>) -> Risposta { solo_gestore(&a, &io)?; save(&a, None, r, String::new()).await }
async fn change_shared(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(r): Corpo<ReadyReply>) -> Risposta { solo_gestore(&a, &io)?; save(&a, None, r, id).await }
async fn unshare(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta { solo_gestore(&a, &io)?; delete_one(&a, None, &id) }

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Where { account_id: String, #[serde(default)] to: String, #[serde(default)] subject: String }
/// Ready for the message being written: the details of whoever writes and of who receives it are already in.
async fn text(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(w): Corpo<Where>) -> Risposta {
    let user = &io.u.id;
    let box_ = a.c.db.casella(user, &w.account_id)?;
    let r = a.c.db.replies(user)?.into_iter().chain(a.c.db.office_replies()?.into_iter().filter(|r| r.is_for(&box_.email))).find(|r| r.id == id).ok_or_else(gone)?;
    // An address still being typed isn't worth an error.
    let name = compose::destinatari(&w.to).ok().and_then(|l| l.into_iter().next()).map(|x| x.name).unwrap_or_default();
    let now = chrono::DateTime::from_timestamp_millis(adesso()).unwrap_or_default().with_timezone(&a.c.db.fuso_di(user)?);
    let today = now.format(match language::adesso() { Lingua::It => "%d/%m/%Y", Lingua::En => "%Y-%m-%d", Lingua::De => "%d.%m.%Y" }).to_string();
    let who = office::details(&a.c.db.office_people()?, &box_.email, &box_.display_name);
    let (html, text) = uscita_a_parte(&replies::text(&r.html, who, &name, &w.subject, &today)).await?;
    Ok(Json(json!({"html": html, "text": text.trim()})))
}
