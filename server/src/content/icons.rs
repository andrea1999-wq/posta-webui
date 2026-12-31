//! Senders' pictures kept on disk (`icone.db`, next to the main store), so that they are looked up once and not at every restart.
//! Encrypted, under keyed fingerprints: the file doesn't tell who writes to whom. It's only a copy: it stays out of the
//! backups, and if it can't be read it's thrown away and filled again.
use crate::{
    crypto::{self, Keys},
    error::{AppError, Outcome},
    images::Image,
};
use hmac::{Hmac, KeyInit, Mac};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Mutex, MutexGuard},
};

/// 2: always PNG, and more places to look in.
const VERSION: i64 = 2;
/// A picture is looked up again after a month; "there isn't one" after three days, in case it was the network's fault.
const VALID_FOR: i64 = 30 * 86_400_000;
const NONE_VALID_FOR: i64 = 3 * 86_400_000;
const MAXIMUM: usize = 4000;
/// Larger ones stay in memory only.
const WEIGHT: usize = 256 * 1024;
type Fingerprint = [u8; 16];

pub struct Icons {
    db: Mutex<Connection>,
    key: [u8; 32],
    /** Fingerprint -> version (empty: there is no picture) and until when. */
    known: Mutex<HashMap<Fingerprint, (String, i64)>>,
}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn context(i: &Fingerprint) -> String {
    format!("icona:{}", crypto::b64u(i))
}

