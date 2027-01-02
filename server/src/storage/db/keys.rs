//! Passkeys, and the tokens of assistants with their log.
use super::*;

/// How long the token of an assistant that connected by itself lasts before it must be renewed.
pub const ACCESS_LIFETIME: i64 = 3_600_000;
/// The token to use and the one that renews it.
fn new_pair() -> (String, String) {
    let new = |before: &str| format!("{before}{}", crypto::b64u(&crypto::random::<32>()));
    (new("posta_"), new("postar_"))
}

impl Database {
    pub fn passkey(&self, user: &str) -> Outcome<Vec<serde_json::Value>> {
        self.listing(
            "SELECT id, name, created_at, last_used FROM passkeys WHERE user_id = ? ORDER BY created_at",
            [user],
            |r| {
                Ok(serde_json::json!({
                    "id": r.get::<_,
                    String>(0)?,
                    "name": r.get::<_,
                    String>(1)?,
                    "createdAt": iso(r.get(2)?),
                    "lastUsed": r.get::<_,
                    Option<i64>>(3)?.map(iso),
                }))
            },
        )
    }
    pub fn challenges(&self) -> &[u8; 32] {
        &self.keys.challenges
    }
    pub fn has_passkeys(&self) -> Outcome<bool> {
        Ok(self.db().one("SELECT EXISTS (SELECT 1 FROM passkeys)", [], |r| r.get(0))?)
    }
    /// False if it's already there.
    pub fn new_passkey(&self, user: &str, id: &str, name: &str, alg: i64, key: &[u8], counter: u32) -> Outcome<bool> {
        Ok(self.execute(
            "INSERT INTO passkeys (id, user_id, name, alg, public_key, count, created_at) VALUES (?,?,?,?,?,?,?) ON CONFLICT DO NOTHING",
            params![id, user, name, alg, key, counter, right_now()],
        )? > 0)
    }
    /// (user, algorithm, public key, counter)
    pub fn passkey_key(&self, id: &str) -> Outcome<Option<(String, i64, Vec<u8>, u32)>> {
        Ok(self
            .db()
            .one("SELECT user_id, alg, public_key, count FROM passkeys WHERE id = ?", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()?)
    }
    /// False if the counter already got here meanwhile.
    pub fn used_passkey(&self, id: &str, counter: u32) -> Outcome<bool> {
        Ok(self.execute(
            "UPDATE passkeys SET count = ?1, last_used = ?2 WHERE id = ?3 AND (count < ?1 OR count = 0 AND ?1 = 0)",
            params![counter, right_now(), id],
        )? > 0)
    }
    pub fn remove_passkey(&self, user: &str, id: &str) -> Outcome<bool> {
        Ok(self.execute("DELETE FROM passkeys WHERE user_id = ? AND id = ?", [user, id])? > 0)
    }
    pub fn remove_all_passkeys(&self, user: &str) -> Outcome<()> {
        self.execute("DELETE FROM passkeys WHERE user_id = ?", [user]).map(drop)
    }

    /// The token is seen only once: its fingerprint stays here.
    pub fn create_token(
        &self,
        user: &str,
        name: &str,
        permissions: &str,
        mailboxes: Option<&str>,
        expires: Option<i64>,
    ) -> Outcome<String> {
        let g = format!("posta_{}", crypto::b64u(&crypto::random::<32>()));
        self.execute(
            "INSERT INTO mcp_tokens (id, user_id, token_hash, name, scopes, accounts, created_at, expires_at) VALUES (?,?,?,?,?,?,?,?)",
            params![
                crypto::new_id(),
                user,
                crypto::sha256(g.as_bytes()),
                name,
                permissions,
                mailboxes,
                right_now(),
                expires
            ],
        )?;
        Ok(g)
    }
    /// (id, user, permissions, allowed mailboxes, name)
    pub fn token(&self, g: &str, ip: &str) -> Outcome<Option<(String, String, String, Option<String>, String)>> {
        let now = right_now();
        let r: Option<(String, String, String, Option<String>, Option<i64>, String)> = self
            .db()
            .one(
                "SELECT t.id, t.user_id, t.scopes, t.accounts, t.last_used, t.name FROM mcp_tokens t LEFT JOIN mcp_grants g ON g.token_id = t.id WHERE t.token_hash = ?1 AND (t.expires_at IS NULL OR t.expires_at > ?2) AND (g.access_until IS NULL OR g.access_until > ?2)",
                params![crypto::sha256(g.as_bytes()), now],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .optional()?;
        let Some((id, u, p, c, last, name)) = r else { return Ok(None) };
        if last.is_none_or(|t| now - t > 60_000) {
            self.execute("UPDATE mcp_tokens SET last_used = ?, last_ip = ? WHERE id = ?", params![now, ip, id])?;
        }
        Ok(Some((id, u, p, c, name)))
    }
    /// The two tokens of an assistant that connected by itself: the one to use, which lasts an hour, and the one to renew it.
    #[allow(clippy::too_many_arguments)]
    pub fn create_grant(
        &self,
        user: &str,
        name: &str,
        permissions: &str,
        mailboxes: Option<&str>,
        expires: Option<i64>,
        client: &[u8],
        site: &str,
    ) -> Outcome<(String, String)> {
        let ((access, renewal), id, now) = (new_pair(), crypto::new_id(), right_now());
        let mut db = self.db();
        let t = db.transaction()?;
        t.execute(
            "INSERT INTO mcp_tokens (id, user_id, token_hash, name, scopes, accounts, created_at, expires_at) VALUES (?,?,?,?,?,?,?,?)",
            params![id, user, crypto::sha256(access.as_bytes()), name, permissions, mailboxes, now, expires],
        )?;
        t.execute(
            "INSERT INTO mcp_grants (token_id, access_until, refresh_hash, client, site) VALUES (?,?,?,?,?)",
            params![id, now + ACCESS_LIFETIME, crypto::sha256(renewal.as_bytes()), client, site],
        )?;
        t.commit()?;
        Ok((access, renewal))
    }
    /// New tokens for the one that renews, if it's still good: (to use, to renew, permissions). The one just spent stays
    /// good for two minutes: an answer lost on the way must not disconnect the assistant.
    pub fn renew_grant(&self, renewal: &str, client: &[u8]) -> Outcome<Option<(String, String, String)>> {
        let (now, spent) = (right_now(), crypto::sha256(renewal.as_bytes()));
        let mut db = self.db();
        let t = db.transaction()?;
        let found: Option<(String, String)> = t
            .query_row(
                "SELECT t.id, t.scopes FROM mcp_grants g JOIN mcp_tokens t ON t.id = g.token_id WHERE g.client = ?2 AND (t.expires_at IS NULL OR t.expires_at > ?3) AND (g.refresh_hash = ?1 OR g.old_refresh = ?1 AND g.old_until > ?3)",
                params![spent, client, now],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((id, permissions)) = found else { return Ok(None) };
        let (access, next) = new_pair();
        t.execute("UPDATE mcp_tokens SET token_hash = ? WHERE id = ?", params![crypto::sha256(access.as_bytes()), id])?;
        t.execute(
            "UPDATE mcp_grants SET access_until = ?, refresh_hash = ?, old_refresh = ?, old_until = ? WHERE token_id = ?",
            params![now + ACCESS_LIFETIME, crypto::sha256(next.as_bytes()), spent, now + 120_000, id],
        )?;
        t.commit()?;
        Ok(Some((access, next, permissions)))
    }
    pub fn tokens(&self, user: &str) -> Outcome<Vec<serde_json::Value>> {
        self.listing("SELECT t.id, t.name, t.scopes, t.accounts, t.created_at, t.expires_at, t.last_used, t.last_ip, g.site FROM mcp_tokens t LEFT JOIN mcp_grants g ON g.token_id = t.id WHERE t.user_id = ? ORDER BY t.created_at DESC", [user], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_,
                String>(0)?,
                "name": r.get::<_,
                String>(1)?,
                "scopes": r.get::<_,
                String>(2)?.split(' ').filter(|s| !s.is_empty()).collect::<Vec<_>>(),
                "accounts": r.get::<_,
                Option<String>>(3)?.map(|c| c.split(' ').map(String::from).collect::<Vec<_>>()),
                "createdAt": iso(r.get(4)?),
                "expiresAt": r.get::<_,
                Option<i64>>(5)?.map(iso),
                "lastUsed": r.get::<_,
                Option<i64>>(6)?.map(iso),
                "lastIp": r.get::<_,
                Option<String>>(7)?,
                "site": r.get::<_,
                Option<String>>(8)?,
            }))
        })
    }
    /// Log of what assistants do. Identical reads close together share one row, with a count.
    pub fn mark_assistant(
        &self,
        user: &str,
        token: &str,
        name: &str,
        tool: &str,
        mailbox: &str,
        detail: &str,
        failed: bool,
    ) -> Outcome<()> {
        let (now, detail) = (right_now(), detail.chars().take(300).collect::<String>());
        let is_equal = self.execute("UPDATE assistant_events SET times = times + 1, at = ?8 WHERE id = (SELECT max(id) FROM assistant_events WHERE user_id = ?1)
            AND token_id = ?2 AND assistant = ?3 AND tool = ?4 AND mailbox = ?5 AND detail = ?6 AND failed = ?7 AND at > ?8 - 600000 AND tool NOT IN ('send_message', 'create_draft', 'create_event', 'update_event', 'delete_event')",
            params![user, token, name, tool, mailbox, detail, failed, now])?;
        if is_equal > 0 {
            return Ok(());
        }
        self.execute(
            "INSERT INTO assistant_events (user_id, at, token_id, assistant, tool, mailbox, detail, failed) VALUES (?,?,?,?,?,?,?,?)",
            params![user, now, token, name, tool, mailbox, detail, failed],
        )?;
        self.execute("DELETE FROM assistant_events WHERE user_id = ?1 AND id <= (SELECT id FROM assistant_events WHERE user_id = ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2)", params![user, MAX_ASSISTANT_EVENTS]).map(drop)
    }
    pub fn marked_assistants(&self, user: &str) -> Outcome<Vec<serde_json::Value>> {
        self.listing("SELECT id, at, assistant, tool, mailbox, detail, failed, times FROM assistant_events WHERE user_id = ? ORDER BY id DESC LIMIT 200", [user], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_,
                i64>(0)?,
                "at": iso(r.get(1)?),
                "assistant": r.get::<_,
                String>(2)?,
                "tool": r.get::<_,
                String>(3)?,
                "mailbox": r.get::<_,
                String>(4)?,
                "detail": r.get::<_,
                String>(5)?,
                "failed": r.get::<_,
                bool>(6)?,
                "times": r.get::<_,
                i64>(7)?,
            }))
        })
    }
    pub fn remove_tokens(&self, user: &str) -> Outcome<()> {
        self.execute("DELETE FROM mcp_tokens WHERE user_id = ?", [user]).map(drop)
    }
    pub fn remove_token(&self, user: &str, id: &str) -> Outcome<bool> {
        Ok(self.execute("DELETE FROM mcp_tokens WHERE user_id = ? AND id = ?", [user, id])? > 0)
    }
}
