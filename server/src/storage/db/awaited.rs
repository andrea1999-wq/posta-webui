//! Messages one is waiting an answer to. What they say is encrypted; the Message-ID isn't, as for the followed ones.
use super::*;

/// Kept at most, per mailbox, and for how long after the time has passed.
const MAX_AWAITED: i64 = 500;
const LATE_FOR: i64 = 90 * 86_400_000;

#[derive(Clone, Debug)]
pub struct Awaited {
    pub id: String,
    pub user: String,
    pub account: String,
    pub message: String,
    pub due: i64,
    pub late: bool,
    /** Subject, recipients, when it left. */
    pub data: serde_json::Value,
}

impl Database {
    fn awaited_where(&self, how: &str, p: impl rusqlite::Params) -> Outcome<Vec<Awaited>> {
        self.listing(&format!("SELECT w.id, a.user_id, w.account_id, w.message_id, w.due, w.late, w.data FROM awaited w JOIN accounts a ON a.id = w.account_id WHERE {how}"), p, |r| {
            let id: String = r.get(0)?;
            let data = crypto::decrypt(&self.keys.credentials, &r.get::<_, Vec<u8>>(6)?, &format!("awaited:{id}"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            Ok(Awaited {
                user: r.get(1)?,
                account: r.get(2)?,
                message: r.get(3)?,
                due: r.get(4)?,
                late: r.get(5)?,
                data,
                id,
            })
        })
    }
    pub fn await_answer(&self, account: &str, message: &str, due: i64, data: &serde_json::Value) -> Outcome<()> {
        let id = crypto::new_id();
        let b = crypto::encrypt(&self.keys.credentials, data.to_string().as_bytes(), &format!("awaited:{id}"));
        self.execute("INSERT INTO awaited VALUES (?1, ?2, ?3, ?4, 0, ?5)", params![id, account, message, due, b])?;
        self.execute(
            "DELETE FROM awaited WHERE (late = 1 AND due < ?1) OR (account_id = ?2 AND id NOT IN (SELECT id FROM awaited WHERE account_id = ?2 ORDER BY due DESC LIMIT ?3))",
            params![right_now() - LATE_FOR, account, MAX_AWAITED],
        )
        .map(drop)
    }
    /// Those whose time has passed first, then by when it will.
    pub fn awaited(&self, user: &str) -> Outcome<Vec<Awaited>> {
        self.awaited_where("a.user_id = ? ORDER BY w.late DESC, w.due", [user])
    }
    pub fn awaited_in(&self, account: &str) -> Outcome<Vec<Awaited>> {
        self.awaited_where("w.account_id = ? ORDER BY w.due", [account])
    }
    pub fn awaited_due(&self, now: i64) -> Outcome<Vec<Awaited>> {
        self.awaited_where("w.late = 0 AND w.due <= ? ORDER BY w.due LIMIT 50", [now])
    }
    pub fn next_awaited(&self) -> Outcome<Option<i64>> {
        Ok(self.db().one("SELECT MIN(due) FROM awaited WHERE late = 0", [], |r| r.get(0))?)
    }
    pub fn awaited_late(&self, id: &str) -> Outcome<bool> {
        Ok(self.execute("UPDATE awaited SET late = 1 WHERE id = ? AND late = 0", [id])? > 0)
    }
    /// Asked again later, whether its time had passed or not.
    pub fn await_until(&self, id: &str, due: i64) -> Outcome<bool> {
        Ok(self.execute("UPDATE awaited SET due = ?2, late = 0 WHERE id = ?1", params![id, due])? > 0)
    }
    pub fn stop_awaiting(&self, id: &str) -> Outcome<bool> {
        Ok(self.execute("DELETE FROM awaited WHERE id = ?", [id])? > 0)
    }
    /// It never left.
    pub fn never_left(&self, account: &str, message: &str) -> Outcome<()> {
        self.execute("DELETE FROM awaited WHERE account_id = ? AND message_id = ?", [account, message]).map(drop)
    }
}
