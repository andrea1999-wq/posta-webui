//! From the uploaded file into the mailbox, without repeating what is already there.
use super::{
    ATTEMPTS, Job,
    archive::{Lock, check_lock, read_file},
    lock,
    mbox::{Match, fingerprint},
    names::find,
    upload::not_found,
    was_stopped,
};
use crate::{
    api::App,
    auth::Me,
    error::{AppError, Outcome},
    imap::{Imap, ListedFolder},
    language, mailbox,
    types::Account,
};
use axum::{
    Json,
    extract::{Path as UrlPath, State},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::atomic::Ordering::Relaxed,
    time::Duration,
};
use tokio::sync::mpsc;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Where {
    account_id: String,
    /** Missing: the folders of the file. */
    folder: Option<String>,
    password: Option<String>,
}
/// Deletes the file whatever happens.
struct DeleteOnDrop(PathBuf);
impl Drop for DeleteOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub(super) async fn import(
    State(a): State<App>,
    me: Me,
    UrlPath(id): UrlPath<String>,
    Json(q): Json<Where>,
) -> Outcome<Json<Value>> {
    let u = me.u.id.clone();
    let mailbox = a.c.db.mailbox(&u, &q.account_id)?;
    let (name, size, arrived) = lock(&a.transfers.uploaded)
        .get(&id)
        .filter(|c| c.user == u)
        .map(|c| (c.name.clone(), c.size, c.arrived.clone()))
        .ok_or_else(not_found)?;
    if *arrived.lock().await != size {
        return Err(not_found());
    }
    // Checked before starting: the uploaded file stays, whoever imports only has to type the password again.
    let (f, key) = (
        lock(&a.transfers.uploaded).get(&id).ok_or_else(not_found)?.file.clone(),
        q.password.filter(|p| !p.is_empty()),
    );
    let c = key.clone();
    match tokio::task::spawn_blocking(move || check_lock(&f, c.as_deref()))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
    {
        Lock::Open => {}
        Lock::Closed => return Err(AppError::Code(423, tr!("Questo file è protetto da una password"))),
        Lock::Wrong => return Err(AppError::Code(423, tr!("La password del file non è giusta"))),
    }
    let l = Job::new(id.clone(), &u, &mailbox.id, false, name.clone(), size);
    a.transfers.begin(&l)?;
    let file = DeleteOnDrop(lock(&a.transfers.uploaded).remove(&id).ok_or_else(not_found)?.file);
    let j = l.json();
    language::spawn(async move {
        let (tx, rx) = mpsc::channel(2);
        let (l2, f) = (l.clone(), file.0.clone());
        let reads = language::spawn_blocking(move || read_file(&f, &name, key.as_deref(), &l2, &tx));
        let r = put_everything(&a, &u, &mailbox, q.folder, &l, rx).await;
        let seen = reads.await.unwrap_or_else(|_| Err(tr!("Il file è rovinato")));
        drop(file);
        a.c.import_finished(&mailbox.id);
        a.c.mail.forget(&mailbox.id);
        a.c.event(&u, json!({"type": "reset", "accountId": mailbox.id}));
        let completed = l.completed.load(Relaxed) + l.skipped.load(Relaxed);
        match (r, seen) {
            _ if l.enough.load(Relaxed) => l.finish("cancelled", String::new()),
            (Err(e), _) => {
                tracing::info!(error = %e, "importazione interrotta");
                l.finish("failed", e.to_string())
            }
            (_, Err(e)) => l.finish("failed", e),
            _ if completed == 0 => l.finish("failed", tr!("Nessun messaggio importato: in questo file non ci sono mail che so leggere, o la casella le ha rifiutate. Servono uno ZIP, un MBOX o un EML.")),
            _ => l.finish("done", String::new()),
        }
    });
    Ok(Json(j))
}

async fn already_inside(i: &mut Imap, folder: &str, l: &Job) -> Outcome<HashSet<u64>> {
    let n = i.reopen(folder).await?.exist;
    let mut s = HashSet::with_capacity(n as usize);
    let mut from = 1;
    while from <= n {
        if l.enough.load(Relaxed) {
            return Err(was_stopped());
        }
        let a = (from + 999).min(n);
        s.extend(
            i.fetch(&format!("{from}:{a}"), "UID BODY.PEEK[HEADER.FIELDS (MESSAGE-ID DATE FROM SUBJECT)]", false)
                .await?
                .iter()
                .filter_map(|p| p.sections.first())
                .map(|x| fingerprint(x)),
        );
        from = a + 1;
    }
    Ok(s)
}
struct Destination {
    path: String,
    inside: HashSet<u64>,
    marked: bool,
}

