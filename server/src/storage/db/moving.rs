//! Moving between this server and vinciraia99's. The two databases come from the same one, and since then have had as many changes in a
//! different order: the same number means two different shapes. One from there is told by what it lacks, and converted when it's opened,
//! after setting a copy aside. The way back is `posta copia <file> vinciraia99`.
use super::*;
use std::collections::BTreeSet;

/// After this many changes the two hold the same things, a few tables aside (1.28 on that side).
const PARI: usize = 32;
/// Up to here the changes are the very same.
const UGUALI: usize = 12;
/// In clear, there or up to 0.35 here: `recents.rs` takes them away as soon as the database is open.
const DI_PASSAGGIO: [&str; 3] = ["contacts_plain", "contact_state", "recent_recipients"];
/// Only here: they come and go with the conversion.
const NOSTRE: &str = "CREATE TABLE recents (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, data BLOB NOT NULL);
ALTER TABLE outbox ADD COLUMN recipients INTEGER NOT NULL DEFAULT 0;";
const SUA: &str = "CREATE TABLE recent_recipients (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, address TEXT NOT NULL, name TEXT NOT NULL,
  last_used INTEGER NOT NULL, uses INTEGER NOT NULL DEFAULT 1, PRIMARY KEY (user_id, address));";

type Forma = BTreeSet<(String, String)>;
fn forma(c: &Connection) -> Esito<Forma> {
    let mut s = c.prepare("SELECT m.name, p.name FROM sqlite_master m JOIN pragma_table_info(m.name) p WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%'")?;
    let r = s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<Result<Forma, _>>()?;
    Ok(r.into_iter().filter(|(t, _)| !DI_PASSAGGIO.contains(&t.as_str())).collect())
}
/// What a database of ours has after `versione` changes.
fn attesa(versione: usize) -> Esito<Forma> {
    let c = Connection::open_in_memory()?;
    for m in &MIGRAZIONI[..versione] { c.execute_batch(m)? }
    forma(&c)
}
#[derive(Debug, PartialEq)]
enum Da { Qui, Pari, Altra }
fn da_dove(c: &Connection, versione: usize) -> Esito<Da> {
    if versione <= UGUALI || versione > MIGRAZIONI.len() { return Ok(Da::Qui) }
    // One of ours never lacks anything; what it may have in excess doesn't matter.
    let ha = forma(c)?;
    let manca: Vec<_> = attesa(versione)?.difference(&ha).cloned().collect();
    if manca.is_empty() { return Ok(Da::Qui) }
    let solo_queste = manca.iter().all(|(t, k)| t == "recents" || (t == "outbox" && k == "recipients"));
    Ok(if versione == PARI && solo_queste { Da::Pari } else { Da::Altra })
}
/// Called while opening, before the changes: nothing to do for a database of ours.
pub(super) fn accogli(c: &mut Connection, file: &Path, versione: usize) -> Esito<()> {
    match da_dove(c, versione)? {
        Da::Qui => return Ok(()),
        Da::Altra => return Err(Errore::Interno(format!("il database {} viene dal server di vinciraia99, ma da una versione che questa non sa convertire (schema {versione}): prima porta quel server alla 1.28, poi riprova", file.display()))),
        Da::Pari => {}
    }
    // The copies being checked or restored are copies already.
    if file.file_name().is_some_and(|n| n == "posta.db") {
        let prima = file.with_file_name(format!("posta.db.vinciraia99-{}", adesso()));
        copies::copia(file, &prima).map_err(Errore::Interno)?;
        tracing::info!("dati del server di vinciraia99: li converto, quelli di prima restano in {}", prima.display());
    }
    let t = c.transaction()?;
    t.execute_batch(NOSTRE)?;
    // The one change of ours that touches what was already saved.
    t.execute_batch(MIGRAZIONI[PARI - 1])?;
    t.commit()?;
    Ok(())
}
/// Turns a copy of ours into a database that vinciraia99's server opens as its own. `file` is only ever a copy.
pub fn per_vinciraia99(file: &Path, chiavi: Arc<Chiavi>) -> Result<(), String> {
    let a = Archivio::apri(file, chiavi).map_err(|e| e.to_string())?;
    // With the wrong key the recipients would silently get lost.
    a.contenuto().map_err(|e| format!("i dati non si leggono con questa chiave: {e}"))?;
    let fai = || -> Esito<()> {
        let utenti = a.elenco("SELECT id FROM users", [], |r| r.get::<_, String>(0))?;
        let recenti = utenti.into_iter().map(|u| Ok((a.recenti(&u)?, u))).collect::<Esito<Vec<_>>>()?;
        let di_troppo = { let qui = forma(&a.db())?; let pari = attesa(PARI)?; let t = |f: &Forma| f.iter().map(|x| x.0.clone()).collect::<BTreeSet<_>>(); t(&qui).difference(&t(&pari)).cloned().collect::<Vec<_>>() };
        let mut db = a.db();
        let t = db.transaction()?;
        t.execute_batch(SUA)?;
        for (l, u) in recenti { for r in l { t.execute("INSERT INTO recent_recipients VALUES (?,?,?,?,?)", params![u, r.address, r.name, r.last, r.uses])?; } }
        for x in di_troppo { t.execute_batch(&format!("DROP TABLE \"{x}\";"))?; }
        t.execute_batch(&format!("DROP TABLE recents; ALTER TABLE outbox DROP COLUMN recipients; PRAGMA user_version = {PARI};"))?;
        t.commit()?;
        // A single file, with no side files to carry along.
        db.query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(()))?;
        Ok(())
    };
    fai().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    const CHIAVE: &str = "0123456789012345678901234567890123";
    fn chiavi() -> Arc<Chiavi> { Arc::new(Chiavi::nuove(CHIAVE)) }
    fn cartella() -> std::path::PathBuf { let d = std::env::temp_dir().join(format!("posta-prova-{}", crypto::nuovo_id())); std::fs::create_dir_all(&d).unwrap(); d }
    fn chi(l: &[Indirizzo]) -> Vec<(&str, &str)> { l.iter().map(|x| (x.name.as_str(), x.address.as_str())).collect() }

    #[test]
    fn andata_e_ritorno_tra_i_due_server() {
        let d = cartella();
        let (nostro, suo) = (d.join("posta.db"), d.join("suo.db"));
        let a = Archivio::apri(&nostro, chiavi()).unwrap();
        let u = a.crea_utente("anna", None).unwrap().unwrap();
        a.ricorda_destinatari(&u, &[Indirizzo { name: "Marco".into(), address: "marco@example.com".into() }]).unwrap();
        a.db().execute("INSERT INTO accounts (id, user_id, name, display_name, email, color, imap, imap_password, smtp, smtp_password, append_sent, position, created_at) VALUES ('c', ?1, '', '', 'a@example.com', '', '', x'', '', x'', 1, 0, 1)", [&u]).unwrap();
        a.db().execute("INSERT INTO outbox (id, account_id, due, state, scheduled, sealed, created_at, recipients) VALUES ('o', 'c', 1, 'failed', 0, x'', 1, 3)", []).unwrap();
        drop(a);
        copies::copia(&nostro, &suo).unwrap();
        // The mailbox above can't be deciphered: what is checked here is the shape and the recipients.
        assert!(per_vinciraia99(&suo, chiavi()).is_err());
        let c = Connection::open(&suo).unwrap(); c.execute_batch("DELETE FROM outbox; DELETE FROM accounts;").unwrap(); drop(c);
        per_vinciraia99(&suo, chiavi()).unwrap();
        let mut c = Connection::open(&suo).unwrap();
        assert_eq!(c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 32);
        assert_eq!(c.query_row("SELECT name || address || uses FROM recent_recipients", [], |r| r.get::<_, String>(0)).unwrap(), "Marcomarco@example.com1");
        assert_eq!(da_dove(&c, PARI).unwrap(), Da::Pari);
        // One that lacks something else is from another version of theirs: it isn't touched.
        c.execute_batch("DROP TABLE signatures;").unwrap();
        assert_eq!(da_dove(&c, PARI).unwrap(), Da::Altra);
        assert!(accogli(&mut c, &suo, PARI).is_err());
        drop(c);

        // And back, by simply opening it as the database of this server.
        std::fs::remove_file(&suo).unwrap();
        copies::copia(&nostro, &suo).unwrap();
        let c = Connection::open(&suo).unwrap(); c.execute_batch("DELETE FROM outbox; DELETE FROM accounts;").unwrap(); drop(c);
        per_vinciraia99(&suo, chiavi()).unwrap();
        for f in ["", "-wal", "-shm"] { let _ = std::fs::remove_file(copies::con_coda(&nostro, f)); }
        std::fs::rename(&suo, &nostro).unwrap();
        let a = Archivio::apri(&nostro, chiavi()).unwrap();
        assert_eq!(chi(&a.cerca_destinatari(&u, "mar").unwrap()), [("Marco", "marco@example.com")]);
        assert_eq!(da_dove(&a.db(), MIGRAZIONI.len()).unwrap(), Da::Qui);
        assert_eq!(a.db().query_row("SELECT count(*) FROM sqlite_master WHERE name = 'recent_recipients'", [], |r| r.get::<_, i64>(0)).unwrap(), 0, "in chiaro non resta niente");
        drop(a);
        assert_eq!(std::fs::read_dir(&d).unwrap().filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().starts_with("posta.db.vinciraia99-")).count(), 1, "la copia di prima");
        // Opened again there is nothing left to convert.
        drop(Archivio::apri(&nostro, chiavi()).unwrap());
        assert_eq!(std::fs::read_dir(&d).unwrap().filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().starts_with("posta.db.vinciraia99-")).count(), 1);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn i_nostri_non_si_scambiano_mai() {
        for v in 0..=MIGRAZIONI.len() {
            let c = Connection::open_in_memory().unwrap();
            for m in &MIGRAZIONI[..v] { c.execute_batch(m).unwrap() }
            assert_eq!(da_dove(&c, v).unwrap(), Da::Qui, "schema {v}");
        }
    }
}
