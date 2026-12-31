//! Users, their preferences and the second factor.
use super::*;

impl Database {
    /// Nothing if the name is already taken. The first one owns the server.
    pub fn create_user(&self, username: &str, hash: Option<&str>) -> Outcome<Option<String>> {
        let id = crypto::new_id();
        let n =
            self.execute("INSERT INTO users (id, username, password_hash, created_at, role) SELECT ?1, ?2, ?3, ?4, CASE WHEN EXISTS (SELECT 1 FROM users) THEN 'user' ELSE 'owner' END WHERE true ON CONFLICT DO NOTHING", params![id, username, hash, right_now()])?;
        Ok((n > 0).then_some(id))
    }
    pub fn user(&self, id: &str) -> Outcome<Option<User>> {
        Ok(self
            .db()
            .one("SELECT id, username, preferences, totp_attivo, lingua FROM users WHERE id = ?", [id], |r| {
                Ok(User {
                    id: r.get(0)?,
                    username: r.get(1)?,
                    preferences: {
                        let mut p: Preferences = serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or_default();
                        p.calendar_alerts.get_or_insert_default();
                        p
                    },
                    totp: r.get(3)?,
                    language: Language::from(&r.get::<_, String>(4)?).unwrap_or_default(),
                })
            })
            .optional()?)
    }
    pub fn language(&self, id: &str) -> Language {
        self.user(id).ok().flatten().map_or_else(Language::default, |u| u.language)
    }
    pub fn save_language(&self, id: &str, l: Language) -> Outcome<()> {
        self.execute("UPDATE users SET lingua = ? WHERE id = ?", [l.short_code(), id]).map(drop)
    }
    pub fn user_by_name(&self, username: &str) -> Outcome<Option<(String, Option<String>)>> {
        Ok(self
            .db()
            .one("SELECT id, password_hash FROM users WHERE username = ?", [username], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?)
    }
    pub fn how_many_users(&self) -> Outcome<i64> {
        Ok(self.db().one("SELECT COUNT(*) FROM users", [], |r| r.get(0))?)
    }
    pub fn user_hash(&self, id: &str) -> Outcome<Option<String>> {
        Ok(self.db().one("SELECT password_hash FROM users WHERE id = ?", [id], |r| r.get(0)).optional()?.flatten())
    }
    pub fn change_password(&self, id: &str, hash: &str) -> Outcome<()> {
        self.execute("UPDATE users SET password_hash = ? WHERE id = ?", params![hash, id]).map(drop)
    }
    pub fn save_preferences(&self, id: &str, p: &Preferences) -> Outcome<()> {
        self.execute(
            "UPDATE users SET preferences = ? WHERE id = ?",
            params![serde_json::to_string(p).unwrap_or_default(), id],
        )
        .map(drop)
    }

    pub fn prepare_totp(&self, id: &str, secret: &[u8]) -> Outcome<()> {
        let s = crypto::encrypt(&self.keys.credentials, secret, &format!("totp:{id}"));
        self.execute("UPDATE users SET totp = ?, totp_ultimo = 0 WHERE id = ? AND totp_attivo = 0", params![s, id])
            .map(drop)
    }
    /// Secret and last step used.
    pub fn totp(&self, id: &str) -> Outcome<Option<(Vec<u8>, i64)>> {
        let r: Option<(Option<Vec<u8>>, i64)> = self
            .db()
            .one("SELECT totp, totp_ultimo FROM users WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        match r {
            Some((Some(s), u)) => Ok(Some((crypto::decrypt(&self.keys.credentials, &s, &format!("totp:{id}"))?, u))),
            _ => Ok(None),
        }
    }
    /// Marks the step as used; false if another request has used it meanwhile.
    pub fn use_totp(&self, id: &str, step: i64) -> Outcome<bool> {
        Ok(self
            .execute("UPDATE users SET totp_ultimo = ? WHERE id = ? AND totp_ultimo < ?", params![step, id, step])?
            > 0)
    }
    pub fn enable_totp(&self, id: &str, codes: &[Vec<u8>]) -> Outcome<()> {
        let mut db = self.db();
        let t = db.transaction()?;
        t.run("UPDATE users SET totp_attivo = 1 WHERE id = ?", [id])?;
        t.run("DELETE FROM recovery_codes WHERE user_id = ?", [id])?;
        for c in codes {
            t.run("INSERT INTO recovery_codes VALUES (?,?)", params![id, c])?;
        }
        Ok(t.commit()?)
    }
    pub fn disable_totp(&self, id: &str) -> Outcome<()> {
        self.execute("UPDATE users SET totp = NULL, totp_attivo = 0, totp_ultimo = 0 WHERE id = ?", [id])?;
        self.execute("DELETE FROM recovery_codes WHERE user_id = ?", [id]).map(drop)
    }
    pub fn use_recovery(&self, id: &str, hash: &[u8]) -> Outcome<bool> {
        Ok(self.execute("DELETE FROM recovery_codes WHERE user_id = ? AND hash = ?", params![id, hash])? > 0)
    }
    pub fn recoveries_left(&self, id: &str) -> Outcome<i64> {
        Ok(self.db().one("SELECT COUNT(*) FROM recovery_codes WHERE user_id = ?", [id], |r| r.get(0))?)
    }
}
