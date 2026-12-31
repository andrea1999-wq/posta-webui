//! Settings in one file, to take them to another server or keep them: signatures, rules, categories, ready-made replies, absences and
//! preferences; for whoever manages the server, also what they decided for everybody. The mail travels apart (transfer/). No password is ever
//! in it, nor what the filters have learnt: that only makes sense with this server's keys.
use super::*;
use crate::{
    away::{Away, OfficeAway},
    office::{MAX_OFFICE, OfficeSignature, People},
    replies::{MAX_REPLIES, ReadyReply},
    rules::{MAX_RULES, Rule},
    signatures::{Choice, MAX_SIGNATURES, Signature, Written},
    topics::Topic,
    users::Role,
};
use std::collections::BTreeMap;

const KIND: &str = "settings";
const VERSION: u32 = 1;
/// Pictures of the signatures included.
const MAX_FILE: usize = 64 * 1024 * 1024;
const MAX_LIST: usize = 500;
const MAX_SENDERS: usize = 5000;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/api/settings/export", get(export))
        .route("/api/settings/import", post(import))
        .layer(DefaultBodyLimit::max(MAX_FILE))
}

/// Only the address says which mailbox it was: on another server the ids are others.
#[derive(Default, Deserialize, serde::Serialize)]
#[serde(default)]
struct Named {
    id: String,
    email: String,
    name: String,
}
#[derive(Default, Deserialize, serde::Serialize)]
#[serde(default)]
struct Topics {
    on: bool,
    topics: Vec<Topic>,
}
#[derive(Default, Deserialize, serde::Serialize)]
#[serde(default)]
struct Office {
    signatures: Vec<OfficeSignature>,
    people: People,
    replies: Vec<ReadyReply>,
    away: Vec<OfficeAway>,
}
#[derive(Default, Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase", default)]
struct SettingsCopy {
    #[serde(rename = "posta")]
    mail: String,
    version: u32,
    accounts: Vec<Named>,
    preferences: serde_json::Map<String, Value>,
    signatures: Vec<Signature>,
    star_rules: Vec<Rule>,
    topics: Option<Topics>,
    image_domains: Vec<String>,
    pixel_allowed: Vec<String>,
    sender_categories: BTreeMap<String, Category>,
    replies: Vec<ReadyReply>,
    away: Option<Away>,
    #[serde(skip_serializing_if = "Option::is_none")]
    office: Option<Office>,
}

async fn export(State(a): State<App>, me: Me) -> Outcome<Response> {
    let (db, u) = (&a.c.db, &me.u.id);
    let Value::Object(preferences) = json!(me.u.preferences) else {
        return Err(AppError::Internal("preferenze".into()));
    };
    let topics = db.topics(u)?.map(|s| Topics { on: s.on, topics: s.topics });
    let office = if db.role(u)? >= Role::Manager {
        Some(Office {
            signatures: db.office_signatures()?,
            people: db.office_people()?,
            replies: db.office_replies()?,
            away: db.office_away()?,
        })
    } else {
        None
    };
    let f = SettingsCopy {
        mail: KIND.into(),
        version: VERSION,
        accounts: db.mailboxes(u)?.into_iter().map(|c| Named { id: c.id, email: c.email, name: c.name }).collect(),
        preferences,
        signatures: db.signatures(u)?,
        star_rules: db.rules(u)?,
        topics,
        image_domains: db.domains(u)?,
        pixel_allowed: db.allowed_pixels(u)?,
        sender_categories: db.categories(u)?.into_iter().collect(),
        replies: db.replies(u)?,
        away: Some(db.away(u)?),
        office,
    };
    let text = serde_json::to_string_pretty(&f).map_err(|e| AppError::Internal(e.to_string()))?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/json; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"posta-settings-{}.json\"", &iso(right_now())[..10]),
            ),
        ],
        text,
    )
        .into_response())
}

