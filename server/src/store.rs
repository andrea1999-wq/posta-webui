//! The mail kept on disk (`mail.db`, next to the main store): list rows and whole messages, so that after a restart they open
//! and are found without asking the mail servers again. Everything readable is compressed and then encrypted; words are searched
//! through keyed fingerprints, never written. It's only a copy of what the servers have: it stays out of the backups, and if it
//! can't be opened it's thrown away and filled again.
use crate::{crypto::{self, Chiavi}, error::{Errore, Esito}, mailbox::Sorgente, message::{self as msg, Letto}, types::{Indirizzo, Riepilogo}};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use hmac::{Hmac, KeyInit, Mac};
use rusqlite::{Connection, OptionalExtension, params};
use std::{collections::{HashMap, HashSet}, io::{Read, Write}, path::Path, sync::{Mutex, MutexGuard, atomic::{AtomicBool, Ordering}}};

/// Raised when the tables change: the file is simply redone.
const VERSIONE: i64 = 1;
/// Distinct words remembered per message: past these it's a list of data, not a text.
const MAX_PAROLE: usize = 1500;
/// How much of the text is looked at.
const MAX_TESTO: usize = 200_000;
/// A message can't unpack to more than this, whatever is written in the file.
const MAX_APERTO: u64 = 64 * 1024 * 1024;

const TABELLE: &str = "
CREATE TABLE messages (
  n INTEGER PRIMARY KEY, account TEXT NOT NULL, folder TEXT NOT NULL, validity TEXT NOT NULL, uid INTEGER NOT NULL,
  arrived INTEGER NOT NULL DEFAULT 0, seen INTEGER NOT NULL DEFAULT 0, flagged INTEGER NOT NULL DEFAULT 0, summary BLOB, body BLOB,
  UNIQUE (account, folder, validity, uid));
CREATE INDEX messages_arrived ON messages(arrived);
CREATE TABLE words (word BLOB NOT NULL, n INTEGER NOT NULL REFERENCES messages(n) ON DELETE CASCADE, PRIMARY KEY (word, n)) WITHOUT ROWID;
CREATE INDEX words_n ON words(n);
";

// "IS NOT NULL" stays out of the WHERE: there SQLite goes back to the rows, index or not.
/// What is asked over and over about every row, without reading the rows: they take hundreds of MB, and on a small server
/// they never stay in memory. Files made before get it the first time it is needed.
const INDICE: &str = "CREATE INDEX IF NOT EXISTS messages_state ON messages(account, folder, validity, uid, arrived, seen, (summary IS NOT NULL), (body IS NOT NULL))";
const Q_INDICE: &str = "SELECT n, arrived, uid, seen, (summary IS NOT NULL) FROM messages INDEXED BY messages_state WHERE account = ?";
const Q_PRESENTI: &str = "SELECT uid, (body IS NOT NULL) AND (summary IS NOT NULL) FROM messages INDEXED BY messages_state WHERE account = ? AND folder = ? AND validity = ?";
/// Left to the others between one piece of a long job and the next.
pub const PAUSA: std::time::Duration = std::time::Duration::from_millis(if cfg!(test) { 0 } else { 150 });
/// In `application_id`: the previews saved by older versions have been made again.
const ANTEPRIME: i64 = 2;

const NUMERI: &str = "CREATE TABLE IF NOT EXISTS topic_counts (user TEXT PRIMARY KEY, data BLOB NOT NULL)";
/// Words written together, and how many times as long it rests after.
const PAROLE: usize = 40;
const RIPOSO: u32 = 6;
async fn fuori<T: Send + 'static>(f: impl FnOnce() -> Esito<T> + Send + 'static) -> Esito<T> { tokio::task::spawn_blocking(f).await.map_err(|e| Errore::Interno(e.to_string()))? }
/// Rows read without letting anyone else in: each may be a wait for the disk.
const INSIEME: usize = 20;
/// Mailbox, folder, UIDVALIDITY, UID.
pub type Quale = crate::habits::Quale;
pub struct Deposito { db: Mutex<Connection>, chiave: [u8; 32], massimo: i64, indicizzato: AtomicBool, /** One message at a time goes to the disk. */ scrive: tokio::sync::Mutex<()> }

fn contesto(cosa: &str, k: &Quale) -> String { format!("{cosa}:{}\0{}\0{}\0{}", k.0, k.1, k.2, k.3) }
fn parole(s: &str) -> impl Iterator<Item = String> + '_ {
    s.split(|c: char| !c.is_alphanumeric()).filter(|p| (2..=40).contains(&p.chars().count())).map(str::to_lowercase)
}
/// What can be searched in a message besides its row.
fn testo_di(m: &Letto) -> String {
    let taglia = |s: &str| s[..s.floor_char_boundary(MAX_TESTO)].to_string();
    let corpo = match (m.testo.as_deref().filter(|t| !t.trim().is_empty()), m.html.as_deref()) {
        (Some(t), _) => taglia(t),
        (None, Some(h)) => mail_parser::decoders::html::html_to_text(&taglia(h)),
        _ => String::new(),
    };
    let chi: Vec<&str> = [&m.da, &m.a, &m.cc].into_iter().flatten().flat_map(|a| [a.name.as_str(), a.address.as_str()]).collect();
    format!("{}\n{}\n{corpo}", m.oggetto, chi.join(" "))
}

