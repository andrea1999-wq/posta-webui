//! Open sessions and the sign-in log.
use super::*;

impl Database {
    /// Returns the token to put in the cookie; only its fingerprint stays in the database.
    pub fn open_session(&self, user: &str, agent: &str, ip: &str) -> Outcome<String> {
        let token = crypto::b64u(&crypto::random::<32>());
        let now = right_now();
        self.remove_expired()?;
        self.execute(
            "INSERT INTO sessions VALUES (?,?,?,?,?,?,?)",
            params![
                crypto::new_id(),
                user,
                crypto::sha256(token.as_bytes()),
                now,
                now,
                agent.chars().take(300).collect::<String>(),
                ip
            ],
        )?;
        Ok(token)
    }
    pub(super) fn remove_expired(&self) -> Outcome<usize> {
        self.execute(
            "DELETE FROM sessions WHERE last_used < ? OR created_at < ?",
            [right_now() - SESSION_LIFETIME, right_now() - MAX_LIFETIME],
        )
    }
    /// (session id, user)
    pub fn session(&self, token: &str, ip: &str) -> Outcome<Option<(String, User)>> {
        let now = right_now();
        let r: Option<(String, String, i64)> = self
            .db()
            .one(
                "SELECT id, user_id, last_used FROM sessions WHERE token_hash = ? AND last_used >= ? AND created_at >= ?",
                params![crypto::sha256(token.as_bytes()), now - SESSION_LIFETIME, now - MAX_LIFETIME],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((id, uid, last)) = r else { return Ok(None) };
        if now - last > 3_600_000 {
            self.execute("UPDATE sessions SET last_used = ?, ip = ? WHERE id = ?", params![now, ip, id])?;
        }
        Ok(self.user(&uid)?.map(|u| (id, u)))
    }
    pub fn sessions(&self, user: &str) -> Outcome<Vec<serde_json::Value>> {
        self.remove_expired()?;
        self.listing(
            "SELECT id, created_at, last_used, user_agent, ip FROM sessions WHERE user_id = ? ORDER BY last_used DESC",
            [user],
            |r| {
                Ok(serde_json::json!({
                    "id": r.get::<_,
                    String>(0)?,
                    "createdAt": iso(r.get(1)?),
                    "lastUsed": iso(r.get(2)?),
                    "userAgent": r.get::<_,
                    String>(3)?,
                    "ip": r.get::<_,
                    String>(4)?,
                }))
            },
        )
    }
    /// Has the user signed in from this address before?
    pub fn known_address(&self, username: &str, ip: &str) -> Outcome<bool> {
        Ok(self.db().one("SELECT EXISTS(SELECT 1 FROM sessions s JOIN users u ON u.id = s.user_id WHERE u.username = ? AND s.ip = ?)", [username, ip], |r| r.get(0))?)
    }
    pub fn close_session(&self, user: &str, id: &str) -> Outcome<bool> {
        Ok(self.execute("DELETE FROM sessions WHERE user_id = ? AND id = ?", params![user, id])? > 0)
    }
    pub fn close_others(&self, user: &str, except: &str) -> Outcome<usize> {
        self.execute("DELETE FROM sessions WHERE user_id = ? AND id <> ?", params![user, except])
    }

    pub fn mark(&self, user: &str, what: &str, failed: bool, ip: &str, agent: &str, detail: &str) -> Outcome<()> {
        self.execute(
            "INSERT INTO security_events (user_id, at, kind, failed, ip, user_agent, detail) VALUES (?,?,?,?,?,?,?)",
            params![
                user,
                right_now(),
                what,
                failed,
                ip,
                agent.chars().take(300).collect::<String>(),
                detail.chars().take(100).collect::<String>()
            ],
        )?;
        self.execute("DELETE FROM security_events WHERE user_id = ?1 AND failed = ?2 AND id <= (SELECT id FROM security_events WHERE user_id = ?1 AND failed = ?2 ORDER BY id DESC LIMIT 1 OFFSET ?3)", params![user, failed, MAX_SECURITY_EVENTS])
            .map(drop)
    }
    pub fn marked(&self, user: &str) -> Outcome<Vec<serde_json::Value>> {
        self.listing("SELECT id, at, kind, failed, ip, user_agent, detail FROM security_events WHERE user_id = ? ORDER BY id DESC LIMIT 100", [user], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_,
                i64>(0)?,
                "at": iso(r.get(1)?),
                "kind": r.get::<_,
                String>(2)?,
                "failed": r.get::<_,
                bool>(3)?,
                "ip": r.get::<_,
                String>(4)?,
                "userAgent": r.get::<_,
                String>(5)?,
                "detail": r.get::<_,
                String>(6)?,
            }))
        })
    }
}
