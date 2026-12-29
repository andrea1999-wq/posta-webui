//! Senders' pictures kept on disk (`icone.db`, next to the main store), so that they are looked up once and not at every restart.
//! Encrypted, under keyed fingerprints: the file doesn't tell who writes to whom. It's only a copy: it stays out of the
//! backups, and if it can't be read it's thrown away and filled again.
use crate::{crypto::{self, Chiavi}, error::{Errore, Esito}, images::Immagine};
use hmac::{Hmac, KeyInit, Mac};
use rusqlite::{Connection, OptionalExtension, params};
use std::{collections::HashMap, path::Path, sync::{Mutex, MutexGuard}};

/// 2: always PNG, and more places to look in.
const VERSIONE: i64 = 2;
/// A picture is looked up again after a month; "there isn't one" after three days, in case it was the network's fault.
const VALE: i64 = 30 * 86_400_000;
const VALE_NESSUNA: i64 = 3 * 86_400_000;
const MASSIMO: usize = 4000;
/// Larger ones stay in memory only.
const PESO: usize = 256 * 1024;
type Impronta = [u8; 16];

pub struct Icone { db: Mutex<Connection>, chiave: [u8; 32], /** Fingerprint -> version (empty: there is no picture) and until when. */ note: Mutex<HashMap<Impronta, (String, i64)>> }
fn b<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
fn contesto(i: &Impronta) -> String { format!("icona:{}", crypto::b64u(i)) }

