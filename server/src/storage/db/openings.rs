//! Openings of sent messages.
use super::*;

impl Archivio {
    /// `parte`: when it should leave; `partito` says when it really does.
    pub fn traccia(&self, utente: &str, casella: &str, segno: &str, messaggio: &str, parte: i64) -> Esito<()> {
        self.esegui("INSERT INTO tracked (token, user_id, account_id, message_id, created_at, left_at) VALUES (?,?,?,?,?,?)", params![segno, utente, casella, messaggio, adesso(), parte])?;
        self.esegui("DELETE FROM tracked WHERE created_at < ?1 OR (user_id = ?2 AND token NOT IN (SELECT token FROM tracked WHERE user_id = ?2 ORDER BY created_at DESC LIMIT ?3))", params![adesso() - DURATA_TRACCIATI, utente, MAX_TRACCIATI]).map(drop)
    }
    /// Subject and recipients of a followed message, to list it without asking the mail server.
    pub fn descrivi_traccia(&self, utente: &str, casella: &str, messaggio: &str, v: &serde_json::Value) -> Esito<()> {
        let s = crypto::cifra(&self.chiavi.credenziali, v.to_string().as_bytes(), &format!("tracciato:{casella}:{messaggio}"));
        self.esegui("UPDATE tracked SET detail = ? WHERE user_id = ? AND account_id = ? AND message_id = ?", params![s, utente, casella, messaggio]).map(drop)
    }
    pub fn partito(&self, utente: &str, casella: &str, messaggio: &str) -> Esito<()> {
        self.esegui("UPDATE tracked SET left_at = ? WHERE user_id = ? AND account_id = ? AND message_id = ?", params![adesso(), utente, casella, messaggio]).map(drop)
    }
    /// It never left: the choice is remembered, but there's nothing to wait for.
    pub fn ritira_traccia(&self, utente: &str, casella: &str, messaggio: &str) -> Esito<()> {
        self.esegui("UPDATE tracked SET cancelled = 1 WHERE user_id = ? AND account_id = ? AND message_id = ?", [utente, casella, messaggio]).map(drop)
    }
    /// The followed messages, newest first: mailbox, Message-ID, when written, what is known about it, openings.
    pub fn tracciati(&self, utente: &str) -> Esito<Vec<(String, String, i64, Option<serde_json::Value>, serde_json::Value)>> {
        self.elenco("SELECT account_id, message_id, created_at, detail, opens, first_open, last_open, auto_opens > 0 FROM tracked WHERE user_id = ? AND cancelled = 0 ORDER BY created_at DESC, rowid DESC LIMIT 500", [utente], |r| {
            let (c, m): (String, String) = (r.get(0)?, r.get(1)?);
            let d = r.get::<_, Option<Vec<u8>>>(3)?.and_then(|b| crypto::decifra(&self.chiavi.credenziali, &b, &format!("tracciato:{c}:{m}")).ok()).and_then(|b| serde_json::from_slice(&b).ok());
            Ok((c, m, r.get(2)?, d, serde_json::json!({"opens": r.get::<_, i64>(4)?, "first": r.get::<_, Option<i64>>(5)?.map(iso), "last": r.get::<_, Option<i64>>(6)?.map(iso), "auto": r.get::<_, bool>(7)?})))
        })
    }
    /// Its pixel becomes one like any other: later openings aren't recorded or announced.
    pub fn dimentica_tracciato(&self, utente: &str, casella: &str, messaggio: &str) -> Esito<bool> {
        Ok(self.esegui("DELETE FROM tracked WHERE user_id = ? AND account_id = ? AND message_id = ?", [utente, casella, messaggio])? > 0)
    }
    /// Whose message it is: user, mailbox, Message-ID. `da_solo`: whether, that long after leaving, a program asked and not a person.
    pub fn segna_apertura(&self, segno: &str, da_solo: impl Fn(i64) -> bool) -> Esito<Option<(String, String, String)>> {
        let ora = adesso();
        let Some((partito, esca)) = self.elenco("SELECT coalesce(left_at, created_at), trap_at FROM tracked WHERE token = ?", [segno], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?)))?.pop() else { return Ok(None) };
        let sql = if da_solo(ora - partito) || esca.is_some_and(|t| ora - t < DOPO_ESCA) { "UPDATE tracked SET auto_opens = auto_opens + 1 WHERE token = ?1 AND ?2 > 0 AND ?3 > 0 RETURNING user_id, account_id, message_id" }
            // On the right of the "=" there are the values of before.
            else { "UPDATE tracked SET opens = opens + (last_open IS NULL OR last_open < ?2 - ?3), counted_at = iif(last_open IS NULL OR last_open < ?2 - ?3, ?2, counted_at), prev_open = iif(last_open IS NULL OR last_open < ?2 - ?3, last_open, prev_open),
                first_open = coalesce(first_open, ?2), last_open = ?2 WHERE token = ?1 RETURNING user_id, account_id, message_id" };
        Ok(self.elenco(sql, params![segno, ora, STESSA_APERTURA], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.pop())
    }
    /// Something followed the link nobody can press: a program is looking at the message, and the opening it has just caused wasn't one.
    pub fn segna_esca(&self, segno: &str) -> Esito<Option<(String, String, String)>> {
        Ok(self.elenco("UPDATE tracked SET trap_at = ?2, auto_opens = auto_opens + 1, counted_at = NULL, opens = opens - (coalesce(counted_at, 0) > ?2 - ?3),
                first_open = iif(coalesce(counted_at, 0) > ?2 - ?3 AND opens <= 1, NULL, first_open), last_open = iif(coalesce(counted_at, 0) > ?2 - ?3, prev_open, last_open)
                WHERE token = ?1 RETURNING user_id, account_id, message_id", params![segno, adesso(), DOPO_ESCA], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.pop())
    }
    /// Nothing if it wasn't asked for on that message.
    pub fn lettura(&self, utente: &str, casella: &str, messaggio: &str) -> Esito<Option<serde_json::Value>> {
        Ok(self.elenco("SELECT opens, first_open, last_open, auto_opens > 0 FROM tracked WHERE user_id = ? AND account_id = ? AND message_id = ?", [utente, casella, messaggio], |r| {
            Ok(serde_json::json!({"opens": r.get::<_, i64>(0)?, "first": r.get::<_, Option<i64>>(1)?.map(iso), "last": r.get::<_, Option<i64>>(2)?.map(iso), "auto": r.get::<_, bool>(3)?}))
        })?.pop())
    }
}
