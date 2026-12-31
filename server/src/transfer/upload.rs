//! The file to import arrives in pieces, and waits on the disk only until it is used.
use super::lock;
use crate::{
    api::App,
    auth::Me,
    error::{AppError, Outcome},
};
use axum::{
    Json,
    body::Bytes,
    extract::{Path as UrlPath, Query, State},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{fs::File, path::PathBuf, sync::Arc, time::Instant};

/// One piece of the uploaded file: small enough for the proxies in front of Posta.
pub(super) const PIECE: usize = 8 * 1024 * 1024;
const MAX_FILE: u64 = 100 << 30;
/// Left free on the server's disk, whatever is uploaded: this, or a tenth if the disk is small.
const FREE: u64 = 2 << 30;

pub(super) struct Uploaded {
    pub user: String,
    pub name: String,
    pub size: u64,
    pub file: PathBuf,
    pub from: Instant,
    /** One piece at a time. */
    pub arrived: Arc<tokio::sync::Mutex<u64>>,
}

#[derive(Deserialize)]
pub(super) struct Announcement {
    name: String,
    size: u64,
}
pub(super) async fn announce(State(a): State<App>, me: Me, Json(q): Json<Announcement>) -> Outcome<Json<Value>> {
    let t = &a.transfers;
    t.clean();
    if q.size == 0 {
        return Err(AppError::Data(tr!("Il file è vuoto")));
    }
    // Only one per user: the one before was abandoned halfway.
    lock(&t.uploaded).retain(|_, c| {
        let own = c.user == me.u.id;
        if own {
            let _ = std::fs::remove_file(&c.file);
        }
        !own
    });
    let d = a.c.cfg.data.join("importa");
    let broken = |e: std::io::Error| AppError::Internal(format!("importa: {e}"));
    std::fs::create_dir_all(&d).map_err(broken)?;
    let expected: u64 = lock(&t.uploaded).values().map(|c| c.size).sum();
    let space = rustix::fs::statvfs(&d).map_or(u64::MAX, |s| {
        s.f_bavail.saturating_mul(s.f_frsize).saturating_sub(FREE.min(s.f_blocks.saturating_mul(s.f_frsize) / 10))
    });
    if q.size > MAX_FILE || q.size.saturating_add(expected) > space {
        return Err(AppError::Code(
            413,
            tr!(
                "Sul server non c'è abbastanza spazio per questo file. Dividilo in parti più piccole, per esempio una cartella alla volta."
            ),
        ));
    }
    let id = crate::crypto::b64u(&crate::crypto::random::<16>());
    let file = d.join(&id);
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&file).map_err(broken)?;
    let name = q.name.chars().filter(|c| !c.is_control()).take(200).collect();
    lock(&t.uploaded).insert(
        id.clone(),
        Uploaded { user: me.u.id, name, size: q.size, file, from: Instant::now(), arrived: Default::default() },
    );
    Ok(Json(json!({"id": id, "chunk": PIECE})))
}
#[derive(Deserialize)]
pub(super) struct Offset {
    at: u64,
}
/// The answer says how much has arrived: whoever uploads goes on from there, even after losing the connection.
pub(super) async fn piece(
    State(a): State<App>,
    me: Me,
    UrlPath(id): UrlPath<String>,
    q: Query<Offset>,
    b: Bytes,
) -> Outcome<Json<Value>> {
    let (file, size, arrived) = lock(&a.transfers.uploaded)
        .get(&id)
        .filter(|c| c.user == me.u.id)
        .map(|c| (c.file.clone(), c.size, c.arrived.clone()))
        .ok_or_else(not_found)?;
    let mut n = arrived.lock().await;
    if q.at == *n && !b.is_empty() {
        if *n + b.len() as u64 > size {
            return Err(AppError::Data(tr!("Richiesta non valida")));
        }
        let (from, how_many) = (*n, b.len() as u64);
        tokio::task::spawn_blocking(move || {
            use std::os::unix::fs::FileExt;
            File::options().write(true).open(file)?.write_all_at(&b, from)
        })
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .map_err(|e| AppError::Internal(format!("importa: {e}")))?;
        *n += how_many;
    }
    Ok(Json(json!({"received": *n})))
}
pub(super) fn not_found() -> AppError {
    AppError::Missing(tr!("Il caricamento si è interrotto: ricomincia. I messaggi già importati non si ripetono."))
}
pub(super) async fn discard(State(a): State<App>, me: Me, UrlPath(id): UrlPath<String>) -> Json<Value> {
    lock(&a.transfers.uploaded).retain(|k, c| {
        let them = *k == id && c.user == me.u.id;
        if them {
            let _ = std::fs::remove_file(&c.file);
        }
        !them
    });
    Json(json!({"ok": true}))
}
