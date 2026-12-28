//! Signing in with Google and Microsoft, and the drives for big files.
use super::*;

impl Archivio {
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

    pub(super) fn contesto_deposito(utente: &str, id: &str) -> String { format!("deposito:{utente}:{id}") }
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
}
