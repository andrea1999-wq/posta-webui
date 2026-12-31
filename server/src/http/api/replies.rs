//! Ready-made replies (mail/replies.rs): one's own, and those shared by whoever manages the server.
use super::*;
use crate::{
    replies::{self, MAX_HTML, MAX_REPLIES, ReadyReply},
    users::managers_only,
};

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/api/replies", get(list).post(add))
        .route("/api/replies/{id}", put(change).delete(remove))
        .route("/api/replies/{id}/text", post(text))
        .route("/api/office/replies", get(shared).post(share))
        .route("/api/office/replies/{id}", put(change_shared).delete(unshare))
        .layer(DefaultBodyLimit::max(2 * MAX_HTML))
}
fn not_found() -> AppError {
    AppError::Missing(tr!("Questa risposta pronta non c'è più"))
}

/// Without saying whom else the shared ones are for.
async fn list(State(a): State<App>, me: Me) -> ApiResult {
    let boxes = a.c.db.mailboxes(&me.u.id)?;
    let shared: Vec<_> =
        a.c.db
            .office_replies()?
            .into_iter()
            .filter(|r| boxes.iter().any(|b| r.is_for(&b.email)))
            .map(|r| {
                json!({
                    "id": r.id,
                    "name": r.name,
                    "html": r.html,
                    "accounts": boxes.iter().filter(|b| r.is_for(&b.email)).map(|b| &b.id).collect::<Vec<_>>(),
                })
            })
            .collect();
    let own: Vec<_> =
        a.c.db.replies(&me.u.id)?.into_iter().map(|r| json!({"id": r.id, "name": r.name, "html": r.html})).collect();
    Ok(Json(json!({"own": own, "shared": shared})))
}
/// `id` empty: a new one.
async fn save(a: &App, user: Option<&str>, r: ReadyReply, id: String) -> ApiResult {
    let fresh = id.is_empty();
    let mut r = r.clean(if fresh { crypto::new_id() } else { id }).await?;
    if user.is_some() {
        r.senders.clear()
    }
    a.c.db.change_replies(user, |l| {
        match l.iter().position(|x| x.id == r.id) {
            Some(i) => l[i] = r.clone(),
            None if !fresh => return Err(not_found()),
            None if l.len() >= MAX_REPLIES => {
                return Err(AppError::Data(tr!("Al massimo {0} risposte pronte", MAX_REPLIES)));
            }
            None => l.push(r.clone()),
        }
        l.sort_by_key(|x| x.name.to_lowercase());
        Ok(())
    })?;
    Ok(Json(json!(r)))
}
fn delete_one(a: &App, user: Option<&str>, id: &str) -> ApiResult {
    a.c.db.change_replies(user, |l| {
        let n = l.len();
        l.retain(|x| x.id != id);
        if l.len() == n { Err(not_found()) } else { Ok(()) }
    })?;
    Ok(Json(json!({"ok": true})))
}
async fn add(State(a): State<App>, me: Me, JsonBody(r): JsonBody<ReadyReply>) -> ApiResult {
    save(&a, Some(&me.u.id), r, String::new()).await
}
async fn change(State(a): State<App>, me: Me, Path(id): Path<String>, JsonBody(r): JsonBody<ReadyReply>) -> ApiResult {
    save(&a, Some(&me.u.id), r, id).await
}
async fn remove(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    delete_one(&a, Some(&me.u.id), &id)
}

async fn shared(State(a): State<App>, me: Me) -> ApiResult {
    managers_only(&a, &me)?;
    Ok(Json(json!({"replies": a.c.db.office_replies()?})))
}
async fn share(State(a): State<App>, me: Me, JsonBody(r): JsonBody<ReadyReply>) -> ApiResult {
    managers_only(&a, &me)?;
    save(&a, None, r, String::new()).await
}
async fn change_shared(
    State(a): State<App>,
    me: Me,
    Path(id): Path<String>,
    JsonBody(r): JsonBody<ReadyReply>,
) -> ApiResult {
    managers_only(&a, &me)?;
    save(&a, None, r, id).await
}
async fn unshare(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    managers_only(&a, &me)?;
    delete_one(&a, None, &id)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Where {
    account_id: String,
    #[serde(default)]
    to: String,
    #[serde(default)]
    subject: String,
}
/// Ready for the message being written: the details of whoever writes and of who receives it are already in.
async fn text(State(a): State<App>, me: Me, Path(id): Path<String>, JsonBody(w): JsonBody<Where>) -> ApiResult {
    let user = &me.u.id;
    let box_ = a.c.db.mailbox(user, &w.account_id)?;
    let r =
        a.c.db
            .replies(user)?
            .into_iter()
            .chain(a.c.db.office_replies()?.into_iter().filter(|r| r.is_for(&box_.email)))
            .find(|r| r.id == id)
            .ok_or_else(not_found)?;
    // An address still being typed isn't worth an error.
    let name = compose::recipients(&w.to).ok().and_then(|l| l.into_iter().next()).map(|x| x.name).unwrap_or_default();
    let now =
        chrono::DateTime::from_timestamp_millis(right_now()).unwrap_or_default().with_timezone(&a.c.db.zone_of(user)?);
    let today = now
        .format(match language::current() {
            Language::It => "%d/%m/%Y",
            Language::En => "%Y-%m-%d",
            Language::De => "%d.%m.%Y",
        })
        .to_string();
    let who = office::details(&a.c.db.office_people()?, &box_.email, &box_.display_name);
    let (html, text) = outgoing_apart(&replies::text(&r.html, who, &name, &w.subject, &today)).await?;
    Ok(Json(json!({"html": html, "text": text.trim()})))
}
