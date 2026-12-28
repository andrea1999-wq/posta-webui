//! Stato salvato: utenti, sessioni, caselle (password cifrate), preferenze, posta in uscita (cifrata).
//! The content of received messages is never written to disk. Every query is tied
//! to the user: there is no function that reads a mailbox without saying whose it is.
use crate::{crypto::{self, Chiavi}, error::{Errore, Esito}, language::{self, LINGUE, Lingua}, oauth::{Chi, Cliente}, types::*};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::{collections::HashMap, path::Path, sync::{Arc, Mutex, MutexGuard, RwLock}};

const MIGRAZIONI: &[&str] = &["
CREATE TABLE users (
  id TEXT PRIMARY KEY, username TEXT NOT NULL UNIQUE, password_hash TEXT,
  totp BLOB, totp_attivo INTEGER NOT NULL DEFAULT 0, totp_ultimo INTEGER NOT NULL DEFAULT 0,
  preferences TEXT NOT NULL DEFAULT '{}', created_at INTEGER NOT NULL);
CREATE TABLE recovery_codes (user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, hash BLOB NOT NULL, PRIMARY KEY (user_id, hash));
CREATE TABLE sessions (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, token_hash BLOB NOT NULL UNIQUE,
  created_at INTEGER NOT NULL, last_used INTEGER NOT NULL, user_agent TEXT NOT NULL, ip TEXT NOT NULL);
CREATE TABLE accounts (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  name TEXT NOT NULL, display_name TEXT NOT NULL, email TEXT NOT NULL, color TEXT NOT NULL,
  imap TEXT NOT NULL, imap_password BLOB NOT NULL, smtp TEXT NOT NULL, smtp_password BLOB NOT NULL,
  append_sent INTEGER NOT NULL, position INTEGER NOT NULL, created_at INTEGER NOT NULL);
CREATE INDEX accounts_user ON accounts(user_id);
CREATE TABLE recent_recipients (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, address TEXT NOT NULL, name TEXT NOT NULL,
  last_used INTEGER NOT NULL, uses INTEGER NOT NULL DEFAULT 1, PRIMARY KEY (user_id, address));
CREATE TABLE image_domains (user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, domain TEXT NOT NULL, PRIMARY KEY (user_id, domain));
CREATE TABLE sender_categories (user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, address TEXT NOT NULL, category TEXT NOT NULL, PRIMARY KEY (user_id, address));
CREATE TABLE push_subscriptions (
  endpoint TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  p256dh TEXT NOT NULL, auth TEXT NOT NULL, created_at INTEGER NOT NULL);
CREATE TABLE inbox_state (account_id TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE, uid_validity TEXT NOT NULL, last_uid INTEGER NOT NULL);
CREATE TABLE snoozes (
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE, folder TEXT NOT NULL, uid_validity TEXT NOT NULL,
  uid INTEGER NOT NULL, until INTEGER NOT NULL, PRIMARY KEY (account_id, folder, uid_validity, uid));
CREATE INDEX snoozes_until ON snoozes(until);
CREATE TABLE outbox (
  id TEXT PRIMARY KEY, account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  due INTEGER NOT NULL, state TEXT NOT NULL, scheduled INTEGER NOT NULL, attempts INTEGER NOT NULL DEFAULT 0, error TEXT,
  sealed BLOB NOT NULL, created_at INTEGER NOT NULL);
CREATE INDEX outbox_due ON outbox(state, due);
", "
ALTER TABLE accounts ADD COLUMN google INTEGER NOT NULL DEFAULT 0;
CREATE TABLE google_clients (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, client_id TEXT NOT NULL, secret BLOB NOT NULL);
", "
DROP TABLE google_clients;
ALTER TABLE accounts DROP COLUMN google;
ALTER TABLE accounts ADD COLUMN microsoft INTEGER NOT NULL DEFAULT 0;
CREATE TABLE microsoft_clients (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, client_id TEXT NOT NULL);
CREATE TABLE calendar_sources (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, kind TEXT NOT NULL,
  name TEXT NOT NULL, url BLOB NOT NULL, username TEXT NOT NULL, password BLOB NOT NULL, created_at INTEGER NOT NULL);
CREATE INDEX calendar_sources_user ON calendar_sources(user_id);
CREATE TABLE calendars (
  id TEXT PRIMARY KEY, source_id TEXT NOT NULL REFERENCES calendar_sources(id) ON DELETE CASCADE, url BLOB NOT NULL,
  name TEXT NOT NULL, color TEXT NOT NULL, visible INTEGER NOT NULL DEFAULT 1, writable INTEGER NOT NULL, position INTEGER NOT NULL);
CREATE TABLE mcp_tokens (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, token_hash BLOB NOT NULL UNIQUE,
  name TEXT NOT NULL, scopes TEXT NOT NULL, accounts TEXT, created_at INTEGER NOT NULL, expires_at INTEGER, last_used INTEGER, last_ip TEXT);
", "
CREATE TABLE passkeys (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, name TEXT NOT NULL,
  alg INTEGER NOT NULL, public_key BLOB NOT NULL, count INTEGER NOT NULL, created_at INTEGER NOT NULL, last_used INTEGER);
CREATE INDEX passkeys_user ON passkeys(user_id);
", "
CREATE TABLE security_events (
  id INTEGER PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, at INTEGER NOT NULL,
  kind TEXT NOT NULL, failed INTEGER NOT NULL, ip TEXT NOT NULL, user_agent TEXT NOT NULL, detail TEXT NOT NULL);
CREATE INDEX security_events_user ON security_events(user_id, failed, id);
", "
CREATE TABLE assistant_events (
  id INTEGER PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, at INTEGER NOT NULL, token_id TEXT NOT NULL,
  assistant TEXT NOT NULL, tool TEXT NOT NULL, mailbox TEXT NOT NULL, detail TEXT NOT NULL, failed INTEGER NOT NULL, times INTEGER NOT NULL DEFAULT 1);
CREATE INDEX assistant_events_user ON assistant_events(user_id, id);
", "
CREATE TABLE autosaves (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, id TEXT NOT NULL, updated_at INTEGER NOT NULL, sealed BLOB NOT NULL,
  PRIMARY KEY (user_id, id));
", "
CREATE TABLE unsubscriptions (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  address TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (account_id, address));
", "
CREATE TABLE oauth_clients (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, provider TEXT NOT NULL, client_id TEXT NOT NULL, secret BLOB NOT NULL,
  PRIMARY KEY (user_id, provider));
INSERT INTO oauth_clients SELECT user_id, 'microsoft', client_id, x'' FROM microsoft_clients;
DROP TABLE microsoft_clients;
ALTER TABLE accounts ADD COLUMN oauth TEXT;
UPDATE accounts SET oauth = 'microsoft' WHERE microsoft = 1;
ALTER TABLE accounts DROP COLUMN microsoft;
", "
DROP TABLE oauth_clients;
", "
ALTER TABLE users ADD COLUMN lingua TEXT NOT NULL DEFAULT 'it';
", "
CREATE TABLE tracked (
  token TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  message_id TEXT NOT NULL, created_at INTEGER NOT NULL, opens INTEGER NOT NULL DEFAULT 0, auto_opens INTEGER NOT NULL DEFAULT 0, first_open INTEGER, last_open INTEGER);
CREATE INDEX tracked_message ON tracked(user_id, account_id, message_id);
", "
-- Le immagini ora si vedono di serie: anche per chi aveva già salvato le preferenze. Da qui in poi vale la sua scelta.
UPDATE users SET preferences = json_set(preferences, '$.alwaysShowImages', json('true')) WHERE json_valid(preferences);
", "
CREATE TABLE spam_words (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, word BLOB NOT NULL, spam INTEGER NOT NULL, ham INTEGER NOT NULL,
  PRIMARY KEY (user_id, word)) WITHOUT ROWID;
CREATE TABLE spam_messages (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, message BLOB NOT NULL, spam INTEGER NOT NULL, by_hand INTEGER NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (user_id, message)) WITHOUT ROWID;
CREATE TABLE spam_senders (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, sender BLOB NOT NULL, spam INTEGER NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (user_id, sender)) WITHOUT ROWID;
", "
-- Indirizzi e domini a cui l'utente permette di sapere quando apre i loro messaggi.
CREATE TABLE pixel_allowed (user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, who TEXT NOT NULL, PRIMARY KEY (user_id, who));
", "
-- Le app registrate presso Google e Microsoft da chi gestisce il server, quando le mette dalle impostazioni.
CREATE TABLE server_oauth (provider TEXT PRIMARY KEY, client_id TEXT NOT NULL, secret BLOB NOT NULL);
", "
-- Oggetto e destinatari dei messaggi seguiti, cifrati, per l'elenco delle aperture. `cancelled`: non e mai partito.
ALTER TABLE tracked ADD COLUMN detail BLOB;
ALTER TABLE tracked ADD COLUMN cancelled INTEGER NOT NULL DEFAULT 0;
", "
-- Le prime righe di tutte le caselle, cifrate: si vedono subito anche dopo un riavvio.
CREATE TABLE last_list (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, data BLOB NOT NULL);
", "
-- L'esito del controllo di ogni messaggio, cifrato: si controlla una volta sola. `message` e un'impronta.
CREATE TABLE checks (account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE, message TEXT NOT NULL, data BLOB NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (account_id, message));
", "
-- Regole che contrassegnano da sole le mail in arrivo, cifrate, e fin dove sono state applicate in ogni casella.
CREATE TABLE star_rules (id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, data BLOB NOT NULL, at INTEGER NOT NULL);
CREATE TABLE star_state (account_id TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE, uid_validity TEXT NOT NULL, last_uid INTEGER NOT NULL);
", "
-- Che cosa apre di solito ogni utente, per scaricarlo in anticipo: impronte con chiave e conteggi, mai parole.
CREATE TABLE habit_words (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, word BLOB NOT NULL, opened INTEGER NOT NULL, ignored INTEGER NOT NULL,
  PRIMARY KEY (user_id, word)) WITHOUT ROWID;
CREATE TABLE habit_messages (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, message BLOB NOT NULL, opened INTEGER NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (user_id, message)) WITHOUT ROWID;
", "
-- Gli avvisi ora mostrano di serie il contenuto. Il primo utente l'ha chiesto anche per sé, che aveva già salvato le preferenze; agli altri resta la loro scelta.
UPDATE users SET preferences = json_set(preferences, '$.notificationContent', 'preview')
  WHERE id = (SELECT id FROM users ORDER BY created_at, rowid LIMIT 1) AND json_valid(preferences) AND json_extract(preferences, '$.notificationContent') = 'minimal';
", "
-- Chi scrive e a chi si scrive, per i suggerimenti: una rubrica cifrata per casella.
CREATE TABLE contacts (account_id TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE, data BLOB NOT NULL);
", "
-- Google Drive e OneDrive collegati, per i file troppo grandi per una mail.
CREATE TABLE drives (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, kind TEXT NOT NULL, email TEXT NOT NULL,
  token BLOB NOT NULL, created_at INTEGER NOT NULL, UNIQUE (user_id, kind, email));
", "
-- Categorie delle mail: quali ci sono, le loro regole e che cosa ha detto l'utente, tutto cifrato.
CREATE TABLE topics (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, data BLOB NOT NULL);
", "
-- Ultime ricerche, uguali su tutti i dispositivi: un elenco cifrato per utente.
CREATE TABLE searches (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, data BLOB NOT NULL);
", "
-- In quale categoria sta ogni mail: solo dov'è, mai che cosa dice. Categorie e mittenti sono impronte con chiave; quello che si è imparato è cifrato.
CREATE TABLE topic_places (
  place INTEGER PRIMARY KEY, account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE, folder TEXT NOT NULL, validity TEXT NOT NULL,
  UNIQUE (account_id, folder));
CREATE TABLE topic_links (
  place INTEGER NOT NULL REFERENCES topic_places(place) ON DELETE CASCADE, uid INTEGER NOT NULL, arrived INTEGER NOT NULL, seen INTEGER NOT NULL,
  topic INTEGER NOT NULL, sender INTEGER NOT NULL, how INTEGER NOT NULL, again INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (place, uid)) WITHOUT ROWID;
CREATE INDEX topic_links_topic ON topic_links(topic, arrived, place, uid, seen) WHERE topic <> 0;
CREATE TABLE topic_learned (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, data BLOB NOT NULL);
", "
-- Per distinguere chi legge dai programmi che controllano la posta: quando è partita, l'ultima apertura contata (e quella prima, per tornare indietro) e quando qualcuno ha seguito l'esca.
ALTER TABLE tracked ADD COLUMN left_at INTEGER;
ALTER TABLE tracked ADD COLUMN counted_at INTEGER;
ALTER TABLE tracked ADD COLUMN prev_open INTEGER;
ALTER TABLE tracked ADD COLUMN trap_at INTEGER;
UPDATE tracked SET left_at = created_at;
", "
-- Più persone sullo stesso server: chi è il proprietario, chi lo gestisce con lui e quanto può prendere ognuno. I limiti sono JSON; NULL: quelli di tutti.
ALTER TABLE users ADD COLUMN role TEXT NOT NULL DEFAULT 'user';
ALTER TABLE users ADD COLUMN limits TEXT;
UPDATE users SET role = 'owner' WHERE id = (SELECT id FROM users ORDER BY created_at, rowid LIMIT 1);
CREATE UNIQUE INDEX users_owner ON users(role) WHERE role = 'owner';
CREATE TABLE server_settings (name TEXT PRIMARY KEY, value TEXT NOT NULL);
-- I collegamenti per chi e invitato (senza utente) o deve rientrare. Del segreto resta solo l'impronta.
CREATE TABLE invites (
  id TEXT PRIMARY KEY, hash BLOB NOT NULL UNIQUE, user_id TEXT REFERENCES users(id) ON DELETE CASCADE,
  created_by TEXT REFERENCES users(id) ON DELETE CASCADE, note TEXT NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL);
-- Quanti messaggi ha spedito ognuno nell'ultimo giorno in cui l'ha fatto.
CREATE TABLE sends (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, day INTEGER NOT NULL, n INTEGER NOT NULL);
"];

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
        let db = if file == Path::new(":memory:") { Connection::open_in_memory()? } else {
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
        for (i, m) in MIGRAZIONI.iter().enumerate().skip(versione) {
            db.execute_batch(&format!("BEGIN; {m} PRAGMA user_version = {}; COMMIT;", i + 1))?;
        }
        Ok(Archivio { db: Arc::new(Mutex::new(db)), chiavi, oauth: Default::default() })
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

    // ---- utenti -----------------------------------------------------------------------------
    /// Nothing if the name is already taken. The first one owns the server.
    pub fn crea_utente(&self, username: &str, hash: Option<&str>) -> Esito<Option<String>> {
        let id = crypto::nuovo_id();
        let n = self.esegui("INSERT INTO users (id, username, password_hash, created_at, role) SELECT ?1, ?2, ?3, ?4, CASE WHEN EXISTS (SELECT 1 FROM users) THEN 'user' ELSE 'owner' END WHERE true ON CONFLICT DO NOTHING", params![id, username, hash, adesso()])?;
        Ok((n > 0).then_some(id))
    }
    pub fn utente(&self, id: &str) -> Esito<Option<Utente>> {
        Ok(self.db().query_row("SELECT id, username, preferences, totp_attivo, lingua FROM users WHERE id = ?", [id], |r| {
            Ok(Utente { id: r.get(0)?, username: r.get(1)?, preferenze: serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(), totp: r.get(3)?, lingua: Lingua::da(&r.get::<_, String>(4)?).unwrap_or_default() })
        }).optional()?)
    }
    pub fn lingua(&self, id: &str) -> Lingua { self.utente(id).ok().flatten().map_or_else(Lingua::default, |u| u.lingua) }
    pub fn salva_lingua(&self, id: &str, l: Lingua) -> Esito<()> { self.esegui("UPDATE users SET lingua = ? WHERE id = ?", [l.sigla(), id]).map(drop) }
    pub fn utente_per_nome(&self, username: &str) -> Esito<Option<(String, Option<String>)>> {
        Ok(self.db().query_row("SELECT id, password_hash FROM users WHERE username = ?", [username], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }
    pub fn quanti_utenti(&self) -> Esito<i64> {
        Ok(self.db().query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))?)
    }
    pub fn hash_utente(&self, id: &str) -> Esito<Option<String>> {
        Ok(self.db().query_row("SELECT password_hash FROM users WHERE id = ?", [id], |r| r.get(0)).optional()?.flatten())
    }
    pub fn cambia_password(&self, id: &str, hash: &str) -> Esito<()> {
        self.esegui("UPDATE users SET password_hash = ? WHERE id = ?", params![hash, id]).map(drop)
    }
    pub fn salva_preferenze(&self, id: &str, p: &Preferenze) -> Esito<()> {
        self.esegui("UPDATE users SET preferences = ? WHERE id = ?", params![serde_json::to_string(p).unwrap_or_default(), id]).map(drop)
    }

    // ---- second factor ---------------------------------------------------------------------
    pub fn prepara_totp(&self, id: &str, segreto: &[u8]) -> Esito<()> {
        let s = crypto::cifra(&self.chiavi.credenziali, segreto, &format!("totp:{id}"));
        self.esegui("UPDATE users SET totp = ?, totp_ultimo = 0 WHERE id = ? AND totp_attivo = 0", params![s, id]).map(drop)
    }
    /// Secret and last step used.
    pub fn totp(&self, id: &str) -> Esito<Option<(Vec<u8>, i64)>> {
        let r: Option<(Option<Vec<u8>>, i64)> = self.db().query_row("SELECT totp, totp_ultimo FROM users WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        match r {
            Some((Some(s), u)) => Ok(Some((crypto::decifra(&self.chiavi.credenziali, &s, &format!("totp:{id}"))?, u))),
            _ => Ok(None),
        }
    }
    /// Marks the step as used; false if another request has used it meanwhile.
    pub fn usa_totp(&self, id: &str, passo: i64) -> Esito<bool> {
        Ok(self.esegui("UPDATE users SET totp_ultimo = ? WHERE id = ? AND totp_ultimo < ?", params![passo, id, passo])? > 0)
    }
    pub fn attiva_totp(&self, id: &str, codici: &[Vec<u8>]) -> Esito<()> {
        let mut db = self.db();
        let t = db.transaction()?;
        t.execute("UPDATE users SET totp_attivo = 1 WHERE id = ?", [id])?;
        t.execute("DELETE FROM recovery_codes WHERE user_id = ?", [id])?;
        for c in codici {
            t.execute("INSERT INTO recovery_codes VALUES (?,?)", params![id, c])?;
        }
        Ok(t.commit()?)
    }
    pub fn disattiva_totp(&self, id: &str) -> Esito<()> {
        self.esegui("UPDATE users SET totp = NULL, totp_attivo = 0, totp_ultimo = 0 WHERE id = ?", [id])?;
        self.esegui("DELETE FROM recovery_codes WHERE user_id = ?", [id]).map(drop)
    }
    pub fn usa_recupero(&self, id: &str, hash: &[u8]) -> Esito<bool> {
        Ok(self.esegui("DELETE FROM recovery_codes WHERE user_id = ? AND hash = ?", params![id, hash])? > 0)
    }
    pub fn recuperi_rimasti(&self, id: &str) -> Esito<i64> {
        Ok(self.db().query_row("SELECT COUNT(*) FROM recovery_codes WHERE user_id = ?", [id], |r| r.get(0))?)
    }

    // ---- sessioni ---------------------------------------------------------------------------
    /// Returns the token to put in the cookie; only its fingerprint stays in the database.
    pub fn apri_sessione(&self, utente: &str, agente: &str, ip: &str) -> Esito<String> {
        let gettone = crypto::b64u(&crypto::casuali::<32>());
        let ora = adesso();
        self.togli_scadute()?;
        self.esegui("INSERT INTO sessions VALUES (?,?,?,?,?,?,?)", params![crypto::nuovo_id(), utente, crypto::sha256(gettone.as_bytes()), ora, ora, agente.chars().take(300).collect::<String>(), ip])?;
        Ok(gettone)
    }
    fn togli_scadute(&self) -> Esito<usize> {
        self.esegui("DELETE FROM sessions WHERE last_used < ? OR created_at < ?", [adesso() - DURATA_SESSIONE, adesso() - DURATA_MASSIMA])
    }
    /// (session id, user)
    pub fn sessione(&self, gettone: &str, ip: &str) -> Esito<Option<(String, Utente)>> {
        let ora = adesso();
        let r: Option<(String, String, i64)> = self.db().query_row("SELECT id, user_id, last_used FROM sessions WHERE token_hash = ? AND last_used >= ? AND created_at >= ?",
            params![crypto::sha256(gettone.as_bytes()), ora - DURATA_SESSIONE, ora - DURATA_MASSIMA], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
        let Some((id, uid, ultimo)) = r else { return Ok(None) };
        if ora - ultimo > 3_600_000 {
            self.esegui("UPDATE sessions SET last_used = ?, ip = ? WHERE id = ?", params![ora, ip, id])?;
        }
        Ok(self.utente(&uid)?.map(|u| (id, u)))
    }
    pub fn sessioni(&self, utente: &str) -> Esito<Vec<serde_json::Value>> {
        self.togli_scadute()?;
        self.elenco("SELECT id, created_at, last_used, user_agent, ip FROM sessions WHERE user_id = ? ORDER BY last_used DESC", [utente], |r| {
            Ok(serde_json::json!({"id": r.get::<_, String>(0)?, "createdAt": iso(r.get(1)?), "lastUsed": iso(r.get(2)?), "userAgent": r.get::<_, String>(3)?, "ip": r.get::<_, String>(4)?}))
        })
    }
    /// Has the user signed in from this address before?
    pub fn indirizzo_noto(&self, username: &str, ip: &str) -> Esito<bool> {
        Ok(self.db().query_row("SELECT EXISTS(SELECT 1 FROM sessions s JOIN users u ON u.id = s.user_id WHERE u.username = ? AND s.ip = ?)", [username, ip], |r| r.get(0))?)
    }
    pub fn chiudi_sessione(&self, utente: &str, id: &str) -> Esito<bool> {
        Ok(self.esegui("DELETE FROM sessions WHERE user_id = ? AND id = ?", params![utente, id])? > 0)
    }
    pub fn chiudi_altre(&self, utente: &str, tranne: &str) -> Esito<usize> {
        self.esegui("DELETE FROM sessions WHERE user_id = ? AND id <> ?", params![utente, tranne])
    }

    // ---- sign-in log ---------------------------------------------------------------
    pub fn segna(&self, utente: &str, cosa: &str, fallito: bool, ip: &str, agente: &str, dettaglio: &str) -> Esito<()> {
        self.esegui("INSERT INTO security_events (user_id, at, kind, failed, ip, user_agent, detail) VALUES (?,?,?,?,?,?,?)", params![utente, adesso(), cosa, fallito, ip, agente.chars().take(300).collect::<String>(), dettaglio.chars().take(100).collect::<String>()])?;
        self.esegui("DELETE FROM security_events WHERE user_id = ?1 AND failed = ?2 AND id <= (SELECT id FROM security_events WHERE user_id = ?1 AND failed = ?2 ORDER BY id DESC LIMIT 1 OFFSET ?3)", params![utente, fallito, MAX_EVENTI_SICUREZZA]).map(drop)
    }
    pub fn segnati(&self, utente: &str) -> Esito<Vec<serde_json::Value>> {
        self.elenco("SELECT id, at, kind, failed, ip, user_agent, detail FROM security_events WHERE user_id = ? ORDER BY id DESC LIMIT 100", [utente], |r| {
            Ok(serde_json::json!({"id": r.get::<_, i64>(0)?, "at": iso(r.get(1)?), "kind": r.get::<_, String>(2)?, "failed": r.get::<_, bool>(3)?, "ip": r.get::<_, String>(4)?, "userAgent": r.get::<_, String>(5)?, "detail": r.get::<_, String>(6)?}))
        })
    }

    // ---- caselle ----------------------------------------------------------------------------
    fn contesto(u: &str, a: &str, tipo: &str) -> String {
        format!("casella:{u}:{a}:{tipo}")
    }
    const CASELLA: &str = "SELECT id, name, display_name, email, color, imap, smtp, append_sent, imap_password, smtp_password, oauth FROM accounts WHERE user_id = ?";
    fn riga_casella(r: &Row) -> rusqlite::Result<(Account, Vec<u8>, Vec<u8>)> {
        let server = |i: usize| -> rusqlite::Result<Server> {
            serde_json::from_str(&r.get::<_, String>(i)?).map_err(|e| rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e)))
        };
        Ok((Account { id: r.get(0)?, name: r.get(1)?, display_name: r.get(2)?, email: r.get(3)?, color: r.get(4)?, imap: server(5)?, smtp: server(6)?, append_sent: r.get(7)?, oauth: r.get::<_, Option<String>>(10)?.as_deref().and_then(Chi::da) }, r.get(8)?, r.get(9)?))
    }
    /// Without passwords.
    pub fn caselle(&self, utente: &str) -> Esito<Vec<Account>> {
        self.elenco(&format!("{} ORDER BY position, created_at", Self::CASELLA), [utente], |r| Ok(Self::riga_casella(r)?.0))
    }
    /// The mailboxes meant by "casella:…" in a search.
    pub fn solo_caselle(&self, utente: &str, nomi: &[String]) -> Esito<std::collections::HashSet<String>> {
        let l = self.caselle(utente)?;
        Ok(crate::query::quali(nomi, &l.iter().map(|c| (c.id.as_str(), c.email.as_str(), c.name.as_str())).collect::<Vec<_>>()))
    }
    /// (user, mailbox) of the whole server.
    pub fn tutte_le_caselle(&self) -> Esito<Vec<(String, String)>> {
        self.elenco("SELECT user_id, id FROM accounts ORDER BY user_id, position, created_at", [], |r| Ok((r.get(0)?, r.get(1)?)))
    }
    pub fn possiede(&self, utente: &str, casella: &str) -> Esito<()> {
        let c: bool = self.db().query_row("SELECT EXISTS(SELECT 1 FROM accounts WHERE user_id = ? AND id = ?)", [utente, casella], |r| r.get(0))?;
        c.then_some(()).ok_or_else(|| Errore::Assente(tr!("Casella non trovata")))
    }
    /// Passwords in clear, without the app of Google or Microsoft: enough to know they can be read, not to connect.
    fn casella_in_chiaro(&self, utente: &str, id: &str) -> Esito<Account> {
        let r = self.db().query_row(&format!("{} AND id = ?", Self::CASELLA), [utente, id], Self::riga_casella).optional()?;
        let (mut a, i, s) = r.ok_or_else(|| Errore::Assente(tr!("Casella non trovata")))?;
        let apri = |b: &[u8], t| crypto::decifra(&self.chiavi.credenziali, b, &Self::contesto(utente, id, t)).map(|v| String::from_utf8_lossy(&v).into_owned());
        a.imap.password = apri(&i, "imap")?;
        a.smtp.password = apri(&s, "smtp")?;
        Ok(a)
    }
    /// With passwords in clear: only for connecting.
    pub fn casella(&self, utente: &str, id: &str) -> Esito<Account> {
        let mut a = self.casella_in_chiaro(utente, id)?;
        if let Some(chi) = a.oauth {
            let mut c = self.cliente(chi)?;
            let (db, chiavi, u, k) = (self.db.clone(), self.chiavi.clone(), utente.to_string(), id.to_string());
            c.salva = Some(Arc::new(move |vecchio, nuovo| {
                let esito = (|| -> Esito<()> {
                    let db = db.lock().unwrap_or_else(|e| e.into_inner());
                    let c: Option<Vec<u8>> = db.query_row("SELECT imap_password FROM accounts WHERE user_id = ? AND id = ? AND oauth = ?", [&u, &k, chi.sigla()], |r| r.get(0)).optional()?;
                    // If the mailbox was reconnected meanwhile, the token of that sign-in wins.
                    let Some(c) = c else { return Ok(()) };
                    if crypto::decifra(&chiavi.credenziali, &c, &Self::contesto(&u, &k, "imap"))? != vecchio.as_bytes() { return Ok(()) }
                    let chiudi = |t| crypto::cifra(&chiavi.credenziali, nuovo.as_bytes(), &Self::contesto(&u, &k, t));
                    db.execute("UPDATE accounts SET imap_password = ?, smtp_password = ? WHERE user_id = ? AND id = ?", params![chiudi("imap"), chiudi("smtp"), u, k])?;
                    Ok(())
                })();
                if let Err(e) = esito { tracing::error!(errore = %e, "gettone di {} non salvato", chi.nome()) }
            }));
            (a.imap.oauth, a.smtp.oauth) = (Some(c.clone()), Some(c));
        }
        Ok(a)
    }
    /// Creates (empty id) or updates a mailbox. Passwords must already be complete.
    pub fn salva_casella(&self, utente: &str, a: &Account) -> Esito<Account> {
        let nuova = a.id.is_empty();
        let id = if nuova { crypto::nuovo_id() } else { a.id.clone() };
        let chiudi = |p: &str, t| crypto::cifra(&self.chiavi.credenziali, p.as_bytes(), &Self::contesto(utente, &id, t));
        let (ip, sp) = (chiudi(&a.imap.password, "imap"), chiudi(&a.smtp.password, "smtp"));
        let (i, s) = (serde_json::to_string(&a.imap).unwrap_or_default(), serde_json::to_string(&a.smtp).unwrap_or_default());
        if nuova {
            self.posto_per_casella(utente)?;
            self.esegui("INSERT INTO accounts SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11, COALESCE(MAX(position),-1)+1, ?12, ?13 FROM accounts WHERE user_id = ?2",
                params![id, utente, a.name, a.display_name, a.email, a.color, i, ip, s, sp, a.append_sent, adesso(), a.oauth.map(Chi::sigla)])?;
        } else {
            self.esegui("UPDATE accounts SET name=?3, display_name=?4, email=?5, color=?6, imap=?7, imap_password=?8, smtp=?9, smtp_password=?10, append_sent=?11, oauth=?12 WHERE id=?1 AND user_id=?2",
                params![id, utente, a.name, a.display_name, a.email, a.color, i, ip, s, sp, a.append_sent, a.oauth.map(Chi::sigla)])?;
        }
        Ok(Account { id, ..a.clone() })
    }
    /// False if it doesn't exist or still has outgoing mail: those messages would vanish with it, and may be the only copy.
    pub fn elimina_casella(&self, utente: &str, id: &str) -> Esito<bool> {
        let via = self.esegui("DELETE FROM accounts WHERE user_id = ? AND id = ? AND NOT EXISTS (SELECT 1 FROM outbox WHERE account_id = accounts.id)", [utente, id])? > 0;
        if via { self.esegui("DELETE FROM last_list WHERE user_id = ?", [utente])?; }
        Ok(via)
    }
    /// The unified inbox as it was last time (see `Posta::salva_elenco`).
    pub fn salva_elenco(&self, utente: &str, v: &str) -> Esito<()> {
        let s = crypto::cifra(&self.chiavi.credenziali, v.as_bytes(), &format!("elenco:{utente}"));
        self.esegui("INSERT INTO last_list VALUES (?1, ?2) ON CONFLICT(user_id) DO UPDATE SET data = ?2", params![utente, s]).map(drop)
    }
    /// The outcome of a check already done (see `api::controlla_messaggio`).
    pub fn controllo(&self, casella: &str, messaggio: &str) -> Esito<Option<String>> {
        let s = self.elenco("SELECT data FROM checks WHERE account_id = ? AND message = ?", [casella, messaggio], |r| r.get::<_, Vec<u8>>(0))?.pop();
        Ok(s.and_then(|b| crypto::decifra(&self.chiavi.credenziali, &b, &format!("controllo:{casella}:{messaggio}")).ok()).and_then(|b| String::from_utf8(b).ok()))
    }
    pub fn segna_controllo(&self, casella: &str, messaggio: &str, esito: &str) -> Esito<()> {
        let s = crypto::cifra(&self.chiavi.credenziali, esito.as_bytes(), &format!("controllo:{casella}:{messaggio}"));
        self.esegui("INSERT INTO checks VALUES (?1, ?2, ?3, ?4) ON CONFLICT(account_id, message) DO UPDATE SET data = ?3, at = ?4", params![casella, messaggio, s, adesso()])?;
        self.esegui("DELETE FROM checks WHERE account_id = ?1 AND rowid NOT IN (SELECT rowid FROM checks WHERE account_id = ?1 ORDER BY at DESC, rowid DESC LIMIT ?2)", params![casella, MAX_CONTROLLI]).map(drop)
    }
    pub fn elenco_salvato(&self, utente: &str) -> Esito<Option<String>> {
        let s = self.elenco("SELECT data FROM last_list WHERE user_id = ?", [utente], |r| r.get::<_, Vec<u8>>(0))?.pop();
        Ok(s.and_then(|b| crypto::decifra(&self.chiavi.credenziali, &b, &format!("elenco:{utente}")).ok()).and_then(|b| String::from_utf8(b).ok()))
    }
    /// The mailbox changed: the list with its messages is no longer good.
    pub fn scorda_elenco(&self, casella: &str) -> Esito<()> {
        self.esegui("DELETE FROM last_list WHERE user_id = (SELECT user_id FROM accounts WHERE id = ?)", [casella]).map(drop)
    }

    // ---- Google and Microsoft -------------------------------------------------------------------
    /// At startup: first what the configuration says, then what was set from the settings.
    pub fn accendi(&self, fissi: HashMap<Chi, Cliente>) -> Esito<()> {
        let mut tutti: HashMap<Chi, (Cliente, bool)> = fissi.into_iter().map(|(k, c)| (k, (c, true))).collect();
        for (sigla, id, s) in self.elenco("SELECT provider, client_id, secret FROM server_oauth", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Vec<u8>>(2)?)))? {
            let Some(chi) = Chi::da(&sigla).filter(|c| !tutti.contains_key(c)) else { continue };
            match crypto::decifra(&self.chiavi.credenziali, &s, &format!("server-oauth:{sigla}")) {
                Ok(s) => { tutti.insert(chi, (Cliente::nuovo(chi, id, String::from_utf8_lossy(&s).into_owned()), false)); }
                Err(e) => tracing::error!(errore = %e, "accesso con {} non leggibile", chi.nome()),
            }
        }
        *self.oauth.write().unwrap_or_else(|e| e.into_inner()) = tutti;
        Ok(())
    }
    /// Those turned on: the app ID and whether the server configuration decides it.
    pub fn accesi(&self) -> HashMap<Chi, (String, bool)> {
        self.oauth.read().unwrap_or_else(|e| e.into_inner()).iter().map(|(k, c)| (*k, (c.0.id.clone(), c.1))).collect()
    }
    /// `None` turns it off. Tokens only work for the app that requested them: while something is connected it can't be changed.
    pub fn imposta_accesso(&self, chi: Chi, nuovo: Option<(&str, &str)>) -> Esito<()> {
        let mut tutti = self.oauth.write().unwrap_or_else(|e| e.into_inner());
        let vecchio = tutti.get(&chi);
        if vecchio.is_some_and(|c| c.1) { return Err(Errore::Codice(409, tr!("L'accesso con {0} è deciso dalla configurazione del server", chi.nome()))) }
        if vecchio.is_some_and(|c| nuovo.is_none_or(|n| n.0 != c.0.id)) {
            let usato: bool = self.db().query_row("SELECT EXISTS(SELECT 1 FROM accounts WHERE oauth = ?1) OR EXISTS(SELECT 1 FROM calendar_sources WHERE kind = ?1) OR EXISTS(SELECT 1 FROM drives WHERE kind = ?1)", [chi.sigla()], |r| r.get(0))?;
            if usato { return Err(Errore::Codice(409, tr!("Ci sono caselle o calendari collegati con {0}: prima vanno tolti", chi.nome()))) }
        }
        match nuovo {
            Some((id, segreto)) => {
                let s = crypto::cifra(&self.chiavi.credenziali, segreto.as_bytes(), &format!("server-oauth:{}", chi.sigla()));
                self.esegui("INSERT INTO server_oauth (provider, client_id, secret) VALUES (?1, ?2, ?3) ON CONFLICT (provider) DO UPDATE SET client_id = ?2, secret = ?3", params![chi.sigla(), id, s])?;
                tutti.insert(chi, (Cliente::nuovo(chi, id.into(), segreto.into()), false));
            }
            None => { self.esegui("DELETE FROM server_oauth WHERE provider = ?", [chi.sigla()])?; tutti.remove(&chi); }
        }
        Ok(())
    }
    pub fn cliente(&self, chi: Chi) -> Esito<Cliente> {
        self.oauth.read().unwrap_or_else(|e| e.into_inner()).get(&chi).map(|c| c.0.clone()).ok_or_else(|| Errore::Server(tr!("Su questo server l'accesso con {0} non è acceso", chi.nome())))
    }
    /// Is there another mailbox or calendar, anyone's, with the same address? Revoking one Google token closes them all.
    /// `questo`: the mailbox or calendar source being removed.
    pub fn stesso_accesso(&self, questo: &str, chi: Chi, email: &str) -> Esito<bool> {
        Ok(self.db().query_row("SELECT EXISTS(SELECT 1 FROM accounts WHERE id <> ?1 AND oauth = ?2 AND lower(email) = lower(?3)) OR EXISTS(SELECT 1 FROM calendar_sources WHERE id <> ?1 AND kind = ?2 AND lower(username) = lower(?3)) OR EXISTS(SELECT 1 FROM drives WHERE id <> ?1 AND kind = ?2 AND lower(email) = lower(?3))", [questo, chi.sigla(), email], |r| r.get(0))?)
    }

    // ---- Drive and OneDrive (see drives.rs) ---------------------------------------------------
    fn contesto_deposito(utente: &str, id: &str) -> String { format!("deposito:{utente}:{id}") }
    /// (id, service, address), without secrets.
    pub fn depositi(&self, utente: &str) -> Esito<Vec<(String, String, String)>> {
        self.elenco("SELECT id, kind, email FROM drives WHERE user_id = ? ORDER BY created_at", [utente], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
    }
    pub fn deposito(&self, utente: &str, id: &str) -> Esito<(Deposito, Cliente)> {
        let r: Option<(String, String, Vec<u8>)> = self.db().query_row("SELECT kind, email, token FROM drives WHERE user_id = ? AND id = ?", [utente, id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
        let (chi, email, g) = r.ok_or_else(|| Errore::Assente(tr!("Spazio per i file non trovato")))?;
        let k = Self::contesto_deposito(utente, id);
        let rinnovo = String::from_utf8_lossy(&crypto::decifra(&self.chiavi.credenziali, &g, &k)?).into_owned();
        let mut c = self.cliente(Chi::da(&chi).ok_or_else(|| Errore::Interno("servizio sconosciuto".into()))?)?.per(crate::oauth::Scopo::File);
        let (db, chiavi, id2) = (self.db.clone(), self.chiavi.clone(), id.to_string());
        c.salva = Some(Arc::new(move |vecchio, nuovo| {
            let esito = (|| -> Esito<()> {
                let db = db.lock().unwrap_or_else(|e| e.into_inner());
                let g: Option<Vec<u8>> = db.query_row("SELECT token FROM drives WHERE id = ?", [&id2], |r| r.get(0)).optional()?;
                // Connected again meanwhile: that token wins.
                let Some(g) = g else { return Ok(()) };
                if crypto::decifra(&chiavi.credenziali, &g, &k)? != vecchio.as_bytes() { return Ok(()) }
                db.execute("UPDATE drives SET token = ? WHERE id = ?", params![crypto::cifra(&chiavi.credenziali, nuovo.as_bytes(), &k), id2])?;
                Ok(())
            })();
            if let Err(e) = esito { tracing::error!(errore = %e, "gettone dei file non salvato") }
        }));
        Ok((Deposito { email, rinnovo }, c))
    }
    pub fn salva_deposito(&self, utente: &str, chi: Chi, email: &str, rinnovo: &str) -> Esito<()> {
        let vecchio = self.depositi(utente)?.into_iter().find(|d| d.1 == chi.sigla() && d.2.eq_ignore_ascii_case(email));
        let id = vecchio.map_or_else(crypto::nuovo_id, |d| d.0);
        let g = crypto::cifra(&self.chiavi.credenziali, rinnovo.as_bytes(), &Self::contesto_deposito(utente, &id));
        self.esegui("INSERT INTO drives (id, user_id, kind, email, token, created_at) VALUES (?,?,?,?,?,?) ON CONFLICT (id) DO UPDATE SET token = excluded.token", params![id, utente, chi.sigla(), email, g, adesso()]).map(drop)
    }
    pub fn elimina_deposito(&self, utente: &str, id: &str) -> Esito<bool> { Ok(self.esegui("DELETE FROM drives WHERE user_id = ? AND id = ?", [utente, id])? > 0) }

    // ---- calendari ----------------------------------------------------------------------------
    fn chiudi_cal(&self, utente: &str, id: &str, tipo: &str, v: &str) -> Vec<u8> { crypto::cifra(&self.chiavi.credenziali, v.as_bytes(), &format!("calendario:{utente}:{id}:{tipo}")) }
    fn apri_cal(&self, utente: &str, id: &str, tipo: &str, v: &[u8]) -> Esito<String> { Ok(String::from_utf8_lossy(&crypto::decifra(&self.chiavi.credenziali, v, &format!("calendario:{utente}:{id}:{tipo}"))?).into_owned()) }
    pub fn fonti(&self, utente: &str) -> Esito<Vec<Fonte>> {
        self.elenco("SELECT id, kind, name, url, username, password FROM calendar_sources WHERE user_id = ? ORDER BY created_at", [utente], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get::<_, Vec<u8>>(3)?, r.get(4)?, r.get::<_, Vec<u8>>(5)?)))?
            .into_iter().map(|(id, tipo, nome, u, n, p)| Ok(Fonte { url: self.apri_cal(utente, &id, "url", &u)?, password: self.apri_cal(utente, &id, "password", &p)?, id, tipo, nome, utente: n })).collect()
    }
    pub fn fonte(&self, utente: &str, id: &str) -> Esito<Fonte> { self.fonti(utente)?.into_iter().find(|f| f.id == id).ok_or_else(|| Errore::Assente(tr!("Calendario non trovato"))) }
    pub fn calendari(&self, utente: &str) -> Esito<Vec<(Calendario, Fonte)>> {
        let fonti = self.fonti(utente)?;
        let l = self.elenco("SELECT c.id, c.source_id, c.url, c.name, c.color, c.visible, c.writable FROM calendars c JOIN calendar_sources s ON s.id = c.source_id WHERE s.user_id = ? ORDER BY s.created_at, c.position", [utente],
            |r| Ok((Calendario { id: r.get(0)?, fonte: r.get(1)?, url: String::new(), nome: r.get(3)?, colore: r.get(4)?, visibile: r.get(5)?, scrive: r.get(6)? }, r.get::<_, Vec<u8>>(2)?)))?;
        l.into_iter().filter_map(|(c, u)| { let f = fonti.iter().find(|f| f.id == c.fonte)?.clone(); Some(self.apri_cal(utente, &c.id, "url", &u).map(|url| (Calendario { url, ..c }, f))) }).collect()
    }
    fn aggiungi_calendari(&self, t: &rusqlite::Transaction, utente: &str, fonte: &str, l: &[Calendario], da: usize) -> Esito<()> {
        for (i, c) in l.iter().enumerate() {
            let id = crypto::nuovo_id();
            t.execute("INSERT INTO calendars (id, source_id, url, name, color, visible, writable, position) VALUES (?,?,?,?,?,?,?,?)", params![id, fonte, self.chiudi_cal(utente, &id, "url", &c.url), c.nome, c.colore, c.visibile, c.scrive, (da + i) as i64])?;
        }
        Ok(())
    }
    pub fn salva_fonte(&self, utente: &str, f: &Fonte, l: &[Calendario]) -> Esito<()> {
        let id = crypto::nuovo_id();
        let mut db = self.db();
        let t = db.transaction()?;
        t.execute("INSERT INTO calendar_sources (id, user_id, kind, name, url, username, password, created_at) VALUES (?,?,?,?,?,?,?,?)",
            params![id, utente, f.tipo, f.nome, self.chiudi_cal(utente, &id, "url", &f.url), f.utente, self.chiudi_cal(utente, &id, "password", &f.password), adesso()])?;
        self.aggiungi_calendari(&t, utente, &id, l, 0)?;
        Ok(t.commit()?)
    }
    /// A new sign-in to a service already connected.
    pub fn cambia_password_fonte(&self, utente: &str, id: &str, password: &str) -> Esito<()> {
        self.esegui("UPDATE calendar_sources SET password = ? WHERE id = ? AND user_id = ?", params![self.chiudi_cal(utente, id, "password", password), id, utente])?;
        Ok(())
    }
    /// Aligns the list with the service's, keeping names and colours chosen here.
    pub fn aggiorna_fonte(&self, utente: &str, id: &str, l: &[Calendario]) -> Esito<()> {
        let miei: Vec<Calendario> = self.calendari(utente)?.into_iter().map(|c| c.0).filter(|c| c.fonte == id).collect();
        let nuovi: Vec<Calendario> = l.iter().filter(|c| !miei.iter().any(|m| m.url == c.url)).cloned().collect();
        let mut db = self.db();
        let t = db.transaction()?;
        for m in &miei {
            match l.iter().find(|c| c.url == m.url) { Some(c) => t.execute("UPDATE calendars SET writable = ? WHERE id = ?", params![c.scrive, m.id])?, None => t.execute("DELETE FROM calendars WHERE id = ?", [&m.id])? };
        }
        self.aggiungi_calendari(&t, utente, id, &nuovi, miei.len())?;
        Ok(t.commit()?)
    }
    pub fn elimina_fonte(&self, utente: &str, id: &str) -> Esito<bool> { Ok(self.esegui("DELETE FROM calendar_sources WHERE user_id = ? AND id = ?", [utente, id])? > 0) }
    pub fn cambia_calendario(&self, utente: &str, id: &str, nome: &str, colore: &str, visibile: bool) -> Esito<bool> {
        Ok(self.esegui("UPDATE calendars SET name = ?, color = ?, visible = ? WHERE id = ? AND source_id IN (SELECT id FROM calendar_sources WHERE user_id = ?)", params![nome, colore, visibile, id, utente])? > 0)
    }

    // ---- passkey ---------------------------------------------------------------------------------
    pub fn passkey(&self, utente: &str) -> Esito<Vec<serde_json::Value>> {
        self.elenco("SELECT id, name, created_at, last_used FROM passkeys WHERE user_id = ? ORDER BY created_at", [utente], |r| Ok(serde_json::json!({"id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "createdAt": iso(r.get(2)?), "lastUsed": r.get::<_, Option<i64>>(3)?.map(iso)})))
    }
    pub fn sfide(&self) -> &[u8; 32] { &self.chiavi.sfide }
    pub fn ci_sono_passkey(&self) -> Esito<bool> { Ok(self.db().query_row("SELECT EXISTS (SELECT 1 FROM passkeys)", [], |r| r.get(0))?) }
    /// False if it's already there.
    pub fn nuova_passkey(&self, utente: &str, id: &str, nome: &str, alg: i64, chiave: &[u8], contatore: u32) -> Esito<bool> {
        Ok(self.esegui("INSERT INTO passkeys (id, user_id, name, alg, public_key, count, created_at) VALUES (?,?,?,?,?,?,?) ON CONFLICT DO NOTHING", params![id, utente, nome, alg, chiave, contatore, adesso()])? > 0)
    }
    /// (user, algorithm, public key, counter)
    pub fn chiave_passkey(&self, id: &str) -> Esito<Option<(String, i64, Vec<u8>, u32)>> {
        Ok(self.db().query_row("SELECT user_id, alg, public_key, count FROM passkeys WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?)
    }
    /// False if the counter already got here meanwhile.
    pub fn passkey_usata(&self, id: &str, contatore: u32) -> Esito<bool> {
        Ok(self.esegui("UPDATE passkeys SET count = ?1, last_used = ?2 WHERE id = ?3 AND (count < ?1 OR count = 0 AND ?1 = 0)", params![contatore, adesso(), id])? > 0)
    }
    pub fn togli_passkey(&self, utente: &str, id: &str) -> Esito<bool> { Ok(self.esegui("DELETE FROM passkeys WHERE user_id = ? AND id = ?", [utente, id])? > 0) }
    pub fn togli_tutte_passkey(&self, utente: &str) -> Esito<()> { self.esegui("DELETE FROM passkeys WHERE user_id = ?", [utente]).map(drop) }

    // ---- tokens for assistants (MCP) -------------------------------------------------------------
    /// The token is seen only once: its fingerprint stays here.
    pub fn crea_gettone(&self, utente: &str, nome: &str, permessi: &str, caselle: Option<&str>, scade: Option<i64>) -> Esito<String> {
        let g = format!("posta_{}", crypto::b64u(&crypto::casuali::<32>()));
        self.esegui("INSERT INTO mcp_tokens (id, user_id, token_hash, name, scopes, accounts, created_at, expires_at) VALUES (?,?,?,?,?,?,?,?)", params![crypto::nuovo_id(), utente, crypto::sha256(g.as_bytes()), nome, permessi, caselle, adesso(), scade])?;
        Ok(g)
    }
    /// (id, user, permissions, allowed mailboxes, name)
    pub fn gettone(&self, g: &str, ip: &str) -> Esito<Option<(String, String, String, Option<String>, String)>> {
        let ora = adesso();
        let r: Option<(String, String, String, Option<String>, Option<i64>, String)> = self.db().query_row("SELECT id, user_id, scopes, accounts, last_used, name FROM mcp_tokens WHERE token_hash = ? AND (expires_at IS NULL OR expires_at > ?)",
            params![crypto::sha256(g.as_bytes()), ora], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).optional()?;
        let Some((id, u, p, c, ultimo, nome)) = r else { return Ok(None) };
        if ultimo.is_none_or(|t| ora - t > 60_000) { self.esegui("UPDATE mcp_tokens SET last_used = ?, last_ip = ? WHERE id = ?", params![ora, ip, id])?; }
        Ok(Some((id, u, p, c, nome)))
    }
    pub fn gettoni(&self, utente: &str) -> Esito<Vec<serde_json::Value>> {
        self.elenco("SELECT id, name, scopes, accounts, created_at, expires_at, last_used, last_ip FROM mcp_tokens WHERE user_id = ? ORDER BY created_at DESC", [utente], |r| {
            Ok(serde_json::json!({"id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "scopes": r.get::<_, String>(2)?.split(' ').filter(|s| !s.is_empty()).collect::<Vec<_>>(),
                "accounts": r.get::<_, Option<String>>(3)?.map(|c| c.split(' ').map(String::from).collect::<Vec<_>>()), "createdAt": iso(r.get(4)?), "expiresAt": r.get::<_, Option<i64>>(5)?.map(iso), "lastUsed": r.get::<_, Option<i64>>(6)?.map(iso), "lastIp": r.get::<_, Option<String>>(7)?}))
        })
    }
    /// Log of what assistants do. Identical reads close together share one row, with a count.
    pub fn segna_assistente(&self, utente: &str, gettone: &str, nome: &str, strumento: &str, casella: &str, dettaglio: &str, fallito: bool) -> Esito<()> {
        let (ora, dettaglio) = (adesso(), dettaglio.chars().take(300).collect::<String>());
        let uguale = self.esegui("UPDATE assistant_events SET times = times + 1, at = ?8 WHERE id = (SELECT max(id) FROM assistant_events WHERE user_id = ?1)
            AND token_id = ?2 AND assistant = ?3 AND tool = ?4 AND mailbox = ?5 AND detail = ?6 AND failed = ?7 AND at > ?8 - 600000 AND tool NOT IN ('send_message', 'create_draft', 'create_event', 'update_event', 'delete_event')",
            params![utente, gettone, nome, strumento, casella, dettaglio, fallito, ora])?;
        if uguale > 0 { return Ok(()) }
        self.esegui("INSERT INTO assistant_events (user_id, at, token_id, assistant, tool, mailbox, detail, failed) VALUES (?,?,?,?,?,?,?,?)", params![utente, ora, gettone, nome, strumento, casella, dettaglio, fallito])?;
        self.esegui("DELETE FROM assistant_events WHERE user_id = ?1 AND id <= (SELECT id FROM assistant_events WHERE user_id = ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2)", params![utente, MAX_EVENTI_ASSISTENTI]).map(drop)
    }
    pub fn segnati_assistenti(&self, utente: &str) -> Esito<Vec<serde_json::Value>> {
        self.elenco("SELECT id, at, assistant, tool, mailbox, detail, failed, times FROM assistant_events WHERE user_id = ? ORDER BY id DESC LIMIT 200", [utente], |r| {
            Ok(serde_json::json!({"id": r.get::<_, i64>(0)?, "at": iso(r.get(1)?), "assistant": r.get::<_, String>(2)?, "tool": r.get::<_, String>(3)?, "mailbox": r.get::<_, String>(4)?,
                "detail": r.get::<_, String>(5)?, "failed": r.get::<_, bool>(6)?, "times": r.get::<_, i64>(7)?}))
        })
    }
    pub fn togli_gettoni(&self, utente: &str) -> Esito<()> { self.esegui("DELETE FROM mcp_tokens WHERE user_id = ?", [utente]).map(drop) }
    pub fn togli_gettone(&self, utente: &str, id: &str) -> Esito<bool> { Ok(self.esegui("DELETE FROM mcp_tokens WHERE user_id = ? AND id = ?", [utente, id])? > 0) }

    // ---- recent recipients ----------------------------------------------------------------
    pub fn ricorda_destinatari(&self, utente: &str, l: &[Indirizzo]) -> Esito<()> {
        for a in l {
            self.esegui("INSERT INTO recent_recipients (user_id, address, name, last_used) VALUES (?,?,?,?)
                ON CONFLICT (user_id, address) DO UPDATE SET name = CASE WHEN excluded.name <> '' THEN excluded.name ELSE name END, last_used = excluded.last_used, uses = uses + 1",
                params![utente, a.address.to_lowercase(), a.name, adesso()])?;
        }
        self.esegui("DELETE FROM recent_recipients WHERE user_id = ?1 AND address NOT IN (SELECT address FROM recent_recipients WHERE user_id = ?1 ORDER BY last_used DESC LIMIT 500)", [utente]).map(drop)
    }
    pub fn cerca_destinatari(&self, utente: &str, q: &str) -> Esito<Vec<Indirizzo>> {
        let like = format!("%{}%", q.to_lowercase().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        self.elenco("SELECT name, address FROM recent_recipients WHERE user_id = ?1 AND (address LIKE ?2 ESCAPE '\\' OR lower(name) LIKE ?2 ESCAPE '\\') ORDER BY uses DESC, last_used DESC LIMIT 8",
            [utente, &like], |r| Ok(Indirizzo { name: r.get(0)?, address: r.get(1)? }))
    }

    // ---- address book read from the mail (see contacts.rs) -------------------------------------
    pub fn rubrica(&self, casella: &str) -> Esito<Option<String>> {
        let s = self.elenco("SELECT data FROM contacts WHERE account_id = ?", [casella], |r| r.get::<_, Vec<u8>>(0))?.pop();
        Ok(s.and_then(|b| crypto::decifra(&self.chiavi.credenziali, &b, &format!("rubrica:{casella}")).ok()).and_then(|b| String::from_utf8(b).ok()))
    }
    pub fn rubriche(&self, utente: &str) -> Esito<Vec<String>> {
        let l = self.elenco("SELECT c.account_id FROM contacts c JOIN accounts a ON a.id = c.account_id WHERE a.user_id = ?", [utente], |r| r.get::<_, String>(0))?;
        l.iter().filter_map(|c| self.rubrica(c).transpose()).collect()
    }
    /// Nothing happens if the mailbox was removed meanwhile.
    pub fn salva_rubrica(&self, casella: &str, v: &str) -> Esito<()> {
        let s = crypto::cifra(&self.chiavi.credenziali, v.as_bytes(), &format!("rubrica:{casella}"));
        self.esegui("INSERT INTO contacts SELECT id, ?2 FROM accounts WHERE id = ?1 ON CONFLICT(account_id) DO UPDATE SET data = excluded.data", params![casella, s]).map(drop)
    }
    pub fn miei_indirizzi(&self, utente: &str) -> Esito<std::collections::HashSet<String>> {
        Ok(self.elenco("SELECT lower(email) FROM accounts WHERE user_id = ?", [utente], |r| r.get(0))?.into_iter().collect())
    }

    // ---- domains with allowed images, categories by sender ------------------------------------
    pub fn domini(&self, utente: &str) -> Esito<Vec<String>> {
        self.elenco("SELECT domain FROM image_domains WHERE user_id = ? ORDER BY domain", [utente], |r| r.get(0))
    }
    pub fn aggiungi_dominio(&self, utente: &str, d: &str) -> Esito<()> {
        self.esegui("INSERT INTO image_domains VALUES (?,?) ON CONFLICT DO NOTHING", [utente, d]).map(drop)
    }
    pub fn togli_dominio(&self, utente: &str, d: &str) -> Esito<bool> {
        Ok(self.esegui("DELETE FROM image_domains WHERE user_id = ? AND domain = ?", [utente, d])? > 0)
    }
    pub fn pixel_permessi(&self, utente: &str) -> Esito<Vec<String>> {
        self.elenco("SELECT who FROM pixel_allowed WHERE user_id = ? ORDER BY who", [utente], |r| r.get(0))
    }
    pub fn permetti_pixel(&self, utente: &str, chi: &str) -> Esito<()> {
        self.esegui("INSERT INTO pixel_allowed VALUES (?,?) ON CONFLICT DO NOTHING", [utente, chi]).map(drop)
    }
    pub fn vieta_pixel(&self, utente: &str, chi: &str) -> Esito<bool> {
        Ok(self.esegui("DELETE FROM pixel_allowed WHERE user_id = ? AND who = ?", [utente, chi])? > 0)
    }
    pub fn categorie(&self, utente: &str) -> Esito<HashMap<String, Categoria>> {
        Ok(self.elenco("SELECT address, category FROM sender_categories WHERE user_id = ?", [utente], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .into_iter().filter_map(|(a, c)| Some((a, serde_json::from_value(c.into()).ok()?))).collect())
    }
    pub fn imposta_categoria(&self, utente: &str, indirizzo: &str, c: Option<Categoria>) -> Esito<()> {
        let a = indirizzo.to_lowercase();
        match c {
            None => self.esegui("DELETE FROM sender_categories WHERE user_id = ? AND address = ?", [utente, &a]),
            Some(c) => self.esegui("INSERT INTO sender_categories VALUES (?,?,?) ON CONFLICT (user_id, address) DO UPDATE SET category = excluded.category",
                params![utente, a, serde_json::to_value(c).ok().and_then(|v| v.as_str().map(String::from))]),
        }.map(drop)
    }

    /// Accepted unsubscribe requests: (mailbox, sender) -> when.
    pub fn disdette(&self, utente: &str) -> Esito<HashMap<(String, String), i64>> {
        Ok(self.elenco("SELECT account_id, address, at FROM unsubscriptions WHERE user_id = ?", [utente], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))?.into_iter().collect())
    }
    // ---- spam (see spam.rs) ----------------------------------------------------------------
    pub fn chiavi(&self) -> &Chiavi { &self.chiavi }
    /// False if this message was already known. The total number of messages is stored under the empty word.
    pub fn spam_impara(&self, utente: &str, messaggio: &[u8], parole: &[Vec<u8>], mittente: Option<&Vec<u8>>, spam: bool, di_mano: bool) -> Esito<bool> {
        let mut db = self.db();
        let t = db.transaction()?;
        let ora = adesso();
        if let Some(m) = mittente { t.execute("INSERT INTO spam_senders VALUES (?,?,?,?) ON CONFLICT DO UPDATE SET spam = excluded.spam, at = excluded.at", params![utente, m, spam, ora])?; }
        let prima: Option<bool> = t.query_row("SELECT spam FROM spam_messages WHERE user_id = ? AND message = ?", params![utente, messaggio], |r| r.get(0)).optional()?;
        let nuovo = prima.is_none() || di_mano && prima != Some(spam);
        if nuovo {
            let (s, b) = (i64::from(spam), i64::from(!spam));
            // If the user changed their mind, what was learnt is removed from the other side.
            let (via_s, via_b) = if prima.is_some() { (b, s) } else { (0, 0) };
            let mut q = t.prepare_cached("INSERT INTO spam_words VALUES (?1,?2,?3,?4) ON CONFLICT DO UPDATE SET spam = max(0, spam + ?3 - ?5), ham = max(0, ham + ?4 - ?6)")?;
            for p in parole.iter().map(Vec::as_slice).chain([&[][..]]) { q.execute(params![utente, p, s, b, via_s, via_b])?; }
        }
        if nuovo || di_mano { t.execute("INSERT INTO spam_messages VALUES (?,?,?,?,?) ON CONFLICT DO UPDATE SET spam = excluded.spam, by_hand = excluded.by_hand, at = excluded.at", params![utente, messaggio, spam, di_mano, ora])?; }
        let conta = |tabella: &str| t.query_row(&format!("SELECT COUNT(*) FROM {tabella} WHERE user_id = ?"), [utente], |r| r.get::<_, i64>(0));
        if conta("spam_words")? > MAX_PAROLE { t.execute("DELETE FROM spam_words WHERE user_id = ? AND spam + ham <= 1 AND word <> x''", [utente])?; }
        for (tabella, chiave) in [("spam_messages", "message"), ("spam_senders", "sender")] {
            if conta(tabella)? > MAX_IMPARATI { t.execute(&format!("DELETE FROM {tabella} WHERE user_id = ?1 AND {chiave} IN (SELECT {chiave} FROM {tabella} WHERE user_id = ?1 ORDER BY at LIMIT ?2)"), params![utente, MAX_IMPARATI / 10])?; }
        }
        t.commit()?;
        Ok(nuovo)
    }
    /// (spam, good) of each known word, and of all learnt messages.
    pub fn spam_pesi<'a>(&self, utente: &str, parole: impl Iterator<Item = &'a Vec<u8>>) -> Esito<(HashMap<Vec<u8>, (i64, i64)>, (i64, i64))> {
        let totali = self.spam_quanti(utente)?;
        let mut o = HashMap::new();
        if totali.0 == 0 || totali.1 == 0 { return Ok((o, totali)) }
        let db = self.db();
        let mut q = db.prepare_cached("SELECT spam, ham FROM spam_words WHERE user_id = ? AND word = ?")?;
        for p in parole { if let Some(x) = q.query_row(params![utente, p], |r| Ok((r.get(0)?, r.get(1)?))).optional()? { o.insert(p.clone(), x); } }
        Ok((o, totali))
    }
    pub fn spam_quanti(&self, utente: &str) -> Esito<(i64, i64)> {
        Ok(self.db().query_row("SELECT spam, ham FROM spam_words WHERE user_id = ? AND word = x''", [utente], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.unwrap_or_default())
    }
    fn spam_si_no<'a>(&self, sql: &str, utente: &str, l: impl Iterator<Item = &'a Vec<u8>>) -> Esito<HashMap<Vec<u8>, bool>> {
        let db = self.db();
        let mut q = db.prepare_cached(sql)?;
        let mut o = HashMap::new();
        for x in l { if let Some(s) = q.query_row(params![utente, x], |r| r.get(0)).optional()? { o.insert(x.clone(), s); } }
        Ok(o)
    }
    /// Only what the user said, not examples picked up automatically.
    pub fn spam_detti<'a>(&self, utente: &str, l: impl Iterator<Item = &'a Vec<u8>>) -> Esito<HashMap<Vec<u8>, bool>> { self.spam_si_no("SELECT spam FROM spam_messages WHERE user_id = ? AND message = ? AND by_hand = 1", utente, l) }
    pub fn spam_mittenti<'a>(&self, utente: &str, l: impl Iterator<Item = &'a Vec<u8>>) -> Esito<HashMap<Vec<u8>, bool>> { self.spam_si_no("SELECT spam FROM spam_senders WHERE user_id = ? AND sender = ?", utente, l) }
    pub fn spam_dimentica(&self, utente: &str) -> Esito<()> {
        for t in ["spam_words", "spam_messages", "spam_senders"] { self.esegui(&format!("DELETE FROM {t} WHERE user_id = ?"), [utente])?; }
        Ok(())
    }
    // ---- reading habits (see habits.rs) ---------------------------------------------------------
    /// Whether this message was opened or ignored, if already counted.
    pub fn abitudine(&self, utente: &str, messaggio: &[u8]) -> Esito<Option<bool>> {
        Ok(self.db().query_row("SELECT opened FROM habit_messages WHERE user_id = ? AND message = ?", params![utente, messaggio], |r| r.get(0)).optional()?)
    }
    /// Totals are stored under the empty word. Something ignored and then opened changes side; never the other way round.
    pub fn impara_abitudine(&self, utente: &str, messaggio: &[u8], parole: &[Vec<u8>], aperto: bool) -> Esito<bool> {
        let mut db = self.db();
        let t = db.transaction()?;
        let prima: Option<bool> = t.query_row("SELECT opened FROM habit_messages WHERE user_id = ? AND message = ?", params![utente, messaggio], |r| r.get(0)).optional()?;
        if prima.is_some_and(|p| p || !aperto) { return Ok(false) }
        {
            let mut q = t.prepare_cached("INSERT INTO habit_words VALUES (?1,?2,?3,?4) ON CONFLICT DO UPDATE SET opened = opened + ?3, ignored = max(0, ignored + ?4 - ?5)")?;
            for p in parole.iter().map(Vec::as_slice).chain([&[][..]]) { q.execute(params![utente, p, i64::from(aperto), i64::from(!aperto), i64::from(prima.is_some())])?; }
        }
        t.execute("INSERT INTO habit_messages VALUES (?,?,?,?) ON CONFLICT DO UPDATE SET opened = excluded.opened, at = excluded.at", params![utente, messaggio, aperto, adesso()])?;
        let conta = |tabella: &str| t.query_row(&format!("SELECT COUNT(*) FROM {tabella} WHERE user_id = ?"), [utente], |r| r.get::<_, i64>(0));
        if conta("habit_words")? > MAX_PAROLE { t.execute("DELETE FROM habit_words WHERE user_id = ? AND opened + ignored <= 1 AND word <> x''", [utente])?; }
        if conta("habit_messages")? > MAX_IMPARATI { t.execute("DELETE FROM habit_messages WHERE user_id = ?1 AND message IN (SELECT message FROM habit_messages WHERE user_id = ?1 ORDER BY at LIMIT ?2)", params![utente, MAX_IMPARATI / 10])?; }
        t.commit()?;
        Ok(true)
    }
    /// (opened, ignored) of each known word, and of all messages counted.
    pub fn abitudini<'a>(&self, utente: &str, parole: impl Iterator<Item = &'a Vec<u8>>) -> Esito<(HashMap<Vec<u8>, (i64, i64)>, (i64, i64))> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT opened, ignored FROM habit_words WHERE user_id = ? AND word = ?")?;
        let mut una = |p: &[u8]| q.query_row(params![utente, p], |r| Ok((r.get(0)?, r.get(1)?))).optional();
        let totali = una(&[])?.unwrap_or_default();
        let mut o = HashMap::new();
        for p in parole { if let Some(x) = una(p)? { o.insert(p.clone(), x); } }
        Ok((o, totali))
    }

    /// The addresses the user wrote to recently, lowercase.
    pub fn gia_scritti(&self, utente: &str) -> Esito<std::collections::HashSet<String>> {
        Ok(self.elenco("SELECT lower(address) FROM recent_recipients WHERE user_id = ?", [utente], |r| r.get(0))?.into_iter().collect())
    }

    pub fn segna_disdetta(&self, utente: &str, casella: &str, indirizzo: &str) -> Esito<()> {
        self.esegui("INSERT INTO unsubscriptions VALUES (?,?,?,?) ON CONFLICT (account_id, address) DO UPDATE SET at = excluded.at", params![utente, casella, indirizzo.to_lowercase(), adesso()]).map(drop)
    }

    // ---- openings of sent messages --------------------------------------------------------------
    /// `parte`: when it should leave; `partito` says when it really does.
    pub fn traccia(&self, utente: &str, casella: &str, segno: &str, messaggio: &str, parte: i64) -> Esito<()> {
        self.esegui("INSERT INTO tracked (token, user_id, account_id, message_id, created_at, left_at) VALUES (?,?,?,?,?,?)", params![segno, utente, casella, messaggio, adesso(), parte])?;
        self.esegui("DELETE FROM tracked WHERE created_at < ?1 OR (user_id = ?2 AND token NOT IN (SELECT token FROM tracked WHERE user_id = ?2 ORDER BY created_at DESC LIMIT ?3))", params![adesso() - DURATA_TRACCIATI, utente, MAX_TRACCIATI]).map(drop)
    }
    /// Subject and recipients of a followed message, to list it without asking the mail server.
    pub fn descrivi_traccia(&self, utente: &str, casella: &str, messaggio: &str, v: &serde_json::Value) -> Esito<()> {
        let s = crypto::cifra(&self.chiavi.credenziali, v.to_string().as_bytes(), &format!("tracciato:{casella}:{messaggio}"));
        self.esegui("UPDATE tracked SET detail = ? WHERE user_id = ? AND account_id = ? AND message_id = ?", params![s, utente, casella, messaggio]).map(drop)
    }
    pub fn partito(&self, utente: &str, casella: &str, messaggio: &str) -> Esito<()> {
        self.esegui("UPDATE tracked SET left_at = ? WHERE user_id = ? AND account_id = ? AND message_id = ?", params![adesso(), utente, casella, messaggio]).map(drop)
    }
    /// It never left: the choice is remembered, but there's nothing to wait for.
    pub fn ritira_traccia(&self, utente: &str, casella: &str, messaggio: &str) -> Esito<()> {
        self.esegui("UPDATE tracked SET cancelled = 1 WHERE user_id = ? AND account_id = ? AND message_id = ?", [utente, casella, messaggio]).map(drop)
    }
    /// The followed messages, newest first: mailbox, Message-ID, when written, what is known about it, openings.
    pub fn tracciati(&self, utente: &str) -> Esito<Vec<(String, String, i64, Option<serde_json::Value>, serde_json::Value)>> {
        self.elenco("SELECT account_id, message_id, created_at, detail, opens, first_open, last_open, auto_opens > 0 FROM tracked WHERE user_id = ? AND cancelled = 0 ORDER BY created_at DESC, rowid DESC LIMIT 500", [utente], |r| {
            let (c, m): (String, String) = (r.get(0)?, r.get(1)?);
            let d = r.get::<_, Option<Vec<u8>>>(3)?.and_then(|b| crypto::decifra(&self.chiavi.credenziali, &b, &format!("tracciato:{c}:{m}")).ok()).and_then(|b| serde_json::from_slice(&b).ok());
            Ok((c, m, r.get(2)?, d, serde_json::json!({"opens": r.get::<_, i64>(4)?, "first": r.get::<_, Option<i64>>(5)?.map(iso), "last": r.get::<_, Option<i64>>(6)?.map(iso), "auto": r.get::<_, bool>(7)?})))
        })
    }
    /// Its pixel becomes one like any other: later openings aren't recorded or announced.
    pub fn dimentica_tracciato(&self, utente: &str, casella: &str, messaggio: &str) -> Esito<bool> {
        Ok(self.esegui("DELETE FROM tracked WHERE user_id = ? AND account_id = ? AND message_id = ?", [utente, casella, messaggio])? > 0)
    }
    /// Whose message it is: user, mailbox, Message-ID. `da_solo`: whether, that long after leaving, a program asked and not a person.
    pub fn segna_apertura(&self, segno: &str, da_solo: impl Fn(i64) -> bool) -> Esito<Option<(String, String, String)>> {
        let ora = adesso();
        let Some((partito, esca)) = self.elenco("SELECT coalesce(left_at, created_at), trap_at FROM tracked WHERE token = ?", [segno], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?)))?.pop() else { return Ok(None) };
        let sql = if da_solo(ora - partito) || esca.is_some_and(|t| ora - t < DOPO_ESCA) { "UPDATE tracked SET auto_opens = auto_opens + 1 WHERE token = ?1 AND ?2 > 0 AND ?3 > 0 RETURNING user_id, account_id, message_id" }
            // On the right of the "=" there are the values of before.
            else { "UPDATE tracked SET opens = opens + (last_open IS NULL OR last_open < ?2 - ?3), counted_at = iif(last_open IS NULL OR last_open < ?2 - ?3, ?2, counted_at), prev_open = iif(last_open IS NULL OR last_open < ?2 - ?3, last_open, prev_open),
                first_open = coalesce(first_open, ?2), last_open = ?2 WHERE token = ?1 RETURNING user_id, account_id, message_id" };
        Ok(self.elenco(sql, params![segno, ora, STESSA_APERTURA], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.pop())
    }
    /// Something followed the link nobody can press: a program is looking at the message, and the opening it has just caused wasn't one.
    pub fn segna_esca(&self, segno: &str) -> Esito<Option<(String, String, String)>> {
        Ok(self.elenco("UPDATE tracked SET trap_at = ?2, auto_opens = auto_opens + 1, counted_at = NULL, opens = opens - (coalesce(counted_at, 0) > ?2 - ?3),
                first_open = iif(coalesce(counted_at, 0) > ?2 - ?3 AND opens <= 1, NULL, first_open), last_open = iif(coalesce(counted_at, 0) > ?2 - ?3, prev_open, last_open)
                WHERE token = ?1 RETURNING user_id, account_id, message_id", params![segno, adesso(), DOPO_ESCA], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.pop())
    }
    /// Nothing if it wasn't asked for on that message.
    pub fn lettura(&self, utente: &str, casella: &str, messaggio: &str) -> Esito<Option<serde_json::Value>> {
        Ok(self.elenco("SELECT opens, first_open, last_open, auto_opens > 0 FROM tracked WHERE user_id = ? AND account_id = ? AND message_id = ?", [utente, casella, messaggio], |r| {
            Ok(serde_json::json!({"opens": r.get::<_, i64>(0)?, "first": r.get::<_, Option<i64>>(1)?.map(iso), "last": r.get::<_, Option<i64>>(2)?.map(iso), "auto": r.get::<_, bool>(3)?}))
        })?.pop())
    }

    // ---- push notifications -----------------------------------------------------------------------
    /// The subscription belongs to the session: closing the session the device no longer gets anything.
    pub fn aggiungi_iscrizione(&self, utente: &str, sessione: &str, i: &Iscrizione) -> Esito<()> {
        self.esegui("INSERT INTO push_subscriptions VALUES (?,?,?,?,?) ON CONFLICT (endpoint) DO UPDATE SET session_id = excluded.session_id, p256dh = excluded.p256dh, auth = excluded.auth, created_at = excluded.created_at",
            params![i.endpoint, sessione, i.keys.p256dh, i.keys.auth, adesso()])?;
        self.esegui("DELETE FROM push_subscriptions WHERE session_id IN (SELECT id FROM sessions WHERE user_id = ?1) AND endpoint NOT IN
            (SELECT endpoint FROM push_subscriptions WHERE session_id IN (SELECT id FROM sessions WHERE user_id = ?1) ORDER BY created_at DESC LIMIT ?2)", params![utente, MAX_ISCRIZIONI]).map(drop)
    }
    pub fn iscrizioni(&self, utente: &str) -> Esito<Vec<Iscrizione>> {
        self.elenco("SELECT p.endpoint, p.p256dh, p.auth FROM push_subscriptions p JOIN sessions s ON s.id = p.session_id WHERE s.user_id = ? AND s.last_used >= ? AND s.created_at >= ? ORDER BY p.created_at",
            params![utente, adesso() - DURATA_SESSIONE, adesso() - DURATA_MASSIMA], |r| Ok(Iscrizione { endpoint: r.get(0)?, keys: ChiaviPush { p256dh: r.get(1)?, auth: r.get(2)? } }))
    }
    pub fn togli_iscrizione(&self, utente: &str, endpoint: &str) -> Esito<bool> {
        Ok(self.esegui("DELETE FROM push_subscriptions WHERE endpoint = ? AND session_id IN (SELECT id FROM sessions WHERE user_id = ?)", [endpoint, utente])? > 0)
    }
    pub fn utenti_con_push(&self) -> Esito<Vec<String>> {
        self.elenco("SELECT DISTINCT s.user_id FROM push_subscriptions p JOIN sessions s ON s.id = p.session_id", [], |r| r.get(0))
    }
    // ---- rules that star messages (see rules.rs) ------------------------------------------
    /// `None`: never touched, the initial ones apply.
    pub fn argomenti(&self, utente: &str) -> Esito<Option<crate::topics::Scelte>> {
        let b: Option<Vec<u8>> = self.db().query_row("SELECT data FROM topics WHERE user_id = ?", [utente], |r| r.get(0)).optional()?;
        Ok(b.and_then(|b| serde_json::from_slice(&crypto::decifra(&self.chiavi.credenziali, &b, &format!("categorie:{utente}")).ok()?).ok()))
    }
    pub fn imposta_argomenti(&self, utente: &str, s: &crate::topics::Scelte) -> Esito<()> {
        let b = crypto::cifra(&self.chiavi.credenziali, &serde_json::to_vec(s).unwrap_or_default(), &format!("categorie:{utente}"));
        self.esegui("INSERT INTO topics VALUES (?,?) ON CONFLICT (user_id) DO UPDATE SET data = excluded.data", params![utente, b]).map(drop)
    }
    /// Latest searches, newest first.
    pub fn ricerche(&self, utente: &str) -> Esito<Vec<String>> { self.ricerche_in(&self.db(), utente) }
    fn ricerche_in(&self, db: &Connection, utente: &str) -> Esito<Vec<String>> {
        let b: Option<Vec<u8>> = db.query_row("SELECT data FROM searches WHERE user_id = ?", [utente], |r| r.get(0)).optional()?;
        Ok(b.and_then(|b| serde_json::from_slice(&crypto::decifra(&self.chiavi.credenziali, &b, &format!("ricerche:{utente}")).ok()?).ok()).unwrap_or_default())
    }
    /// `cambia` works on the list as it is now, with nobody else in between: two devices may search at the same moment.
    fn cambia_ricerche(&self, utente: &str, cambia: impl FnOnce(&mut Vec<String>)) -> Esito<Vec<String>> {
        let db = self.db();
        let mut l = self.ricerche_in(&db, utente)?;
        cambia(&mut l);
        let b = crypto::cifra(&self.chiavi.credenziali, &serde_json::to_vec(&l).unwrap_or_default(), &format!("ricerche:{utente}"));
        db.execute("INSERT INTO searches VALUES (?,?) ON CONFLICT (user_id) DO UPDATE SET data = excluded.data", params![utente, b])?;
        Ok(l)
    }
    /// Done again, a search goes back to the top instead of being there twice.
    pub fn ricorda_ricerca(&self, utente: &str, q: &str) -> Esito<Vec<String>> {
        let q: String = q.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
        if q.is_empty() { return self.ricerche(utente) }
        self.cambia_ricerche(utente, |l| { l.retain(|x| x.to_lowercase() != q.to_lowercase()); l.insert(0, q); l.truncate(MAX_RICERCHE) })
    }
    /// One, or all of them.
    pub fn togli_ricerca(&self, utente: &str, q: Option<&str>) -> Esito<Vec<String>> { self.cambia_ricerche(utente, |l| match q { Some(q) => l.retain(|x| x != q), None => l.clear() }) }
    pub fn regole(&self, utente: &str) -> Esito<Vec<crate::rules::Regola>> {
        let l = self.elenco("SELECT id, data FROM star_rules WHERE user_id = ? ORDER BY at, rowid", [utente], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)))?;
        Ok(l.into_iter().filter_map(|(id, b)| {
            let b = crypto::decifra(&self.chiavi.credenziali, &b, &format!("regola:{utente}:{id}")).ok()?;
            Some(crate::rules::Regola { id, ..serde_json::from_slice(&b).ok()? })
        }).collect())
    }
    pub fn aggiungi_regola(&self, utente: &str, r: &crate::rules::Regola) -> Esito<()> {
        let s = crypto::cifra(&self.chiavi.credenziali, &serde_json::to_vec(r).unwrap_or_default(), &format!("regola:{utente}:{}", r.id));
        self.esegui("INSERT INTO star_rules VALUES (?,?,?,?)", params![r.id, utente, s, adesso()]).map(drop)
    }
    pub fn togli_regola(&self, utente: &str, id: &str) -> Esito<bool> { Ok(self.esegui("DELETE FROM star_rules WHERE user_id = ? AND id = ?", [utente, id])? > 0) }
    pub fn segno_regole(&self, casella: &str) -> Esito<Option<(String, u32)>> {
        Ok(self.db().query_row("SELECT uid_validity, last_uid FROM star_state WHERE account_id = ?", [casella], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }
    pub fn imposta_segno_regole(&self, casella: &str, validita: &str, ultimo: u32) -> Esito<()> {
        self.esegui("INSERT INTO star_state SELECT id, ?2, ?3 FROM accounts WHERE id = ?1 ON CONFLICT (account_id) DO UPDATE SET uid_validity = excluded.uid_validity, last_uid = excluded.last_uid",
            params![casella, validita, ultimo]).map(drop)
    }
    pub fn dimentica_segni_regole(&self, utente: &str) -> Esito<()> {
        self.esegui("DELETE FROM star_state WHERE account_id IN (SELECT id FROM accounts WHERE user_id = ?)", [utente]).map(drop)
    }

    pub fn segno_arrivi(&self, casella: &str) -> Esito<Option<(String, u32)>> {
        Ok(self.db().query_row("SELECT uid_validity, last_uid FROM inbox_state WHERE account_id = ?", [casella], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }
    pub fn imposta_segno(&self, casella: &str, validita: &str, ultimo: u32) -> Esito<()> {
        self.esegui("INSERT INTO inbox_state SELECT id, ?2, ?3 FROM accounts WHERE id = ?1 ON CONFLICT (account_id) DO UPDATE SET uid_validity = excluded.uid_validity, last_uid = excluded.last_uid",
            params![casella, validita, ultimo]).map(drop)
    }
    pub fn dimentica_segni(&self, utente: &str) -> Esito<()> {
        self.esegui("DELETE FROM inbox_state WHERE account_id IN (SELECT id FROM accounts WHERE user_id = ?)", [utente]).map(drop)
    }

    // ---- snoozed messages -----------------------------------------------------------------
    pub fn posticipa(&self, casella: &str, cartella: &str, validita: &str, uids: &[u32], fino: i64) -> Esito<()> {
        for u in uids {
            self.esegui("INSERT INTO snoozes VALUES (?,?,?,?,?) ON CONFLICT DO UPDATE SET until = excluded.until", params![casella, cartella, validita, u, fino])?;
        }
        Ok(())
    }
    pub fn posticipati(&self, casella: &str, cartella: &str, validita: &str) -> Esito<HashMap<u32, i64>> {
        Ok(self.elenco("SELECT uid, until FROM snoozes WHERE account_id = ? AND folder = ? AND uid_validity = ?", [casella, cartella, validita], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
    }
    pub fn togli_posticipati(&self, casella: &str, cartella: &str, validita: &str, uids: &[u32]) -> Esito<()> {
        for u in uids {
            self.esegui("DELETE FROM snoozes WHERE account_id = ? AND folder = ? AND uid_validity = ? AND uid = ?", params![casella, cartella, validita, u])?;
        }
        Ok(())
    }
    pub fn posticipati_scaduti(&self, ora: i64) -> Esito<Vec<Sospeso>> {
        self.elenco("SELECT a.user_id, s.account_id, s.folder, s.uid_validity, s.uid FROM snoozes s JOIN accounts a ON a.id = s.account_id WHERE s.until <= ? ORDER BY s.until LIMIT 500", [ora],
            |r| Ok(Sospeso { user_id: r.get(0)?, account_id: r.get(1)?, folder: r.get(2)?, uid_validity: r.get(3)?, uid: r.get(4)? }))
    }
    pub fn prossimo_posticipato(&self) -> Esito<Option<i64>> {
        Ok(self.db().query_row("SELECT MIN(until) FROM snoozes", [], |r| r.get(0))?)
    }

    // ---- posta in uscita ------------------------------------------------------------------------
    const USCITA: &str = "SELECT o.id, a.user_id, o.account_id, o.due, o.state, o.scheduled, o.attempts, o.error, o.sealed FROM outbox o JOIN accounts a ON a.id = o.account_id";
    fn riga_uscita(r: &Row) -> rusqlite::Result<InUscita> {
        Ok(InUscita { id: r.get(0)?, user_id: r.get(1)?, account_id: r.get(2)?, due: r.get(3)?, state: r.get(4)?, scheduled: r.get(5)?, attempts: r.get(6)?, error: r.get(7)?, sigillato: r.get(8)? })
    }
    /// Nothing if the user already has too many. Count and insert are a single command: two simultaneous requests can't exceed the limit.
    pub fn accoda(&self, casella: &str, quando: i64, programmato: bool, contenuto: &[u8]) -> Esito<Option<String>> { self.metti_in_uscita(casella, quando, programmato, contenuto, "waiting", MAX_IN_USCITA) }
    /// A message leaving right away, while the user waits. Born `sending`: if the server stops something is known about it, but it doesn't leave again by itself.
    pub fn accoda_subito(&self, casella: &str, contenuto: &[u8]) -> Esito<Option<String>> { self.metti_in_uscita(casella, adesso(), false, contenuto, "sending", i64::MAX) }
    fn metti_in_uscita(&self, casella: &str, quando: i64, programmato: bool, contenuto: &[u8], stato: &str, massimo: i64) -> Esito<Option<String>> {
        self.conta_invio(casella)?;
        let id = crypto::nuovo_id();
        let s = crypto::cifra(&self.chiavi.uscita, contenuto, &format!("uscita:{id}"));
        let n = self.esegui("INSERT INTO outbox (id, account_id, due, state, scheduled, sealed, created_at) SELECT ?1,?2,?3,?4,?5,?6,?7
            WHERE (SELECT count(*) FROM outbox o JOIN accounts a ON a.id = o.account_id WHERE o.state != 'sent' AND a.user_id = (SELECT user_id FROM accounts WHERE id = ?2)) < ?8",
            params![id, casella, quando, stato, programmato, s, adesso(), massimo])?;
        Ok((n > 0).then_some(id))
    }
    pub fn apri_uscita(&self, u: &InUscita) -> Esito<Vec<u8>> {
        crypto::decifra(&self.chiavi.uscita, &u.sigillato, &format!("uscita:{}", u.id))
    }
    /// The data went back in time (copy restored, update cancelled): what was waiting to leave
    /// may have left after the copy, so it doesn't leave again by itself. `tutti`: also what was scheduled for later.
    pub fn uscita_dopo_ritorno(&self, perche: fn() -> String, tutti: bool) -> Esito<usize> {
        self.incerti(perche, |motivo, copia, l| self.esegui("UPDATE outbox SET state = 'failed', error = ?1 WHERE state = 'waiting' AND (?2 OR due <= ?3) AND account_id IN (SELECT a.id FROM accounts a JOIN users u ON u.id = a.user_id WHERE a.append_sent = ?4 AND u.lingua = ?5)",
            params![motivo, tutti, adesso(), copia, l]))
    }
    /// The reason written next to a message whose sending is uncertain, in each user's language.
    fn incerti(&self, perche: fn() -> String, segna: impl Fn(String, bool, &str) -> Esito<usize>) -> Esito<usize> {
        let mut n = 0;
        for l in LINGUE { for copia in [true, false] { n += segna(language::qui(l, || format!("{} {}", perche(), crate::compose::incerto(copia))), copia, l.sigla())?; } }
        Ok(n)
    }

    // ---- unfinished messages ----------------------------------------------------------------------
    /// The text being written, encrypted: if the window closes suddenly we resume from here.
    pub fn salva_a_meta(&self, utente: &str, id: &str, contenuto: &[u8]) -> Esito<()> {
        let s = crypto::cifra(&self.chiavi.bozze, contenuto, &format!("bozza:{utente}:{id}"));
        self.esegui("INSERT INTO autosaves VALUES (?,?,?,?) ON CONFLICT DO UPDATE SET updated_at = excluded.updated_at, sealed = excluded.sealed", params![utente, id, adesso(), s])?;
        self.esegui("DELETE FROM autosaves WHERE updated_at < ?1 OR (user_id = ?2 AND id NOT IN (SELECT id FROM autosaves WHERE user_id = ?2 ORDER BY updated_at DESC LIMIT ?3))", params![adesso() - DURATA_SALVATI, utente, MAX_SALVATI]).map(drop)
    }
    /// Id, time and content, newest first.
    pub fn a_meta(&self, utente: &str) -> Esito<Vec<(String, i64, Vec<u8>)>> {
        self.elenco("SELECT id, updated_at, sealed FROM autosaves WHERE user_id = ? AND updated_at >= ? ORDER BY updated_at DESC", params![utente, adesso() - DURATA_SALVATI], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get::<_, Vec<u8>>(2)?)))?
            .into_iter().map(|(id, t, s)| { let c = crypto::decifra(&self.chiavi.bozze, &s, &format!("bozza:{utente}:{id}"))?; Ok((id, t, c)) }).collect()
    }
    pub fn togli_a_meta(&self, utente: &str, id: &str) -> Esito<()> {
        self.esegui("DELETE FROM autosaves WHERE user_id = ? AND id = ?", [utente, id]).map(drop)
    }

    // ---- posta in uscita, letture --------------------------------------------------------------------
    pub fn uscita(&self, utente: &str) -> Esito<Vec<InUscita>> {
        self.elenco(&format!("{} WHERE a.user_id = ? ORDER BY o.due", Self::USCITA), [utente], Self::riga_uscita)
    }
    pub fn una_uscita(&self, id: &str) -> Esito<Option<InUscita>> {
        Ok(self.elenco(&format!("{} WHERE o.id = ?", Self::USCITA), [id], Self::riga_uscita)?.pop())
    }
    pub fn quanti_in_uscita(&self, utente: &str, casella: &str) -> Esito<i64> {
        Ok(self.db().query_row("SELECT count(*) FROM outbox o JOIN accounts a ON a.id = o.account_id WHERE a.user_id = ? AND a.id = ?", [utente, casella], |r| r.get(0))?)
    }
    /// To be sent (`waiting`) or already sent but missing the copy in Sent (`sent`). Only the ids: messages are read one at a time.
    pub fn uscita_scaduta(&self, ora: i64) -> Esito<Vec<String>> {
        self.elenco("SELECT id FROM outbox WHERE state IN ('waiting', 'sent') AND due <= ? ORDER BY due LIMIT 20", [ora], |r| r.get(0))
    }
    pub fn prossima_uscita(&self) -> Esito<Option<i64>> {
        Ok(self.db().query_row("SELECT MIN(due) FROM outbox WHERE state IN ('waiting', 'sent')", [], |r| r.get(0))?)
    }
    /// Moves from one state to another only if nobody changed it meanwhile: that's what prevents
    /// cancelling a message already leaving or sending it twice.
    pub fn stato_uscita(&self, id: &str, da: &str, a: &str, quando: Option<i64>, errore: Option<&str>) -> Esito<bool> {
        Ok(self.esegui("UPDATE outbox SET state = ?3, due = COALESCE(?4, due), error = ?5, attempts = attempts + (?3 IN ('sending', 'saving')) WHERE id = ?1 AND state = ?2", params![id, da, a, quando, errore])? > 0)
    }
    pub fn togli_uscita(&self, id: &str) -> Esito<()> {
        self.esegui("DELETE FROM outbox WHERE id = ?", [id]).map(drop)
    }
    /// The message has left but still has to be copied to Sent: from here it can no longer be sent. We keep what
    /// really left, so the copy is identical even if saved hours later.
    pub fn spedito(&self, id: &str, contenuto: &[u8]) -> Esito<()> {
        let s = crypto::cifra(&self.chiavi.uscita, contenuto, &format!("uscita:{id}"));
        self.esegui("UPDATE outbox SET state = 'saving', attempts = 1, error = NULL, due = ?2, sealed = ?3 WHERE id = ?1", params![id, adesso(), s]).map(drop)
    }
    /// At startup: if the server stopped during a send we don't know whether it left, so no retry. A copy to
    /// Sent left halfway is resumed instead.
    pub fn uscita_interrotta(&self) -> Esito<usize> {
        self.esegui("UPDATE outbox SET state = 'sent', due = ? WHERE state = 'saving'", [adesso()])?;
        self.incerti(|| tr!("Il server si è fermato durante l'invio."), |motivo, copia, l| self.esegui("UPDATE outbox SET state = 'failed', error = ?1 WHERE state = 'sending' AND account_id IN (SELECT a.id FROM accounts a JOIN users u ON u.id = a.user_id WHERE a.append_sent = ?2 AND u.lingua = ?3)",
            params![motivo, copia, l]))
    }
}

/// Copy of the database while the server is running. The key isn't needed: what is encrypted stays encrypted.
pub fn copia(da: &Path, a: &Path) -> Result<(), String> {
    if !da.is_file() { return Err(format!("{} non c'è", da.display())) }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(a).map_err(|e| format!("{}: {e}", a.display()))?;
    }
    let esito = (|| {
        let c = Connection::open(da)?;
        c.execute_batch("PRAGMA busy_timeout = 30000;")?;
        c.execute("VACUUM INTO ?", [a.to_string_lossy()])?;
        Connection::open(a)?.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))
    })();
    let guasto = match esito { Ok(s) if s == "ok" => return Ok(()), Ok(s) => s, Err(e) => e.to_string() };
    let _ = std::fs::remove_file(a);
    Err(format!("copia non riuscita: {guasto}"))
}

/// What is in a copy that really opens with this key.
pub struct Contenuto { pub utenti: usize, pub caselle: usize, pub calendari: usize, pub uscita: usize, pub a_meta: usize }
impl Archivio {
    /// Opens everything encrypted: a copy that can't be decrypted is useless. Whether signing in with Google or Microsoft
    /// is turned on doesn't matter here: the commands don't load it, and the mailboxes are good all the same.
    fn contenuto(&self) -> Esito<Contenuto> {
        let utenti = self.elenco("SELECT id FROM users", [], |r| r.get::<_, String>(0))?;
        for (sigla, s) in self.elenco("SELECT provider, secret FROM server_oauth", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)))? {
            crypto::decifra(&self.chiavi.credenziali, &s, &format!("server-oauth:{sigla}"))?;
        }
        let mut c = Contenuto { utenti: utenti.len(), caselle: 0, calendari: 0, uscita: 0, a_meta: 0 };
        for u in &utenti {
            self.totp(u)?;
            for a in self.caselle(u)? { self.casella_in_chiaro(u, &a.id)?; c.caselle += 1 }
            c.calendari += self.fonti(u)?.len();
            for x in self.uscita(u)? { self.apri_uscita(&x)?; c.uscita += 1 }
            c.a_meta += self.a_meta(u)?.len();
        }
        Ok(c)
    }
}
fn con_coda(f: &Path, coda: &str) -> std::path::PathBuf { let mut s = f.as_os_str().to_owned(); s.push(coda); s.into() }
fn togli_file(f: &Path) { for c in ["", "-wal", "-shm", "-journal"] { let _ = std::fs::remove_file(con_coda(f, c)); } }
/// Prepares a copy of the store in `prova`, updates it to this version and checks it's intact and readable. The source copy doesn't change.
fn prepara_copia(copia: &Path, prova: &Path, chiavi: Arc<Chiavi>) -> Result<(Archivio, Contenuto), String> {
    if !copia.is_file() { return Err(format!("{} non c'è", copia.display())) }
    if std::fs::metadata(copia).is_ok_and(|m| m.len() == 0) { return Err("la copia è vuota".into()) }
    {
        #[cfg(unix)]
        use std::os::unix::fs::OpenOptionsExt;
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        o.mode(0o600);
        let mut a = o.open(prova).map_err(|e| format!("{}: {e}", prova.display()))?;
        std::io::copy(&mut std::fs::File::open(copia).map_err(|e| format!("{}: {e}", copia.display()))?, &mut a).map_err(|e| format!("{}: {e}", prova.display()))?;
        a.sync_all().map_err(|e| e.to_string())?;
    }
    let rotta = |e: rusqlite::Error| format!("la copia è rovinata: {e}");
    let c = Connection::open(prova).map_err(rotta)?;
    let esito: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(rotta)?;
    if esito != "ok" { return Err(format!("la copia è rovinata: {}", esito.lines().next().unwrap_or_default())) }
    let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(rotta)?;
    if v == 0 { return Err("non è una copia di Posta".into()) }
    if v > MIGRAZIONI.len() as i64 { return Err("la copia è di una versione di Posta più nuova di questa: prima aggiorna Posta".into()) }
    drop(c);
    let a = Archivio::apri(prova, chiavi).map_err(|e| e.to_string())?;
    let c = a.contenuto().map_err(|e| format!("la copia non si legge con questa chiave: {e}"))?;
    Ok((a, c))
}
/// Checks that a copy can really bring things back into operation. Changes nothing.
pub fn verifica(dati: &Path, copia: &Path, chiavi: Arc<Chiavi>) -> Result<Contenuto, String> {
    let prova = dati.join(format!(".verifica-{}.db", crypto::nuovo_id()));
    let esito = prepara_copia(copia, &prova, chiavi).map(|x| x.1);
    togli_file(&prova);
    esito
}
/// Puts a copy in place of the database, with the server stopped. The previous one stays next to it, under the returned name.
pub fn ripristina(dati: &Path, copia: &Path, chiavi: Arc<Chiavi>) -> Result<(Contenuto, usize, Option<std::path::PathBuf>), String> {
    let (ora, prova) = (dati.join("posta.db"), dati.join(format!(".ripristino-{}.db", crypto::nuovo_id())));
    let esito = (|| {
        let (a, c) = prepara_copia(copia, &prova, chiavi)?;
        let fermi = a.uscita_dopo_ritorno(|| tr!("I dati vengono da una copia ripristinata."), true).map_err(|e| e.to_string())?;
        // A single file, with no side files to carry along.
        a.db().query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(())).map_err(|e| e.to_string())?;
        drop(a);
        // The command may run as root: files must stay owned by whoever runs the server.
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let d = std::fs::metadata(dati).map_err(|e| e.to_string())?;
            if std::fs::metadata(&prova).is_ok_and(|p| p.uid() != d.uid() || p.gid() != d.gid()) { std::os::unix::fs::chown(&prova, Some(d.uid()), Some(d.gid())).map_err(|e| format!("proprietario dei dati: {e}"))? }
        }
        let prima = if ora.exists() {
            // With the server running WAL can't be left: it's the safe way to notice. A damaged database is simply set aside.
            if let Ok(c) = Connection::open(&ora) {
                let _ = c.execute_batch("PRAGMA busy_timeout = 1000;");
                let in_uso = match c.query_row("PRAGMA journal_mode = DELETE", [], |r| r.get::<_, String>(0)) {
                    Ok(m) => m == "wal",
                    Err(e) => matches!(e.sqlite_error_code(), Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)),
                };
                if in_uso { return Err("Posta è in funzione: fermala e riprova".into()) }
            }
            let p = dati.join(format!("posta.db.prima-{}", adesso()));
            for c in ["-wal", "-shm", ""] { let f = con_coda(&ora, c); if f.exists() { std::fs::rename(&f, con_coda(&p, c)).map_err(|e| e.to_string())? } }
            Some(p)
        } else { None };
        std::fs::rename(&prova, &ora).map_err(|e| format!("{e}; il database di prima è {}", prima.as_deref().unwrap_or(&ora).display()))?;
        Ok((c, fermi, prima))
    })();
    togli_file(&prova);
    esito
}

