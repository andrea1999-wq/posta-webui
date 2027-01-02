//! Saved state: users, sessions, mailboxes (encrypted passwords), preferences, outgoing mail (encrypted).
//! The content of received messages is never written to disk. Every query is tied
//! to the user: there is no function that reads a mailbox without saying whose it is.
use crate::{
    crypto::{self, Keys},
    error::{AppError, Outcome},
    language::{self, LANGUAGES, Language},
    oauth::{Client, Provider},
    types::*,
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, RwLock},
};

mod accounts;
mod awaited;
mod calendars;
mod choices;
mod copies;
mod keys;
pub use keys::ACCESS_LIFETIME;
mod learning;
mod migrations;
mod moving;
mod office;
mod openings;
mod outbox;
mod people;
mod personal;
mod recents;
mod sessions;
mod sign_ins;
mod signatures;
#[cfg(test)]
mod tests;
mod users;

pub use awaited::Awaited;
pub use calendars::event_fingerprint;
pub use copies::*;
use migrations::*;
pub use moving::for_vinciraia99;
pub use personal::AwayMark;

/// A session ends after 30 days without use and in any case 90 days after sign-in: a stolen cookie can't
/// stay valid forever just because someone keeps using it.
pub const SESSION_LIFETIME: i64 = 30 * 86_400_000;
pub const MAX_LIFETIME: i64 = 90 * 86_400_000;
/// Sign-in log rows per user. Failed attempts have their own room: whoever makes thousands of them
/// must not be able to erase the traces of the rest.
const MAX_SECURITY_EVENTS: i64 = 200;
const MAX_ASSISTANT_EVENTS: i64 = 1000;
/// Messages waiting to leave per user.
const MAX_OUTGOING: i64 = 200;
const MAX_SUBSCRIPTIONS: i64 = 20;
const MAX_SEARCHES: usize = 50;
/// Unfinished messages per user, and how long they are kept.
const MAX_SAVED: i64 = 20;
const SAVED_LIFETIME: i64 = 30 * 86_400_000;
/// Messages watched for opening, per user, and for how long.
const MAX_TRACKED: i64 = 5000;
const TRACKED_LIFETIME: i64 = 365 * 86_400_000;
/// The same program may request the image several times in a row: within this time it's a single opening.
const SAME_OPENING: i64 = 60_000;
/// How close to the bait an opening has to be to come from the same program.
const AFTER_BAIT: i64 = 120_000;
/// Message check outcomes remembered, per mailbox.
const MAX_CHECKS: i64 = 5000;
/// How much the spam filter remembers, per user. Beyond that, words seen only once and the oldest messages are dropped.
const MAX_WORDS: i64 = 60_000;
const MAX_LEARNED: i64 = 10_000;

#[derive(Clone, Debug)]
pub struct User {
    pub id: String,
    pub username: String,
    pub preferences: Preferences,
    pub totp: bool,
    /** For alerts and background work: the interface's language, the last time it was opened. */
    pub language: Language,
}

#[derive(Clone, Debug)]
pub struct Suspended {
    pub user_id: String,
    pub account_id: String,
    pub folder: String,
    pub uid_validity: String,
    pub uid: u32,
}

#[derive(Clone, Debug)]
pub struct Outgoing {
    pub id: String,
    pub user_id: String,
    pub account_id: String,
    pub due: i64,
    pub state: String,
    pub scheduled: bool,
    pub attempts: u32,
    pub error: Option<String>,
    pub sealed: Vec<u8>,
}

/// A calendar service. `kind`: "caldav" with its credentials, "google" with the refresh token in place of the
/// password, "ics" for an iCal address (which is itself a secret).
#[derive(Clone)]
pub struct CalendarSource {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub url: String,
    pub user: String,
    pub password: String,
}
#[derive(Clone, Debug)]
pub struct Calendar {
    pub id: String,
    pub source: String,
    pub url: String,
    pub name: String,
    pub color: String,
    pub visible: bool,
    pub writes: bool,
}

