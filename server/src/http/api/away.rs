//! The automatic answer while away (mail/away.rs): one's own, and those whoever manages the server sets for others.
use super::*;
use crate::{away::{Away, MAX_OFFICE_AWAY, OfficeAway}, office, users::solo_gestore};

pub(super) fn routes() -> Router<App> { Router::new().route("/api/away", get(mine).put(set)).route("/api/office/away", get(everyone).put(set_everyone)) }

/// `active`: the mailboxes answering today, and whether because of the user or of whoever manages the server.
async fn mine(State(a): State<App>, io: Io) -> Risposta { shown(&a, &io.u.id) }
fn shown(a: &App, user: &str) -> Risposta {
    let boxes = a.c.db.caselle(user)?;
    let mut active = vec![];
    for b in &boxes { if let Some((_, which)) = a.c.away_for(user, b)? { active.push(json!({"accountId": b.id, "office": which.starts_with("office")})) } }
    let office: Vec<_> = a.c.db.office_away()?.into_iter().filter_map(|x| { let b = boxes.iter().find(|b| b.email.to_lowercase() == x.email)?; Some(json!({"accountId": b.id, "away": x.away})) }).collect();
    Ok(Json(json!({"own": a.c.db.away(user)?, "office": office, "active": active})))
}
/// Starting it means asking the mail servers where they have got to: nobody waits for that.
pub(super) fn begin(a: &App, users: Vec<String>) {
    let c = a.c.clone();
    tokio::spawn(async move { for u in users { if let Err(e) = c.away_round(&u).await { tracing::warn!(errore = %e, "risposta automatica non avviata") } } });
}
async fn set(State(a): State<App>, io: Io, Corpo(mut x): Corpo<Away>) -> Risposta {
    x.check()?;
    for b in &x.accounts { a.c.db.possiede(&io.u.id, b)? }
    a.c.db.save_away(&io.u.id, &x)?;
    begin(&a, vec![io.u.id.clone()]);
    shown(&a, &io.u.id)
}

#[derive(Deserialize)]
struct Everyone { away: Vec<OfficeAway> }
async fn everyone(State(a): State<App>, io: Io) -> Risposta {
    solo_gestore(&a, &io)?;
    Ok(Json(json!({"away": a.c.db.office_away()?})))
}
pub(super) fn tidy(l: Vec<OfficeAway>) -> Esito<Vec<OfficeAway>> {
    if l.len() > MAX_OFFICE_AWAY { return Err(Errore::Dati(tr!("Al massimo {0} persone", MAX_OFFICE_AWAY))) }
    let mut o: Vec<OfficeAway> = vec![];
    for mut x in l {
        x.email = x.email.trim().to_lowercase();
        if x.email.starts_with('@') || !office::valid(&x.email) { return Err(Errore::Dati(tr!("“{0}” non è un indirizzo valido", x.email))) }
        x.away.accounts.clear();
        x.away.check()?;
        // Written twice: the last one counts.
        o.retain(|y| y.email != x.email);
        o.push(x);
    }
    o.sort_by(|a, b| a.email.cmp(&b.email));
    Ok(o)
}
async fn set_everyone(State(a): State<App>, io: Io, Corpo(x): Corpo<Everyone>) -> Risposta {
    solo_gestore(&a, &io)?;
    let l = tidy(x.away)?;
    a.c.db.save_office_away(&l)?;
    let mut users: Vec<String> = a.c.db.tutte_le_caselle()?.into_iter().map(|(u, _)| u).collect();
    users.sort_unstable();
    users.dedup();
    begin(&a, users);
    Ok(Json(json!({"away": l})))
}
