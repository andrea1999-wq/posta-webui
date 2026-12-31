//! Messages opened or just arrived, the pictures inside the opened ones and the rows of the lists already seen, kept on disk (`cache.db`, next to the main store) so
//! that they open at once even after a restart. Small on purpose: a fixed amount of room, one write per message and no index of
//! words; when it's full, what hasn't been opened for longest goes. Encrypted. It's only a copy: it stays out of the backups, and
//! if it can't be read it's thrown away and filled again.
use crate::{
    crypto::{self, Keys},
    error::{AppError, Outcome},
    habits::MessageKey,
    images::Image,
    types::{Row, Summary},
};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use hmac::{Hmac, KeyInit, Mac};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::HashMap,
    io::{Read, Write},
    path::Path,
    sync::{Mutex, MutexGuard},
};

/// 2: the rows kept before had addresses and tags in their previews. 3: and placeholders left by the sender.
const VERSION: i64 = 3;
const DAY: i64 = 86_400_000;
/// A picture is asked for again after a month.
const IMAGE_VALID_FOR: i64 = 30 * DAY;
/// Results of a search are shown again for this long, while it is done anew.
const SEARCH_VALID_FOR: i64 = 14 * DAY;
/// Where they are, instead of a folder: no folder is called this.
const SEARCHES: &str = "\0searches";
/// Larger pictures stay in memory only.
const IMAGE_WEIGHT: usize = 1024 * 1024;
/// A message can't unpack to more than this, whatever is written in the file.
const MAX_OPEN: u64 = 16 * 1024 * 1024;
type Fingerprint = [u8; 16];

/// What there is, by fingerprint: when it was last used and how much it weighs. The sum is kept up to date, because it's
/// needed at every write and there may be tens of thousands.
#[derive(Default)]
struct KeptItems {
    items: HashMap<Fingerprint, (i64, i64)>,
    total: i64,
}
impl KeptItems {
    fn insert(&mut self, item: Fingerprint, used: i64, size: i64) {
        self.total += size;
        if let Some((_, before)) = self.items.insert(item, (used, size)) {
            self.total -= before
        }
    }
    fn remove(&mut self, item: &Fingerprint) {
        if let Some((_, size)) = self.items.remove(item) {
            self.total -= size
        }
    }
    fn touch(&mut self, item: &Fingerprint, used: i64) {
        if let Some(x) = self.items.get_mut(item) {
            x.0 = used
        }
    }
}

pub struct Cache {
    db: Mutex<Connection>,
    key: [u8; 32],
    maximum: i64,
    kept: Mutex<KeptItems>,
}
fn context(i: &Fingerprint) -> String {
    format!("cache:{}", crypto::b64u(i))
}

/// Work that waits for the disk: this thread's other requests move to another one, or with a slow disk everything would stop.
pub fn blocking<T>(f: impl FnOnce() -> T) -> T {
    match tokio::runtime::Handle::try_current() {
        Ok(h) if h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => tokio::task::block_in_place(f),
        _ => f(),
    }
}
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.try_lock() {
        Ok(g) => g,
        Err(_) => blocking(|| m.lock().unwrap_or_else(|e| e.into_inner())),
    }
}

