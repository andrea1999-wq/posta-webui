//! Users, their preferences and the second factor.
use super::*;

impl Archivio {
    /// Nothing if the name is already taken. The first one owns the server.
    pub fn crea_utente(&self, username: &str, hash: Option<&str>) -> Esito<Option<String>> {
        let id = crypto::nuovo_id();
        let n = self.esegui("INSERT INTO users (id, username, password_hash, created_at, role) SELECT ?1, ?2, ?3, ?4, CASE WHEN EXISTS (SELECT 1 FROM users) THEN 'user' ELSE 'owner' END WHERE true ON CONFLICT DO NOTHING", params![id, username, hash, adesso()])?;
        Ok((n > 0).then_some(id))
    }
    pub fn utente(&self, id: &str) -> Esito<Option<Utente>> {
        Ok(self.db().query_row("SELECT id, username, preferences, totp_attivo, lingua FROM users WHERE id = ?", [id], |r| {
            Ok(Utente { id: r.get(0)?, username: r.get(1)?, preferenze: { let mut p: Preferenze = serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default(); p.calendar_alerts.get_or_insert_default(); p }, totp: r.get(3)?, lingua: Lingua::da(&r.get::<_, String>(4)?).unwrap_or_default() })
        }).optional()?)
    }
    pub fn lingua(&self, id: &str) -> Lingua { self.utente(id).ok().flatten().map_or_else(Lingua::default, |u| u.lingua) }
    pub fn salva_lingua(&self, id: &str, l: Lingua) -> Esito<()> { self.esegui("UPDATE users SET lingua = ? WHERE id = ?", [l.sigla(), id]).map(drop) }
    pub fn utente_per_nome(&self, username: &str) -> Esito<Option<(String, Option<String>)>> {
        Ok(self.db().query_row("SELECT id, password_hash FROM users WHERE username = ?", [username], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }
    pub fn quanti_utenti(&self) -> Esito<i64> {
        Ok(self.db().query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))?)
    }
    pub fn hash_utente(&self, id: &str) -> Esito<Option<String>> {
        Ok(self.db().query_row("SELECT password_hash FROM users WHERE id = ?", [id], |r| r.get(0)).optional()?.flatten())
    }
    pub fn cambia_password(&self, id: &str, hash: &str) -> Esito<()> {
        self.esegui("UPDATE users SET password_hash = ? WHERE id = ?", params![hash, id]).map(drop)
    }
    pub fn salva_preferenze(&self, id: &str, p: &Preferenze) -> Esito<()> {
        self.esegui("UPDATE users SET preferences = ? WHERE id = ?", params![serde_json::to_string(p).unwrap_or_default(), id]).map(drop)
    }

    pub fn prepara_totp(&self, id: &str, segreto: &[u8]) -> Esito<()> {
        let s = crypto::cifra(&self.chiavi.credenziali, segreto, &format!("totp:{id}"));
        self.esegui("UPDATE users SET totp = ?, totp_ultimo = 0 WHERE id = ? AND totp_attivo = 0", params![s, id]).map(drop)
    }
    /// Secret and last step used.
    pub fn totp(&self, id: &str) -> Esito<Option<(Vec<u8>, i64)>> {
        let r: Option<(Option<Vec<u8>>, i64)> = self.db().query_row("SELECT totp, totp_ultimo FROM users WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        match r {
            Some((Some(s), u)) => Ok(Some((crypto::decifra(&self.chiavi.credenziali, &s, &format!("totp:{id}"))?, u))),
            _ => Ok(None),
        }
    }
    /// Marks the step as used; false if another request has used it meanwhile.
    pub fn usa_totp(&self, id: &str, passo: i64) -> Esito<bool> {
        Ok(self.esegui("UPDATE users SET totp_ultimo = ? WHERE id = ? AND totp_ultimo < ?", params![passo, id, passo])? > 0)
    }
    pub fn attiva_totp(&self, id: &str, codici: &[Vec<u8>]) -> Esito<()> {
        let mut db = self.db();
        let t = db.transaction()?;
        t.execute("UPDATE users SET totp_attivo = 1 WHERE id = ?", [id])?;
        t.execute("DELETE FROM recovery_codes WHERE user_id = ?", [id])?;
        for c in codici {
            t.execute("INSERT INTO recovery_codes VALUES (?,?)", params![id, c])?;
        }
        Ok(t.commit()?)
    }
    pub fn disattiva_totp(&self, id: &str) -> Esito<()> {
        self.esegui("UPDATE users SET totp = NULL, totp_attivo = 0, totp_ultimo = 0 WHERE id = ?", [id])?;
        self.esegui("DELETE FROM recovery_codes WHERE user_id = ?", [id]).map(drop)
    }
    pub fn usa_recupero(&self, id: &str, hash: &[u8]) -> Esito<bool> {
        Ok(self.esegui("DELETE FROM recovery_codes WHERE user_id = ? AND hash = ?", params![id, hash])? > 0)
    }
    pub fn recuperi_rimasti(&self, id: &str) -> Esito<i64> {
        Ok(self.db().query_row("SELECT COUNT(*) FROM recovery_codes WHERE user_id = ?", [id], |r| r.get(0))?)
    }
}