pub struct Database {
    db: Arc<Mutex<Connection>>,
    keys: Arc<Keys>,
    /** Both sign in on their own site. The flag tells it comes from the server configuration, which wins: see config.rs. */
    oauth: RwLock<HashMap<Provider, (Client, bool)>>,
    /** What was learned from the corrections, already read. */
    pub(crate) schools: crate::corrections::Schools,
}

/// Statements compiled once and used again: the same few hundred are asked over and over.
pub(crate) trait Prepared {
    /// Like `query_row`.
    fn one<T>(
        &self,
        sql: &str,
        p: impl rusqlite::Params,
        f: impl FnOnce(&Row) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T>;
    /// Like `execute`.
    fn run(&self, sql: &str, p: impl rusqlite::Params) -> rusqlite::Result<usize>;
}
impl Prepared for Connection {
    fn one<T>(
        &self,
        sql: &str,
        p: impl rusqlite::Params,
        f: impl FnOnce(&Row) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T> {
        self.prepare_cached(sql)?.query_row(p, f)
    }
    fn run(&self, sql: &str, p: impl rusqlite::Params) -> rusqlite::Result<usize> {
        self.prepare_cached(sql)?.execute(p)
    }
}
/// How many statements stay compiled.
const PREPARED: usize = 256;

impl Database {
    pub fn open(file: &Path, keys: Arc<Keys>) -> Outcome<Self> {
        let mut db = if file == Path::new(":memory:") {
            Connection::open_in_memory()?
        } else {
            if let Some(d) = file.parent() {
                std::fs::create_dir_all(d).map_err(|e| AppError::Internal(format!("{}: {e}", d.display())))?;
            }
            #[cfg(unix)]
            {
                // Before opening it: the file must not be readable by others even for an instant.
                use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .mode(0o600)
                    .open(file)
                    .and_then(|f| f.set_permissions(std::fs::Permissions::from_mode(0o600)))
                    .map_err(|e| AppError::Internal(format!("{}: {e}", file.display())))?;
            }
            Connection::open(file)?
        };
        // Temporary files in memory: in the container only the data folder can be written.
        db.execute_batch("PRAGMA temp_store = MEMORY; PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000; PRAGMA secure_delete = ON;")?;
        let version: usize = db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
        if version > MIGRATIONS.len() {
            return Err(AppError::Internal(format!(
                "il database {} è di una versione più nuova di Posta (schema {version}, questa arriva a {}): aggiorna Posta oppure rimetti la copia di prima",
                file.display(),
                MIGRATIONS.len()
            )));
        }
        moving::adopt(&mut db, file, version)?;
        for (i, m) in MIGRATIONS.iter().enumerate().skip(version) {
            db.execute_batch(&format!("BEGIN; {m} PRAGMA user_version = {}; COMMIT;", i + 1))?;
        }
        // Only now: the migrations change the tables the statements were compiled for.
        db.set_prepared_statement_cache_capacity(PREPARED);
        let a = Database { db: Arc::new(Mutex::new(db)), keys, oauth: Default::default(), schools: Default::default() };
        a.encrypt_recent()?;
        Ok(a)
    }
    pub(crate) fn db(&self) -> MutexGuard<'_, Connection> {
        crate::cache::lock(&self.db)
    }
    pub(crate) fn listing<T>(
        &self,
        sql: &str,
        p: impl rusqlite::Params,
        f: impl FnMut(&Row) -> rusqlite::Result<T>,
    ) -> Outcome<Vec<T>> {
        let db = self.db();
        let mut s = db.prepare_cached(sql)?;
        let r = s.query_map(p, f)?.collect::<Result<Vec<_>, _>>()?;
        Ok(r)
    }
    pub(crate) fn execute(&self, sql: &str, p: impl rusqlite::Params) -> Outcome<usize> {
        Ok(self.db().run(sql, p)?)
    }
}
