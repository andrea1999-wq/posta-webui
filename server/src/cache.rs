//! Messages opened or just arrived, the pictures inside the opened ones and the rows of the lists already seen, kept on disk (`cache.db`, next to the main store) so
//! that they open at once even after a restart. Small on purpose: a fixed amount of room, one write per message and no index of
//! words; when it's full, what hasn't been opened for longest goes. Encrypted. It's only a copy: it stays out of the backups, and
//! if it can't be read it's thrown away and filled again.
use crate::{crypto::{self, Chiavi}, error::{Errore, Esito}, habits::Quale, images::Immagine, types::Riepilogo};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use hmac::{Hmac, KeyInit, Mac};
use rusqlite::{Connection, OptionalExtension, params};
use std::{collections::HashMap, io::{Read, Write}, path::Path, sync::{Mutex, MutexGuard}};

/// 2: the rows kept before had addresses and tags in their previews.
const VERSIONE: i64 = 2;
const GIORNO: i64 = 86_400_000;
/// A picture is asked for again after a month.
const VALE_IMMAGINE: i64 = 30 * GIORNO;
/// Results of a search are shown again for this long, while it is done anew.
const VALE_RICERCA: i64 = 14 * GIORNO;
/// Where they are, instead of a folder: no folder is called this.
const RICERCHE: &str = "\0searches";
/// Larger pictures stay in memory only.
const PESO_IMMAGINE: usize = 1024 * 1024;
/// A message can't unpack to more than this, whatever is written in the file.
const MAX_APERTO: u64 = 16 * 1024 * 1024;
type Impronta = [u8; 16];

pub struct Cache { db: Mutex<Connection>, chiave: [u8; 32], massimo: i64, /** What there is: last used and size. */ note: Mutex<HashMap<Impronta, (i64, i64)>> }
fn contesto(i: &Impronta) -> String { format!("cache:{}", crypto::b64u(i)) }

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

