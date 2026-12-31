//! Openings of sent messages.
use super::*;

impl Database {
    /// `leaves_at`: when it should leave; `mark_left` says when it really does.
    pub fn track(&self, user: &str, mailbox: &str, marker: &str, message: &str, leaves_at: i64) -> Outcome<()> {
        self.execute(
            "INSERT INTO tracked (token, user_id, account_id, message_id, created_at, left_at) VALUES (?,?,?,?,?,?)",
            params![marker, user, mailbox, message, right_now(), leaves_at],
        )?;
        self.execute(
            "DELETE FROM tracked WHERE created_at < ?1 OR (user_id = ?2 AND token NOT IN (SELECT token FROM tracked WHERE user_id = ?2 ORDER BY created_at DESC LIMIT ?3))",
            params![right_now() - TRACKED_LIFETIME, user, MAX_TRACKED],
        )
        .map(drop)
    }
    /// Subject and recipients of a followed message, to list it without asking the mail server.
    pub fn describe_trace(&self, user: &str, mailbox: &str, message: &str, v: &serde_json::Value) -> Outcome<()> {
        let s = crypto::encrypt(
            &self.keys.credentials,
            v.to_string().as_bytes(),
            &format!("tracciato:{mailbox}:{message}"),
        );
        self.execute(
            "UPDATE tracked SET detail = ? WHERE user_id = ? AND account_id = ? AND message_id = ?",
            params![s, user, mailbox, message],
        )
        .map(drop)
    }
    pub fn mark_left(&self, user: &str, mailbox: &str, message: &str) -> Outcome<()> {
        self.execute(
            "UPDATE tracked SET left_at = ? WHERE user_id = ? AND account_id = ? AND message_id = ?",
            params![right_now(), user, mailbox, message],
        )
        .map(drop)
    }
    /// It never left: the choice is remembered, but there's nothing to wait for.
    pub fn withdraw_trace(&self, user: &str, mailbox: &str, message: &str) -> Outcome<()> {
        self.execute(
            "UPDATE tracked SET cancelled = 1 WHERE user_id = ? AND account_id = ? AND message_id = ?",
            [user, mailbox, message],
        )
        .map(drop)
    }
    /// The followed messages, newest first: mailbox, Message-ID, when written, what is known about it, openings.
    pub fn tracked(
        &self,
        user: &str,
    ) -> Outcome<Vec<(String, String, i64, Option<serde_json::Value>, serde_json::Value)>> {
        self.listing("SELECT account_id, message_id, created_at, detail, opens, first_open, last_open, auto_opens > 0 FROM tracked WHERE user_id = ? AND cancelled = 0 ORDER BY created_at DESC, rowid DESC LIMIT 500", [user], |r| {
            let (c, m): (String, String) = (r.get(0)?, r.get(1)?);
            let d = r
                .get::<_, Option<Vec<u8>>>(3)?
                .and_then(|b| crypto::decrypt(&self.keys.credentials, &b, &format!("tracciato:{c}:{m}")).ok())
                .and_then(|b| serde_json::from_slice(&b).ok());
            Ok((
                c,
                m,
                r.get(2)?,
                d,
                serde_json::json!({
                    "opens": r.get::<_,
                    i64>(4)?,
                    "first": r.get::<_,
                    Option<i64>>(5)?.map(iso),
                    "last": r.get::<_,
                    Option<i64>>(6)?.map(iso),
                    "auto": r.get::<_,
                    bool>(7)?,
                }),
            ))
        })
    }
    /// Its pixel becomes one like any other: later openings aren't recorded or announced.
    pub fn forget_tracked(&self, user: &str, mailbox: &str, message: &str) -> Outcome<bool> {
        Ok(self.execute(
            "DELETE FROM tracked WHERE user_id = ? AND account_id = ? AND message_id = ?",
            [user, mailbox, message],
        )? > 0)
    }
    /// Whose message it is: user, mailbox, Message-ID. `by_itself`: whether, that long after leaving, a program asked and not a person.
    pub fn mark_opening(
        &self,
        marker: &str,
        by_itself: impl Fn(i64) -> bool,
    ) -> Outcome<Option<(String, String, String)>> {
        let now = right_now();
        let Some((departed, bait)) = self
            .listing("SELECT coalesce(left_at, created_at), trap_at FROM tracked WHERE token = ?", [marker], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?))
            })?
            .pop()
        else {
            return Ok(None);
        };
        let sql = if by_itself(now - departed) || bait.is_some_and(|t| now - t < AFTER_BAIT) {
            "UPDATE tracked SET auto_opens = auto_opens + 1 WHERE token = ?1 AND ?2 > 0 AND ?3 > 0 RETURNING user_id, account_id, message_id"
        }
        // On the right of the "=" there are the values of before.
        else {
            "UPDATE tracked SET opens = opens + (last_open IS NULL OR last_open < ?2 - ?3), counted_at = iif(last_open IS NULL OR last_open < ?2 - ?3, ?2, counted_at), prev_open = iif(last_open IS NULL OR last_open < ?2 - ?3, last_open, prev_open),
                first_open = coalesce(first_open, ?2), last_open = ?2 WHERE token = ?1 RETURNING user_id, account_id, message_id"
        };
        Ok(self.listing(sql, params![marker, now, SAME_OPENING], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.pop())
    }
    /// Something followed the link nobody can press: a program is looking at the message, and the opening it has just caused wasn't one.
    pub fn mark_bait(&self, marker: &str) -> Outcome<Option<(String, String, String)>> {
        Ok(self.listing("UPDATE tracked SET trap_at = ?2, auto_opens = auto_opens + 1, counted_at = NULL, opens = opens - (coalesce(counted_at, 0) > ?2 - ?3),
                first_open = iif(coalesce(counted_at, 0) > ?2 - ?3 AND opens <= 1, NULL, first_open), last_open = iif(coalesce(counted_at, 0) > ?2 - ?3, prev_open, last_open)
                WHERE token = ?1 RETURNING user_id, account_id, message_id", params![marker, right_now(), AFTER_BAIT], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.pop())
    }
    /// Nothing if it wasn't asked for on that message.
    pub fn openings_of(&self, user: &str, mailbox: &str, message: &str) -> Outcome<Option<serde_json::Value>> {
        Ok(self
            .listing("SELECT opens, first_open, last_open, auto_opens > 0 FROM tracked WHERE user_id = ? AND account_id = ? AND message_id = ?", [user, mailbox, message], |r| {
                Ok(serde_json::json!({
                    "opens": r.get::<_,
                    i64>(0)?,
                    "first": r.get::<_,
                    Option<i64>>(1)?.map(iso),
                    "last": r.get::<_,
                    Option<i64>>(2)?.map(iso),
                    "auto": r.get::<_,
                    bool>(3)?,
                }))
            })?
            .pop())
    }
}