#[cfg(test)]
mod prove {
    use super::*;
    fn nuovo() -> Archivio { Archivio::apri(Path::new(":memory:"), Arc::new(Chiavi::nuove("0123456789012345678901234567890123"))).unwrap() }
    /// A cookie in continuous use still expires, and failed attempts don't erase the rest.
    #[test]
    fn sessioni_a_termine_e_registro() {
        let a = nuovo();
        let u = a.crea_utente("anna", None).unwrap().unwrap();
        let g = a.apri_sessione(&u, "x", "192.0.2.1").unwrap();
        for (nata, vale) in [(DURATA_MASSIMA - 60_000, true), (DURATA_MASSIMA + 60_000, false)] {
            a.esegui("UPDATE sessions SET created_at = ?, last_used = ?", [adesso() - nata, adesso()]).unwrap();
            assert_eq!(a.sessione(&g, "192.0.2.1").unwrap().is_some(), vale);
        }
        assert!(a.sessioni(&u).unwrap().is_empty());
        a.segna(&u, "login", false, "192.0.2.1", "x", "").unwrap();
        for _ in 0..MAX_EVENTI_SICUREZZA + 20 { a.segna(&u, "wrong-password", true, "192.0.2.9", "x", "").unwrap() }
        let n = |f: bool| a.db().query_row("SELECT count(*) FROM security_events WHERE failed = ?", [f], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!((n(false), n(true)), (1, MAX_EVENTI_SICUREZZA));
    }
    #[test]
    fn registro_degli_assistenti() {
        let a = nuovo();
        let (u, v) = (a.crea_utente("anna", None).unwrap().unwrap(), a.crea_utente("bruno", None).unwrap().unwrap());
        for _ in 0..3 { a.segna_assistente(&u, "g", "Claude", "read_message", "Casa", "", false).unwrap() }
        for _ in 0..2 { a.segna_assistente(&u, "g", "Claude", "send_message", "Casa", "b@x.it", false).unwrap() }
        let l = a.segnati_assistenti(&u).unwrap();
        assert_eq!(l.iter().map(|x| (x["tool"].as_str().unwrap(), x["times"].as_i64().unwrap())).collect::<Vec<_>>(), [("send_message", 1), ("send_message", 1), ("read_message", 3)]);
        assert!(a.segnati_assistenti(&v).unwrap().is_empty());
        for i in 0..MAX_EVENTI_ASSISTENTI + 5 { a.segna_assistente(&u, "g", "Claude", "read_message", &i.to_string(), "", false).unwrap() }
        assert_eq!(a.db().query_row("SELECT count(*) FROM assistant_events", [], |r| r.get::<_, i64>(0)).unwrap(), MAX_EVENTI_ASSISTENTI);
    }
    #[test]
    fn aperture() {
        let a = nuovo();
        let (u, v) = (a.crea_utente("anna", None).unwrap().unwrap(), a.crea_utente("bruno", None).unwrap().unwrap());
        a.db().execute("INSERT INTO accounts (id, user_id, name, display_name, email, color, imap, imap_password, smtp, smtp_password, append_sent, position, created_at) VALUES ('c', ?1, '', '', 'a@x.it', '', '', x'', '', x'', 1, 0, 1)", [&u]).unwrap();
        a.traccia(&u, "c", "segno", "<1@x>", adesso() - 5000).unwrap();
        let l = |a: &Archivio| a.lettura(&u, "c", "<1@x>").unwrap().unwrap();
        assert_eq!(l(&a), serde_json::json!({"opens": 0, "first": null, "last": null, "auto": false}));
        assert!(a.segna_apertura("altro", |_| false).unwrap().is_none() && a.lettura(&v, "c", "<1@x>").unwrap().is_none() && a.lettura(&u, "d", "<1@x>").unwrap().is_none());
        a.segna_apertura("segno", |t| (5000..60_000).contains(&t)).unwrap().unwrap();
        assert!(l(&a)["opens"] == 0 && l(&a)["auto"] == true && l(&a)["first"].is_null());
        for _ in 0..3 { assert_eq!(a.segna_apertura("segno", |_| false).unwrap().unwrap(), (u.clone(), "c".into(), "<1@x>".into())) }
        assert_eq!(l(&a)["opens"], 1, "richieste di fila: un'apertura sola");
        a.esegui("UPDATE tracked SET first_open = 1000, last_open = 1000", []).unwrap();
        a.segna_apertura("segno", |_| false).unwrap();
        assert!(l(&a)["opens"] == 2 && l(&a)["first"] == iso(1000) && l(&a)["last"] != iso(1000));
        // The bait takes back the opening just counted, and only that; what comes right after doesn't count either.
        a.segna_esca("segno").unwrap().unwrap();
        assert!(l(&a)["opens"] == 1 && l(&a)["first"] == iso(1000) && l(&a)["last"] == iso(1000));
        a.segna_esca("segno").unwrap(); a.segna_apertura("segno", |_| false).unwrap();
        assert!(l(&a)["opens"] == 1 && a.segna_esca("altro").unwrap().is_none());
        a.esegui("UPDATE tracked SET trap_at = 1, opens = 0, first_open = NULL, last_open = NULL", []).unwrap();
        a.segna_apertura("segno", |_| false).unwrap(); assert_eq!(l(&a)["opens"], 1);
        a.segna_esca("segno").unwrap(); assert!(l(&a)["opens"] == 0 && l(&a)["first"].is_null() && l(&a)["last"].is_null() && l(&a)["auto"] == true);
        a.partito(&u, "c", "<1@x>").unwrap(); a.segna_apertura("segno", |t| { assert!((0..5000).contains(&t)); true }).unwrap();
        a.esegui("UPDATE tracked SET opens = 2", []).unwrap();
        // In the list with subject and recipients, unreadable in the database; gone if it never left.
        assert!(matches!(&a.tracciati(&u).unwrap()[..], [(c, m, _, None, l)] if c == "c" && m == "<1@x>" && l["opens"] == 2));
        a.descrivi_traccia(&u, "c", "<1@x>", &serde_json::json!({"subject": "Riservato"})).unwrap();
        assert_eq!(a.tracciati(&u).unwrap()[0].3.as_ref().unwrap()["subject"], "Riservato");
        let cifrato: Vec<u8> = a.db().query_row("SELECT detail FROM tracked", [], |r| r.get(0)).unwrap();
        assert!(!cifrato.windows(9).any(|w| w == b"Riservato") && a.tracciati(&v).unwrap().is_empty());
        a.ritira_traccia(&u, "c", "<1@x>").unwrap();
        assert!(a.tracciati(&u).unwrap().is_empty() && a.lettura(&u, "c", "<1@x>").unwrap().is_some());
        a.esegui("UPDATE tracked SET created_at = 1", []).unwrap();
        a.traccia(&u, "c", "nuovo", "<2@x>", adesso()).unwrap();
        assert!(a.lettura(&u, "c", "<1@x>").unwrap().is_none() && a.lettura(&u, "c", "<2@x>").unwrap().is_some());
    }
    #[test]
    fn copia_mentre_gira() {
        let d = std::env::temp_dir().join(format!("posta-copia-{}", crypto::nuovo_id()));
        let a = Archivio::apri(&d.join("posta.db"), Arc::new(Chiavi::nuove("0123456789012345678901234567890123"))).unwrap();
        a.crea_utente("anna", None).unwrap();
        copia(&d.join("posta.db"), &d.join("c.db")).unwrap();
        assert_eq!(Connection::open(d.join("c.db")).unwrap().query_row("SELECT username FROM users", [], |r| r.get::<_, String>(0)).unwrap(), "anna");
        assert!(copia(&d.join("posta.db"), &d.join("c.db")).is_err(), "non sovrascrive");
        assert!(copia(&d.join("nessuno.db"), &d.join("e.db")).is_err() && !d.join("e.db").exists());
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(d.join("c.db")).unwrap().permissions()) & 0o777, 0o600);
        std::fs::remove_dir_all(d).unwrap();
    }
    /// A 0.2.0 database opens with the new version without losing mailboxes or passwords.
    #[test]
    fn dalla_versione_di_prima() {
        let d = std::env::temp_dir().join(format!("posta-migrazione-{}", crypto::nuovo_id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("posta.db");
        {
            let c = Connection::open(&f).unwrap();
            for m in &MIGRAZIONI[..2] { c.execute_batch(m).unwrap() }
            c.execute_batch("PRAGMA user_version = 2;
                INSERT INTO users (id, username, created_at) VALUES ('u', 'anna', 1);
                INSERT INTO google_clients VALUES ('u', 'x', x'00');
                INSERT INTO accounts (id, user_id, name, display_name, email, color, imap, imap_password, smtp, smtp_password, append_sent, position, created_at)
                VALUES ('c', 'u', 'Casa', 'Anna', 'a@x.it', '#112233', '{\"host\":\"i.x.it\",\"port\":993,\"tls\":\"tls\",\"user\":\"a\"}', x'01', '{\"host\":\"s.x.it\",\"port\":465,\"tls\":\"tls\",\"user\":\"a\"}', x'02', 1, 0, 1);").unwrap();
        }
        for _ in 0..2 {
            let a = Archivio::apri(&f, Arc::new(Chiavi::nuove("0123456789012345678901234567890123"))).unwrap();
            let l: (String, Vec<u8>, i64) = a.db().query_row("SELECT email, imap_password, oauth IS NULL FROM accounts", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
            assert_eq!(l, ("a@x.it".into(), vec![1], 1));
            assert_eq!(a.db().query_row("SELECT count(*) FROM sqlite_master WHERE name = 'google_clients'", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
            assert!(a.calendari("u").unwrap().is_empty() && a.gettoni("u").unwrap().is_empty() && a.passkey("u").unwrap().is_empty());
        }
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Sign-ins set from the settings survive a restart, encrypted, and can't be removed from under a connected mailbox.
    #[test]
    fn accessi_dalle_impostazioni() {
        let d = std::env::temp_dir().join(format!("posta-accessi-{}", crypto::nuovo_id()));
        let apri = || Archivio::apri(&d.join("posta.db"), Arc::new(Chiavi::nuove("0123456789012345678901234567890123"))).unwrap();
        let a = apri();
        assert_eq!(a.proprietario().unwrap(), None);
        let anna = a.crea_utente("anna", None).unwrap().unwrap();
        a.crea_utente("bruno", None).unwrap();
        assert_eq!(a.proprietario().unwrap().as_ref(), Some(&anna));
        let g = "1-a.apps.googleusercontent.com";
        a.imposta_accesso(Chi::Google, Some((g, "segretissimo"))).unwrap();
        assert!(!a.db().query_row("SELECT secret FROM server_oauth", [], |r| r.get::<_, Vec<u8>>(0)).unwrap().windows(12).any(|w| w == b"segretissimo"));
        drop(a);
        let a = apri();
        a.accendi(HashMap::from([(Chi::Microsoft, Cliente::nuovo(Chi::Microsoft, "m".into(), String::new()))])).unwrap();
        assert_eq!(a.cliente(Chi::Google).unwrap().segreto, "segretissimo");
        assert_eq!(a.accesi(), HashMap::from([(Chi::Google, (g.into(), false)), (Chi::Microsoft, ("m".into(), true))]));
        // What is in the server configuration isn't touched from here.
        assert!(a.imposta_accesso(Chi::Microsoft, None).is_err());
        a.db().execute("INSERT INTO calendar_sources (id, user_id, kind, name, url, username, password, created_at) VALUES ('f', ?1, 'google', '', x'', '', x'', 1)", [&anna]).unwrap();
        assert!(a.imposta_accesso(Chi::Google, None).is_err() && a.imposta_accesso(Chi::Google, Some(("2-b.apps.googleusercontent.com", "x"))).is_err());
        a.imposta_accesso(Chi::Google, Some((g, "nuovo"))).unwrap();
        a.db().execute("DELETE FROM calendar_sources", []).unwrap();
        a.imposta_accesso(Chi::Google, None).unwrap();
        assert!(a.cliente(Chi::Google).is_err());
        drop(a);
        std::fs::remove_dir_all(d).unwrap();
    }
    /// A copy with mailboxes signed in on Google's or Microsoft's site is checked and restored even if nobody turned that sign-in on here.
    #[test]
    fn copie_con_caselle_senza_password() {
        let d = std::env::temp_dir().join(format!("posta-copia-oauth-{}", crypto::nuovo_id()));
        let chiavi = || Arc::new(Chiavi::nuove("0123456789012345678901234567890123"));
        let (ora, c) = (d.join("posta.db"), d.join("c.db"));
        let a = Archivio::apri(&ora, chiavi()).unwrap();
        let u = a.crea_utente("anna", None).unwrap().unwrap();
        a.imposta_accesso(Chi::Microsoft, Some(("m", ""))).unwrap();
        a.imposta_accesso(Chi::Google, Some(("g", "segreto"))).unwrap();
        for chi in [Chi::Microsoft, Chi::Google] {
            let s = Server { host: "x".into(), port: 1, tls: Tls::Tls, user: "anna".into(), password: "rinnovo".into(), oauth: None };
            a.salva_casella(&u, &Account { id: String::new(), name: "x".into(), display_name: String::new(), email: "anna@x.it".into(), color: "#112233".into(), imap: s.clone(), smtp: s, append_sent: true, oauth: Some(chi) }).unwrap();
        }
        copia(&ora, &c).unwrap();
        drop(a);
        assert_eq!(verifica(&d, &c, chiavi()).unwrap().caselle, 2);
        assert!(verifica(&d, &c, Arc::new(Chiavi::nuove("un'altra chiave, lunga quanto basta"))).is_err());
        assert_eq!(ripristina(&d, &c, chiavi()).unwrap().0.caselle, 2);
        // Back in place, they connect as before.
        let a = Archivio::apri(&ora, chiavi()).unwrap();
        let id = a.caselle(&u).unwrap()[0].id.clone();
        assert!(a.casella(&u, &id).is_err());
        a.accendi(HashMap::new()).unwrap();
        assert!(a.casella(&u, &id).unwrap().imap.oauth.is_some());
        // An unreadable app secret is noticed too, even with no mailbox left.
        a.db().execute_batch("DELETE FROM accounts; UPDATE server_oauth SET secret = x'00';").unwrap();
        copia(&ora, &d.join("rotta.db")).unwrap();
        assert!(verifica(&d, &d.join("rotta.db"), chiavi()).is_err());
        drop(a);
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Whoever already has a Microsoft mailbox from 0.9.0 finds it connected; the server now provides the app.
    #[test]
    fn microsoft_dalla_0_9() {
        let d = std::env::temp_dir().join(format!("posta-migrazione-{}", crypto::nuovo_id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("posta.db");
        let n = MIGRAZIONI.iter().position(|m| m.contains("CREATE TABLE oauth_clients")).unwrap();
        {
            let c = Connection::open(&f).unwrap();
            for m in &MIGRAZIONI[..n] { c.execute_batch(m).unwrap() }
            c.execute_batch(&format!("PRAGMA user_version = {n};
                INSERT INTO users (id, username, created_at) VALUES ('u', 'anna', 1);
                INSERT INTO microsoft_clients VALUES ('u', 'app');")).unwrap();
            for (id, ms) in [("m", 1), ("p", 0)] {
                c.execute("INSERT INTO accounts (id, user_id, name, display_name, email, color, imap, imap_password, smtp, smtp_password, append_sent, position, created_at, microsoft)
                    VALUES (?1, 'u', '', '', 'a@x.it', '#112233', '{\"host\":\"i.x.it\",\"port\":993,\"tls\":\"tls\",\"user\":\"a\"}', x'01', '{\"host\":\"s.x.it\",\"port\":465,\"tls\":\"tls\",\"user\":\"a\"}', x'02', 1, 0, 1, ?2)", params![id, ms]).unwrap();
            }
        }
        let a = Archivio::apri(&f, Arc::new(Chiavi::nuove("0123456789012345678901234567890123"))).unwrap();
        assert_eq!(a.caselle("u").unwrap().iter().map(|c| (c.id.as_str(), c.oauth)).collect::<HashMap<_, _>>(), HashMap::from([("m", Some(Chi::Microsoft)), ("p", None)]));
        assert_eq!(a.db().query_row("SELECT count(*) FROM sqlite_master WHERE name LIKE '%\\_clients' ESCAPE '\\'", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        assert!(a.cliente(Chi::Microsoft).is_err() && a.stesso_accesso("altra", Chi::Microsoft, "A@x.it").unwrap() && !a.stesso_accesso("m", Chi::Microsoft, "a@x.it").unwrap());
        std::fs::remove_dir_all(d).unwrap();
    }
    /// Images are turned on only once: whoever turns them off later finds them off.
    #[test]
    fn contenuto_negli_avvisi_solo_al_primo_utente() {
        let d = std::env::temp_dir().join(format!("posta-migrazione-{}", crypto::nuovo_id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("posta.db");
        let n = MIGRAZIONI.iter().position(|m| m.contains("$.notificationContent")).unwrap();
        {
            let c = Connection::open(&f).unwrap();
            for m in &MIGRAZIONI[..n] { c.execute_batch(m).unwrap() }
            c.execute_batch(&format!("PRAGMA user_version = {n};")).unwrap();
            for (id, quando) in [("b", 2), ("a", 1)] {
                c.execute("INSERT INTO users (id, username, preferences, created_at) VALUES (?1, ?1, ?2, ?3)", params![id, r#"{"theme":"nord","notificationContent":"minimal"}"#, quando]).unwrap();
            }
            c.execute("INSERT INTO users (id, username, created_at) VALUES ('c', 'c', 3)", []).unwrap();
        }
        let apri = || Archivio::apri(&f, Arc::new(Chiavi::nuove("0123456789012345678901234567890123"))).unwrap();
        let a = apri();
        let di = |a: &Archivio, id: &str| a.utente(id).unwrap().unwrap().preferenze;
        assert_eq!((di(&a, "a").notification_content.as_str(), di(&a, "a").theme.as_str()), ("preview", "nord"));
        assert_eq!((di(&a, "b").notification_content.as_str(), di(&a, "c").notification_content.as_str()), ("minimal", "preview"));
        // Chosen again later, privacy stays.
        a.salva_preferenze("a", &Preferenze { notification_content: "minimal".into(), ..di(&a, "a") }).unwrap();
        drop(a);
        assert_eq!(di(&apri(), "a").notification_content, "minimal");
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn ultime_ricerche() {
        let db = Archivio::apri(Path::new(":memory:"), Arc::new(Chiavi::nuove(&"k".repeat(40)))).unwrap();
        let (u, altro) = (db.crea_utente("anna", None).unwrap().unwrap(), db.crea_utente("bruno", None).unwrap().unwrap());
        for q in ["fattura", "  treno   roma ", "Fattura", "   "] { db.ricorda_ricerca(&u, q).unwrap(); }
        assert_eq!(db.ricerche(&u).unwrap(), ["Fattura", "treno roma"]);
        assert!(db.ricerche(&altro).unwrap().is_empty());
        let grezzo: Vec<u8> = db.db().query_row("SELECT data FROM searches WHERE user_id = ?", [&u], |r| r.get(0)).unwrap();
        assert!(!grezzo.windows(5).any(|w| w == b"treno"));
        assert_eq!(db.togli_ricerca(&u, Some("treno roma")).unwrap(), ["Fattura"]);
        for i in 0..60 { db.ricorda_ricerca(&u, &format!("n{i}")).unwrap(); }
        let l = db.ricerche(&u).unwrap();
        assert!(l.len() == MAX_RICERCHE && l[0] == "n59");
        assert!(db.togli_ricerca(&u, None).unwrap().is_empty());
    }
    #[test]
    fn immagini_accese_una_volta() {
        let d = std::env::temp_dir().join(format!("posta-migrazione-{}", crypto::nuovo_id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("posta.db");
        let n = MIGRAZIONI.iter().position(|m| m.contains("$.alwaysShowImages")).unwrap();
        {
            let c = Connection::open(&f).unwrap();
            for m in &MIGRAZIONI[..n] { c.execute_batch(m).unwrap() }
            c.execute_batch(&format!("PRAGMA user_version = {n};")).unwrap();
            c.execute("INSERT INTO users (id, username, preferences, created_at) VALUES ('u', 'anna', ?1, 1)", [r#"{"theme":"nord","alwaysShowImages":false}"#]).unwrap();
            c.execute("INSERT INTO users (id, username, created_at) VALUES ('v', 'bruno', 1)", []).unwrap();
        }
        let apri = || Archivio::apri(&f, Arc::new(Chiavi::nuove("0123456789012345678901234567890123"))).unwrap();
        let preferenze = |a: &Archivio, id: &str| serde_json::from_str::<Preferenze>(&a.db().query_row("SELECT preferences FROM users WHERE id = ?", [id], |r| r.get::<_, String>(0)).unwrap()).unwrap();
        let a = apri();
        let p = preferenze(&a, "u");
        assert!(p.always_show_images && p.theme == "nord" && preferenze(&a, "v").always_show_images);
        a.db().execute("UPDATE users SET preferences = ?1 WHERE id = 'u'", [serde_json::to_string(&Preferenze { always_show_images: false, ..p }).unwrap()]).unwrap();
        drop(a);
        assert!(!preferenze(&apri(), "u").always_show_images);
        std::fs::remove_dir_all(d).unwrap();
    }
}
