//! Mailboxes, with their passwords encrypted.
use super::*;

impl Archivio {
    pub(super) fn contesto(u: &str, a: &str, tipo: &str) -> String {
        format!("casella:{u}:{a}:{tipo}")
    }
    pub(super) const CASELLA: &str = "SELECT id, name, display_name, email, color, imap, smtp, append_sent, imap_password, smtp_password, oauth FROM accounts WHERE user_id = ?";
    pub(super) fn riga_casella(r: &Row) -> rusqlite::Result<(Account, Vec<u8>, Vec<u8>)> {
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
    pub(super) fn casella_in_chiaro(&self, utente: &str, id: &str) -> Esito<Account> {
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
    /// From now on this folder is listed by date (see `mixed_folders`).
    pub fn segna_mescolata(&self, casella: &str, cartella: &str) -> Esito<()> {
        self.esegui("INSERT OR IGNORE INTO mixed_folders SELECT id, ?2 FROM accounts WHERE id = ?1", params![casella, cartella]).map(drop)
    }
    pub fn mescolata(&self, casella: &str, cartella: &str) -> Esito<bool> {
        Ok(self.db().query_row("SELECT 1 FROM mixed_folders WHERE account_id = ? AND folder = ?", [casella, cartella], |_| Ok(())).optional()?.is_some())
    }
    pub fn elenco_salvato(&self, utente: &str) -> Esito<Option<String>> {
        let s = self.elenco("SELECT data FROM last_list WHERE user_id = ?", [utente], |r| r.get::<_, Vec<u8>>(0))?.pop();
        Ok(s.and_then(|b| crypto::decifra(&self.chiavi.credenziali, &b, &format!("elenco:{utente}")).ok()).and_then(|b| String::from_utf8(b).ok()))
    }
    /// The mailbox changed: the list with its messages is no longer good.
    pub fn scorda_elenco(&self, casella: &str) -> Esito<()> {
        self.esegui("DELETE FROM last_list WHERE user_id = (SELECT user_id FROM accounts WHERE id = ?)", [casella]).map(drop)
    }
}