/// Work that waits for the disk: this thread's other requests move to another one, or with a slow disk everything would stop.
pub fn aspetta<T>(f: impl FnOnce() -> T) -> T {
    match tokio::runtime::Handle::try_current() {
        Ok(h) if h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => tokio::task::block_in_place(f),
        _ => f(),
    }
}
pub fn occupa<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.try_lock() { Ok(g) => g, Err(_) => aspetta(|| m.lock().unwrap_or_else(|e| e.into_inner())) }
}

impl Deposito {
    /// `massimo_mb`: how much room it may take; past that the oldest messages go.
    pub fn apri(file: &Path, chiavi: &Chiavi, massimo_mb: usize) -> Esito<Self> {
        let chiave = chiavi.archivio;
        // The key is checked too: with another one nothing here could be read.
        let segno = crypto::sha256_hex(&[b"mail".as_slice(), &chiave].concat());
        let prova = || -> Esito<Option<Connection>> {
            let c = if file == Path::new(":memory:") { Connection::open_in_memory()? } else {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
                    std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(file).and_then(|f| f.set_permissions(std::fs::Permissions::from_mode(0o600)))
                        .map_err(|e| Errore::Interno(format!("{}: {e}", file.display())))?;
                }
                Connection::open(file)?
            };
            // Before the tables, or it has no effect: room given back when messages go.
            // Temporary files in memory: in the container only the data folder can be written, and SQLite would look elsewhere.
            c.execute_batch("PRAGMA temp_store = MEMORY; PRAGMA auto_vacuum = INCREMENTAL; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000; PRAGMA secure_delete = ON; PRAGMA cache_size = -4000;")?;
            match c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? {
                0 => { c.execute_batch(&format!("BEGIN; {TABELLE} CREATE TABLE key_check (mark TEXT NOT NULL); INSERT INTO key_check VALUES ('{segno}'); PRAGMA user_version = {VERSIONE}; COMMIT;"))?; Ok(Some(c)) }
                VERSIONE => Ok(c.query_row("SELECT mark FROM key_check", [], |r| r.get::<_, String>(0)).is_ok_and(|s| s == segno).then_some(c)),
                _ => Ok(None),
            }
        };
        let db = match prova() {
            Ok(Some(c)) => c,
            altro => {
                if let Err(e) = altro { tracing::warn!(errore = %e, "archivio delle mail non leggibile, lo rifaccio") }
                Self::cancella(file);
                prova()?.ok_or_else(|| Errore::Interno("archivio delle mail non creato".into()))?
            }
        };
        Ok(Deposito { db: Mutex::new(db), chiave, massimo: massimo_mb as i64 * 1024 * 1024, indicizzato: AtomicBool::new(false), scrive: Default::default() })
    }
    /// Turned off, or not readable: nothing stays on disk.
    pub fn cancella(file: &Path) { for coda in ["", "-wal", "-shm"] { let mut f = file.as_os_str().to_owned(); f.push(coda); let _ = std::fs::remove_file(f); } }
    fn db(&self) -> MutexGuard<'_, Connection> { occupa(&self.db) }
    /// The connection, once the index of the rows is there.
    fn con_indice(&self) -> Esito<MutexGuard<'_, Connection>> {
        let db = self.db();
        if !self.indicizzato.load(Ordering::Relaxed) { db.execute_batch(INDICE)?; self.indicizzato.store(true, Ordering::Relaxed) }
        Ok(db)
    }
    /// The last known numbers of the categories: after a restart they are there at once, while everything is read again.
    pub fn tieni_numeri(&self, u: &str, n: &HashMap<String, (usize, usize)>) -> Esito<()> {
        let b = self.chiudi("numeri", &(u.into(), String::new(), String::new(), 0), &serde_json::to_vec(n).map_err(|e| Errore::Interno(e.to_string()))?)?;
        let db = self.db();
        db.execute_batch(NUMERI)?;
        db.execute("INSERT OR REPLACE INTO topic_counts VALUES (?, ?)", params![u, b])?;
        Ok(())
    }
    pub fn numeri(&self, u: &str) -> Option<HashMap<String, (usize, usize)>> {
        let b: Vec<u8> = { let db = self.db(); db.execute_batch(NUMERI).ok()?; db.query_row("SELECT data FROM topic_counts WHERE user = ?", [u], |r| r.get(0)).ok()? };
        serde_json::from_slice(&self.riapri("numeri", &(u.into(), String::new(), String::new(), 0), &b)?).ok()
    }
    fn chiudi(&self, cosa: &str, k: &Quale, b: &[u8]) -> Esito<Vec<u8>> {
        let mut z = DeflateEncoder::new(vec![], Compression::fast());
        let z = z.write_all(b).and_then(|()| z.finish()).map_err(|e| Errore::Interno(e.to_string()))?;
        Ok(crypto::cifra(&self.chiave, &z, &contesto(cosa, k)))
    }
    fn riapri(&self, cosa: &str, k: &Quale, b: &[u8]) -> Option<Vec<u8>> {
        let z = crypto::decifra(&self.chiave, b, &contesto(cosa, k)).ok()?;
        let mut o = vec![];
        DeflateDecoder::new(&z[..]).take(MAX_APERTO).read_to_end(&mut o).ok()?;
        Some(o)
    }
    /// A word of a mailbox: the same word in another one gives something else.
    fn impronta(&self, casella: &str, parola: &str) -> Vec<u8> {
        let mut m = Hmac::<sha2::Sha256>::new_from_slice(&self.chiave).expect("una chiave di 32 byte va bene");
        for x in [casella.as_bytes(), &[0], parola.as_bytes()] { m.update(x) }
        m.finalize().into_bytes()[..8].to_vec()
    }
    fn riga_da(&self, k: &Quale, b: &[u8], letto: bool, stella: bool) -> Option<Riepilogo> {
        let (mut r, a, f): (Riepilogo, Option<Indirizzo>, bool) = serde_json::from_slice(&self.riapri("riga", k, b)?).ok()?;
        (r.rispondi_a, r.falso, r.seen, r.flagged) = (a, f, letto, stella);
        Some(r)
    }

    pub fn metti_righe(&self, l: &[Riepilogo]) -> Esito<()> { aspetta(|| {
        let mut pronte = vec![];
        for r in l {
            let k: Quale = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid);
            // What isn't sent to the page (reply address, failed check) is kept next to the row.
            pronte.push((self.chiudi("riga", &k, serde_json::to_string(&(r, &r.rispondi_a, r.falso)).map_err(|e| Errore::Interno(e.to_string()))?.as_bytes())?, k, r));
        }
        let mut db = self.db();
        let t = db.transaction()?;
        for (b, k, r) in pronte {
            t.execute("INSERT INTO messages (account, folder, validity, uid, arrived, seen, flagged, summary) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
                ON CONFLICT DO UPDATE SET arrived = ?5, seen = ?6, flagged = ?7, summary = ?8", params![k.0, k.1, k.2, k.3, r.arrivo, r.seen, r.flagged, b])?;
        }
        Ok(t.commit()?)
    }) }
    /// The rows there are, among these. Read and starred are as last known.
    pub fn righe(&self, casella: &str, cartella: &str, validita: &str, uids: &[u32]) -> Esito<HashMap<u32, Riepilogo>> { aspetta(|| {
        let mut l = vec![];
        for pezzo in uids.chunks(INSIEME) {
            let db = self.db();
            let mut q = db.prepare_cached("SELECT summary, seen, flagged FROM messages WHERE account = ? AND folder = ? AND validity = ? AND uid = ? AND summary IS NOT NULL")?;
            for &u in pezzo { if let Some(x) = q.query_row(params![casella, cartella, validita, u], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get(1)?, r.get(2)?))).optional()? { l.push((u, x)) } }
        }
        Ok(l.into_iter().filter_map(|(u, (b, s, f))| Some((u, self.riga_da(&(casella.into(), cartella.into(), validita.into(), u), &b, s, f)?))).collect())
    }) }
    /// Everything there is a row for in these mailboxes: number, arrival, UID and whether it was read.
    pub fn indice(&self, caselle: &[String]) -> Esito<Vec<(i64, i64, u32, bool)>> { aspetta(|| {
        let db = self.con_indice()?;
        let mut q = db.prepare_cached(Q_INDICE)?;
        let mut o = vec![];
        for c in caselle { for x in q.query_map([c], |r| Ok((r.get::<_, bool>(4)?, (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))))? { let (riga, x) = x?; if riga { o.push(x) } } }
        Ok(o)
    }) }
    pub fn righe_n(&self, l: &[i64]) -> Esito<Vec<(i64, Riepilogo)>> { aspetta(|| {
        let mut o = vec![];
        for pezzo in l.chunks(INSIEME) {
            let db = self.db();
            let mut q = db.prepare_cached("SELECT account, folder, validity, uid, summary, seen, flagged FROM messages WHERE n = ? AND summary IS NOT NULL")?;
            for &n in pezzo { if let Some(x) = q.query_row([n], |r| Ok(((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?), r.get::<_, Vec<u8>>(4)?, r.get(5)?, r.get(6)?))).optional()? { o.push((n, x)) } }
        }
        Ok(o.into_iter().filter_map(|(n, (k, b, s, f))| Some((n, self.riga_da(&k, &b, s, f)?))).collect())
    }) }
    /// Previews that came out empty or full of written-out fillers, made again from the whole message. Tells how many.
    /// Once per file, and slowly: it reads everything there is, and whoever opens the mail comes first.
    pub fn rifai_anteprime(&self) -> Esito<usize> {
        if self.db().query_row("PRAGMA application_id", [], |r| r.get::<_, i64>(0))? >= ANTEPRIME { return Ok(0) }
        let tutti: Vec<i64> = self.db().prepare("SELECT n FROM messages WHERE summary IS NOT NULL")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        let mut quante = 0;
        for pezzo in tutti.chunks(100) {
            let mut nuove = vec![];
            for (_, mut r) in self.righe_n(pezzo)?.into_iter().filter(|(_, r)| r.snippet.is_empty() || r.snippet.contains('&')) {
                let mut t = msg::una_riga(&r.snippet);
                // Too little left: the rest of the message says more.
                if t.chars().count() < 40 && let Some((b, _)) = self.corpo(&(r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid)) { t = msg::anteprima_intera(&msg::leggi(&b)) }
                if t != r.snippet { r.snippet = t; nuove.push(r) }
            }
            quante += nuove.len();
            if !nuove.is_empty() { self.metti_righe(&nuove)? }
            std::thread::sleep(PAUSA);
        }
        self.db().execute_batch(&format!("PRAGMA application_id = {ANTEPRIME}"))?;
        Ok(quante)
    }
    /// The message ready for the disk, its words, and the number of its row.
    fn prepara_corpo(&self, k: &Quale, arrivo: Option<i64>, crudo: &[u8]) -> Esito<(i64, Vec<u8>, Vec<Vec<u8>>)> {
        let b = self.chiudi("corpo", k, crudo)?;
        let mut viste = HashSet::new();
        for p in parole(&testo_di(&msg::leggi(crudo))) { if viste.len() >= MAX_PAROLE { break } viste.insert(self.impronta(&k.0, &p)); }
        let mut viste: Vec<Vec<u8>> = viste.into_iter().collect();
        viste.sort_unstable();
        let n = self.db().query_row("INSERT INTO messages (account, folder, validity, uid, arrived) VALUES (?1,?2,?3,?4,?5)
            ON CONFLICT DO UPDATE SET arrived = CASE WHEN ?5 > 0 THEN ?5 ELSE arrived END RETURNING n", params![k.0, k.1, k.2, k.3, arrivo.unwrap_or(0)], |r| r.get(0))?;
        Ok((n, b, viste))
    }
    /// Nothing happens if the message was deleted in the meantime.
    fn metti_parole(&self, n: i64, l: &[Vec<u8>]) -> Esito<()> {
        let mut db = self.db();
        let t = db.transaction()?;
        { let mut q = t.prepare_cached("INSERT OR IGNORE INTO words SELECT ?1, n FROM messages WHERE n = ?2")?; for w in l { q.execute(params![w, n])?; } }
        Ok(t.commit()?)
    }
    /// Last: until it is there the message counts as missing, and is done again.
    fn chiudi_corpo(&self, n: i64, b: &[u8]) -> Esito<()> { self.db().execute("UPDATE messages SET body = ?2 WHERE n = ?1", params![n, b])?; Ok(()) }
    #[cfg(test)]
    pub fn metti_corpo(&self, k: &Quale, arrivo: Option<i64>, crudo: &[u8]) -> Esito<()> {
        let (n, b, l) = self.prepara_corpo(k, arrivo, crudo)?;
        for p in l.chunks(PAROLE) { self.metti_parole(n, p)? }
        self.chiudi_corpo(n, &b)
    }
    /// A whole message to the disk, slowly. Each word goes to a different place of the file: hundreds of small writes,
    /// that all at once keep a slow disk busy and everyone else waiting. After each piece it rests longer than it worked.
    pub async fn metti_piano(self: std::sync::Arc<Self>, k: Quale, arrivo: Option<i64>, crudo: Vec<u8>) -> Esito<()> {
        let _uno = self.scrive.lock().await;
        let d = self.clone();
        let (n, b, l) = fuori(move || d.prepara_corpo(&k, arrivo, &crudo)).await?;
        for p in l.chunks(PAROLE) {
            let (d, p, prima) = (self.clone(), p.to_vec(), std::time::Instant::now());
            fuori(move || d.metti_parole(n, &p)).await?;
            tokio::time::sleep((prima.elapsed() * RIPOSO).min(std::time::Duration::from_secs(3))).await;
        }
        let d = self.clone();
        fuori(move || d.chiudi_corpo(n, &b)).await
    }
    /// The whole message, exactly as the server gave it, and when it arrived.
    pub fn corpo(&self, k: &Quale) -> Option<(Vec<u8>, Option<i64>)> { aspetta(|| {
        let r = self.db().query_row("SELECT body, arrived FROM messages WHERE account = ? AND folder = ? AND validity = ? AND uid = ? AND body IS NOT NULL", params![k.0, k.1, k.2, k.3], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, i64>(1)?))).optional();
        match r {
            Ok(x) => x.and_then(|(b, a)| Some((self.riapri("corpo", k, &b)?, (a > 0).then_some(a)))),
            Err(e) => { tracing::warn!(errore = %e, "archivio delle mail non letto"); None }
        }
    }) }
    /// UIDs of a folder and whether the whole message is there. Those of another UIDVALIDITY are worth nothing any more: they go.
    pub fn presenti(&self, casella: &str, cartella: &str, validita: &str) -> Esito<HashMap<u32, bool>> { aspetta(|| {
        let db = self.con_indice()?;
        db.execute("DELETE FROM messages WHERE account = ? AND folder = ? AND validity <> ?", [casella, cartella, validita])?;
        let mut q = db.prepare_cached(Q_PRESENTI)?;
        Ok(q.query_map([casella, cartella, validita], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
    }) }
    pub fn segna(&self, casella: &str, cartella: &str, l: &[(u32, bool, bool)]) -> Esito<()> { aspetta(|| {
        let mut db = self.db();
        let t = db.transaction()?;
        { let mut q = t.prepare_cached("UPDATE messages SET seen = ?4, flagged = ?5 WHERE account = ?1 AND folder = ?2 AND uid = ?3 AND (seen <> ?4 OR flagged <> ?5)")?; for (u, s, f) in l { q.execute(params![casella, cartella, u, s, f])?; } }
        Ok(t.commit()?)
    }) }
    /// One of the two changed here, without knowing the other.
    pub fn cambia(&self, casella: &str, cartella: &str, uids: &[u32], stella: bool, valore: bool) -> Esito<()> { aspetta(|| {
        let mut db = self.db();
        let t = db.transaction()?;
        { let mut q = t.prepare_cached(if stella { "UPDATE messages SET flagged = ?4 WHERE account = ?1 AND folder = ?2 AND uid = ?3" } else { "UPDATE messages SET seen = ?4 WHERE account = ?1 AND folder = ?2 AND uid = ?3" })?; for u in uids { q.execute(params![casella, cartella, u, valore])?; } }
        Ok(t.commit()?)
    }) }
    pub fn togli(&self, casella: &str, cartella: &str, uids: &[u32]) -> Esito<()> { aspetta(|| {
        let mut db = self.db();
        let t = db.transaction()?;
        { let mut q = t.prepare_cached("DELETE FROM messages WHERE account = ? AND folder = ? AND uid = ?")?; for u in uids { q.execute(params![casella, cartella, u])?; } }
        Ok(t.commit()?)
    }) }
    /// Folders that no longer exist, and mailboxes deleted or never seen.
    pub fn solo_cartelle(&self, casella: &str, cartelle: &HashSet<String>) -> Esito<()> { aspetta(|| {
        let db = self.db();
        let c: Vec<String> = db.prepare("SELECT DISTINCT folder FROM messages WHERE account = ?")?.query_map([casella], |r| r.get(0))?.collect::<Result<_, _>>()?;
        for c in c.iter().filter(|c| !cartelle.contains(*c)) { db.execute("DELETE FROM messages WHERE account = ? AND folder = ?", [casella, c])?; }
        Ok(())
    }) }
    pub fn solo_caselle(&self, caselle: &HashSet<String>) -> Esito<()> { aspetta(|| {
        let db = self.db();
        let c: Vec<String> = db.prepare("SELECT DISTINCT account FROM messages")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
        for c in c.iter().filter(|c| !caselle.contains(*c)) { db.execute("DELETE FROM messages WHERE account = ?", [c])?; }
        Ok(())
    }) }
    /// Too large: the oldest go. The answer is the date before which it's no use downloading: it would go right away.
    pub fn sfoltisci(&self) -> Esito<Option<i64>> { aspetta(|| {
        let db = self.db();
        let n = |s: &str| db.query_row(s, [], |r| r.get::<_, i64>(0));
        let peso = || -> rusqlite::Result<i64> { Ok((n("PRAGMA page_count")? - n("PRAGMA freelist_count")?) * n("PRAGMA page_size")?) };
        let pieno = peso()? > self.massimo / 100 * 90;
        while peso()? > self.massimo && db.execute("DELETE FROM messages WHERE n IN (SELECT n FROM messages ORDER BY arrived LIMIT 10)", [])? > 0 {}
        // It gives back one page per step: it must be read to the end.
        { let mut q = db.prepare("PRAGMA incremental_vacuum(2000)")?; let mut r = q.query([])?; while r.next()?.is_some() {} }
        Ok(if pieno { db.query_row("SELECT MIN(arrived) FROM messages", [], |r| r.get(0))? } else { None })
    }) }
    /// Messages of these folders with all these words: whole ones in the text, even pieces in sender, subject and preview. Newest first.
    pub fn cerca(&self, sorgenti: &[Sorgente], testo: &str, non_letti: bool, limite: usize) -> Esito<Vec<Riepilogo>> {
        let (cercate, intero) = (parole(testo).collect::<Vec<_>>(), testo.trim().to_lowercase());
        if intero.is_empty() { return Ok(vec![]) }
        let mut o: Vec<Riepilogo> = vec![];
        for s in sorgenti {
            let nelle_parole: HashSet<i64> = {
                let db = self.db();
                let mut q = db.prepare_cached("SELECT n FROM words WHERE word = ?")?;
                let mut insieme: Option<HashSet<i64>> = None;
                for p in &cercate {
                    let qui: HashSet<i64> = q.query_map([self.impronta(&s.casella, p)], |r| r.get(0))?.collect::<Result<_, _>>()?;
                    insieme = Some(match insieme { Some(i) => i.intersection(&qui).copied().collect(), None => qui });
                }
                insieme.unwrap_or_default()
            };
            // A few at a time: opening them all together would take a lot of memory, and others are waiting for the store.
            let (mut prima, mut trovate) = ((i64::MAX, i64::MAX), 0);
            loop {
                let pezzo: Vec<(i64, i64, String, u32, Vec<u8>, bool, bool)> = {
                    let db = self.db();
                    let mut q = db.prepare_cached("SELECT n, arrived, validity, uid, summary, seen, flagged FROM messages WHERE account = ?1 AND folder = ?2 AND summary IS NOT NULL AND (arrived, n) < (?3, ?4) AND (NOT ?5 OR seen = 0) AND (NOT ?6 OR flagged = 1) ORDER BY arrived DESC, n DESC LIMIT 500")?;
                    q.query_map(params![s.casella, s.cartella, prima.0, prima.1, non_letti, s.stella], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?.collect::<Result<_, _>>()?
                };
                let Some(ultimo) = pezzo.last() else { break };
                prima = (ultimo.1, ultimo.0);
                for (n, _, v, uid, b, letto, stella) in pezzo {
                    let Some(r) = self.riga_da(&(s.casella.clone(), s.cartella.clone(), v, uid), &b, letto, stella) else { continue };
                    let nella_riga = || {
                        let t = format!("{}\n{}\n{}", r.subject, r.snippet, r.from.iter().chain(&r.to).flat_map(|a| [a.name.as_str(), a.address.as_str()]).collect::<Vec<_>>().join("\n")).to_lowercase();
                        t.contains(&intero)
                    };
                    if nelle_parole.contains(&n) || nella_riga() { o.push(r); trovate += 1 }
                }
                if trovate >= limite { break }
            }
        }
        o.sort_by_key(|r| std::cmp::Reverse(r.arrivo));
        o.truncate(limite);
        Ok(o)
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    /// Elsewhere with POSTA_PROVA_DATI: to try it as on the real server, where only the data folder can be written.
    fn cartella() -> std::path::PathBuf { std::env::var_os("POSTA_PROVA_DATI").map_or_else(std::env::temp_dir, Into::into).join(format!("posta-deposito-{}", crypto::nuovo_id())) }
    fn chiavi(c: &str) -> Chiavi { Chiavi::nuove(&c.repeat(40)) }
    fn k(c: &str, uid: u32) -> Quale { (c.into(), "INBOX".into(), "1".into(), uid) }
    fn mail(oggetto: &str, corpo: &str) -> Vec<u8> { format!("From: Ida Neri <ida@example.com>\r\nTo: io@example.org\r\nSubject: {oggetto}\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{corpo}\r\n").into_bytes() }
    fn riempi(d: &Deposito, c: &str, uid: u32, oggetto: &str, corpo: &str) {
        let b = mail(oggetto, corpo);
        let mut r = msg::riepilogo(&b, Some(uid as i64 * 1000), b.len() as u64, None);
        (r.account_id, r.folder, r.uid, r.uid_validity) = (c.into(), "INBOX".into(), uid, "1".into());
        d.metti_righe(&[r]).unwrap();
        d.metti_corpo(&k(c, uid), Some(uid as i64 * 1000), &b).unwrap();
    }
    /// One thread only, as on a small server: whoever waits for the store must not stop the others.
    #[tokio::test(flavor = "multi_thread", worker_threads = 1)]
    async fn chi_aspetta_l_archivio_non_ferma_gli_altri() {
        let d = std::sync::Arc::new(Deposito::apri(Path::new(":memory:"), &chiavi("k"), 10).unwrap());
        let (e, (tx, rx)) = (d.clone(), std::sync::mpsc::channel());
        let occupa = std::thread::spawn(move || { let _g = e.db(); tx.send(()).unwrap(); std::thread::sleep(std::time::Duration::from_millis(1500)) });
        rx.recv().unwrap();
        let e = d.clone();
        let lento = tokio::spawn(async move { e.righe("a", "INBOX", "1", &[1]).unwrap().len() });
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let prima = std::time::Instant::now();
        tokio::spawn(async {}).await.unwrap();
        assert!(prima.elapsed() < std::time::Duration::from_millis(700), "{:?}", prima.elapsed());
        assert_eq!(lento.await.unwrap(), 0);
        occupa.join().unwrap();
    }
    #[tokio::test]
    async fn un_messaggio_messo_piano_e_intero_e_si_cerca() {
        let d = std::sync::Arc::new(Deposito::apri(Path::new(":memory:"), &chiavi("k"), 10).unwrap());
        riempi(&d, "a", 1, "Uno", "corto");
        let lungo: String = (0..200).map(|i| format!("parola{i} ")).collect();
        d.clone().metti_piano(k("a", 1), Some(1000), mail("Uno", &lungo)).await.unwrap();
        assert_eq!(d.corpo(&k("a", 1)).unwrap().0, mail("Uno", &lungo));
        let l = [Sorgente { casella: "a".into(), cartella: "INBOX".into(), stella: false }];
        for p in ["parola0", "parola199"] { assert_eq!(d.cerca(&l, p, false, 10).unwrap().len(), 1, "{p}") }
        // Deleted while its words were being written: nothing stays behind, and it isn't an error.
        let (n, b, w) = d.prepara_corpo(&k("a", 2), None, &mail("Due", "altro")).unwrap();
        assert_eq!(d.presenti("a", "INBOX", "1").unwrap().get(&2), Some(&false));
        d.togli("a", "INBOX", &[2]).unwrap();
        d.metti_parole(n, &w).unwrap();
        d.chiudi_corpo(n, &b).unwrap();
        assert_eq!(d.db().query_row("SELECT count(*) FROM words WHERE n = ?", [n], |r| r.get::<_, i64>(0)).unwrap(), 0);
    }
    #[test]
    fn i_numeri_delle_categorie_restano() {
        let d = Deposito::apri(Path::new(":memory:"), &chiavi("k"), 10).unwrap();
        assert!(d.numeri("io").is_none());
        for n in [3, 5] { d.tieni_numeri("io", &[("bills".to_string(), (n, 1))].into()).unwrap() }
        assert_eq!(d.numeri("io").unwrap()["bills"], (5, 1));
        assert!(d.numeri("altro").is_none());
    }
    #[test]
    fn l_indice_non_legge_le_righe() {
        let f = cartella();
        let d = Deposito::apri(&f, &chiavi("k"), 10).unwrap();
        // A file made before the index existed gets it by itself.
        d.db().execute_batch("DROP INDEX IF EXISTS messages_state").unwrap();
        riempi(&d, "a", 1, "Uno", "testo");
        d.metti_corpo(&k("a", 2), None, &mail("Due", "solo il corpo")).unwrap();
        assert_eq!(d.indice(&["a".into(), "b".into()]).unwrap().iter().map(|x| (x.1, x.2, x.3)).collect::<Vec<_>>(), [(1000, 1, false)]);
        assert_eq!(d.presenti("a", "INBOX", "1").unwrap(), [(1, true), (2, false)].into());
        let db = d.db();
        for (q, n) in [(Q_INDICE, 1), (Q_PRESENTI, 3)] {
            let come: String = db.prepare(&format!("EXPLAIN QUERY PLAN {q}")).unwrap().query_row(rusqlite::params_from_iter(vec!["x"; n]), |r| r.get(3)).unwrap();
            assert!(come.contains("USING COVERING INDEX messages_state"), "{come}");
        }
        drop(db);
        Deposito::cancella(&f);
    }
    fn trova(d: &Deposito, c: &str, q: &str) -> Vec<u32> { d.cerca(&[Sorgente::nuova(c, "INBOX")], q, false, 50).unwrap().iter().map(|r| r.uid).collect() }

    #[test]
    fn si_rilegge_uguale_e_su_disco_non_si_legge_niente() {
        let dir = cartella();
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("mail.db");
        let d = Deposito::apri(&f, &chiavi("k"), 100).unwrap();
        riempi(&d, "a", 1, "Preventivo riservatissimo", "La cifra segretissima è 1200");
        drop(d);
        let tutto: Vec<u8> = std::fs::read_dir(&dir).unwrap().flat_map(|x| std::fs::read(x.unwrap().path()).unwrap()).collect();
        for s in ["riservatissimo", "segretissima", "ida@example.com", "Ida Neri"] { assert!(!tutto.windows(s.len()).any(|w| w == s.as_bytes()), "{s}") }
        let d = Deposito::apri(&f, &chiavi("k"), 100).unwrap();
        assert_eq!(d.corpo(&k("a", 1)), Some((mail("Preventivo riservatissimo", "La cifra segretissima è 1200"), Some(1000))));
        assert_eq!(d.righe("a", "INBOX", "1", &[1, 2]).unwrap()[&1].subject, "Preventivo riservatissimo");
        assert_eq!(trova(&d, "a", "segretissima"), [1]);
        drop(d);
        // With another key, or damaged, it starts again from nothing instead of stopping the server.
        let d = Deposito::apri(&f, &chiavi("z"), 100).unwrap();
        assert!(d.corpo(&k("a", 1)).is_none() && trova(&d, "a", "segretissima").is_empty());
        drop(d);
        std::fs::write(&f, b"non e un database, ma proprio per niente, neanche per sbaglio").unwrap();
        for c in ["-wal", "-shm"] { let _ = std::fs::remove_file(dir.join(format!("mail.db{c}"))); }
        riempi(&Deposito::apri(&f, &chiavi("k"), 100).unwrap(), "a", 3, "Di nuovo", "tutto a posto");
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn abbassando_il_limite_lo_spazio_torna() {
        let dir = cartella();
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("mail.db");
        let d = Deposito::apri(&f, &chiavi("k"), 100).unwrap();
        for u in 1..=300 { let b: String = (0..150).map(|_| crypto::nuovo_id()).collect(); d.metti_corpo(&k("a", u), Some(u as i64), format!("Subject: x\r\n\r\n{b}").as_bytes()).unwrap() }
        drop(d);
        let prima = std::fs::metadata(&f).unwrap().len();
        let d = Deposito::apri(&f, &chiavi("k"), 1).unwrap();
        d.sfoltisci().unwrap();
        drop(d);
        let dopo = std::fs::metadata(&f).unwrap().len();
        assert!(prima > 2 * 1024 * 1024 && dopo <= 1024 * 1024 + 65536, "{prima} {dopo}");
        Deposito::cancella(&f);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
    /// On the server nothing can be written outside the data folder: SQLite must not look for a place for its temporary files.
    #[test]
    fn grandi_senza_file_temporanei() {
        let dir = cartella();
        std::fs::create_dir_all(&dir).unwrap();
        let d = Deposito::apri(&dir.join("mail.db"), &chiavi("k"), 100).unwrap();
        for giro in 0..2 {
            for u in 1..=60 { let b: String = (0..8000).map(|_| crypto::nuovo_id() + " ").collect(); d.metti_corpo(&k("a", u), Some(u as i64 + giro), format!("Subject: x\r\n\r\n{b}").as_bytes()).unwrap() }
        }
        d.togli("a", "INBOX", &(1..=20).collect::<Vec<_>>()).unwrap();
        d.solo_cartelle("a", &HashSet::new()).unwrap();
        d.sfoltisci().unwrap();
        assert_eq!(d.db().query_row("PRAGMA temp_store", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
        drop(d);
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn ricerca() {
        let d = Deposito::apri(Path::new(":memory:"), &chiavi("k"), 100).unwrap();
        riempi(&d, "a", 1, "Fattura di marzo", "In allegato la ricevuta del dentista");
        riempi(&d, "a", 2, "Cena", "Prenotato il ristorante per marzo");
        riempi(&d, "b", 3, "Fattura", "di un'altra casella");
        assert_eq!(trova(&d, "a", "marzo"), [2, 1]);
        assert_eq!(trova(&d, "a", "DENTISTA ricevuta"), [1]);
        assert_eq!(trova(&d, "a", "fatt"), [1], "un pezzo di parola nell'oggetto");
        assert_eq!(trova(&d, "a", "ida@example"), [2, 1]);
        assert_eq!(trova(&d, "a", "dentista ristorante"), [0u32; 0]);
        assert_eq!(trova(&d, "a", "  "), [0u32; 0]);
        d.segna("a", "INBOX", &[(2, true, true)]).unwrap();
        let r = d.cerca(&[Sorgente::nuova("a", "INBOX")], "marzo", true, 50).unwrap();
        assert_eq!(r.iter().map(|r| r.uid).collect::<Vec<_>>(), [1]);
        d.togli("a", "INBOX", &[1]).unwrap();
        assert!(trova(&d, "a", "dentista").is_empty() && d.corpo(&k("a", 1)).is_none());
        let resti: i64 = d.db().query_row("SELECT COUNT(*) FROM words WHERE n NOT IN (SELECT n FROM messages)", [], |r| r.get(0)).unwrap();
        assert_eq!(resti, 0);
    }
    #[test]
    fn pulizie() {
        let d = Deposito::apri(Path::new(":memory:"), &chiavi("k"), 1).unwrap();
        for (c, u) in [("a", 1), ("a", 2), ("b", 3)] { riempi(&d, c, u, "x", "y") }
        assert_eq!(d.sfoltisci().unwrap(), None);
        d.solo_caselle(&["a".to_string()].into()).unwrap();
        assert!(d.corpo(&k("b", 3)).is_none() && d.corpo(&k("a", 1)).is_some());
        assert_eq!(d.presenti("a", "INBOX", "1").unwrap(), [(1, true), (2, true)].into());
        // The folder was made again: its old messages are others.
        assert!(d.presenti("a", "INBOX", "2").unwrap().is_empty() && d.corpo(&k("a", 1)).is_none());
        // Past the limit the oldest go, and the answer says from when it's worth keeping.
        for u in 1..=400 { let b: String = (0..150).map(|_| crypto::nuovo_id()).collect(); d.metti_corpo(&k("a", u), Some(u as i64), format!("Subject: x\r\n\r\n{b}").as_bytes()).unwrap() }
        let da = d.sfoltisci().unwrap().unwrap();
        assert!(da > 1 && d.corpo(&k("a", 1)).is_none() && d.corpo(&k("a", 400)).is_some(), "{da}");
        d.solo_cartelle("a", &["Altra".to_string()].into()).unwrap();
        assert!(d.presenti("a", "INBOX", "1").unwrap().is_empty());
    }
}