impl Icons {
    pub fn open(file: &Path, keys: &Keys) -> Outcome<Self> {
        let key = keys.archive;
        let marker = crypto::sha256_hex(&[b"icone".as_slice(), &key].concat());
        let attempt = || -> Outcome<Option<Connection>> {
            let c = if file == Path::new(":memory:") {
                Connection::open_in_memory()?
            } else {
                #[cfg(unix)]
                {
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
            c.execute_batch("PRAGMA temp_store = MEMORY; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA busy_timeout = 5000; PRAGMA cache_size = -500;")?;
            match c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? {
                0 => {
                    c.execute_batch(&format!("BEGIN; CREATE TABLE icons (who BLOB PRIMARY KEY, version TEXT NOT NULL, until INTEGER NOT NULL, kind TEXT NOT NULL, data BLOB);
                        CREATE TABLE key_check (mark TEXT NOT NULL); INSERT INTO key_check VALUES ('{marker}'); PRAGMA user_version = {VERSION}; COMMIT;"))?;
                    Ok(Some(c))
                }
                VERSION => Ok(c
                    .query_row("SELECT mark FROM key_check", [], |r| r.get::<_, String>(0))
                    .is_ok_and(|s| s == marker)
                    .then_some(c)),
                _ => Ok(None),
            }
        };
        let db = match attempt() {
            Ok(Some(c)) => c,
            other => {
                if let Err(e) = other {
                    tracing::warn!(error = %e, "icone salvate non leggibili, le rifaccio")
                }
                for tail in ["", "-wal", "-shm"] {
                    let mut f = file.as_os_str().to_owned();
                    f.push(tail);
                    let _ = std::fs::remove_file(f);
                }
                attempt()?.ok_or_else(|| AppError::Internal("archivio delle icone non creato".into()))?
            }
        };
        let known = db
            .prepare("SELECT who, version, until FROM icons")?
            .query_map([], |r| Ok((r.get::<_, Fingerprint>(0)?, (r.get(1)?, r.get(2)?))))?
            .collect::<Result<HashMap<_, _>, _>>()?;
        Ok(Icons { db: Mutex::new(db), key, known: Mutex::new(known) })
    }
    /// Each user has their own: a picture already there must not tell one who writes to another.
    fn fingerprint(&self, user: &str, who: &str) -> Fingerprint {
        let mut m = Hmac::<sha2::Sha256>::new_from_slice(&self.key).expect("una chiave di 32 byte va bene");
        for x in [b"icona".as_slice(), &[0], user.as_bytes(), &[0], who.as_bytes()] {
            m.update(x)
        }
        let mut o = [0; 16];
        o.copy_from_slice(&m.finalize().into_bytes()[..16]);
        o
    }
    /// The version of the picture, empty if we know there isn't one, nothing if it was never looked up (or too long ago).
    pub fn version(&self, user: &str, who: &str, now: i64) -> Option<String> {
        lock(&self.known).get(&self.fingerprint(user, who)).filter(|x| x.1 > now).map(|x| x.0.clone())
    }
    pub fn get(&self, user: &str, who: &str, now: i64) -> Option<Option<Image>> {
        if self.version(user, who, now)?.is_empty() {
            return Some(None);
        }
        let i = self.fingerprint(user, who);
        let (kind, data) = lock(&self.db)
            .query_row("SELECT kind, data FROM icons WHERE who = ?", [i], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
            })
            .optional()
            .ok()??;
        Some(Some(Image { kind, data: crypto::decrypt(&self.key, &data, &context(&i)).ok()? }))
    }
    pub fn put(&self, user: &str, who: &str, x: Option<&Image>, now: i64) -> Outcome<()> {
        if x.is_some_and(|x| x.data.len() > WEIGHT) {
            return Ok(());
        }
        let i = self.fingerprint(user, who);
        let (version, until) = (
            x.map_or(String::new(), |x| crypto::sha256_hex(&x.data)[..12].to_string()),
            now + if x.is_some() { VALID_FOR } else { NONE_VALID_FOR },
        );
        let db = lock(&self.db);
        db.execute(
            "INSERT OR REPLACE INTO icons VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                i,
                version,
                until,
                x.map_or("", |x| x.kind.as_str()),
                x.map(|x| crypto::encrypt(&self.key, &x.data, &context(&i)))
            ],
        )?;
        let mut n = lock(&self.known);
        n.insert(i, (version, until));
        // Too many: the ones that would expire first go, a good number at a time.
        if n.len() > MAXIMUM {
            let mut l: Vec<(i64, Fingerprint)> = n.iter().map(|(k, v)| (v.1, *k)).collect();
            l.sort_unstable();
            for (_, k) in l.into_iter().take(MAXIMUM / 10) {
                db.execute("DELETE FROM icons WHERE who = ?", [k])?;
                n.remove(&k);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn img(n: u8) -> Image {
        Image { kind: "image/png".into(), data: vec![0x89, b'P', b'N', b'G', n] }
    }
    fn keys(c: &str) -> Keys {
        Keys::new(&c.repeat(40))
    }
    #[test]
    fn they_stay_after_a_restart_and_are_unreadable() {
        let f = std::env::temp_dir().join(format!("posta-icone-{}", crypto::new_id()));
        let d = Icons::open(&f, &keys("k")).unwrap();
        assert!(d.version("io", "a@example.com", 0).is_none());
        d.put("io", "a@example.com", Some(&img(1)), 0).unwrap();
        d.put("io", "b@example.com", None, 0).unwrap();
        drop(d);
        assert!(!std::fs::read(&f).unwrap().windows(11).any(|w| w == b"example.com"));
        let d = Icons::open(&f, &keys("k")).unwrap();
        assert_eq!(d.get("io", "a@example.com", 1).unwrap().unwrap().data, img(1).data);
        assert_eq!(d.version("io", "a@example.com", 1).unwrap().len(), 12);
        assert!(
            d.get("io", "b@example.com", 1).unwrap().is_none()
                && d.version("io", "b@example.com", 1).unwrap().is_empty()
        );
        // Another user knows nothing about it, and with another key it starts again.
        assert!(d.version("altro", "a@example.com", 1).is_none());
        drop(d);
        assert!(Icons::open(&f, &keys("z")).unwrap().version("io", "a@example.com", 1).is_none());
        for c in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{c}", f.display()));
        }
    }
    #[test]
    fn they_expire() {
        let d = Icons::open(Path::new(":memory:"), &keys("k")).unwrap();
        d.put("io", "a@example.com", Some(&img(1)), 0).unwrap();
        d.put("io", "b@example.com", None, 0).unwrap();
        assert!(
            d.version("io", "a@example.com", NONE_VALID_FOR + 1).is_some()
                && d.version("io", "b@example.com", NONE_VALID_FOR + 1).is_none()
        );
        assert!(d.get("io", "a@example.com", VALID_FOR + 1).is_none());
        // Changed: the version changes too, so whoever kept the old one asks again.
        let before = d.version("io", "a@example.com", 1);
        d.put("io", "a@example.com", Some(&img(2)), 1).unwrap();
        assert_ne!(d.version("io", "a@example.com", 2), before);
    }
}
