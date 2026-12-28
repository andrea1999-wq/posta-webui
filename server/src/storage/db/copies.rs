//! Copying, checking and restoring the whole database.
use super::*;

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
pub(super) fn con_coda(f: &Path, coda: &str) -> std::path::PathBuf { let mut s = f.as_os_str().to_owned(); s.push(coda); s.into() }
pub(super) fn togli_file(f: &Path) { for c in ["", "-wal", "-shm", "-journal"] { let _ = std::fs::remove_file(con_coda(f, c)); } }
/// Prepares a copy of the store in `prova`, updates it to this version and checks it's intact and readable. The source copy doesn't change.
pub(super) fn prepara_copia(copia: &Path, prova: &Path, chiavi: Arc<Chiavi>) -> Result<(Archivio, Contenuto), String> {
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

impl Archivio {
    /// Opens everything encrypted: a copy that can't be decrypted is useless. Whether signing in with Google or Microsoft
    /// is turned on doesn't matter here: the commands don't load it, and the mailboxes are good all the same.
    pub(super) fn contenuto(&self) -> Esito<Contenuto> {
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
