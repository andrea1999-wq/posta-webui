//! Signing in with Google and Microsoft, and the drives for big files.
use super::*;

impl Database {
    /// At startup: first what the configuration says, then what was set from the settings.
    pub fn enable(&self, fixed: HashMap<Provider, Client>) -> Outcome<()> {
        let mut providers: HashMap<Provider, (Client, bool)> = fixed.into_iter().map(|(k, c)| (k, (c, true))).collect();
        for (short_code, id, s) in self.listing("SELECT provider, client_id, secret FROM server_oauth", [], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Vec<u8>>(2)?))
        })? {
            let Some(who) = Provider::from(&short_code).filter(|c| !providers.contains_key(c)) else { continue };
            match crypto::decrypt(&self.keys.credentials, &s, &format!("server-oauth:{short_code}")) {
                Ok(s) => {
                    providers.insert(who, (Client::new(who, id, String::from_utf8_lossy(&s).into_owned()), false));
                }
                Err(e) => tracing::error!(error = %e, "accesso con {} non leggibile", who.name()),
            }
        }
        *self.oauth.write().unwrap_or_else(|e| e.into_inner()) = providers;
        Ok(())
    }
    /// Those turned on: the app ID and whether the server configuration decides it.
    pub fn enabled(&self) -> HashMap<Provider, (String, bool)> {
        self.oauth.read().unwrap_or_else(|e| e.into_inner()).iter().map(|(k, c)| (*k, (c.0.id.clone(), c.1))).collect()
    }
    /// `None` turns it off. Tokens only work for the app that requested them: while something is connected it can't be changed.
    pub fn set_sign_in(&self, who: Provider, new: Option<(&str, &str)>) -> Outcome<()> {
        let mut providers = self.oauth.write().unwrap_or_else(|e| e.into_inner());
        let old = providers.get(&who);
        if old.is_some_and(|c| c.1) {
            return Err(AppError::Code(
                409,
                tr!("L'accesso con {0} è deciso dalla configurazione del server", who.name()),
            ));
        }
        if old.is_some_and(|c| new.is_none_or(|n| n.0 != c.0.id)) {
            let used: bool =
                self.db()
                    .one("SELECT EXISTS(SELECT 1 FROM accounts WHERE oauth = ?1) OR EXISTS(SELECT 1 FROM calendar_sources WHERE kind = ?1) OR EXISTS(SELECT 1 FROM drives WHERE kind = ?1)", [who.short_code()], |r| r.get(0))?;
            if used {
                return Err(AppError::Code(
                    409,
                    tr!("Ci sono caselle o calendari collegati con {0}: prima vanno tolti", who.name()),
                ));
            }
        }
        match new {
            Some((id, secret)) => {
                let s = crypto::encrypt(
                    &self.keys.credentials,
                    secret.as_bytes(),
                    &format!("server-oauth:{}", who.short_code()),
                );
                self.execute("INSERT INTO server_oauth (provider, client_id, secret) VALUES (?1, ?2, ?3) ON CONFLICT (provider) DO UPDATE SET client_id = ?2, secret = ?3", params![who.short_code(), id, s])?;
                providers.insert(who, (Client::new(who, id.into(), secret.into()), false));
            }
            None => {
                self.execute("DELETE FROM server_oauth WHERE provider = ?", [who.short_code()])?;
                providers.remove(&who);
            }
        }
        Ok(())
    }
    pub fn client(&self, who: Provider) -> Outcome<Client> {
        self.oauth
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&who)
            .map(|c| c.0.clone())
            .ok_or_else(|| AppError::Server(tr!("Su questo server l'accesso con {0} non è acceso", who.name())))
    }
    /// Is there another mailbox or calendar, anyone's, with the same address? Revoking one Google token closes them all.
    /// `this`: the mailbox or calendar source being removed.
    pub fn same_sign_in(&self, this: &str, who: Provider, email: &str) -> Outcome<bool> {
        Ok(self.db().one(
            "SELECT EXISTS(SELECT 1 FROM accounts WHERE id <> ?1 AND oauth = ?2 AND lower(email) = lower(?3)) OR EXISTS(SELECT 1 FROM calendar_sources WHERE id <> ?1 AND kind = ?2 AND lower(username) = lower(?3)) OR EXISTS(SELECT 1 FROM drives WHERE id <> ?1 AND kind = ?2 AND lower(email) = lower(?3))",
            [this, who.short_code(), email],
            |r| r.get(0),
        )?)
    }

    pub(super) fn storage_context(user: &str, id: &str) -> String {
        format!("deposito:{user}:{id}")
    }
    /// (id, service, address), without secrets.
    pub fn storages(&self, user: &str) -> Outcome<Vec<(String, String, String)>> {
        self.listing("SELECT id, kind, email FROM drives WHERE user_id = ? ORDER BY created_at", [user], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
    }
    pub fn storage(&self, user: &str, id: &str) -> Outcome<(Storage, Client)> {
        let r: Option<(String, String, Vec<u8>)> = self
            .db()
            .one("SELECT kind, email, token FROM drives WHERE user_id = ? AND id = ?", [user, id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?;
        let (who, email, g) = r.ok_or_else(|| AppError::Missing(tr!("Spazio per i file non trovato")))?;
        let k = Self::storage_context(user, id);
        let renewal = String::from_utf8_lossy(&crypto::decrypt(&self.keys.credentials, &g, &k)?).into_owned();
        let mut c = self
            .client(Provider::from(&who).ok_or_else(|| AppError::Internal("servizio sconosciuto".into()))?)?
            .for_purpose(crate::oauth::Purpose::File);
        let (db, keys, id2) = (self.db.clone(), self.keys.clone(), id.to_string());
        c.save = Some(Arc::new(move |old, new| {
            let outcome = (|| -> Outcome<()> {
                let db = db.lock().unwrap_or_else(|e| e.into_inner());
                let g: Option<Vec<u8>> =
                    db.one("SELECT token FROM drives WHERE id = ?", [&id2], |r| r.get(0)).optional()?;
                // Connected again meanwhile: that token wins.
                let Some(g) = g else { return Ok(()) };
                if crypto::decrypt(&keys.credentials, &g, &k)? != old.as_bytes() {
                    return Ok(());
                }
                db.run(
                    "UPDATE drives SET token = ? WHERE id = ?",
                    params![crypto::encrypt(&keys.credentials, new.as_bytes(), &k), id2],
                )?;
                Ok(())
            })();
            if let Err(e) = outcome {
                tracing::error!(error = %e, "gettone dei file non salvato")
            }
        }));
        Ok((Storage { email, renewal }, c))
    }
    pub fn save_storage(&self, user: &str, who: Provider, email: &str, renewal: &str) -> Outcome<()> {
        let old = self.storages(user)?.into_iter().find(|d| d.1 == who.short_code() && d.2.eq_ignore_ascii_case(email));
        let id = old.map_or_else(crypto::new_id, |d| d.0);
        let g = crypto::encrypt(&self.keys.credentials, renewal.as_bytes(), &Self::storage_context(user, &id));
        self.execute(
            "INSERT INTO drives (id, user_id, kind, email, token, created_at) VALUES (?,?,?,?,?,?) ON CONFLICT (id) DO UPDATE SET token = excluded.token",
            params![id, user, who.short_code(), email, g, right_now()],
        )
        .map(drop)
    }
    pub fn delete_storage(&self, user: &str, id: &str) -> Outcome<bool> {
        Ok(self.execute("DELETE FROM drives WHERE user_id = ? AND id = ?", [user, id])? > 0)
    }
}
