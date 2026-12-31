//! Actions on messages, spam, "mark all as read", suggested recipients.
use super::*;

#[derive(Deserialize)]
pub(super) struct Actions {
    messages: Vec<Ref>,
    action: Action,
}
pub(super) async fn actions(State(a): State<App>, me: Me, JsonBody(x): JsonBody<Actions>) -> ApiResult {
    let v = execute_actions(&a, &me.u.id, x.messages, &x.action).await?;
    if me.u.preferences.spam_filter && matches!(x.action, Action::Move { .. } | Action::Archive) {
        learn_from(&a, me.u.id, &v["undo"], matches!(x.action, Action::Archive))
    }
    Ok(Json(v))
}
/// The filter learns from what the user moves: into Spam, out of Spam and, as an example of good mail, into Archive.
/// What assistants move doesn't count: a message written on purpose could convince them. Done after answering,
/// one at a time and in order: if the message was put back meanwhile, it is no longer there and nothing is learnt.
pub(super) fn learn_from(a: &App, u: String, undo: &Value, archive: bool) {
    static ROW: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let relocated: Vec<(Ref, Vec<u32>, String)> = undo
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| {
            let t = |k: &str| x[k].as_str().map(str::to_string);
            let uids: Vec<u32> =
                x["uids"].as_array()?.iter().filter_map(|n| n.as_u64().map(|n| n as u32)).take(200).collect();
            Some((
                Ref { account_id: t("accountId")?, folder: t("folder")?, uid: 0, uid_validity: t("uidValidity")? },
                uids,
                t("restoreTo")?,
            ))
        })
        .collect();
    if relocated.is_empty() {
        return;
    }
    let a = a.clone();
    tokio::spawn(async move {
        let _f = ROW.lock().await;
        for (r, uids, before) in relocated {
            let p = &a.c.mail;
            let (from, target) =
                (p.usage(&u, &r.account_id, &before).await, p.usage(&u, &r.account_id, &r.folder).await);
            let (spam, by_hand) = match (from, target) {
                (Some(FolderUse::Junk), Some(FolderUse::Junk | FolderUse::Trash)) => continue,
                (_, Some(FolderUse::Junk)) => (true, true),
                (Some(FolderUse::Junk), _) => (false, true),
                _ if archive && before == "INBOX" => (false, false),
                _ => continue,
            };
            match tokio::time::timeout(Duration::from_secs(60), p.summaries(&u, &r, &uids)).await {
                Ok(Ok(l)) => {
                    if let Err(e) = crate::spam::learn(&a.c.db, &u, &l, spam, by_hand) {
                        tracing::warn!(error = %e, "spam: non imparato")
                    } else if by_hand && !l.is_empty() {
                        a.c.event(&u, json!({"type": "changed"}))
                    }
                }
                Ok(Err(e)) => tracing::info!(error = %e, "spam: messaggi non riletti"),
                Err(_) => tracing::info!("spam: casella troppo lenta"),
            }
        }
    });
}
#[derive(Deserialize)]
pub(super) struct NotSpam {
    messages: Vec<Ref>,
}
/// "Not spam" on messages that are already in their place.
pub(super) async fn not_spam(State(a): State<App>, me: Me, JsonBody(x): JsonBody<NotSpam>) -> ApiResult {
    if x.messages.is_empty() || x.messages.len() > 200 {
        return Err(AppError::Data(tr!("Richiesta non valida")));
    }
    for r in &x.messages {
        valid_reference(r)?;
        a.c.db.must_own(&me.u.id, &r.account_id)?;
        crate::spam::learn(&a.c.db, &me.u.id, &a.c.mail.summaries(&me.u.id, r, &[r.uid]).await?, false, true)?;
    }
    Ok(Json(json!({"ok": true})))
}
pub(super) async fn spam_counts(State(a): State<App>, me: Me) -> ApiResult {
    let (s, b) = a.c.db.spam_counts(&me.u.id)?;
    Ok(Json(json!({"spam": s, "ham": b})))
}
pub(super) async fn spam_forget(State(a): State<App>, me: Me) -> ApiResult {
    a.c.db.spam_forget(&me.u.id)?;
    Ok(Json(json!({"spam": 0, "ham": 0})))
}
/// Learns from the mail already there: what is in Spam and what is in the inbox, read and not looking like spam. Only if the user asks.
pub(super) async fn spam_from_mail(State(a): State<App>, me: Me) -> ApiResult {
    const HOW_MANY: usize = 200;
    let u = &me.u.id;
    a.limits
        .attempt(&[(&format!("spam:{u}"), 10)])
        .map_err(|_| AppError::Code(429, tr!("Troppe richieste. Riprova fra qualche minuto.")))?;
    let errors = futures::future::join_all(a.c.db.mailboxes(u)?.into_iter().map(|c| {
        let a = &a;
        async move {
            let job = async {
                if let Some(s) = a.c.mail.special(u, &c.id, FolderUse::Junk).await? {
                    crate::spam::learn(
                        &a.c.db,
                        u,
                        &a.c.mail.examples(u, &c.id, &s, HOW_MANY, true).await?,
                        true,
                        false,
                    )?;
                }
                let mut l = a.c.mail.examples(u, &c.id, "INBOX", HOW_MANY, false).await?;
                crate::spam::mark(&a.c.db, u, &mut l)?;
                crate::spam::learn(&a.c.db, u, l.iter().filter(|r| r.spam.is_none()), false, false).map(drop)
            };
            match tokio::time::timeout(Duration::from_secs(90), job).await {
                Ok(Ok(())) => None,
                Ok(Err(e)) => Some(json!({"accountId": c.id, "error": e.to_string()})),
                Err(_) => Some(
                    json!({"accountId": c.id, "error": tr!("Il server di posta impiega troppo. Riprova fra poco.")}),
                ),
            }
        }
    }))
    .await
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    let (s, b) = a.c.db.spam_counts(u)?;
    Ok(Json(json!({"spam": s, "ham": b, "errors": errors})))
}
/// An assistant did it: open windows don't know and get refreshed.
pub fn after_actions(a: &App, u: &str) {
    a.c.event(u, json!({"type": "changed"}))
}
pub async fn execute_actions(a: &App, u: &str, messages: Vec<Ref>, action: &Action) -> Outcome<Value> {
    if messages.is_empty() || messages.len() > 1000 {
        return Err(AppError::Data(tr!("Da 1 a 1000 messaggi per volta")));
    }
    let mut groups: Vec<(Ref, Vec<u32>)> = vec![];
    for m in messages {
        valid_reference(&m)?;
        a.c.db.must_own(u, &m.account_id)?;
        match groups
            .iter_mut()
            .find(|g| g.0.account_id == m.account_id && g.0.folder == m.folder && g.0.uid_validity == m.uid_validity)
        {
            Some(g) => g.1.push(m.uid),
            None => {
                let i = m.uid;
                groups.push((m, vec![i]))
            }
        }
    }
    let (mut undo, mut permanent, mut create) = (vec![], false, vec![]);
    for (r, mut uids) in groups {
        uids.sort_unstable();
        uids.dedup();
        let e = match action {
            Action::Snooze { until } => a.c.snooze(u, &r, &uids, until).await?,
            Action::Unsnooze => a.c.wake_snoozed(u, &r, &uids).await?,
            z => {
                if let Action::Move { destination } = z
                    && (destination.is_empty() || destination.len() > 1000)
                {
                    return Err(AppError::Data(tr!("Cartella non valida")));
                }
                let e = a.c.mail.action(u, &r, &uids, z).await?;
                // A snoozed message moved by hand no longer comes back by itself.
                if !matches!(z, Action::Seen { .. } | Action::Flagged { .. }) {
                    a.c.db.remove_snoozed(&r.account_id, &r.folder, &r.uid_validity, &uids)?
                }
                e
            }
        };
        if r.folder == "INBOX" && !matches!(action, Action::Flagged { .. }) {
            a.c.changed_arrival(u, &r.account_id)
        }
        undo.extend(e.undo);
        permanent |= e.permanent;
        create.extend(e.created);
    }
    Ok(json!({"undo": undo, "permanent": permanent, "createdFolders": create}))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct AllRead {
    account_id: Option<String>,
    folder: String,
}
/// A folder, or the inbox of all mailboxes. If one mailbox doesn't answer the others are done all the same.
pub(super) async fn all_read(State(a): State<App>, me: Me, JsonBody(x): JsonBody<AllRead>) -> ApiResult {
    let u = &me.u.id;
    if x.folder.is_empty() || x.folder.len() > 1000 {
        return Err(AppError::Data(tr!("Cartella non valida")));
    }
    if let Some(t) = x.folder.strip_prefix(crate::topics::FOLDER) {
        let l = a.c.mail.unread_of(u, t)?;
        if l.is_empty() {
            return Ok(Json(json!({"marked": [], "errors": []})));
        }
        let mut completed: Vec<Value> = vec![];
        for r in &l {
            match completed.iter_mut().find(|f| {
                f["accountId"] == r.account_id && f["folder"] == r.folder && f["uidValidity"] == r.uid_validity
            }) {
                Some(f) => {
                    if let Some(u) = f["uids"].as_array_mut() {
                        u.push(json!(r.uid))
                    }
                }
                None => completed.push(json!({
                    "accountId": r.account_id,
                    "folder": r.folder,
                    "uidValidity": r.uid_validity,
                    "uids": [r.uid],
                })),
            }
        }
        execute_actions(&a, u, l, &Action::Seen { value: true }).await?;
        return Ok(Json(json!({"marked": completed, "errors": []})));
    }
    let target: Vec<ListSource> = match x.account_id {
        Some(c) => {
            a.c.db.must_own(u, &c)?;
            vec![ListSource::new(c, x.folder)]
        }
        None => all(&a, u, Some(&x.folder)).await?,
    };
    // With tens of thousands of messages it takes minutes: more than browsers wait, and it must finish even if the page is closed.
    let (done, ready) = tokio::sync::oneshot::channel();
    let (a, u) = (a.clone(), u.clone());
    crate::language::spawn(async move {
        let r = mark_all(&a, &u, target).await;
        if let Err(r) = done.send(r) {
            let (how_many, errors) = match r {
                Ok(v) => (
                    v["marked"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|m| m["uids"].as_array().map_or(0, Vec::len))
                        .sum::<usize>(),
                    v["errors"].clone(),
                ),
                Err(e) => (0, json!([{"accountId": "", "error": e.to_string()}])),
            };
            a.c.event(&u, json!({"type": "readAll", "marked": how_many, "errors": errors}));
        }
    });
    match tokio::time::timeout(READ_WAIT, ready).await {
        Ok(Ok(r)) => r.map(Json),
        Ok(Err(_)) => Err(AppError::Internal("segna tutto come letto interrotto".into())),
        Err(_) => Ok(Json(json!({"marked": [], "errors": [], "pending": true}))),
    }
}
/// After this the page stops waiting, and gets a notice at the end.
pub(super) const READ_WAIT: Duration = Duration::from_secs(8);
pub(super) async fn mark_all(a: &App, u: &str, target: Vec<ListSource>) -> Outcome<Value> {
    let only = target.len() == 1;
    let outcomes = futures::future::join_all(target.iter().map(|s| a.c.mail.all_read(u, s))).await;
    let (mut completed, mut errors) = (vec![], vec![]);
    for (ListSource { mailbox: c, folder: f, .. }, e) in target.into_iter().zip(outcomes) {
        match e {
            Err(e) if only => return Err(e),
            Err(e) => errors.push(json!({"accountId": c, "error": e.to_string()})),
            Ok((_, uids)) if uids.is_empty() => {}
            Ok((v, uids)) => {
                if f == "INBOX" {
                    a.c.changed_arrival(u, &c)
                }
                completed.push(json!({"accountId": c, "folder": f, "uidValidity": v, "uids": uids}));
            }
        }
    }
    for m in &completed {
        a.c.event(u, json!({"type": "mailbox", "accountId": m["accountId"], "folder": m["folder"]}))
    }
    Ok(json!({"marked": completed, "errors": errors}))
}
#[derive(Deserialize)]
pub(super) struct Search {
    #[serde(default)]
    q: String,
}
pub(super) async fn recipients(
    State(a): State<App>,
    me: Me,
    QueryParams(q): QueryParams<Search>,
) -> Outcome<Json<Vec<MailAddress>>> {
    Ok(Json(a.c.mail.hints(&me.u.id, q.q.chars().take(200).collect::<String>().trim())?))
}