impl Cache {
    /// Turned off: nothing stays on disk.
    pub fn cancella(file: &Path) { for coda in ["", "-wal", "-shm"] { let mut f = file.as_os_str().to_owned(); f.push(coda); let _ = std::fs::remove_file(f); } }
    pub fn apri(file: &Path, chiavi: &Chiavi, massimo_mb: usize) -> Esito<Self> {
        let chiave = chiavi.archivio;
        let segno = crypto::sha256_hex(&[b"cache".as_slice(), &chiave].concat());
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
            c.execute_batch("PRAGMA temp_store = MEMORY; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA busy_timeout = 5000; PRAGMA cache_size = -1000; PRAGMA journal_size_limit = 4194304;")?;
            match c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? {
                0 => {
                    c.execute_batch(&format!("BEGIN; CREATE TABLE items (who BLOB PRIMARY KEY, account TEXT NOT NULL, folder TEXT NOT NULL, uid INTEGER NOT NULL, used INTEGER NOT NULL, size INTEGER NOT NULL, time INTEGER NOT NULL, data BLOB NOT NULL);
                        CREATE INDEX items_place ON items(account, folder, uid); CREATE INDEX items_note ON items(who, used, size);
                        CREATE TABLE key_check (mark TEXT NOT NULL); INSERT INTO key_check VALUES ('{segno}'); PRAGMA user_version = {VERSIONE}; COMMIT;"))?;
                    Ok(Some(c))
                }
                VERSIONE => Ok(c.query_row("SELECT mark FROM key_check", [], |r| r.get::<_, String>(0)).is_ok_and(|s| s == segno).then_some(c)),
                _ => Ok(None),
            }
        };
        let db = match prova() {
            Ok(Some(c)) => c,
            altro => {
                if let Err(e) = altro { tracing::warn!(errore = %e, "cache delle mail non leggibile, la rifaccio") }
                Self::cancella(file);
                prova()?.ok_or_else(|| Errore::Interno("cache delle mail non creata".into()))?
            }
        };
        // Added later: how much belongs to whom, without going through the messages.
        db.execute_batch("CREATE INDEX IF NOT EXISTS items_weight ON items(account, used, size, who);")?;
        let note = db.prepare("SELECT who, used, size FROM items INDEXED BY items_note")?.query_map([], |r| Ok((r.get::<_, Impronta>(0)?, (r.get(1)?, r.get(2)?))))?.collect::<Result<HashMap<_, _>, _>>()?;
        Ok(Cache { db: Mutex::new(db), chiave, massimo: massimo_mb as i64 * 1024 * 1024, note: Mutex::new(note) })
    }
    fn impronta(&self, pezzi: &[&str]) -> Impronta {
        let mut m = Hmac::<sha2::Sha256>::new_from_slice(&self.chiave).expect("una chiave di 32 byte va bene");
        for x in pezzi { m.update(x.as_bytes()); m.update(&[0]) }
        let mut o = [0; 16];
        o.copy_from_slice(&m.finalize().into_bytes()[..16]);
        o
    }
    fn di_mail(&self, k: &Quale) -> Impronta { self.impronta(&["mail", &k.0, &k.1, &k.2, &k.3.to_string()]) }
    /// Without touching the disk.
    pub fn ha(&self, k: &Quale) -> bool { occupa(&self.note).contains_key(&self.di_mail(k)) }
    /// What is there and its time. Being used is written down at most once a day: reading must not cost a write.
    fn leggi(&self, i: Impronta, ora: i64) -> Option<(Vec<u8>, i64)> {
        let usato = occupa(&self.note).get(&i)?.0;
        aspetta(|| {
            let db = occupa(&self.db);
            let (b, t) = db.query_row("SELECT data, time FROM items WHERE who = ?", [i], |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, i64>(1)?))).optional()
                .unwrap_or_else(|e| { tracing::warn!(errore = %e, "cache delle mail non letta"); None })?;
            if ora - usato > GIORNO && db.execute("UPDATE items SET used = ?2 WHERE who = ?1", params![i, ora]).is_ok() && let Some(n) = occupa(&self.note).get_mut(&i) { n.0 = ora }
            drop(db);
            Some((crypto::decifra(&self.chiave, &b, &contesto(&i)).ok()?, t))
        })
    }
    fn scrivi(&self, i: Impronta, dove: (&str, &str, u32), tempo: i64, chiaro: &[u8], ora: i64) -> Esito<()> { self.scrivi_tutti(&[(i, dove, tempo, chiaro)], ora) }
    /// One write for all of them.
    fn scrivi_tutti(&self, cose: &[(Impronta, (&str, &str, u32), i64, &[u8])], ora: i64) -> Esito<()> { aspetta(|| {
        let pronte: Vec<_> = cose.iter().map(|(i, dove, tempo, chiaro)| (*i, *dove, *tempo, crypto::cifra(&self.chiave, chiaro, &contesto(i)))).collect();
        let mut db = occupa(&self.db);
        let t = db.transaction()?;
        for (i, dove, tempo, b) in &pronte { t.execute("INSERT OR REPLACE INTO items VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)", params![i, dove.0, dove.1, dove.2, ora, b.len() as i64, tempo, b])?; }
        // Too much: what hasn't been used for longest goes, a tenth at a time. The file doesn't shrink: the room is used again.
        let mut via = vec![];
        {
            let mut n = occupa(&self.note);
            for (i, _, _, b) in &pronte { n.insert(*i, (ora, b.len() as i64)); }
            let mut totale: i64 = n.values().map(|x| x.1).sum();
            if totale > self.massimo {
                let mut l: Vec<(i64, i64, Impronta)> = n.iter().map(|(k, x)| (x.0, x.1, *k)).collect();
                l.sort_unstable();
                for (_, p, k) in l { if totale <= self.massimo / 10 * 9 { break } totale -= p; n.remove(&k); via.push(k) }
            }
        }
        for k in via { t.execute("DELETE FROM items WHERE who = ?", [k])?; }
        Ok(t.commit()?)
    }) }

    fn piccolo(b: &[u8]) -> Esito<Vec<u8>> {
        let mut z = DeflateEncoder::new(vec![], Compression::fast());
        z.write_all(b).and_then(|()| z.finish()).map_err(|e| Errore::Interno(e.to_string()))
    }
    fn intero(z: &[u8]) -> Option<Vec<u8>> {
        let mut o = vec![];
        DeflateDecoder::new(z).take(MAX_APERTO).read_to_end(&mut o).ok()?;
        Some(o)
    }

    /// The whole message as the server gave it, and when it arrived.
    pub fn mail(&self, k: &Quale, ora: i64) -> Option<(Vec<u8>, Option<i64>)> {
        let (z, t) = self.leggi(self.di_mail(k), ora)?;
        Some((Self::intero(&z)?, (t > 0).then_some(t)))
    }
    /// It never changes: if it's already there, nothing is written.
    pub fn metti_mail(&self, k: &Quale, arrivo: Option<i64>, crudo: &[u8], ora: i64) -> Esito<()> {
        if crudo.is_empty() || self.ha(k) { return Ok(()) }
        self.scrivi(self.di_mail(k), (&k.0, &k.1, k.3), arrivo.unwrap_or(0), &Self::piccolo(crudo)?, ora)
    }
    fn di_riga(&self, casella: &str, cartella: &str, validita: &str, uid: u32) -> Impronta { self.impronta(&["riga", casella, cartella, validita, &uid.to_string()]) }
    /// Rows of a list, those there are: without them every page asks the mail server for headers and beginnings again. Read and
    /// starred are as they were: whoever shows them has just asked for the real ones.
    pub fn righe(&self, casella: &str, cartella: &str, validita: &str, uids: &[u32], ora: i64) -> Vec<(u32, Riepilogo)> {
        uids.iter().filter_map(|&u| {
            let (z, _) = self.leggi(self.di_riga(casella, cartella, validita, u), ora)?;
            let (mut r, rispondi_a, falso): (Riepilogo, _, _) = serde_json::from_slice(&Self::intero(&z)?).ok()?;
            (r.rispondi_a, r.falso) = (rispondi_a, falso);
            Some((u, r))
        }).collect()
    }
    pub fn metti_righe(&self, l: &[Riepilogo], ora: i64) -> Esito<()> {
        let pronte = l.iter().map(|r| Ok((self.di_riga(&r.account_id, &r.folder, &r.uid_validity, r.uid), r, Self::piccolo(&serde_json::to_vec(&(r, &r.rispondi_a, r.falso)).map_err(|e| Errore::Interno(e.to_string()))?)?))).collect::<Esito<Vec<_>>>()?;
        self.scrivi_tutti(&pronte.iter().map(|(i, r, z)| (*i, (r.account_id.as_str(), r.folder.as_str(), r.uid), r.arrivo, z.as_slice())).collect::<Vec<_>>(), ora)
    }
    /// What a search found last time. `chiave`: whose, where and what.
    pub fn ricerca(&self, chiave: &str, ora: i64) -> Option<Vec<u8>> {
        let (z, t) = self.leggi(self.impronta(&["ricerca", chiave]), ora)?;
        if ora - t > VALE_RICERCA { return None }
        Self::intero(&z)
    }
    pub fn metti_ricerca(&self, utente: &str, chiave: &str, b: &[u8], ora: i64) -> Esito<()> { self.scrivi(self.impronta(&["ricerca", chiave]), (utente, RICERCHE, 0), ora, &Self::piccolo(b)?, ora) }
    /// A picture of an opened message. Each user has their own.
    pub fn immagine(&self, utente: &str, url: &str, ora: i64) -> Option<Immagine> {
        let (b, t) = self.leggi(self.impronta(&["immagine", utente, url]), ora)?;
        if ora - t > VALE_IMMAGINE { return None }
        let fine = b.iter().position(|x| *x == 0)?;
        Some(Immagine { tipo: std::str::from_utf8(&b[..fine]).ok()?.into(), dati: b[fine + 1..].to_vec() })
    }
    pub fn metti_immagine(&self, utente: &str, url: &str, x: &Immagine, ora: i64) -> Esito<()> {
        if x.dati.len() > PESO_IMMAGINE { return Ok(()) }
        self.scrivi(self.impronta(&["immagine", utente, url]), (utente, "", 0), ora, &[x.tipo.as_bytes(), &[0], x.dati.as_slice()].concat(), ora)
    }
    /// Deleted or moved.
    pub fn togli(&self, casella: &str, cartella: &str, uids: &[u32]) -> Esito<()> { aspetta(|| {
        let db = occupa(&self.db);
        let mut q = db.prepare_cached("DELETE FROM items WHERE account = ? AND folder = ? AND uid = ? RETURNING who")?;
        for u in uids { for k in q.query_map(params![casella, cartella, u], |r| r.get::<_, Impronta>(0))? { occupa(&self.note).remove(&k?); } }
        Ok(())
    }) }
    /// Bytes for each mailbox or user.
    pub fn pesi(&self) -> Esito<HashMap<String, i64>> { aspetta(|| {
        Ok(occupa(&self.db).prepare_cached("SELECT account, SUM(size) FROM items INDEXED BY items_weight GROUP BY account")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?)
    }) }
    /// What belongs to these stays within `massimo` bytes. A tenth more goes, as for the whole.
    pub fn sfoltisci(&self, di: &[String], massimo: i64) -> Esito<()> { aspetta(|| {
        let mut db = occupa(&self.db);
        let mut l: Vec<(i64, i64, Impronta)> = vec![];
        {
            let mut q = db.prepare_cached("SELECT used, size, who FROM items INDEXED BY items_weight WHERE account = ?")?;
            for x in di { for r in q.query_map([x], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))? { l.push(r?) } }
        }
        let mut totale: i64 = l.iter().map(|x| x.1).sum();
        if totale <= massimo { return Ok(()) }
        l.sort_unstable();
        let t = db.transaction()?;
        let mut via = vec![];
        for (_, p, k) in l { if totale <= massimo / 10 * 9 { break } totale -= p; t.execute("DELETE FROM items WHERE who = ?", [k])?; via.push(k) }
        t.commit()?;
        let mut n = occupa(&self.note);
        for k in via { n.remove(&k); }
        Ok(())
    }) }
    /// The searches go too: they may have found its mail.
    pub fn togli_casella(&self, casella: &str) -> Esito<()> { aspetta(|| {
        let db = occupa(&self.db);
        let mut q = db.prepare("DELETE FROM items WHERE account = ? OR folder = ? RETURNING who")?;
        for k in q.query_map([casella, RICERCHE], |r| r.get::<_, Impronta>(0))? { occupa(&self.note).remove(&k?); }
        Ok(())
    }) }
}

