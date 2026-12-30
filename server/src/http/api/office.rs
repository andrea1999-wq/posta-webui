//! Signatures for everybody, decided by whoever manages the server (mail/office.rs). They see the addresses they write here themselves,
//! never whose mailboxes there are.
use super::*;
use crate::{office::{self, MAX_OFFICE, OfficeSignature, People, Place}, signatures::MAX_HTML, users::solo_gestore};

pub(super) fn routes() -> Router<App> {
    Router::new().route("/api/office", get(all)).route("/api/office/signatures", post(add)).route("/api/office/signatures/{id}", put(change).delete(remove))
        .route("/api/office/order", put(order)).route("/api/office/people", put(people)).route("/api/office/preview", post(preview)).route("/api/office/mine", get(mine))
        .layer(DefaultBodyLimit::max(2 * MAX_HTML))
}
fn gone() -> Errore { Errore::Assente(tr!("Questa firma non c'è più")) }
fn day(a: &App, user: &str, at: i64) -> Esito<String> { Ok(chrono::DateTime::from_timestamp_millis(at).unwrap_or_default().with_timezone(&a.c.db.fuso_di(user)?).format("%Y-%m-%d").to_string()) }

async fn all(State(a): State<App>, io: Io) -> Risposta {
    solo_gestore(&a, &io)?;
    Ok(Json(json!({"signatures": a.c.db.office_signatures()?, "people": a.c.db.office_people()?})))
}
async fn cleaned(mut s: OfficeSignature, id: String) -> Esito<OfficeSignature> {
    if s.html.len() > MAX_HTML || s.design.to_string().len() > MAX_HTML / 10 { return Err(Errore::Dati(tr!("La firma pesa troppo: al massimo 3 MB. Usa foto più piccole."))) }
    s.id = id;
    s.html = uscita_a_parte(&s.html).await?.0;
    s.check()?;
    Ok(s)
}
async fn add(State(a): State<App>, io: Io, Corpo(s): Corpo<OfficeSignature>) -> Risposta {
    solo_gestore(&a, &io)?;
    let s = cleaned(s, crypto::nuovo_id()).await?;
    a.c.db.change_office_signatures(|l| if l.len() >= MAX_OFFICE { Err(Errore::Dati(tr!("Al massimo {0} firme", MAX_OFFICE))) } else { l.push(s.clone()); Ok(()) })?;
    Ok(Json(json!(s)))
}
async fn change(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(s): Corpo<OfficeSignature>) -> Risposta {
    solo_gestore(&a, &io)?;
    let s = cleaned(s, id).await?;
    a.c.db.change_office_signatures(|l| { *l.iter_mut().find(|x| x.id == s.id).ok_or_else(gone)? = s.clone(); Ok(()) })?;
    Ok(Json(json!(s)))
}
async fn remove(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    solo_gestore(&a, &io)?;
    a.c.db.change_office_signatures(|l| { let n = l.len(); l.retain(|x| x.id != id); if l.len() == n { Err(gone()) } else { Ok(()) } })?;
    Ok(Json(json!({"ok": true})))
}
#[derive(Deserialize)]
struct Order { ids: Vec<String> }
async fn order(State(a): State<App>, io: Io, Corpo(o): Corpo<Order>) -> Risposta {
    solo_gestore(&a, &io)?;
    // One added meanwhile by someone else goes last.
    a.c.db.change_office_signatures(|l| { l.sort_by_key(|s| o.ids.iter().position(|i| *i == s.id).unwrap_or(usize::MAX)); Ok(()) })?;
    Ok(Json(json!({"ok": true})))
}
#[derive(Deserialize)]
struct Everyone { people: People }
async fn people(State(a): State<App>, io: Io, Corpo(p): Corpo<Everyone>) -> Risposta {
    solo_gestore(&a, &io)?;
    let p = office::tidy(p.people)?;
    a.c.db.save_office_people(&p)?;
    Ok(Json(json!(p)))
}
#[derive(Deserialize)]
struct Shown { html: String, email: String }
/// How it comes out for a person, before saving it.
async fn preview(State(a): State<App>, io: Io, Corpo(s): Corpo<Shown>) -> Risposta {
    solo_gestore(&a, &io)?;
    let html = uscita_a_parte(&s.html).await?.0;
    let who = details(&a.c.db.office_people()?, &s.email, "");
    Ok(Json(json!({"html": uscita_a_parte(&office::fill(&html, &who)).await?.0})))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Whose { account_id: String }
/// For whoever writes: what will be added when the message leaves. Which one exactly also depends on the recipients.
async fn mine(State(a): State<App>, io: Io, Domanda(q): Domanda<Whose>) -> Risposta {
    let (user, box_) = (&io.u.id, a.c.db.casella(&io.u.id, &q.account_id)?);
    let today = day(&a, user, adesso())?;
    let l = a.c.db.office_signatures()?;
    let names = |p: Place| l.iter().filter(|s| s.place == p && s.concerns(&box_.email, &today)).map(|s| s.name.clone()).collect::<Vec<_>>();
    Ok(Json(json!({"instead": names(Place::Instead), "below": names(Place::Below)})))
}

/// What was written of them; the name of the mailbox if there is nothing better.
fn details(people: &People, email: &str, name: &str) -> std::collections::BTreeMap<String, String> {
    let email = email.trim().to_lowercase();
    let mut d = people.get(&email).cloned().unwrap_or_default();
    if !name.trim().is_empty() { d.entry("name".into()).or_insert_with(|| name.trim().into()); }
    d.insert("email".into(), email);
    d
}
/// A message about to leave, already cleaned, with the signatures it must have. `at`: when it leaves.
pub async fn sign(a: &App, user: &str, account: &Account, b: &Bozza, (html, text): (String, String), at: i64) -> Esito<(String, String)> {
    let l = a.c.db.office_signatures()?;
    if l.is_empty() { return Ok((html, text)) }
    let mut to = vec![];
    for x in [&b.to, &b.cc, &b.bcc] { to.extend(compose::destinatari(x)?.into_iter().map(|i| i.address.to_lowercase())) }
    let (instead, below) = office::chosen(&l, &account.email.to_lowercase(), &to, b.in_reply_to.is_some() || b.forward_from.is_some(), &day(a, user, at)?);
    if instead.is_none() && below.is_empty() { return Ok((html, text)) }
    let who = details(&a.c.db.office_people()?, &account.email, &account.display_name);
    let instead = instead.map(|s| office::fill(&s.html, &who));
    let below: Vec<_> = below.into_iter().map(|s| office::fill(&s.html, &who)).collect();
    // Cleaned again: the plain text comes from there too.
    uscita_a_parte(&office::put_in(&html, instead.as_deref(), &below)).await
}