/// What is already there stays, the same thing isn't added twice, and what doesn't pass the filters it would pass written by hand is left out.
async fn import(State(a): State<App>, me: Me, JsonBody(f): JsonBody<SettingsCopy>) -> ApiResult {
    if f.mail != KIND {
        return Err(AppError::Data(tr!("Questo file non contiene le impostazioni di Posta")));
    }
    if f.version > VERSION {
        return Err(AppError::Data(tr!(
            "Questo file viene da una versione più nuova di Posta: aggiorna prima questo server"
        )));
    }
    let (db, u) = (&a.c.db, me.u.id.as_str());
    let mine = db.mailboxes(u)?;
    let boxes: HashMap<String, String> = f
        .accounts
        .iter()
        .filter_map(|x| Some((x.id.clone(), mine.iter().find(|m| m.email.eq_ignore_ascii_case(&x.email))?.id.clone())))
        .collect();
    let missing: Vec<&str> =
        f.accounts.iter().filter(|x| !boxes.contains_key(&x.id)).map(|x| x.email.as_str()).collect();

    let ids = signatures_in(&a, u, f.signatures, &boxes).await?;
    let preferences = preferences_in(&a, u, f.preferences, &boxes, &ids)?;

    let mut rules = 0;
    let mut there = db.rules(u)?;
    // As for the first rule added by hand: from here on.
    if there.is_empty() && !f.star_rules.is_empty() {
        db.forget_rule_marks(u)?
    }
    for mut r in f.star_rules.into_iter().filter_map(Rule::clean) {
        if there.len() >= MAX_RULES {
            break;
        }
        if there.iter().any(|x| json!([x.all, x.conditions]) == json!([r.all, r.conditions])) {
            continue;
        }
        r.id = crypto::new_id();
        db.add_rule(u, &r)?;
        there.push(r);
        rules += 1;
    }
    let topics = match f.topics {
        Some(t) => a.c.mail.take_topics(u, t.on, t.topics).await?,
        None => 0,
    };

    let mut senders = 0;
    let room = MAX_LIST.saturating_sub(db.domains(u)?.len());
    for d in f.image_domains.iter().filter_map(|d| msg::normal_domain(d)).take(room) {
        db.add_domain(u, &d)?;
        senders += 1
    }
    let room = MAX_LIST.saturating_sub(db.allowed_pixels(u)?.len());
    for d in f.pixel_allowed.iter().filter_map(|d| msg::normal_sender(d)).take(room) {
        db.allow_pixels(u, &d)?;
        senders += 1
    }
    for (who, c) in f.sender_categories.into_iter().filter(|x| compose::valid_address(&x.0)).take(MAX_SENDERS) {
        db.set_category(u, &who, Some(c))?;
        senders += 1
    }

    let replies = replies_in(&a, Some(u), f.replies).await?;
    let mut away = false;
    if let Some(mut x) = f.away.filter(|x| !x.text.is_empty()) {
        let some = !x.accounts.is_empty();
        x.accounts = x.accounts.iter().filter_map(|b| boxes.get(b).cloned()).collect();
        // It was only for mailboxes that aren't here: it mustn't answer from the others.
        if some && x.accounts.is_empty() {
            x.on = false
        }
        if x.check().is_ok() {
            db.save_away(u, &x)?;
            away = true
        }
    }
    let office = match f.office {
        Some(o) if db.role(u)? >= Role::Manager => office_in(&a, o).await?,
        _ => 0,
    };
    if away {
        away::begin(&a, vec![u.into()])
    }
    a.c.event(u, json!({"type": "settings"}));
    Ok(Json(json!({
        "signatures": ids.len(),
        "rules": rules,
        "topics": topics,
        "senders": senders,
        "replies": replies,
        "away": away,
        "office": office,
        "preferences": preferences,
        "missing": missing,
    })))
}
/// The ids they had -> those they have here.
async fn signatures_in(
    a: &App,
    u: &str,
    l: Vec<Signature>,
    boxes: &HashMap<String, String>,
) -> Outcome<HashMap<String, String>> {
    let mut there = a.c.db.signatures(u)?;
    let mut ids = HashMap::new();
    for mut s in l {
        let old = std::mem::take(&mut s.id);
        s.account_id = s.account_id.and_then(|b| boxes.get(&b).cloned());
        let Ok(s) = Written::from(s).clean(crypto::new_id()).await else { continue };
        if let Some(x) = there
            .iter()
            .find(|x| x.name == s.name && x.html == s.html && x.template == s.template && x.account_id == s.account_id)
        {
            ids.insert(old, x.id.clone());
            continue;
        }
        if there.len() >= MAX_SIGNATURES {
            break;
        }
        a.c.db.save_signature(u, &s)?;
        ids.insert(old, s.id.clone());
        there.push(s);
    }
    Ok(ids)
}
/// Field by field over those of now: a file from another version may lack some, or have one we don't know.
fn preferences_in(
    a: &App,
    u: &str,
    new: serde_json::Map<String, Value>,
    boxes: &HashMap<String, String>,
    ids: &HashMap<String, String>,
) -> Outcome<bool> {
    let Some(now) = a.c.db.user(u)?.map(|x| x.preferences) else { return Ok(false) };
    if new.is_empty() {
        return Ok(false);
    }
    let Value::Object(mut all) = json!(now) else { return Ok(false) };
    for (k, v) in new {
        if !v.is_null() && all.contains_key(&k) {
            all.insert(k, v);
        }
    }
    let Some(mut p) = serde_json::from_value::<Preferences>(Value::Object(all)).ok() else { return Ok(false) };
    // They name calendars of the other server.
    p.invite_target = now.invite_target.clone();
    if let Some(c) = &mut p.calendar_alerts {
        c.muted = now.calendar_alerts.as_ref().map(|x| x.muted.clone()).unwrap_or_default()
    }
    p.account_sounds = p.account_sounds.into_iter().filter_map(|(k, s)| Some((boxes.get(&k)?.clone(), s))).collect();
    p.signatures = p.signatures.into_iter().filter_map(|(k, t)| Some((boxes.get(&k)?.clone(), t))).collect();
    if let Some(s) = &mut p.signature_use {
        // Empty means "none", and stays so. One that didn't come through counts as not chosen.
        let id = |x: Option<String>| x.and_then(|x| if x.is_empty() { Some(x) } else { ids.get(&x).cloned() });
        s.boxes = std::mem::take(&mut s.boxes)
            .into_iter()
            .filter_map(|(k, c)| {
                Some((
                    if k.is_empty() { k } else { boxes.get(&k)?.clone() },
                    Choice { fresh: id(c.fresh), reply: id(c.reply) },
                ))
            })
            .collect();
    }
    if !p.valid() {
        return Ok(false);
    }
    signatures::fill_texts(a, u, &mut p)?;
    a.c.db.save_preferences(u, &p)?;
    a.c.calendars.moved(u);
    Ok(true)
}
async fn replies_in(a: &App, user: Option<&str>, l: Vec<ReadyReply>) -> Outcome<usize> {
    let mut clean = vec![];
    for r in l.into_iter().take(MAX_REPLIES) {
        if let Ok(mut r) = r.clean(crypto::new_id()).await {
            if user.is_some() {
                r.senders.clear()
            }
            clean.push(r)
        }
    }
    a.c.db.change_replies(user, |there| {
        let before = there.len();
        for r in clean {
            if there.len() < MAX_REPLIES && !there.iter().any(|x| x.name == r.name && x.html == r.html) {
                there.push(r)
            }
        }
        there.sort_by_key(|x| x.name.to_lowercase());
        Ok(there.len() - before)
    })
}
async fn office_in(a: &App, o: Office) -> Outcome<usize> {
    let mut clean = vec![];
    for s in o.signatures.into_iter().take(MAX_OFFICE) {
        if let Ok(s) = office::validated(s, crypto::new_id()).await {
            clean.push(s)
        }
    }
    let mut n = a.c.db.change_office_signatures(|there| {
        let before = there.len();
        for s in clean {
            if there.len() < MAX_OFFICE
                && !there.iter().any(|x| x.name == s.name && x.html == s.html && x.senders == s.senders)
            {
                there.push(s)
            }
        }
        Ok(there.len() - before)
    })?;
    // Who is already described here stays as described here.
    let mut people = a.c.db.office_people()?;
    let known = people.len();
    for (who, d) in o.people {
        people.entry(who.trim().to_lowercase()).or_insert(d);
    }
    if let Ok(p) = crate::office::tidy(people) {
        n += p.len().saturating_sub(known);
        a.c.db.save_office_people(&p)?
    }
    n += replies_in(a, None, o.replies).await?;
    let there = a.c.db.office_away()?;
    let mut l = there.clone();
    l.extend(o.away.into_iter().filter(|x| !there.iter().any(|y| y.email.eq_ignore_ascii_case(x.email.trim()))));
    if let Ok(l) = away::tidy(l) {
        n += l.len().saturating_sub(there.len());
        a.c.db.save_office_away(&l)?
    }
    Ok(n)
}
