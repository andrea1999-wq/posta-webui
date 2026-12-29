//! Open sessions and the sign-in log.
use super::*;

impl Archivio {
    /// Returns the token to put in the cookie; only its fingerprint stays in the database.
    pub fn apri_sessione(&self, utente: &str, agente: &str, ip: &str) -> Esito<String> {
        let gettone = crypto::b64u(&crypto::casuali::<32>());
        let ora = adesso();
        self.togli_scadute()?;
        self.esegui("INSERT INTO sessions VALUES (?,?,?,?,?,?,?)", params![crypto::nuovo_id(), utente, crypto::sha256(gettone.as_bytes()), ora, ora, agente.chars().take(300).collect::<String>(), ip])?;
        Ok(gettone)
    }
    pub(super) fn togli_scadute(&self) -> Esito<usize> {
        self.esegui("DELETE FROM sessions WHERE last_used < ? OR created_at < ?", [adesso() - DURATA_SESSIONE, adesso() - DURATA_MASSIMA])
    }
    /// (session id, user)
    pub fn sessione(&self, gettone: &str, ip: &str) -> Esito<Option<(String, Utente)>> {
        let ora = adesso();
        let r: Option<(String, String, i64)> = self.db().query_row("SELECT id, user_id, last_used FROM sessions WHERE token_hash = ? AND last_used >= ? AND created_at >= ?",
            params![crypto::sha256(gettone.as_bytes()), ora - DURATA_SESSIONE, ora - DURATA_MASSIMA], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
        let Some((id, uid, ultimo)) = r else { return Ok(None) };
        if ora - ultimo > 3_600_000 {
            self.esegui("UPDATE sessions SET last_used = ?, ip = ? WHERE id = ?", params![ora, ip, id])?;
        }
        Ok(self.utente(&uid)?.map(|u| (id, u)))
    }
    pub fn sessioni(&self, utente: &str) -> Esito<Vec<serde_json::Value>> {
        self.togli_scadute()?;
        self.elenco("SELECT id, created_at, last_used, user_agent, ip FROM sessions WHERE user_id = ? ORDER BY last_used DESC", [utente], |r| {
            Ok(serde_json::json!({"id": r.get::<_, String>(0)?, "createdAt": iso(r.get(1)?), "lastUsed": iso(r.get(2)?), "userAgent": r.get::<_, String>(3)?, "ip": r.get::<_, String>(4)?}))
        })
    }
    /// Has the user signed in from this address before?
    pub fn indirizzo_noto(&self, username: &str, ip: &str) -> Esito<bool> {
        Ok(self.db().query_row("SELECT EXISTS(SELECT 1 FROM sessions s JOIN users u ON u.id = s.user_id WHERE u.username = ? AND s.ip = ?)", [username, ip], |r| r.get(0))?)
    }
    pub fn chiudi_sessione(&self, utente: &str, id: &str) -> Esito<bool> {
        Ok(self.esegui("DELETE FROM sessions WHERE user_id = ? AND id = ?", params![utente, id])? > 0)
    }
    pub fn chiudi_altre(&self, utente: &str, tranne: &str) -> Esito<usize> {
        self.esegui("DELETE FROM sessions WHERE user_id = ? AND id <> ?", params![utente, tranne])
    }

    pub fn segna(&self, utente: &str, cosa: &str, fallito: bool, ip: &str, agente: &str, dettaglio: &str) -> Esito<()> {
        self.esegui("INSERT INTO security_events (user_id, at, kind, failed, ip, user_agent, detail) VALUES (?,?,?,?,?,?,?)", params![utente, adesso(), cosa, fallito, ip, agente.chars().take(300).collect::<String>(), dettaglio.chars().take(100).collect::<String>()])?;
        self.esegui("DELETE FROM security_events WHERE user_id = ?1 AND failed = ?2 AND id <= (SELECT id FROM security_events WHERE user_id = ?1 AND failed = ?2 ORDER BY id DESC LIMIT 1 OFFSET ?3)", params![utente, fallito, MAX_EVENTI_SICUREZZA]).map(drop)
    }
    pub fn segnati(&self, utente: &str) -> Esito<Vec<serde_json::Value>> {
        self.elenco("SELECT id, at, kind, failed, ip, user_agent, detail FROM security_events WHERE user_id = ? ORDER BY id DESC LIMIT 100", [utente], |r| {
            Ok(serde_json::json!({"id": r.get::<_, i64>(0)?, "at": iso(r.get(1)?), "kind": r.get::<_, String>(2)?, "failed": r.get::<_, bool>(3)?, "ip": r.get::<_, String>(4)?, "userAgent": r.get::<_, String>(5)?, "detail": r.get::<_, String>(6)?}))
        })
    }
}
