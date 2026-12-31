//! The automatic answer while away (mail/away.rs): one's own, and those whoever manages the server sets for others.
use super::*;
use crate::{
    away::{Away, MAX_OFFICE_AWAY, OfficeAway},
    office,
    users::managers_only,
};

pub(super) fn routes() -> Router<App> {
    Router::new().route("/api/away", get(mine).put(set)).route("/api/office/away", get(list_all).put(set_for_others))
}

/// `active`: the mailboxes answering today, and whether because of the user or of whoever manages the server.
async fn mine(State(a): State<App>, me: Me) -> ApiResult {
    shown(&a, &me.u.id)
}
fn shown(a: &App, user: &str) -> ApiResult {
    let boxes = a.c.db.mailboxes(user)?;
    let mut active = vec![];
    for b in &boxes {
        if let Some((_, which)) = a.c.away_for(user, b)? {
            active.push(json!({"accountId": b.id, "office": which.starts_with("office")}))
        }
    }
    let office: Vec<_> =
        a.c.db
            .office_away()?
            .into_iter()
            .filter_map(|x| {
                let b = boxes.iter().find(|b| b.email.to_lowercase() == x.email)?;
                Some(json!({"accountId": b.id, "away": x.away}))
            })
            .collect();
    Ok(Json(json!({"own": a.c.db.away(user)?, "office": office, "active": active})))
}
/// Starting it means asking the mail servers where they have got to: nobody waits for that.
pub(super) fn begin(a: &App, users: Vec<String>) {
    let c = a.c.clone();
    tokio::spawn(async move {
        for u in users {
            if let Err(e) = c.away_round(&u).await {
                tracing::warn!(error = %e, "risposta automatica non avviata")
            }
        }
    });
}
async fn set(State(a): State<App>, me: Me, JsonBody(mut x): JsonBody<Away>) -> ApiResult {
    x.check()?;
    for b in &x.accounts {
        a.c.db.must_own(&me.u.id, b)?
    }
    a.c.db.save_away(&me.u.id, &x)?;
    begin(&a, vec![me.u.id.clone()]);
    shown(&a, &me.u.id)
}

#[derive(Deserialize)]
struct Everyone {
    away: Vec<OfficeAway>,
}
async fn list_all(State(a): State<App>, me: Me) -> ApiResult {
    managers_only(&a, &me)?;
    Ok(Json(json!({"away": a.c.db.office_away()?})))
}
pub(super) fn tidy(l: Vec<OfficeAway>) -> Outcome<Vec<OfficeAway>> {
    if l.len() > MAX_OFFICE_AWAY {
        return Err(AppError::Data(tr!("Al massimo {0} persone", MAX_OFFICE_AWAY)));
    }
    let mut o: Vec<OfficeAway> = vec![];
    for mut x in l {
        x.email = x.email.trim().to_lowercase();
        if x.email.starts_with('@') || !office::valid(&x.email) {
            return Err(AppError::Data(tr!("“{0}” non è un indirizzo valido", x.email)));
        }
        x.away.accounts.clear();
        x.away.check()?;
        // Written twice: the last one counts.
        o.retain(|y| y.email != x.email);
        o.push(x);
    }
    o.sort_by(|a, b| a.email.cmp(&b.email));
    Ok(o)
}
async fn set_for_others(State(a): State<App>, me: Me, JsonBody(x): JsonBody<Everyone>) -> ApiResult {
    managers_only(&a, &me)?;
    let l = tidy(x.away)?;
    a.c.db.save_office_away(&l)?;
    let mut users: Vec<String> = a.c.db.all_mailboxes()?.into_iter().map(|(u, _)| u).collect();
    users.sort_unstable();
    users.dedup();
    begin(&a, users);
    Ok(Json(json!({"away": l})))
}
