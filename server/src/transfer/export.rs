//! From the mailbox to a ZIP, straight to whoever downloads it.
use super::{
    ATTEMPTS, Job, KEY_VALID, MAX_MESSAGE, lock,
    mbox::{fingerprint, into_mbox},
    names::{file_name, parts},
    was_stopped,
};
use crate::{
    api::App,
    auth::Me,
    error::{AppError, Outcome},
    imap::{Imap, ListedFolder, P, values::compact_set},
    language, mailbox,
    types::{Account, FolderUse},
};
use axum::{
    Json,
    body::{Body, Bytes},
    extract::{Query, State},
    http::header,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    io::Write,
    sync::{Arc, atomic::Ordering::Relaxed},
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

/// Beyond this an MBOX goes on in another file: many programs don't read larger ones.
const MAX_MBOX: u64 = 2_000_000_000;
const MIN_PASSWORD: usize = 8;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ExportRequest {
    account_id: String,
    folder: Option<String>,
    id: String,
    /** Its password came just before (see `close`). */
    locked: Option<String>,
}
#[derive(Deserialize)]
pub(super) struct Key {
    id: String,
    password: String,
}

enum ToFile {
    Open(String),
    Bytes(Vec<u8>),
    End,
}

/// The password of an export about to start: not in the address of the download, which ends up in logs and histories.
pub(super) async fn close(State(a): State<App>, me: Me, Json(q): Json<Key>) -> Outcome<Json<Value>> {
    if q.id.len() > 64 || q.id.is_empty() || q.password.len() > 1000 {
        return Err(AppError::Data(tr!("Richiesta non valida")));
    }
    if q.password.chars().count() < MIN_PASSWORD {
        return Err(AppError::Data(tr!("Per il file serve una password di almeno {0} caratteri", MIN_PASSWORD)));
    }
    a.transfers.clean();
    let mut c = lock(&a.transfers.keys);
    c.retain(|k, _| k.0 != me.u.id);
    c.insert((me.u.id, q.id), (Instant::now(), q.password));
    Ok(Json(json!({"ok": true})))
}
pub(super) async fn export(State(a): State<App>, me: Me, q: Query<ExportRequest>) -> Outcome<Response> {
    let u = me.u.id.clone();
    if q.id.len() > 64 || q.id.is_empty() {
        return Err(AppError::Data(tr!("Richiesta non valida")));
    }
    let mailbox = a.c.db.mailbox(&u, &q.account_id)?;
    let today = time::OffsetDateTime::now_utc().date();
    let name = format!(
        "Posta-{}-{today}.zip",
        file_name(&mailbox.email)
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || "@.-_".contains(c) { c } else { '_' })
            .collect::<String>()
    );
    // Before connecting: a download that doesn't start can't say why, the page reads it here.
    let l = Job::new(q.id.clone(), &u, &mailbox.id, true, name.clone(), 0);
    a.transfers.begin(&l)?;
    let key =
        lock(&a.transfers.keys).remove(&(u.clone(), q.id.clone())).filter(|c| c.0.elapsed() < KEY_VALID).map(|c| c.1);
    // Never in the clear if a password was asked for.
    if q.locked.is_some() && key.is_none() {
        let e = AppError::Data(tr!("La password del file non è arrivata: riprova."));
        l.finish("failed", e.to_string());
        return Err(e);
    }
    prepare(a, u, mailbox, q.folder.clone(), l.clone(), name, key)
        .await
        .inspect_err(|e| l.finish("failed", e.to_string()))
}
async fn prepare(
    a: App,
    u: String,
    mailbox: Account,
    folder: Option<String>,
    l: Arc<Job>,
    name: String,
    key: Option<String>,
) -> Outcome<Response> {
    let mut i = Imap::connect(&mailbox.imap, a.c.cfg.internal_hosts).await?;
    let all = i.listing().await?;
    let mut choices: Vec<ListedFolder> = all
        .iter()
        .filter(|v| {
            mailbox::can_open(v)
                && match &folder {
                    Some(f) => v.path == *f,
                    None => mailbox::use_of(&all, v) != Some(FolderUse::Flagged),
                }
        })
        .cloned()
        .collect();
    if choices.is_empty() {
        return Err(AppError::Missing(tr!("Cartella non trovata")));
    }
    // "All mail" last: of what is also in another folder, only the first copy.
    let of_everything = |v: &ListedFolder| mailbox::use_of(&all, v) == Some(FolderUse::All);
    choices.sort_by_key(|v| (of_everything(v), v.path != "INBOX"));
    let duplicates = choices.len() > 1 && choices.iter().any(of_everything);
    let mut taken = HashSet::new();
    let list: Vec<(String, bool, String)> = choices
        .iter()
        .map(|v| {
            let base = parts(&all, v).iter().map(|x| file_name(x)).collect::<Vec<_>>().join("/");
            let mut n = base.clone();
            let mut k = 2;
            while !taken.insert(n.to_lowercase()) {
                n = format!("{base} ({k})");
                k += 1
            }
            (v.path.clone(), of_everything(v), n)
        })
        .collect();
    let (tx, mut rx) = mpsc::channel::<ToFile>(4);
    let (outside, body) = mpsc::channel::<Result<Bytes, std::io::Error>>(8);
    let error = outside.clone();
    let writes = tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        let mut z = ::zip::ZipWriter::new_stream(std::io::BufWriter::with_capacity(64 * 1024, Output(outside)));
        let how = ::zip::write::SimpleFileOptions::default()
            .compression_method(::zip::CompressionMethod::Deflated)
            .compression_level(Some(4));
        let how = match &key {
            Some(p) => how.with_aes_encryption(::zip::AesMode::Aes256, p),
            None => how,
        };
        let mut finished = false;
        while let Some(v) = rx.blocking_recv() {
            match v {
                ToFile::Open(n) => z.start_file(n, how)?,
                ToFile::Bytes(b) => z.write_all(&b)?,
                ToFile::End => {
                    finished = true;
                    break;
                }
            }
        }
        // Without its end the file is recognised as broken: better than one that looks whole.
        if !finished {
            return Err(std::io::ErrorKind::Interrupted.into());
        }
        z.finish()?.into_inner().flush()
    });
    let (c, l2) = (a.clone(), l.clone());
    language::spawn(async move {
        let r = read_everything(&c, &u, i, &mailbox, &list, duplicates, &l2, &tx).await;
        if r.is_ok() {
            let _ = tx.send(ToFile::End).await;
        }
        drop(tx);
        let written = matches!(writes.await, Ok(Ok(())));
        match r {
            Ok(()) if written => l2.finish("done", String::new()),
            Err(AppError::Internal(_)) | Ok(()) => l2.finish("cancelled", String::new()),
            Err(e) => {
                tracing::info!(error = %e, "esportazione interrotta");
                l2.finish("failed", e.to_string())
            }
        }
        if !written {
            let _ = error.send(Err(std::io::ErrorKind::Interrupted.into())).await;
        }
    });
    let body = Body::from_stream(futures::stream::unfold(body, |mut r| async move { r.recv().await.map(|x| (x, r)) }));
    // "identity": already compressed, compressing it again would only slow it down.
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (header::CONTENT_ENCODING, "identity".into()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\"")),
            (header::CACHE_CONTROL, "no-store".into()),
            (header::CONTENT_SECURITY_POLICY, "default-src 'none'; sandbox".into()),
        ],
        body,
    )
        .into_response())
}
struct Output(mpsc::Sender<Result<Bytes, std::io::Error>>);
impl Write for Output {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.blocking_send(Ok(Bytes::copy_from_slice(b))).map_err(|_| std::io::ErrorKind::BrokenPipe)?;
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
#[allow(clippy::too_many_arguments)]
async fn read_everything(
    a: &App,
    u: &str,
    mut i: Imap,
    mailbox: &Account,
    list: &[(String, bool, String)],
    duplicates: bool,
    l: &Job,
    tx: &mpsc::Sender<ToFile>,
) -> Outcome<()> {
    let mut opened = vec![];
    for (path, ..) in list {
        opened.push(match i.open(path).await {
            Ok(x) => x.exist as u64,
            Err(e @ (AppError::Network(_) | AppError::Time(_))) => return Err(e),
            Err(_) => 0,
        })
    }
    l.total.store(opened.iter().sum(), Relaxed);
    let (mut seen, mut lost) = (HashSet::new(), String::new());
    for (path, everything, name) in list {
        *lock(&l.folder) = path.clone();
        let mut validity = match i.reopen(path).await {
            Ok(x) => x.validity,
            Err(e @ (AppError::Network(_) | AppError::Time(_))) => return Err(e),
            Err(e) => {
                lost += &format!("{path}: {e}\r\n");
                l.failures.fetch_add(1, Relaxed);
                continue;
            }
        };
        let mut to_do = vec![];
        let mut uids = i.search(&[P::C("ALL")], true).await?;
        uids.sort_unstable();
        // An empty folder is still a folder.
        send_out(tx, ToFile::Open(format!("{name}.mbox"))).await?;
        let (mut written, mut part, mut failed) = (0u64, 1, 0);
        for group in uids.chunks(500) {
            let mut sizes: Option<Vec<(u32, u64)>> = None;
            loop {
                if l.enough.load(Relaxed) {
                    return Err(was_stopped());
                }
                let step: Outcome<bool> = async {
                    if sizes.is_none() {
                        let mut m: Vec<_> = i
                            .fetch(&compact_set(group), "UID RFC822.SIZE", true)
                            .await?
                            .into_iter()
                            .map(|p| (p.uid, p.size))
                            .collect();
                        m.sort_unstable();
                        m.reverse();
                        sizes = Some(m);
                    }
                    let m = sizes.as_mut().expect("appena lette");
                    // Together until they are a few megabytes: one request each would take forever.
                    if to_do.is_empty() {
                        let mut weight = 0;
                        while let Some((uid, n)) = m.last().copied() {
                            if n > MAX_MESSAGE as u64 {
                                m.pop();
                                l.failures.fetch_add(1, Relaxed);
                                l.point.fetch_add(1, Relaxed);
                                lost += &format!("{path}, UID {uid}: {}\r\n", tr!("messaggio troppo grande"));
                                continue;
                            }
                            if !to_do.is_empty() && (weight + n > 4 << 20 || to_do.len() >= 50) {
                                break;
                            }
                            weight += n;
                            to_do.push(uid);
                            m.pop();
                        }
                        if to_do.is_empty() {
                            return Ok(true);
                        }
                    }
                    let mut taken = i.fetch(&compact_set(&to_do), "UID FLAGS INTERNALDATE BODY.PEEK[]", true).await?;
                    taken.sort_by_key(|p| p.uid);
                    let mut requested: HashSet<u32> = to_do.drain(..).collect();
                    for p in taken {
                        let Some(raw) = p.sections.first() else { continue };
                        if !requested.remove(&p.uid) {
                            continue;
                        }
                        l.point.fetch_add(1, Relaxed);
                        if duplicates {
                            let new = seen.insert(fingerprint(raw));
                            if *everything && !new {
                                l.skipped.fetch_add(1, Relaxed);
                                continue;
                            }
                        }
                        let b = into_mbox(raw, &p.flag, p.arrival);
                        if written > 0 && written + b.len() as u64 > MAX_MBOX {
                            part += 1;
                            written = 0;
                            send_out(tx, ToFile::Open(format!("{name}.part{part}.mbox"))).await?
                        }
                        written += b.len() as u64;
                        send_out(tx, ToFile::Bytes(b)).await?;
                        l.completed.fetch_add(1, Relaxed);
                    }
                    // Deleted in the meantime: nothing to keep.
                    l.point.fetch_add(requested.len() as u64, Relaxed);
                    Ok(false)
                }
                .await;
                match step {
                    Ok(true) => break,
                    Ok(false) => failed = 0,
                    Err(e @ (AppError::Network(_) | AppError::Time(_))) if failed < ATTEMPTS => {
                        failed += 1;
                        tracing::info!(error = %e, "esportazione: riprovo");
                        tokio::time::sleep(Duration::from_secs(2 << failed)).await;
                        // With the password or the access of now, that may have changed.
                        let Ok(mut n) =
                            Imap::connect(&a.c.db.mailbox(u, &mailbox.id)?.imap, a.c.cfg.internal_hosts).await
                        else {
                            continue;
                        };
                        let x = n.reopen(path).await?;
                        if x.validity != validity {
                            return Err(AppError::Expired);
                        }
                        validity = x.validity;
                        i = n;
                    }
                    Err(e) => return Err(e),
                }
            }
        }
    }
    if !lost.is_empty() {
        send_out(tx, ToFile::Open(format!("{}.txt", tr!("Non esportati")))).await?;
        send_out(tx, ToFile::Bytes(lost.into_bytes())).await?
    }
    i.sign_out().await;
    Ok(())
}
async fn send_out(tx: &mpsc::Sender<ToFile>, v: ToFile) -> Outcome<()> {
    tx.send(v).await.map_err(|_| was_stopped())
}
