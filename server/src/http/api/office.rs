//! Signatures for everybody, decided by whoever manages the server (mail/office.rs). They see the addresses they write here themselves,
//! never whose mailboxes there are.
use super::*;
use crate::{
    clicks,
    office::{self, MAX_OFFICE, OfficeSignature, People, Place},
    signatures::MAX_HTML,
    users::managers_only,
};

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/api/office", get(all))
        .route("/api/office/signatures", post(add))
        .route("/api/office/signatures/{id}", put(change).delete(remove))
        .route("/api/office/order", put(reorder))
        .route("/api/office/people", put(people))
        .route("/api/office/preview", post(preview))
        .route("/api/office/mine", get(mine))
        .route("/api/office/clicks", get(counts))
        .layer(DefaultBodyLimit::max(2 * MAX_HTML))
}
fn not_found() -> AppError {
    AppError::Missing(tr!("Questa firma non c'è più"))
}
pub(super) fn day(a: &App, user: &str, at: i64) -> Outcome<String> {
    Ok(chrono::DateTime::from_timestamp_millis(at)
        .unwrap_or_default()
        .with_timezone(&a.c.db.zone_of(user)?)
        .format("%Y-%m-%d")
        .to_string())
}

async fn all(State(a): State<App>, me: Me) -> ApiResult {
    managers_only(&a, &me)?;
    Ok(Json(json!({"signatures": a.c.db.office_signatures()?, "people": a.c.db.office_people()?})))
}
pub(super) async fn validated(mut s: OfficeSignature, id: String) -> Outcome<OfficeSignature> {
    if s.html.len() > MAX_HTML || s.design.to_string().len() > MAX_HTML / 10 {
        return Err(AppError::Data(tr!("La firma pesa troppo: al massimo 3 MB. Usa foto più piccole.")));
    }
    s.id = id;
    s.html = outgoing_apart(&s.html).await?.0;
    s.check()?;
    Ok(s)
}
async fn add(State(a): State<App>, me: Me, JsonBody(s): JsonBody<OfficeSignature>) -> ApiResult {
    managers_only(&a, &me)?;
    let s = validated(s, crypto::new_id()).await?;
    a.c.db.change_office_signatures(|l| {
        if l.len() >= MAX_OFFICE {
            Err(AppError::Data(tr!("Al massimo {0} firme", MAX_OFFICE)))
        } else {
            l.push(s.clone());
            Ok(())
        }
    })?;
    Ok(Json(json!(s)))
}
async fn change(
    State(a): State<App>,
    me: Me,
    Path(id): Path<String>,
    JsonBody(s): JsonBody<OfficeSignature>,
) -> ApiResult {
    managers_only(&a, &me)?;
    let s = validated(s, id).await?;
    a.c.db.change_office_signatures(|l| {
        *l.iter_mut().find(|x| x.id == s.id).ok_or_else(not_found)? = s.clone();
        Ok(())
    })?;
    Ok(Json(json!(s)))
}
async fn remove(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    managers_only(&a, &me)?;
    a.c.db.change_office_signatures(|l| {
        let n = l.len();
        l.retain(|x| x.id != id);
        if l.len() == n { Err(not_found()) } else { Ok(()) }
    })?;
    Ok(Json(json!({"ok": true})))
}
#[derive(Deserialize)]
struct Order {
    ids: Vec<String>,
}
async fn reorder(State(a): State<App>, me: Me, JsonBody(o): JsonBody<Order>) -> ApiResult {
    managers_only(&a, &me)?;
    // One added meanwhile by someone else goes last.
    a.c.db.change_office_signatures(|l| {
        l.sort_by_key(|s| o.ids.iter().position(|i| *i == s.id).unwrap_or(usize::MAX));
        Ok(())
    })?;
    Ok(Json(json!({"ok": true})))
}
#[derive(Deserialize)]
struct Everyone {
    people: People,
}
async fn people(State(a): State<App>, me: Me, JsonBody(p): JsonBody<Everyone>) -> ApiResult {
    managers_only(&a, &me)?;
    let p = office::tidy(p.people)?;
    a.c.db.save_office_people(&p)?;
    Ok(Json(json!(p)))
}
#[derive(Deserialize)]
struct Shown {
    html: String,
    email: String,
}
/// How it comes out for a person, before saving it.
async fn preview(State(a): State<App>, me: Me, JsonBody(s): JsonBody<Shown>) -> ApiResult {
    managers_only(&a, &me)?;
    let html = outgoing_apart(&s.html).await?.0;
    let who = details(&a.c.db.office_people()?, &s.email, "");
    Ok(Json(json!({"html": outgoing_apart(&office::fill(&html, &who)).await?.0})))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Whose {
    account_id: String,
}
/// For whoever writes: what will be added when the message leaves. Which one exactly also depends on the recipients.
async fn mine(State(a): State<App>, me: Me, QueryParams(q): QueryParams<Whose>) -> ApiResult {
    let (user, box_) = (&me.u.id, a.c.db.mailbox(&me.u.id, &q.account_id)?);
    let today = day(&a, user, right_now())?;
    let l = a.c.db.office_signatures()?;
    let names = |p: Place| {
        l.iter()
            .filter(|s| s.place == p && s.may_apply(&box_.email, &today))
            .map(|s| s.name.clone())
            .collect::<Vec<_>>()
    };
    Ok(Json(json!({"instead": names(Place::Instead), "below": names(Place::Below)})))
}

/// How many days the recent clicks go back.
const RECENT: i64 = 30;
/// Of the signatures that count their links: how many messages they left with, and how often each link was followed. Never by whom.
async fn counts(State(a): State<App>, me: Me) -> ApiResult {
    managers_only(&a, &me)?;
    let since = iso(right_now() - (RECENT - 1) * 86_400_000)[..10].to_string();
    let mut l = vec![];
    for s in a.c.db.office_signatures()? {
        let (sent, links, days) = a.c.db.office_clicks(&s.id, &since)?;
        // One that no longer counts still shows what it had.
        if !s.clicks && sent == 0 {
            continue;
        }
        l.push(json!({
            "id": s.id,
            "name": s.name,
            "counting": s.clicks,
            "sent": sent,
            "links": links.iter().map(|(url, total, recent)| json!({
                "url": url,
                "total": total,
                "recent": recent,
            })).collect::<Vec<_>>(),
            "days": days.iter().map(|(day, n)| json!({"day": day, "clicks": n})).collect::<Vec<_>>(),
        }));
    }
    Ok(Json(json!({"since": since, "days": RECENT, "signatures": l})))
}

/// What was written of them; the name of the mailbox if there is nothing better.
pub(super) fn details(people: &People, email: &str, name: &str) -> std::collections::BTreeMap<String, String> {
    let email = email.trim().to_lowercase();
    let mut d = people.get(&email).cloned().unwrap_or_default();
    if !name.trim().is_empty() {
        d.entry("name".into()).or_insert_with(|| name.trim().into());
    }
    d.insert("email".into(), email);
    d
}
/// A message about to leave, already cleaned, with the signatures it must have. `at`: when it leaves.
pub async fn sign(
    a: &App,
    user: &str,
    account: &Account,
    b: &Draft,
    (html, text): (String, String),
    at: i64,
) -> Outcome<(String, String)> {
    let l = a.c.db.office_signatures()?;
    if l.is_empty() {
        return Ok((html, text));
    }
    let mut to = vec![];
    for x in [&b.to, &b.cc, &b.bcc] {
        to.extend(compose::recipients(x)?.into_iter().map(|i| i.address.to_lowercase()))
    }
    let (instead, below) = office::chosen(
        &l,
        &account.email.to_lowercase(),
        &to,
        b.in_reply_to.is_some() || b.forward_from.is_some(),
        &day(a, user, at)?,
    );
    if instead.is_none() && below.is_empty() {
        return Ok((html, text));
    }
    let who = details(&a.c.db.office_people()?, &account.email, &account.display_name);
    let made = |s: &OfficeSignature| -> Outcome<String> {
        let html = office::fill(&s.html, &who);
        if !s.clicks {
            return Ok(html);
        }
        a.c.db.office_count(&s.id)?;
        clicks::with_counted_links(&html, &a.c.cfg.base, |url| a.c.db.office_link(&s.id, url))
    };
    let instead = instead.map(made).transpose()?;
    let below = below.into_iter().map(made).collect::<Outcome<Vec<_>>>()?;
    // Cleaned again: the plain text comes from there too.
    outgoing_apart(&office::put_in(&html, instead.as_deref(), &below)).await
}
