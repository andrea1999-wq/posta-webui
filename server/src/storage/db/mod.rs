//! Stato salvato: utenti, sessioni, caselle (password cifrate), preferenze, posta in uscita (cifrata).
//! The content of received messages is never written to disk. Every query is tied
//! to the user: there is no function that reads a mailbox without saying whose it is.
use crate::{crypto::{self, Chiavi}, error::{Errore, Esito}, language::{self, LINGUE, Lingua}, oauth::{Chi, Cliente}, types::*};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::{collections::HashMap, path::Path, sync::{Arc, Mutex, MutexGuard, RwLock}};

mod migrations;
mod users;
mod sessions;
mod accounts;
mod sign_ins;
mod calendars;
mod keys;
mod people;
mod recents;
mod learning;
mod openings;
mod choices;
mod signatures;
mod office;
mod personal;
mod awaited;
mod outbox;
mod copies;
mod moving;
#[cfg(test)]
mod tests;

use migrations::*;
pub use copies::*;
pub use awaited::Awaited;
pub use personal::AwayMark;
pub use moving::per_vinciraia99;
pub use calendars::impronta_evento;

/// A session ends after 30 days without use and in any case 90 days after sign-in: a stolen cookie can't
/// stay valid forever just because someone keeps using it.
pub const DURATA_SESSIONE: i64 = 30 * 86_400_000;
pub const DURATA_MASSIMA: i64 = 90 * 86_400_000;
/// Sign-in log rows per user. Failed attempts have their own room: whoever makes thousands of them
/// must not be able to erase the traces of the rest.
const MAX_EVENTI_SICUREZZA: i64 = 200;
const MAX_EVENTI_ASSISTENTI: i64 = 1000;
/// Messages waiting to leave per user.
const MAX_IN_USCITA: i64 = 200;
const MAX_ISCRIZIONI: i64 = 20;
const MAX_RICERCHE: usize = 50;
/// Unfinished messages per user, and how long they are kept.
const MAX_SALVATI: i64 = 20;
const DURATA_SALVATI: i64 = 30 * 86_400_000;
/// Messages watched for opening, per user, and for how long.
const MAX_TRACCIATI: i64 = 5000;
const DURATA_TRACCIATI: i64 = 365 * 86_400_000;
/// The same program may request the image several times in a row: within this time it's a single opening.
const STESSA_APERTURA: i64 = 60_000;
/// How close to the bait an opening has to be to come from the same program.
const DOPO_ESCA: i64 = 120_000;
/// Message check outcomes remembered, per mailbox.
const MAX_CONTROLLI: i64 = 5000;
/// How much the spam filter remembers, per user. Beyond that, words seen only once and the oldest messages are dropped.
const MAX_PAROLE: i64 = 60_000;
const MAX_IMPARATI: i64 = 10_000;

#[derive(Clone, Debug)]
pub struct Utente { pub id: String, pub username: String, pub preferenze: Preferenze, pub totp: bool, /** For alerts and background work: the interface's language, the last time it was opened. */ pub lingua: Lingua }

#[derive(Clone, Debug)]
pub struct Sospeso { pub user_id: String, pub account_id: String, pub folder: String, pub uid_validity: String, pub uid: u32 }

#[derive(Clone, Debug)]
pub struct InUscita {
    pub id: String, pub user_id: String, pub account_id: String, pub due: i64, pub state: String,
    pub scheduled: bool, pub attempts: u32, pub error: Option<String>, pub sigillato: Vec<u8>,
}

/// A calendar service. `tipo`: "caldav" with its credentials, "google" with the refresh token in place of the
/// password, "ics" for an iCal address (which is itself a secret).
#[derive(Clone)]
pub struct Fonte { pub id: String, pub tipo: String, pub nome: String, pub url: String, pub utente: String, pub password: String }
#[derive(Clone, Debug)]
pub struct Calendario { pub id: String, pub fonte: String, pub url: String, pub nome: String, pub colore: String, pub visibile: bool, pub scrive: bool }

pub struct Archivio { db: Arc<Mutex<Connection>>, chiavi: Arc<Chiavi>, /** Both sign in on their own site. The flag tells it comes from the server configuration, which wins: see config.rs. */ oauth: RwLock<HashMap<Chi, (Cliente, bool)>> }

impl Archivio {
    pub fn apri(file: &Path, chiavi: Arc<Chiavi>) -> Esito<Self> {
        let mut db = if file == Path::new(":memory:") { Connection::open_in_memory()? } else {
            if let Some(d) = file.parent() {
                std::fs::create_dir_all(d).map_err(|e| Errore::Interno(format!("{}: {e}", d.display())))?;
            }
            #[cfg(unix)]
            {
                // Before opening it: the file must not be readable by others even for an instant.
                use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
                std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(file).and_then(|f| f.set_permissions(std::fs::Permissions::from_mode(0o600)))
                    .map_err(|e| Errore::Interno(format!("{}: {e}", file.display())))?;
            }
            Connection::open(file)?
        };
        // Temporary files in memory: in the container only the data folder can be written.
        db.execute_batch("PRAGMA temp_store = MEMORY; PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000; PRAGMA secure_delete = ON;")?;
        let versione: usize = db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
        if versione > MIGRAZIONI.len() { return Err(Errore::Interno(format!("il database {} è di una versione più nuova di Posta (schema {versione}, questa arriva a {}): aggiorna Posta oppure rimetti la copia di prima", file.display(), MIGRAZIONI.len()))) }
        moving::accogli(&mut db, file, versione)?;
        for (i, m) in MIGRAZIONI.iter().enumerate().skip(versione) {
            db.execute_batch(&format!("BEGIN; {m} PRAGMA user_version = {}; COMMIT;", i + 1))?;
        }
        let a = Archivio { db: Arc::new(Mutex::new(db)), chiavi, oauth: Default::default() };
        a.cifra_recenti()?;
        Ok(a)
    }
    pub(crate) fn db(&self) -> MutexGuard<'_, Connection> { crate::cache::occupa(&self.db) }
    pub(crate) fn elenco<T>(&self, sql: &str, p: impl rusqlite::Params, f: impl FnMut(&Row) -> rusqlite::Result<T>) -> Esito<Vec<T>> {
        let db = self.db();
        let mut s = db.prepare_cached(sql)?;
        let r = s.query_map(p, f)?.collect::<Result<Vec<_>, _>>()?;
        Ok(r)
    }
    pub(crate) fn esegui(&self, sql: &str, p: impl rusqlite::Params) -> Esito<usize> {
        Ok(self.db().execute(sql, p)?)
    }
}