async fn put_everything(
    a: &App,
    u: &str,
    mailbox: &Account,
    fixed: Option<String>,
    l: &Job,
    mut rx: mpsc::Receiver<Option<Match>>,
) -> Outcome<()> {
    let connect = || async { Imap::connect(&a.c.db.mailbox(u, &mailbox.id)?.imap, a.c.cfg.internal_hosts).await };
    let mut i = connect().await?;
    let mut items = i.listing().await?;
    if let Some(f) = &fixed
        && !items.iter().any(|v| v.path == *f && mailbox::can_open(v))
    {
        return Err(AppError::Missing(tr!("Cartella non trovata")));
    }
    let mut target: HashMap<Vec<String>, Destination> = HashMap::new();
    let mut in_a_row = 0;
    while let Some(t) = rx.recv().await {
        if l.enough.load(Relaxed) {
            return Ok(());
        }
        let Some(t) = t else {
            l.failures.fetch_add(1, Relaxed);
            continue;
        };
        let k = if fixed.is_some() { vec![] } else { t.folder.clone() };
        let who = fingerprint(&t.raw);
        let mut attempt = 0;
        loop {
            let r: Outcome<bool> = async {
                if !target.contains_key(&k) {
                    let path = match &fixed {
                        Some(f) => f.clone(),
                        None => find_or_create(&mut i, &mut items, &k).await?,
                    };
                    let inside = already_inside(&mut i, &path, l).await?;
                    target.insert(k.clone(), Destination { path, inside, marked: false });
                }
                let d = target.get_mut(&k).expect("appena messa");
                *lock(&l.folder) = d.path.clone();
                if d.inside.contains(&who) {
                    return Ok(false);
                }
                // Old messages come in last: without this they would be listed above today's.
                if !d.marked {
                    a.c.db.mark_mixed(&mailbox.id, &d.path)?;
                    d.marked = true
                }
                if d.path == "INBOX" {
                    a.c.imported(&mailbox.id, &t.raw)
                }
                let added = i.add(&d.path, &t.flag, t.when, &t.raw).await?;
                if d.path == "INBOX"
                    && let Some((_, uid)) = added
                {
                    a.c.imported_uid(&mailbox.id, uid)
                }
                d.inside.insert(who);
                Ok(true)
            }
            .await;
            match r {
                Ok(new) => {
                    if new { &l.completed } else { &l.skipped }.fetch_add(1, Relaxed);
                    in_a_row = 0;
                    break;
                }
                Err(e @ (AppError::Network(_) | AppError::Time(_))) => {
                    attempt += 1;
                    if attempt > ATTEMPTS {
                        return Err(e);
                    }
                    tracing::info!(error = %e, "importazione: riprovo");
                    tokio::time::sleep(Duration::from_secs(1 << attempt)).await;
                    if l.enough.load(Relaxed) {
                        return Ok(());
                    }
                    // It may have arrived without us knowing: the folder is read again before trying once more.
                    target.remove(&k);
                    match connect().await {
                        Ok(n) => i = n,
                        Err(AppError::Network(_) | AppError::Time(_)) => {}
                        Err(e) => return Err(e),
                    }
                }
                Err(AppError::Server(m)) => {
                    // This one was refused. Many in a row: it isn't about the message (mailbox full, folder not writable).
                    l.failures.fetch_add(1, Relaxed);
                    in_a_row += 1;
                    if in_a_row >= 20 {
                        return Err(AppError::Server(m));
                    }
                    break;
                }
                Err(e) => return Err(e),
            }
        }
    }
    i.sign_out().await;
    Ok(())
}
async fn find_or_create(i: &mut Imap, items: &mut Vec<ListedFolder>, parts: &[String]) -> Outcome<String> {
    let imported = [tr!("Importati")];
    let parts = if parts.is_empty() { &imported[..] } else { parts };
    if let Some(p) = find(items, &i.prefix().await, parts) {
        return Ok(p);
    }
    let delim = items.iter().map(|v| v.delim.as_str()).find(|d| !d.is_empty()).unwrap_or("").to_string();
    let prefix = i.prefix().await;
    let mut l: Vec<String> =
        parts.iter().map(|x| if delim.is_empty() { x.clone() } else { x.replace(&delim, "_") }).collect();
    // "INBOX." is added by itself.
    if l.len() > 1 && !prefix.is_empty() && l[0].eq_ignore_ascii_case(prefix.trim_end_matches(&delim)) {
        l.remove(0);
    }
    let name = if delim.is_empty() { l.join("_") } else { l.join(&delim) };
    let p = i.create(&name).await.map_err(|e| match e {
        AppError::Server(m) => AppError::Server(tr!("Non riesco a creare la cartella {0}: {1}", name, m)),
        e => e,
    })?;
    *items = i.listing().await?;
    Ok(p)
}