#[cfg(test)]
mod prove {
    use super::*;
    fn chiavi(c: &str) -> Chiavi { Chiavi::nuove(&c.repeat(40)) }
    fn k(c: &str, n: u32) -> Quale { (c.into(), "INBOX".into(), "1".into(), n) }
    /// It can't be compressed, or the size would mean nothing.
    fn caso(n: usize) -> Vec<u8> { let mut o = vec![]; while o.len() < n { o.extend(crypto::nuovo_id().into_bytes()) } o }

    #[test]
    fn resta_dopo_un_riavvio_e_non_si_legge() {
        let f = std::env::temp_dir().join(format!("posta-cache-{}", crypto::nuovo_id()));
        let d = Cache::apri(&f, &chiavi("k"), 10).unwrap();
        assert!(!d.ha(&k("a", 1)) && d.mail(&k("a", 1), 0).is_none());
        d.metti_mail(&k("a", 1), Some(5), b"Subject: segreto\r\n\r\nciao", 0).unwrap();
        d.metti_immagine("io", "https://x.example/a.png", &Immagine { tipo: "image/png".into(), dati: vec![1, 0, 2] }, 0).unwrap();
        drop(d);
        assert!(!std::fs::read(&f).unwrap().windows(7).any(|w| w == b"segreto" || w == b"example"));
        let d = Cache::apri(&f, &chiavi("k"), 10).unwrap();
        assert_eq!(d.mail(&k("a", 1), 1).unwrap(), (b"Subject: segreto\r\n\r\nciao".to_vec(), Some(5)));
        assert_eq!(d.immagine("io", "https://x.example/a.png", 1).unwrap().dati, [1, 0, 2]);
        // Another user has nothing, and after a month it's asked for again.
        assert!(d.immagine("altro", "https://x.example/a.png", 1).is_none() && d.immagine("io", "https://x.example/a.png", VALE_IMMAGINE + 1).is_none());
        drop(d);
        assert!(!Cache::apri(&f, &chiavi("z"), 10).unwrap().ha(&k("a", 1)));
        Cache::cancella(&f);
        assert!(!f.exists());
    }
    #[test]
    fn piena_escono_le_meno_usate() {
        let d = Cache::apri(Path::new(":memory:"), &chiavi("k"), 1).unwrap();
        for n in 0..4 { d.metti_mail(&k("a", n), None, &caso(300_000), n as i64).unwrap() }
        // Opened again days later: it counts as the newest.
        assert!(d.mail(&k("a", 0), 3 * GIORNO).is_some());
        for n in 4..9 { d.metti_mail(&k("a", n), None, &caso(300_000), 3 * GIORNO + n as i64).unwrap() }
        assert!(!d.ha(&k("a", 1)) && d.ha(&k("a", 8)));
        assert!(d.note.lock().unwrap().values().map(|x| x.1).sum::<i64>() <= d.massimo);
        assert_eq!(d.db.lock().unwrap().query_row("SELECT COUNT(*) FROM items", [], |r| r.get::<_, i64>(0)).unwrap() as usize, d.note.lock().unwrap().len());
    }
    #[test]
    fn a_ciascuno_il_suo() {
        let d = Cache::apri(Path::new(":memory:"), &chiavi("k"), 10).unwrap();
        for n in 0..6 { d.metti_mail(&k("a", n), None, &caso(100_000), n as i64).unwrap() }
        d.metti_mail(&k("b", 1), None, &caso(100_000), 0).unwrap();
        d.metti_ricerca("io", "io ciao", &caso(1000), 9).unwrap();
        let prima = d.pesi().unwrap();
        assert!(prima["a"] > prima["b"] * 5 && prima["io"] > 0);
        d.sfoltisci(&["a".into(), "io".into()], 10_000_000).unwrap();
        assert_eq!(d.pesi().unwrap(), prima, "c'è posto: non si toglie niente");
        d.sfoltisci(&["a".into(), "io".into()], prima["b"] * 3).unwrap();
        // The oldest go, and only theirs.
        assert!(!d.ha(&k("a", 0)) && d.ha(&k("a", 5)) && d.ha(&k("b", 1)) && d.ricerca("io ciao", 9).is_some());
        let dopo = d.pesi().unwrap();
        assert!(dopo["a"] + dopo["io"] <= prima["b"] * 3 && dopo["b"] == prima["b"]);
        assert_eq!(d.note.lock().unwrap().values().map(|x| x.1).sum::<i64>(), dopo.values().sum::<i64>());
    }
    #[test]
    fn righe_degli_elenchi() {
        let d = Cache::apri(Path::new(":memory:"), &chiavi("k"), 10).unwrap();
        let r = |uid: u32| {
            let mut r = crate::message::riepilogo(format!("Subject: n{uid}\r\n\r\n").as_bytes(), Some(5), 10, None);
            (r.account_id, r.folder, r.uid, r.uid_validity, r.falso) = ("a".into(), "INBOX".into(), uid, "1".into(), true);
            r
        };
        d.metti_righe(&[r(1), r(2)], 0).unwrap();
        let l = d.righe("a", "INBOX", "1", &[1, 2, 3], 1);
        assert_eq!(l.iter().map(|(u, r)| (*u, r.subject.as_str(), r.falso)).collect::<Vec<_>>(), [(1, "n1", true), (2, "n2", true)]);
        // Recreated folder, and a deleted message. The message itself is another thing.
        assert!(d.righe("a", "INBOX", "2", &[1], 1).is_empty() && !d.ha(&k("a", 1)));
        d.togli("a", "INBOX", &[1]).unwrap();
        assert_eq!(d.righe("a", "INBOX", "1", &[1, 2], 1).len(), 1);
    }
    #[test]
    fn cancellate_non_restano() {
        let d = Cache::apri(Path::new(":memory:"), &chiavi("k"), 10).unwrap();
        for (c, n) in [("a", 1), ("a", 2), ("b", 1)] { d.metti_mail(&k(c, n), None, b"x", 0).unwrap() }
        d.togli("a", "INBOX", &[1]).unwrap();
        assert!(!d.ha(&k("a", 1)) && d.ha(&k("a", 2)) && d.ha(&k("b", 1)));
        d.metti_ricerca("io", "io ciao", b"[1]", 0).unwrap();
        assert_eq!(d.ricerca("io ciao", 1).unwrap(), b"[1]");
        assert!(d.ricerca("altro ciao", 1).is_none() && d.ricerca("io ciao", VALE_RICERCA + 1).is_none());
        d.togli_casella("a").unwrap();
        assert!(d.ricerca("io ciao", 1).is_none());
        assert!(!d.ha(&k("a", 2)) && d.mail(&k("b", 1), 0).is_some());
    }
}
