//! Passkeys, and the tokens of assistants with their log.
use super::*;

impl Archivio {
    pub fn passkey(&self, utente: &str) -> Esito<Vec<serde_json::Value>> {
        self.elenco("SELECT id, name, created_at, last_used FROM passkeys WHERE user_id = ? ORDER BY created_at", [utente], |r| Ok(serde_json::json!({"id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "createdAt": iso(r.get(2)?), "lastUsed": r.get::<_, Option<i64>>(3)?.map(iso)})))
    }
    pub fn sfide(&self) -> &[u8; 32] { &self.chiavi.sfide }
    pub fn ci_sono_passkey(&self) -> Esito<bool> { Ok(self.db().query_row("SELECT EXISTS (SELECT 1 FROM passkeys)", [], |r| r.get(0))?) }
    /// False if it's already there.
    pub fn nuova_passkey(&self, utente: &str, id: &str, nome: &str, alg: i64, chiave: &[u8], contatore: u32) -> Esito<bool> {
        Ok(self.esegui("INSERT INTO passkeys (id, user_id, name, alg, public_key, count, created_at) VALUES (?,?,?,?,?,?,?) ON CONFLICT DO NOTHING", params![id, utente, nome, alg, chiave, contatore, adesso()])? > 0)
    }
    /// (user, algorithm, public key, counter)
    pub fn chiave_passkey(&self, id: &str) -> Esito<Option<(String, i64, Vec<u8>, u32)>> {
        Ok(self.db().query_row("SELECT user_id, alg, public_key, count FROM passkeys WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?)
    }
    /// False if the counter already got here meanwhile.
    pub fn passkey_usata(&self, id: &str, contatore: u32) -> Esito<bool> {
        Ok(self.esegui("UPDATE passkeys SET count = ?1, last_used = ?2 WHERE id = ?3 AND (count < ?1 OR count = 0 AND ?1 = 0)", params![contatore, adesso(), id])? > 0)
    }
    pub fn togli_passkey(&self, utente: &str, id: &str) -> Esito<bool> { Ok(self.esegui("DELETE FROM passkeys WHERE user_id = ? AND id = ?", [utente, id])? > 0) }
    pub fn togli_tutte_passkey(&self, utente: &str) -> Esito<()> { self.esegui("DELETE FROM passkeys WHERE user_id = ?", [utente]).map(drop) }

    /// The token is seen only once: its fingerprint stays here.
    pub fn crea_gettone(&self, utente: &str, nome: &str, permessi: &str, caselle: Option<&str>, scade: Option<i64>) -> Esito<String> {
        let g = format!("posta_{}", crypto::b64u(&crypto::casuali::<32>()));
        self.esegui("INSERT INTO mcp_tokens (id, user_id, token_hash, name, scopes, accounts, created_at, expires_at) VALUES (?,?,?,?,?,?,?,?)", params![crypto::nuovo_id(), utente, crypto::sha256(g.as_bytes()), nome, permessi, caselle, adesso(), scade])?;
        Ok(g)
    }
    /// (id, user, permissions, allowed mailboxes, name)
    pub fn gettone(&self, g: &str, ip: &str) -> Esito<Option<(String, String, String, Option<String>, String)>> {
        let ora = adesso();
        let r: Option<(String, String, String, Option<String>, Option<i64>, String)> = self.db().query_row("SELECT id, user_id, scopes, accounts, last_used, name FROM mcp_tokens WHERE token_hash = ? AND (expires_at IS NULL OR expires_at > ?)",
            params![crypto::sha256(g.as_bytes()), ora], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).optional()?;
        let Some((id, u, p, c, ultimo, nome)) = r else { return Ok(None) };
        if ultimo.is_none_or(|t| ora - t > 60_000) { self.esegui("UPDATE mcp_tokens SET last_used = ?, last_ip = ? WHERE id = ?", params![ora, ip, id])?; }
        Ok(Some((id, u, p, c, nome)))
    }
    pub fn gettoni(&self, utente: &str) -> Esito<Vec<serde_json::Value>> {
        self.elenco("SELECT id, name, scopes, accounts, created_at, expires_at, last_used, last_ip FROM mcp_tokens WHERE user_id = ? ORDER BY created_at DESC", [utente], |r| {
            Ok(serde_json::json!({"id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "scopes": r.get::<_, String>(2)?.split(' ').filter(|s| !s.is_empty()).collect::<Vec<_>>(),
                "accounts": r.get::<_, Option<String>>(3)?.map(|c| c.split(' ').map(String::from).collect::<Vec<_>>()), "createdAt": iso(r.get(4)?), "expiresAt": r.get::<_, Option<i64>>(5)?.map(iso), "lastUsed": r.get::<_, Option<i64>>(6)?.map(iso), "lastIp": r.get::<_, Option<String>>(7)?}))
        })
    }
    /// Log of what assistants do. Identical reads close together share one row, with a count.
    pub fn segna_assistente(&self, utente: &str, gettone: &str, nome: &str, strumento: &str, casella: &str, dettaglio: &str, fallito: bool) -> Esito<()> {
        let (ora, dettaglio) = (adesso(), dettaglio.chars().take(300).collect::<String>());
        let uguale = self.esegui("UPDATE assistant_events SET times = times + 1, at = ?8 WHERE id = (SELECT max(id) FROM assistant_events WHERE user_id = ?1)
            AND token_id = ?2 AND assistant = ?3 AND tool = ?4 AND mailbox = ?5 AND detail = ?6 AND failed = ?7 AND at > ?8 - 600000 AND tool NOT IN ('send_message', 'create_draft', 'create_event', 'update_event', 'delete_event')",
            params![utente, gettone, nome, strumento, casella, dettaglio, fallito, ora])?;
        if uguale > 0 { return Ok(()) }
        self.esegui("INSERT INTO assistant_events (user_id, at, token_id, assistant, tool, mailbox, detail, failed) VALUES (?,?,?,?,?,?,?,?)", params![utente, ora, gettone, nome, strumento, casella, dettaglio, fallito])?;
        self.esegui("DELETE FROM assistant_events WHERE user_id = ?1 AND id <= (SELECT id FROM assistant_events WHERE user_id = ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2)", params![utente, MAX_EVENTI_ASSISTENTI]).map(drop)
    }
    pub fn segnati_assistenti(&self, utente: &str) -> Esito<Vec<serde_json::Value>> {
        self.elenco("SELECT id, at, assistant, tool, mailbox, detail, failed, times FROM assistant_events WHERE user_id = ? ORDER BY id DESC LIMIT 200", [utente], |r| {
            Ok(serde_json::json!({"id": r.get::<_, i64>(0)?, "at": iso(r.get(1)?), "assistant": r.get::<_, String>(2)?, "tool": r.get::<_, String>(3)?, "mailbox": r.get::<_, String>(4)?,
                "detail": r.get::<_, String>(5)?, "failed": r.get::<_, bool>(6)?, "times": r.get::<_, i64>(7)?}))
        })
    }
    pub fn togli_gettoni(&self, utente: &str) -> Esito<()> { self.esegui("DELETE FROM mcp_tokens WHERE user_id = ?", [utente]).map(drop) }
    pub fn togli_gettone(&self, utente: &str, id: &str) -> Esito<bool> { Ok(self.esegui("DELETE FROM mcp_tokens WHERE user_id = ? AND id = ?", [utente, id])? > 0) }
}