impl Cache {
    /// Turned off: nothing stays on disk.
    pub fn erase(file: &Path) {
        for tail in ["", "-wal", "-shm"] {
            let mut f = file.as_os_str().to_owned();
            f.push(tail);
            let _ = std::fs::remove_file(f);
        }
    }
    pub fn open(file: &Path, keys: &Keys, maximum_mb: usize) -> Outcome<Self> {
        let key = keys.archive;
        let marker = crypto::sha256_hex(&[b"cache".as_slice(), &key].concat());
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
            c.execute_batch("PRAGMA temp_store = MEMORY; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA busy_timeout = 5000; PRAGMA cache_size = -1000; PRAGMA journal_size_limit = 4194304;")?;
            match c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? {
                0 => {
                    c.execute_batch(&format!("BEGIN; CREATE TABLE items (who BLOB PRIMARY KEY, account TEXT NOT NULL, folder TEXT NOT NULL, uid INTEGER NOT NULL, used INTEGER NOT NULL, size INTEGER NOT NULL, time INTEGER NOT NULL, data BLOB NOT NULL);
                        CREATE INDEX items_place ON items(account, folder, uid); CREATE INDEX items_note ON items(who, used, size);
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
                    tracing::warn!(error = %e, "cache delle mail non leggibile, la rifaccio")
                }
                Self::erase(file);
                attempt()?.ok_or_else(|| AppError::Internal("cache delle mail non creata".into()))?
            }
        };
        // Added later: how much belongs to whom, without going through the messages.
        db.execute_batch("CREATE INDEX IF NOT EXISTS items_weight ON items(account, used, size, who);")?;
        let mut kept = KeptItems::default();
        for item in db
            .prepare("SELECT who, used, size FROM items INDEXED BY items_note")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        {
            let (item, used, size) = item?;
            kept.insert(item, used, size);
        }
        Ok(Cache { db: Mutex::new(db), key, maximum: maximum_mb as i64 * 1024 * 1024, kept: Mutex::new(kept) })
    }
    fn fingerprint(&self, pieces: &[&str]) -> Fingerprint {
        let mut m = Hmac::<sha2::Sha256>::new_from_slice(&self.key).expect("una chiave di 32 byte va bene");
        for x in pieces {
            m.update(x.as_bytes());
            m.update(&[0])
        }
        let mut o = [0; 16];
        o.copy_from_slice(&m.finalize().into_bytes()[..16]);
        o
    }
    fn of_mail(&self, k: &MessageKey) -> Fingerprint {
        self.fingerprint(&["mail", &k.0, &k.1, &k.2, &k.3.to_string()])
    }
    /// Without touching the disk.
    pub fn has(&self, k: &MessageKey) -> bool {
        lock(&self.kept).items.contains_key(&self.of_mail(k))
    }
    /// What is there and its time.
    fn read(&self, i: Fingerprint, now: i64) -> Option<(Vec<u8>, i64)> {
        self.read_all(&[i], now).pop().map(|(_, data, time)| (data, time))
    }
    /// Those there are among these, by position. The disk is asked once for all of them, and they are decrypted after others
    /// may use it again. Being used is written down at most once a day: reading must not cost a write.
    fn read_all(&self, items: &[Fingerprint], now: i64) -> Vec<(usize, Vec<u8>, i64)> {
        let wanted: Vec<(usize, i64)> = {
            let notes = lock(&self.kept);
            items.iter().enumerate().filter_map(|(n, i)| Some((n, notes.items.get(i)?.0))).collect()
        };
        if wanted.is_empty() {
            return vec![];
        }
        blocking(|| {
            let read = || -> rusqlite::Result<Vec<(usize, Vec<u8>, i64)>> {
                let mut db = lock(&self.db);
                let mut rows = Vec::with_capacity(wanted.len());
                {
                    let mut query = db.prepare_cached("SELECT data, time FROM items WHERE who = ?")?;
                    for (n, _) in &wanted {
                        if let Some((data, time)) =
                            query.query_row([items[*n]], |r| Ok((r.get(0)?, r.get(1)?))).optional()?
                        {
                            rows.push((*n, data, time))
                        }
                    }
                }
                let old: Vec<Fingerprint> =
                    wanted.iter().filter(|(_, used)| now - used > DAY).map(|(n, _)| items[*n]).collect();
                if !old.is_empty() {
                    let t = db.transaction()?;
                    for i in &old {
                        t.prepare_cached("UPDATE items SET used = ?2 WHERE who = ?1")?.execute(params![i, now])?;
                    }
                    t.commit()?;
                    let mut notes = lock(&self.kept);
                    for i in &old {
                        notes.touch(i, now)
                    }
                }
                Ok(rows)
            };
            let rows = read().unwrap_or_else(|e| {
                tracing::warn!(error = %e, "cache delle mail non letta");
                vec![]
            });
            rows.into_iter()
                .filter_map(|(n, data, time)| {
                    Some((n, crypto::decrypt(&self.key, &data, &context(&items[n])).ok()?, time))
                })
                .collect()
        })
    }
    fn write(&self, i: Fingerprint, target: (&str, &str, u32), time: i64, plain: &[u8], now: i64) -> Outcome<()> {
        self.write_all(&[(i, target, time, plain)], now)
    }
    /// One write for all of them.
    fn write_all(&self, things: &[(Fingerprint, (&str, &str, u32), i64, &[u8])], now: i64) -> Outcome<()> {
        blocking(|| {
            let ready: Vec<_> = things
                .iter()
                .map(|(i, target, time, plain)| (*i, *target, *time, crypto::encrypt(&self.key, plain, &context(i))))
                .collect();
            let mut db = lock(&self.db);
            let t = db.transaction()?;
            for (i, target, time, b) in &ready {
                t.prepare_cached("INSERT OR REPLACE INTO items VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)")?
                    .execute(params![i, target.0, target.1, target.2, now, b.len() as i64, time, b])?;
            }
            // Too much: what hasn't been used for longest goes, a tenth at a time. The file doesn't shrink: the room is used again.
            let mut evicted = vec![];
            {
                let mut n = lock(&self.kept);
                for (i, _, _, b) in &ready {
                    n.insert(*i, now, b.len() as i64);
                }
                if n.total > self.maximum {
                    let mut l: Vec<(i64, Fingerprint)> = n.items.iter().map(|(k, x)| (x.0, *k)).collect();
                    l.sort_unstable();
                    for (_, k) in l {
                        if n.total <= self.maximum / 10 * 9 {
                            break;
                        }
                        n.remove(&k);
                        evicted.push(k)
                    }
                }
            }
            for k in evicted {
                t.prepare_cached("DELETE FROM items WHERE who = ?")?.execute([k])?;
            }
            Ok(t.commit()?)
        })
    }

    fn compress(b: &[u8]) -> Outcome<Vec<u8>> {
        let mut z = DeflateEncoder::new(vec![], Compression::fast());
        z.write_all(b).and_then(|()| z.finish()).map_err(|e| AppError::Internal(e.to_string()))
    }
    fn decompress(z: &[u8]) -> Option<Vec<u8>> {
        let mut o = vec![];
        DeflateDecoder::new(z).take(MAX_OPEN).read_to_end(&mut o).ok()?;
        Some(o)
    }

    /// The whole message as the server gave it, and when it arrived.
    pub fn mail(&self, k: &MessageKey, now: i64) -> Option<(Vec<u8>, Option<i64>)> {
        let (z, t) = self.read(self.of_mail(k), now)?;
        Some((Self::decompress(&z)?, (t > 0).then_some(t)))
    }
    /// It never changes: if it's already there, nothing is written.
    pub fn put_mail(&self, k: &MessageKey, arrival: Option<i64>, raw: &[u8], now: i64) -> Outcome<()> {
        if raw.is_empty() || self.has(k) {
            return Ok(());
        }
        self.write(self.of_mail(k), (&k.0, &k.1, k.3), arrival.unwrap_or(0), &Self::compress(raw)?, now)
    }
    fn of_row(&self, mailbox: &str, folder: &str, validity: &str, uid: u32) -> Fingerprint {
        self.fingerprint(&["riga", mailbox, folder, validity, &uid.to_string()])
    }
    /// Rows of a list, those there are: without them every page asks the mail server for headers and beginnings again. Read and
    /// starred are as they were: whoever shows them has just asked for the real ones.
    pub fn rows(&self, mailbox: &str, folder: &str, validity: &str, uids: &[u32], now: i64) -> Vec<(u32, Row)> {
        let items: Vec<Fingerprint> = uids.iter().map(|&u| self.of_row(mailbox, folder, validity, u)).collect();
        self.read_all(&items, now)
            .into_iter()
            .filter_map(|(n, z, _)| {
                let (mut r, reply_to, forged): (Summary, _, _) = serde_json::from_slice(&Self::decompress(&z)?).ok()?;
                (r.reply_to, r.forged) = (reply_to, forged);
                Some((uids[n], Row::new(r)))
            })
            .collect()
    }
    pub fn put_rows(&self, l: &[Row], now: i64) -> Outcome<()> {
        let ready = l
            .iter()
            .map(|r| {
                Ok((
                    self.of_row(&r.account_id, &r.folder, &r.uid_validity, r.uid),
                    r,
                    Self::compress(
                        &serde_json::to_vec(&(r, &r.reply_to, r.forged))
                            .map_err(|e| AppError::Internal(e.to_string()))?,
                    )?,
                ))
            })
            .collect::<Outcome<Vec<_>>>()?;
        self.write_all(
            &ready
                .iter()
                .map(|(i, r, z)| (*i, (r.account_id.as_str(), r.folder.as_str(), r.uid), r.arrival, z.as_slice()))
                .collect::<Vec<_>>(),
            now,
        )
    }
    /// What a search found last time. `key`: whose, where and what.
    pub fn search(&self, key: &str, now: i64) -> Option<Vec<u8>> {
        let (z, t) = self.read(self.fingerprint(&["ricerca", key]), now)?;
        if now - t > SEARCH_VALID_FOR {
            return None;
        }
        Self::decompress(&z)
    }
    pub fn put_search(&self, user: &str, key: &str, b: &[u8], now: i64) -> Outcome<()> {
        self.write(self.fingerprint(&["ricerca", key]), (user, SEARCHES, 0), now, &Self::compress(b)?, now)
    }
    /// A picture of an opened message. Each user has their own.
    pub fn image(&self, user: &str, url: &str, now: i64) -> Option<Image> {
        let (b, t) = self.read(self.fingerprint(&["immagine", user, url]), now)?;
        if now - t > IMAGE_VALID_FOR {
            return None;
        }
        let end = b.iter().position(|x| *x == 0)?;
        Some(Image { kind: std::str::from_utf8(&b[..end]).ok()?.into(), data: b[end + 1..].to_vec() })
    }
    pub fn put_image(&self, user: &str, url: &str, x: &Image, now: i64) -> Outcome<()> {
        if x.data.len() > IMAGE_WEIGHT {
            return Ok(());
        }
        self.write(
            self.fingerprint(&["immagine", user, url]),
            (user, "", 0),
            now,
            &[x.kind.as_bytes(), &[0], x.data.as_slice()].concat(),
            now,
        )
    }
    /// Deleted or moved.
    pub fn remove(&self, mailbox: &str, folder: &str, uids: &[u32]) -> Outcome<()> {
        blocking(|| {
            let db = lock(&self.db);
            let mut q =
                db.prepare_cached("DELETE FROM items WHERE account = ? AND folder = ? AND uid = ? RETURNING who")?;
            for u in uids {
                for k in q.query_map(params![mailbox, folder, u], |r| r.get::<_, Fingerprint>(0))? {
                    lock(&self.kept).remove(&k?);
                }
            }
            Ok(())
        })
    }
    /// Bytes for each mailbox or user.
    pub fn weights(&self) -> Outcome<HashMap<String, i64>> {
        blocking(|| {
            Ok(lock(&self.db)
                .prepare_cached("SELECT account, SUM(size) FROM items INDEXED BY items_weight GROUP BY account")?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<Result<_, _>>()?)
        })
    }
    /// What belongs to these stays within `maximum` bytes. A tenth more goes, as for the whole.
    pub fn thin_out(&self, of: &[String], maximum: i64) -> Outcome<()> {
        blocking(|| {
            let mut db = lock(&self.db);
            let mut l: Vec<(i64, i64, Fingerprint)> = vec![];
            {
                let mut q =
                    db.prepare_cached("SELECT used, size, who FROM items INDEXED BY items_weight WHERE account = ?")?;
                for x in of {
                    for r in q.query_map([x], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))? {
                        l.push(r?)
                    }
                }
            }
            let mut total: i64 = l.iter().map(|x| x.1).sum();
            if total <= maximum {
                return Ok(());
            }
            l.sort_unstable();
            let t = db.transaction()?;
            let mut evicted = vec![];
            for (_, p, k) in l {
                if total <= maximum / 10 * 9 {
                    break;
                }
                total -= p;
                t.prepare_cached("DELETE FROM items WHERE who = ?")?.execute([k])?;
                evicted.push(k)
            }
            t.commit()?;
            let mut n = lock(&self.kept);
            for k in evicted {
                n.remove(&k);
            }
            Ok(())
        })
    }
    /// The searches go too: they may have found its mail.
    pub fn remove_mailbox(&self, mailbox: &str) -> Outcome<()> {
        blocking(|| {
            let db = lock(&self.db);
            let mut q = db.prepare("DELETE FROM items WHERE account = ? OR folder = ? RETURNING who")?;
            for k in q.query_map([mailbox, SEARCHES], |r| r.get::<_, Fingerprint>(0))? {
                lock(&self.kept).remove(&k?);
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn keys(c: &str) -> Keys {
        Keys::new(&c.repeat(40))
    }
    fn k(c: &str, n: u32) -> MessageKey {
        (c.into(), "INBOX".into(), "1".into(), n)
    }
    /// It can't be compressed, or the size would mean nothing.
    fn case(n: usize) -> Vec<u8> {
        let mut o = vec![];
        while o.len() < n {
            o.extend(crypto::new_id().into_bytes())
        }
        o
    }

    #[test]
    fn stays_after_a_restart_and_is_unreadable() {
        let f = std::env::temp_dir().join(format!("posta-cache-{}", crypto::new_id()));
        let d = Cache::open(&f, &keys("k"), 10).unwrap();
        assert!(!d.has(&k("a", 1)) && d.mail(&k("a", 1), 0).is_none());
        d.put_mail(&k("a", 1), Some(5), b"Subject: segreto\r\n\r\nciao", 0).unwrap();
        d.put_image("io", "https://x.example/a.png", &Image { kind: "image/png".into(), data: vec![1, 0, 2] }, 0)
            .unwrap();
        drop(d);
        assert!(!std::fs::read(&f).unwrap().windows(7).any(|w| w == b"segreto" || w == b"example"));
        let d = Cache::open(&f, &keys("k"), 10).unwrap();
        assert_eq!(d.mail(&k("a", 1), 1).unwrap(), (b"Subject: segreto\r\n\r\nciao".to_vec(), Some(5)));
        assert_eq!(d.image("io", "https://x.example/a.png", 1).unwrap().data, [1, 0, 2]);
        // Another user has nothing, and after a month it's asked for again.
        assert!(
            d.image("altro", "https://x.example/a.png", 1).is_none()
                && d.image("io", "https://x.example/a.png", IMAGE_VALID_FOR + 1).is_none()
        );
        drop(d);
        assert!(!Cache::open(&f, &keys("z"), 10).unwrap().has(&k("a", 1)));
        Cache::erase(&f);
        assert!(!f.exists());
    }
    #[test]
    fn when_full_the_least_used_leave() {
        let d = Cache::open(Path::new(":memory:"), &keys("k"), 1).unwrap();
        for n in 0..4 {
            d.put_mail(&k("a", n), None, &case(300_000), n as i64).unwrap()
        }
        // Opened again days later: it counts as the newest.
        assert!(d.mail(&k("a", 0), 3 * DAY).is_some());
        for n in 4..9 {
            d.put_mail(&k("a", n), None, &case(300_000), 3 * DAY + n as i64).unwrap()
        }
        assert!(!d.has(&k("a", 1)) && d.has(&k("a", 8)));
        assert!(d.kept.lock().unwrap().items.values().map(|x| x.1).sum::<i64>() <= d.maximum);
        assert_eq!(
            d.db.lock().unwrap().query_row("SELECT COUNT(*) FROM items", [], |r| r.get::<_, i64>(0)).unwrap() as usize,
            d.kept.lock().unwrap().items.len()
        );
    }
    #[test]
    fn to_each_their_own() {
        let d = Cache::open(Path::new(":memory:"), &keys("k"), 10).unwrap();
        for n in 0..6 {
            d.put_mail(&k("a", n), None, &case(100_000), n as i64).unwrap()
        }
        d.put_mail(&k("b", 1), None, &case(100_000), 0).unwrap();
        d.put_search("io", "io ciao", &case(1000), 9).unwrap();
        let before = d.weights().unwrap();
        assert!(before["a"] > before["b"] * 5 && before["io"] > 0);
        d.thin_out(&["a".into(), "io".into()], 10_000_000).unwrap();
        assert_eq!(d.weights().unwrap(), before, "c'è posto: non si toglie niente");
        d.thin_out(&["a".into(), "io".into()], before["b"] * 3).unwrap();
        // The oldest go, and only theirs.
        assert!(!d.has(&k("a", 0)) && d.has(&k("a", 5)) && d.has(&k("b", 1)) && d.search("io ciao", 9).is_some());
        let after = d.weights().unwrap();
        assert!(after["a"] + after["io"] <= before["b"] * 3 && after["b"] == before["b"]);
        assert_eq!(d.kept.lock().unwrap().items.values().map(|x| x.1).sum::<i64>(), after.values().sum::<i64>());
    }
    #[test]
    fn rows_of_the_lists() {
        let d = Cache::open(Path::new(":memory:"), &keys("k"), 10).unwrap();
        let r = |uid: u32| {
            let mut r = crate::message::summary(format!("Subject: n{uid}\r\n\r\n").as_bytes(), Some(5), 10, None);
            (r.account_id, r.folder, r.uid, r.uid_validity, r.forged) =
                ("a".into(), "INBOX".into(), uid, "1".into(), true);
            r
        };
        d.put_rows(&[r(1).into(), r(2).into()], 0).unwrap();
        let l = d.rows("a", "INBOX", "1", &[1, 2, 3], 1);
        assert_eq!(
            l.iter().map(|(u, r)| (*u, r.subject.as_str(), r.forged)).collect::<Vec<_>>(),
            [(1, "n1", true), (2, "n2", true)]
        );
        // Recreated folder, and a deleted message. The message itself is another thing.
        assert!(d.rows("a", "INBOX", "2", &[1], 1).is_empty() && !d.has(&k("a", 1)));
        d.remove("a", "INBOX", &[1]).unwrap();
        assert_eq!(d.rows("a", "INBOX", "1", &[1, 2], 1).len(), 1);
        // Used again after days: written down, for all of them together.
        d.put_rows(&[r(3).into()], 0).unwrap();
        assert_eq!(d.rows("a", "INBOX", "1", &[3, 2], 2 * DAY).iter().map(|x| x.0).collect::<Vec<_>>(), [3, 2]);
        let notes = d.kept.lock().unwrap();
        assert!(
            notes.items.values().all(|x| x.0 == 2 * DAY)
                && notes.total == notes.items.values().map(|x| x.1).sum::<i64>()
        );
    }
    #[test]
    fn deleted_ones_do_not_stay() {
        let d = Cache::open(Path::new(":memory:"), &keys("k"), 10).unwrap();
        for (c, n) in [("a", 1), ("a", 2), ("b", 1)] {
            d.put_mail(&k(c, n), None, b"x", 0).unwrap()
        }
        d.remove("a", "INBOX", &[1]).unwrap();
        assert!(!d.has(&k("a", 1)) && d.has(&k("a", 2)) && d.has(&k("b", 1)));
        d.put_search("io", "io ciao", b"[1]", 0).unwrap();
        assert_eq!(d.search("io ciao", 1).unwrap(), b"[1]");
        assert!(d.search("altro ciao", 1).is_none() && d.search("io ciao", SEARCH_VALID_FOR + 1).is_none());
        d.remove_mailbox("a").unwrap();
        assert!(d.search("io ciao", 1).is_none());
        assert!(!d.has(&k("a", 2)) && d.mail(&k("b", 1), 0).is_some());
    }
}