impl Icone {
    pub fn apri(file: &Path, chiavi: &Chiavi) -> Esito<Self> {
        let chiave = chiavi.archivio;
        let segno = crypto::sha256_hex(&[b"icone".as_slice(), &chiave].concat());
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
            c.execute_batch("PRAGMA temp_store = MEMORY; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA busy_timeout = 5000; PRAGMA cache_size = -500;")?;
            match c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? {
                0 => {
                    c.execute_batch(&format!("BEGIN; CREATE TABLE icons (who BLOB PRIMARY KEY, version TEXT NOT NULL, until INTEGER NOT NULL, kind TEXT NOT NULL, data BLOB);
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
                if let Err(e) = altro { tracing::warn!(errore = %e, "icone salvate non leggibili, le rifaccio") }
                for coda in ["", "-wal", "-shm"] { let mut f = file.as_os_str().to_owned(); f.push(coda); let _ = std::fs::remove_file(f); }
                prova()?.ok_or_else(|| Errore::Interno("archivio delle icone non creato".into()))?
            }
        };
        let note = db.prepare("SELECT who, version, until FROM icons")?.query_map([], |r| Ok((r.get::<_, Impronta>(0)?, (r.get(1)?, r.get(2)?))))?.collect::<Result<HashMap<_, _>, _>>()?;
        Ok(Icone { db: Mutex::new(db), chiave, note: Mutex::new(note) })
    }
    /// Each user has their own: a picture already there must not tell one who writes to another.
    fn impronta(&self, utente: &str, chi: &str) -> Impronta {
        let mut m = Hmac::<sha2::Sha256>::new_from_slice(&self.chiave).expect("una chiave di 32 byte va bene");
        for x in [b"icona".as_slice(), &[0], utente.as_bytes(), &[0], chi.as_bytes()] { m.update(x) }
        let mut o = [0; 16];
        o.copy_from_slice(&m.finalize().into_bytes()[..16]);
        o
    }
    /// The version of the picture, empty if we know there isn't one, nothing if it was never looked up (or too long ago).
    pub fn versione(&self, utente: &str, chi: &str, ora: i64) -> Option<String> { b(&self.note).get(&self.impronta(utente, chi)).filter(|x| x.1 > ora).map(|x| x.0.clone()) }
    pub fn prendi(&self, utente: &str, chi: &str, ora: i64) -> Option<Option<Immagine>> {
        if self.versione(utente, chi, ora)?.is_empty() { return Some(None) }
        let i = self.impronta(utente, chi);
        let (tipo, dati) = b(&self.db).query_row("SELECT kind, data FROM icons WHERE who = ?", [i], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))).optional().ok()??;
        Some(Some(Immagine { tipo, dati: crypto::decifra(&self.chiave, &dati, &contesto(&i)).ok()? }))
    }
    pub fn metti(&self, utente: &str, chi: &str, x: Option<&Immagine>, ora: i64) -> Esito<()> {
        if x.is_some_and(|x| x.dati.len() > PESO) { return Ok(()) }
        let i = self.impronta(utente, chi);
        let (versione, fino) = (x.map_or(String::new(), |x| crypto::sha256_hex(&x.dati)[..12].to_string()), ora + if x.is_some() { VALE } else { VALE_NESSUNA });
        let db = b(&self.db);
        db.execute("INSERT OR REPLACE INTO icons VALUES (?1, ?2, ?3, ?4, ?5)", params![i, versione, fino, x.map_or("", |x| x.tipo.as_str()), x.map(|x| crypto::cifra(&self.chiave, &x.dati, &contesto(&i)))])?;
        let mut n = b(&self.note);
        n.insert(i, (versione, fino));
        // Too many: the ones that would expire first go, a good number at a time.
        if n.len() > MASSIMO {
            let mut l: Vec<(i64, Impronta)> = n.iter().map(|(k, v)| (v.1, *k)).collect();
            l.sort_unstable();
            for (_, k) in l.into_iter().take(MASSIMO / 10) { db.execute("DELETE FROM icons WHERE who = ?", [k])?; n.remove(&k); }
        }
        Ok(())
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    fn img(n: u8) -> Immagine { Immagine { tipo: "image/png".into(), dati: vec![0x89, b'P', b'N', b'G', n] } }
    fn chiavi(c: &str) -> Chiavi { Chiavi::nuove(&c.repeat(40)) }
    #[test]
    fn restano_dopo_un_riavvio_e_non_si_leggono() {
        let f = std::env::temp_dir().join(format!("posta-icone-{}", crypto::nuovo_id()));
        let d = Icone::apri(&f, &chiavi("k")).unwrap();
        assert!(d.versione("io", "a@example.com", 0).is_none());
        d.metti("io", "a@example.com", Some(&img(1)), 0).unwrap();
        d.metti("io", "b@example.com", None, 0).unwrap();
        drop(d);
        assert!(!std::fs::read(&f).unwrap().windows(11).any(|w| w == b"example.com"));
        let d = Icone::apri(&f, &chiavi("k")).unwrap();
        assert_eq!(d.prendi("io", "a@example.com", 1).unwrap().unwrap().dati, img(1).dati);
        assert_eq!(d.versione("io", "a@example.com", 1).unwrap().len(), 12);
        assert!(d.prendi("io", "b@example.com", 1).unwrap().is_none() && d.versione("io", "b@example.com", 1).unwrap().is_empty());
        // Another user knows nothing about it, and with another key it starts again.
        assert!(d.versione("altro", "a@example.com", 1).is_none());
        drop(d);
        assert!(Icone::apri(&f, &chiavi("z")).unwrap().versione("io", "a@example.com", 1).is_none());
        for c in ["", "-wal", "-shm"] { let _ = std::fs::remove_file(format!("{}{c}", f.display())); }
    }
    #[test]
    fn scadono() {
        let d = Icone::apri(Path::new(":memory:"), &chiavi("k")).unwrap();
        d.metti("io", "a@example.com", Some(&img(1)), 0).unwrap();
        d.metti("io", "b@example.com", None, 0).unwrap();
        assert!(d.versione("io", "a@example.com", VALE_NESSUNA + 1).is_some() && d.versione("io", "b@example.com", VALE_NESSUNA + 1).is_none());
        assert!(d.prendi("io", "a@example.com", VALE + 1).is_none());
        // Changed: the version changes too, so whoever kept the old one asks again.
        let prima = d.versione("io", "a@example.com", 1);
        d.metti("io", "a@example.com", Some(&img(2)), 1).unwrap();
        assert_ne!(d.versione("io", "a@example.com", 2), prima);
    }
}
