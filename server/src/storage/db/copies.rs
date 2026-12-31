//! Copying, checking and restoring the whole database.
use super::*;

/// Copy of the database while the server is running. The key isn't needed: what is encrypted stays encrypted.
pub fn copy(from: &Path, a: &Path) -> Result<(), String> {
    if !from.is_file() {
        return Err(format!("{} non c'è", from.display()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(a)
            .map_err(|e| format!("{}: {e}", a.display()))?;
    }
    let outcome = (|| {
        let c = Connection::open(from)?;
        c.execute_batch("PRAGMA busy_timeout = 30000;")?;
        c.execute("VACUUM INTO ?", [a.to_string_lossy()])?;
        Connection::open(a)?.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0))
    })();
    let broken = match outcome {
        Ok(s) if s == "ok" => return Ok(()),
        Ok(s) => s,
        Err(e) => e.to_string(),
    };
    let _ = std::fs::remove_file(a);
    Err(format!("copia non riuscita: {broken}"))
}

/// What is in a copy that really opens with this key.
pub struct Content {
    pub users: usize,
    pub mailboxes: usize,
    pub calendars: usize,
    pub outgoing: usize,
    pub half_done: usize,
}
pub(super) fn with_suffix(f: &Path, tail: &str) -> std::path::PathBuf {
    let mut s = f.as_os_str().to_owned();
    s.push(tail);
    s.into()
}
pub(super) fn remove_file(f: &Path) {
    for c in ["", "-wal", "-shm", "-journal"] {
        let _ = std::fs::remove_file(with_suffix(f, c));
    }
}
/// Prepares a copy of the store in `attempt`, updates it to this version and checks it's intact and readable. The source copy doesn't change.
pub(super) fn prepare_copy(copy: &Path, attempt: &Path, keys: Arc<Keys>) -> Result<(Database, Content), String> {
    if !copy.is_file() {
        return Err(format!("{} non c'è", copy.display()));
    }
    if std::fs::metadata(copy).is_ok_and(|m| m.len() == 0) {
        return Err("la copia è vuota".into());
    }
    {
        #[cfg(unix)]
        use std::os::unix::fs::OpenOptionsExt;
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        o.mode(0o600);
        let mut a = o.open(attempt).map_err(|e| format!("{}: {e}", attempt.display()))?;
        std::io::copy(&mut std::fs::File::open(copy).map_err(|e| format!("{}: {e}", copy.display()))?, &mut a)
            .map_err(|e| format!("{}: {e}", attempt.display()))?;
        a.sync_all().map_err(|e| e.to_string())?;
    }
    let ruined = |e: rusqlite::Error| format!("la copia è rovinata: {e}");
    let c = Connection::open(attempt).map_err(ruined)?;
    let outcome: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(ruined)?;
    if outcome != "ok" {
        return Err(format!("la copia è rovinata: {}", outcome.lines().next().unwrap_or_default()));
    }
    let v: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0)).map_err(ruined)?;
    if v == 0 {
        return Err("non è una copia di Posta".into());
    }
    if v > MIGRATIONS.len() as i64 {
        return Err("la copia è di una versione di Posta più nuova di questa: prima aggiorna Posta".into());
    }
    drop(c);
    let a = Database::open(attempt, keys).map_err(|e| e.to_string())?;
    let c = a.content().map_err(|e| format!("la copia non si legge con questa chiave: {e}"))?;
    Ok((a, c))
}
/// Checks that a copy can really bring things back into operation. Changes nothing.
pub fn verify(data: &Path, copy: &Path, keys: Arc<Keys>) -> Result<Content, String> {
    let attempt = data.join(format!(".verifica-{}.db", crypto::new_id()));
    let outcome = prepare_copy(copy, &attempt, keys).map(|x| x.1);
    remove_file(&attempt);
    outcome
}
/// Puts a copy in place of the database, with the server stopped. The previous one stays next to it, under the returned name.
pub fn restore(
    data: &Path,
    copy: &Path,
    keys: Arc<Keys>,
) -> Result<(Content, usize, Option<std::path::PathBuf>), String> {
    let (current, trial) = (data.join("posta.db"), data.join(format!(".ripristino-{}.db", crypto::new_id())));
    let outcome = (|| {
        let (a, c) = prepare_copy(copy, &trial, keys)?;
        let stopped = a
            .outgoing_after_return(|| tr!("I dati vengono da una copia ripristinata."), true)
            .map_err(|e| e.to_string())?;
        // A single file, with no side files to carry along.
        a.db().query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(())).map_err(|e| e.to_string())?;
        drop(a);
        // The command may run as root: files must stay owned by whoever runs the server.
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let d = std::fs::metadata(data).map_err(|e| e.to_string())?;
            if std::fs::metadata(&trial).is_ok_and(|p| p.uid() != d.uid() || p.gid() != d.gid()) {
                std::os::unix::fs::chown(&trial, Some(d.uid()), Some(d.gid()))
                    .map_err(|e| format!("proprietario dei dati: {e}"))?
            }
        }
        let before = if current.exists() {
            // With the server running WAL can't be left: it's the safe way to notice. A damaged database is simply set aside.
            if let Ok(c) = Connection::open(&current) {
                let _ = c.execute_batch("PRAGMA busy_timeout = 1000;");
                let in_use = match c.query_row("PRAGMA journal_mode = DELETE", [], |r| r.get::<_, String>(0)) {
                    Ok(m) => m == "wal",
                    Err(e) => matches!(
                        e.sqlite_error_code(),
                        Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
                    ),
                };
                if in_use {
                    return Err("Posta è in funzione: fermala e riprova".into());
                }
            }
            let p = data.join(format!("posta.db.prima-{}", right_now()));
            for c in ["-wal", "-shm", ""] {
                let f = with_suffix(&current, c);
                if f.exists() {
                    std::fs::rename(&f, with_suffix(&p, c)).map_err(|e| e.to_string())?
                }
            }
            Some(p)
        } else {
            None
        };
        std::fs::rename(&trial, &current)
            .map_err(|e| format!("{e}; il database di prima è {}", before.as_deref().unwrap_or(&current).display()))?;
        Ok((c, stopped, before))
    })();
    remove_file(&trial);
    outcome
}

impl Database {
    /// Opens everything encrypted: a copy that can't be decrypted is useless. Whether signing in with Google or Microsoft
    /// is turned on doesn't matter here: the commands don't load it, and the mailboxes are good all the same.
    pub(super) fn content(&self) -> Outcome<Content> {
        let users = self.listing("SELECT id FROM users", [], |r| r.get::<_, String>(0))?;
        for (short_code, s) in self.listing("SELECT provider, secret FROM server_oauth", [], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
        })? {
            crypto::decrypt(&self.keys.credentials, &s, &format!("server-oauth:{short_code}"))?;
        }
        let mut c = Content { users: users.len(), mailboxes: 0, calendars: 0, outgoing: 0, half_done: 0 };
        for u in &users {
            self.totp(u)?;
            for a in self.mailboxes(u)? {
                self.mailbox_in_clear(u, &a.id)?;
                c.mailboxes += 1
            }
            c.calendars += self.sources(u)?.len();
            for x in self.outgoing(u)? {
                self.open_outgoing(&x)?;
                c.outgoing += 1
            }
            c.half_done += self.half_done(u)?.len();
        }
        Ok(c)
    }
}
