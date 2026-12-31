//! Signatures with a name, and the templates to start from.
use super::*;
use crate::signatures::{Choice, MAX_HTML, MAX_SIGNATURES, Signature, SignatureUse, Written, from_text};

/// Pictures travel inside the text.
const BODY: usize = 2 * MAX_HTML;

pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/api/signatures", get(list).post(add))
        .route("/api/signatures/{id}", put(change).delete(remove))
        .layer(DefaultBodyLimit::max(BODY))
}
fn shown(s: &Signature) -> Value {
    json!({
        "id": s.id,
        "name": s.name,
        "html": s.html,
        "accountId": s.account_id,
        "template": s.template,
        "design": s.design,
    })
}
fn not_found() -> AppError {
    AppError::Missing(tr!("Questa firma non c'è più"))
}

/// The plain texts the apps read follow what was chosen here.
pub(super) fn fill_texts(a: &App, user: &str, p: &mut Preferences) -> Outcome<()> {
    let Some(u) = &p.signature_use else { return Ok(()) };
    let boxes = a.c.db.mailboxes(user)?.into_iter().map(|c| c.id).collect::<Vec<_>>();
    (p.signature, p.signatures) = u.texts(&a.c.db.signatures(user)?, &boxes);
    Ok(())
}
fn changed(a: &App, me: &Me) -> Outcome<()> {
    // Read again: cleaning the text takes a while, and the choices may have changed meanwhile.
    let Some(mut p) = a.c.db.user(&me.u.id)?.map(|u| u.preferences) else { return Ok(()) };
    fill_texts(a, &me.u.id, &mut p)?;
    a.c.db.save_preferences(&me.u.id, &p)
}
/// An app that only knows the plain text wrote another one: it holds everywhere. A signature that was only text is changed;
/// one with formatting or pictures stays in the list, and a new one takes its place.
pub(super) fn from_app(a: &App, user: &str, before: &Preferences, p: &mut Preferences) -> Outcome<()> {
    let Some(mut u) = p.signature_use.clone() else { return Ok(()) };
    let mut all = a.c.db.signatures(user)?;
    let names: HashMap<String, String> = a.c.db.mailboxes(user)?.into_iter().map(|c| (c.id, c.name)).collect();
    let common = (String::new(), (before.signature != p.signature).then(|| Some(p.signature.clone())));
    let own = names
        .keys()
        .map(|k| (k.clone(), (before.signatures.get(k) != p.signatures.get(k)).then(|| p.signatures.get(k).cloned())));
    for (k, text) in std::iter::once(common).chain(own).filter_map(|(k, t)| Some((k, t?))) {
        let only = (!k.is_empty()).then(|| k.clone());
        let fresh = match text {
            None => None,
            Some(t) if t.trim().is_empty() => Some(String::new()),
            Some(t) => {
                let plain = u.for_new_message(&all, &k).filter(|s| {
                    s.account_id == only && s.html == from_text(String::new(), String::new(), &s.text, None).html
                });
                if plain.is_none() && all.len() >= MAX_SIGNATURES {
                    continue;
                }
                let (id, name) = plain.map_or_else(
                    || (crypto::new_id(), names.get(&k).cloned().unwrap_or_else(|| tr!("La mia firma"))),
                    |s| (s.id.clone(), s.name.clone()),
                );
                let s = from_text(id.clone(), name, &t, only);
                a.c.db.save_signature(user, &s)?;
                all.retain(|x| x.id != id);
                all.push(s);
                Some(id)
            }
        };
        u.boxes.entry(k).or_default().fresh = fresh;
    }
    p.signature_use = Some(u);
    fill_texts(a, user, p)
}
/// Once: signatures that were only text get a name, and stay chosen where they were.
fn name_old_signatures(a: &App, me: &Me) -> Outcome<()> {
    let (user, mut p) = (&me.u.id, me.u.preferences.clone());
    let mut boxes = HashMap::new();
    let mut keep = |k: &str, name: String, text: &str| -> Outcome<()> {
        // The same id if two pages ask together.
        let id = if text.trim().is_empty() {
            String::new()
        } else {
            crypto::sha256_hex(format!("firma:{user}:{k}").as_bytes())[..32].to_string()
        };
        if !id.is_empty() {
            a.c.db.save_signature(user, &from_text(id.clone(), name, text, (!k.is_empty()).then(|| k.to_string())))?
        }
        boxes.insert(k.to_string(), Choice { fresh: Some(id), reply: None });
        Ok(())
    };
    keep("", tr!("La mia firma"), &p.signature)?;
    for c in a.c.db.mailboxes(user)? {
        if let Some(t) = p.signatures.get(&c.id) {
            keep(&c.id, c.name, t)?
        }
    }
    p.signature_use = Some(SignatureUse { boxes, ..Default::default() });
    a.c.db.save_preferences(user, &p)
}

async fn list(State(a): State<App>, me: Me) -> ApiResult {
    if me.u.preferences.signature_use.is_none() {
        name_old_signatures(&a, &me)?
    }
    Ok(Json(a.c.db.signatures(&me.u.id)?.iter().map(shown).collect()))
}
async fn add(State(a): State<App>, me: Me, JsonBody(w): JsonBody<Written>) -> ApiResult {
    if a.c.db.signatures(&me.u.id)?.len() >= MAX_SIGNATURES {
        return Err(AppError::Data(tr!("Al massimo 60 firme, modelli compresi")));
    }
    save(&a, &me, w, crypto::new_id()).await
}
async fn change(State(a): State<App>, me: Me, Path(id): Path<String>, JsonBody(w): JsonBody<Written>) -> ApiResult {
    if !a.c.db.signatures(&me.u.id)?.iter().any(|s| s.id == id) {
        return Err(not_found());
    }
    save(&a, &me, w, id).await
}
async fn save(a: &App, me: &Me, w: Written, id: String) -> ApiResult {
    if let Some(x) = w.account() {
        a.c.db.must_own(&me.u.id, x)?
    }
    let s = w.clean(id).await?;
    a.c.db.save_signature(&me.u.id, &s)?;
    changed(a, me)?;
    Ok(Json(shown(&s)))
}
async fn remove(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    if !a.c.db.remove_signature(&me.u.id, &id)? {
        return Err(not_found());
    }
    changed(&a, &me)?;
    Ok(Json(json!({"ok": true})))
}
