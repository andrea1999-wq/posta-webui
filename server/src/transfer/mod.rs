//! Takes mail out of a mailbox and puts it back: a ZIP with one MBOX file per folder. Here the jobs, and the routes.
//! The export goes straight from the mail server to whoever downloads it, nothing is kept here. The import is uploaded in
//! pieces, then goes on by itself even with the page closed; its file is deleted as soon as it is over.
use crate::{
    api::App,
    auth::Me,
    error::{AppError, Outcome},
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path as UrlPath, State},
    routing::{delete, get, post, put},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

mod archive;
mod export;
mod import;
mod mbox;
mod names;
mod upload;

use upload::{PIECE, Uploaded};

const EXPIRES: Duration = Duration::from_secs(24 * 3600);
/// Between choosing the password and the start of the download.
const KEY_VALID: Duration = Duration::from_secs(120);
/// How many times in a row a lost connection is tried again.
const ATTEMPTS: u32 = 5;
const MAX_MESSAGE: usize = 100 * 1024 * 1024;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
/// The client went away, or the user pressed Stop.
fn was_stopped() -> AppError {
    AppError::Internal("fermato".into())
}

struct Job {
    id: String,
    user: String,
    mailbox: String,
    export: bool,
    name: String,
    start: Instant,
    /// Messages done, already there, not managed; and how far: messages when exporting, bytes when importing.
    completed: AtomicU64,
    skipped: AtomicU64,
    failures: AtomicU64,
    point: AtomicU64,
    total: AtomicU64,
    enough: AtomicBool,
    state: Mutex<(&'static str, String)>,
    folder: Mutex<String>,
}
impl Job {
    fn new(id: String, user: &str, mailbox: &str, export: bool, name: String, total: u64) -> Arc<Self> {
        Arc::new(Job {
            id,
            user: user.into(),
            mailbox: mailbox.into(),
            export,
            name,
            start: Instant::now(),
            completed: 0.into(),
            skipped: 0.into(),
            failures: 0.into(),
            point: 0.into(),
            total: total.into(),
            enough: false.into(),
            state: Mutex::new(("running", String::new())),
            folder: Default::default(),
        })
    }
    fn in_progress(&self) -> bool {
        lock(&self.state).0 == "running"
    }
    fn finish(&self, how: &'static str, error: String) {
        let mut s = lock(&self.state);
        if s.0 == "running" {
            *s = (how, error)
        }
    }
    fn json(&self) -> Value {
        let (state, error) = lock(&self.state).clone();
        let (p, t) = (self.point.load(Relaxed), self.total.load(Relaxed));
        json!({
            "id": self.id,
            "kind": if self.export { "export" } else { "import" },
            "accountId": self.mailbox,
            "name": self.name,
            "state": state,
            "error": if error.is_empty() { Value::Null } else { error.into() },
            "done": self.completed.load(Relaxed),
            "skipped": self.skipped.load(Relaxed),
            "failed": self.failures.load(Relaxed),
            "folder": *lock(&self.folder),
            "percent": if state == "done" { 100 } else if t == 0 { 0 } else { (p.min(t) as f64 / t as f64 * 100.0).min(99.0) as u64 },
        })
    }
}
#[derive(Default)]
pub struct Transfers {
    jobs: Mutex<Vec<Arc<Job>>>,
    uploaded: Mutex<HashMap<String, Uploaded>>,
    /** (user, export) -> its password, until the download starts. */
    keys: Mutex<HashMap<(String, String), (Instant, String)>>,
}

impl Transfers {
    /// At startup: uploads cut off by a stop can't go on.
    pub fn at_startup(data: &Path) -> Self {
        let _ = std::fs::remove_dir_all(data.join("importa"));
        Self::default()
    }
    fn clean(&self) {
        lock(&self.jobs).retain(|l| l.in_progress() || l.start.elapsed() < EXPIRES);
        lock(&self.uploaded).retain(|_, c| {
            let fresh = c.from.elapsed() < EXPIRES;
            if !fresh {
                let _ = std::fs::remove_file(&c.file);
            }
            fresh
        });
        lock(&self.keys).retain(|_, c| c.0.elapsed() < KEY_VALID);
    }
    /// The user is going away: what was running stops, what they uploaded is deleted.
    pub fn forget_user(&self, user: &str) {
        lock(&self.jobs).retain(|l| {
            if l.user == user {
                l.enough.store(true, Relaxed);
                l.finish("cancelled", String::new());
                false
            } else {
                true
            }
        });
        lock(&self.uploaded).retain(|_, c| {
            let stays = c.user != user;
            if !stays {
                let _ = std::fs::remove_file(&c.file);
            }
            stays
        });
        lock(&self.keys).retain(|k, _| k.0 != user);
    }
    fn begin(&self, l: &Arc<Job>) -> Outcome<()> {
        self.clean();
        let mut jobs = lock(&self.jobs);
        if jobs.iter().any(|x| x.user == l.user && x.export == l.export && x.in_progress()) {
            return Err(AppError::Code(
                409,
                if l.export {
                    tr!("C'è già un'esportazione in corso: aspetta che finisca o fermala.")
                } else {
                    tr!("C'è già un'importazione in corso: aspetta che finisca o fermala.")
                },
            ));
        }
        // Only the last outcome of each kind.
        jobs.retain(|x| x.user != l.user || x.export != l.export);
        jobs.push(l.clone());
        Ok(())
    }
}

pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/transfers", get(listing))
        .route("/api/transfers/{id}", delete(remove))
        .route("/api/export", get(export::export).post(export::close))
        .route("/api/import", post(upload::announce))
        .route(
            "/api/import/{id}",
            put(upload::piece).layer(DefaultBodyLimit::max(PIECE + 1024)).post(import::import).delete(upload::discard),
        )
}
async fn listing(State(a): State<App>, me: Me) -> Json<Value> {
    a.transfers.clean();
    Json(lock(&a.transfers.jobs).iter().filter(|l| l.user == me.u.id).map(|l| l.json()).collect::<Vec<_>>().into())
}
/// Stops it if it's running, otherwise forgets its outcome.
async fn remove(State(a): State<App>, me: Me, UrlPath(id): UrlPath<String>) -> Json<Value> {
    lock(&a.transfers.jobs).retain(|l| {
        if l.id == id && l.user == me.u.id {
            let running = l.in_progress();
            l.enough.store(true, Relaxed);
            l.finish("cancelled", String::new());
            running
        } else {
            true
        }
    });
    Json(json!({"ok": true}))
}

#[cfg(test)]
mod tests;
