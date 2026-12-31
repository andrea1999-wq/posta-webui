//! What the spam filter and the reading habits have learnt.
use super::*;

impl Database {
    pub fn keys(&self) -> &Keys {
        &self.keys
    }
    /// False if this message was already known. The total number of messages is stored under the empty word.
    pub fn spam_learn(
        &self,
        user: &str,
        message: &[u8],
        words: &[Vec<u8>],
        sender: Option<&Vec<u8>>,
        spam: bool,
        by_hand: bool,
    ) -> Outcome<bool> {
        let mut db = self.db();
        let t = db.transaction()?;
        let now = right_now();
        if let Some(m) = sender {
            t.run("INSERT INTO spam_senders VALUES (?,?,?,?) ON CONFLICT DO UPDATE SET spam = excluded.spam, at = excluded.at", params![user, m, spam, now])?;
        }
        let before: Option<bool> = t
            .one("SELECT spam FROM spam_messages WHERE user_id = ? AND message = ?", params![user, message], |r| {
                r.get(0)
            })
            .optional()?;
        let new = before.is_none() || by_hand && before != Some(spam);
        if new {
            let (s, b) = (i64::from(spam), i64::from(!spam));
            // If the user changed their mind, what was learnt is removed from the other side.
            let (remove_s, remove_b) = if before.is_some() { (b, s) } else { (0, 0) };
            let mut q = t.prepare_cached("INSERT INTO spam_words VALUES (?1,?2,?3,?4) ON CONFLICT DO UPDATE SET spam = max(0, spam + ?3 - ?5), ham = max(0, ham + ?4 - ?6)")?;
            for p in words.iter().map(Vec::as_slice).chain([&[][..]]) {
                q.execute(params![user, p, s, b, remove_s, remove_b])?;
            }
        }
        if new || by_hand {
            t.run("INSERT INTO spam_messages VALUES (?,?,?,?,?) ON CONFLICT DO UPDATE SET spam = excluded.spam, by_hand = excluded.by_hand, at = excluded.at", params![user, message, spam, by_hand, now])?;
        }
        let count = |table: &str| {
            t.one(&format!("SELECT COUNT(*) FROM {table} WHERE user_id = ?"), [user], |r| r.get::<_, i64>(0))
        };
        if count("spam_words")? > MAX_WORDS {
            t.run("DELETE FROM spam_words WHERE user_id = ? AND spam + ham <= 1 AND word <> x''", [user])?;
        }
        for (table, key) in [("spam_messages", "message"), ("spam_senders", "sender")] {
            if count(table)? > MAX_LEARNED {
                t.run(&format!("DELETE FROM {table} WHERE user_id = ?1 AND {key} IN (SELECT {key} FROM {table} WHERE user_id = ?1 ORDER BY at LIMIT ?2)"), params![user, MAX_LEARNED / 10])?;
            }
        }
        t.commit()?;
        Ok(new)
    }
    /// (spam, good) of each known word, and of all learnt messages.
    pub fn spam_weights<'a>(
        &self,
        user: &str,
        words: impl Iterator<Item = &'a Vec<u8>>,
    ) -> Outcome<(HashMap<Vec<u8>, (i64, i64)>, (i64, i64))> {
        let totals = self.spam_counts(user)?;
        let mut o = HashMap::new();
        if totals.0 == 0 || totals.1 == 0 {
            return Ok((o, totals));
        }
        let db = self.db();
        let mut q = db.prepare_cached("SELECT spam, ham FROM spam_words WHERE user_id = ? AND word = ?")?;
        for p in words {
            if let Some(x) = q.query_row(params![user, p], |r| Ok((r.get(0)?, r.get(1)?))).optional()? {
                o.insert(p.clone(), x);
            }
        }
        Ok((o, totals))
    }
    pub fn spam_counts(&self, user: &str) -> Outcome<(i64, i64)> {
        Ok(self
            .db()
            .one("SELECT spam, ham FROM spam_words WHERE user_id = ? AND word = x''", [user], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
            .unwrap_or_default())
    }
    pub(super) fn spam_yes_or_no<'a>(
        &self,
        sql: &str,
        user: &str,
        l: impl Iterator<Item = &'a Vec<u8>>,
    ) -> Outcome<HashMap<Vec<u8>, bool>> {
        let db = self.db();
        let mut q = db.prepare_cached(sql)?;
        let mut o = HashMap::new();
        for x in l {
            if let Some(s) = q.query_row(params![user, x], |r| r.get(0)).optional()? {
                o.insert(x.clone(), s);
            }
        }
        Ok(o)
    }
    /// Only what the user said, not examples picked up automatically.
    pub fn spam_told<'a>(&self, user: &str, l: impl Iterator<Item = &'a Vec<u8>>) -> Outcome<HashMap<Vec<u8>, bool>> {
        self.spam_yes_or_no("SELECT spam FROM spam_messages WHERE user_id = ? AND message = ? AND by_hand = 1", user, l)
    }
    pub fn spam_senders<'a>(
        &self,
        user: &str,
        l: impl Iterator<Item = &'a Vec<u8>>,
    ) -> Outcome<HashMap<Vec<u8>, bool>> {
        self.spam_yes_or_no("SELECT spam FROM spam_senders WHERE user_id = ? AND sender = ?", user, l)
    }
    pub fn spam_forget(&self, user: &str) -> Outcome<()> {
        for t in ["spam_words", "spam_messages", "spam_senders"] {
            self.execute(&format!("DELETE FROM {t} WHERE user_id = ?"), [user])?;
        }
        Ok(())
    }
    /// Whether this message was opened or ignored, if already counted.
    pub fn habit(&self, user: &str, message: &[u8]) -> Outcome<Option<bool>> {
        Ok(self
            .db()
            .one("SELECT opened FROM habit_messages WHERE user_id = ? AND message = ?", params![user, message], |r| {
                r.get(0)
            })
            .optional()?)
    }
    /// Totals are stored under the empty word. Something ignored and then opened changes side; never the other way round.
    pub fn learn_habit(&self, user: &str, message: &[u8], words: &[Vec<u8>], is_open: bool) -> Outcome<bool> {
        let mut db = self.db();
        let t = db.transaction()?;
        let before: Option<bool> = t
            .one("SELECT opened FROM habit_messages WHERE user_id = ? AND message = ?", params![user, message], |r| {
                r.get(0)
            })
            .optional()?;
        if before.is_some_and(|p| p || !is_open) {
            return Ok(false);
        }
        {
            let mut q = t.prepare_cached("INSERT INTO habit_words VALUES (?1,?2,?3,?4) ON CONFLICT DO UPDATE SET opened = opened + ?3, ignored = max(0, ignored + ?4 - ?5)")?;
            for p in words.iter().map(Vec::as_slice).chain([&[][..]]) {
                q.execute(params![user, p, i64::from(is_open), i64::from(!is_open), i64::from(before.is_some())])?;
            }
        }
        t.run("INSERT INTO habit_messages VALUES (?,?,?,?) ON CONFLICT DO UPDATE SET opened = excluded.opened, at = excluded.at", params![user, message, is_open, right_now()])?;
        let count = |table: &str| {
            t.one(&format!("SELECT COUNT(*) FROM {table} WHERE user_id = ?"), [user], |r| r.get::<_, i64>(0))
        };
        if count("habit_words")? > MAX_WORDS {
            t.run("DELETE FROM habit_words WHERE user_id = ? AND opened + ignored <= 1 AND word <> x''", [user])?;
        }
        if count("habit_messages")? > MAX_LEARNED {
            t.run("DELETE FROM habit_messages WHERE user_id = ?1 AND message IN (SELECT message FROM habit_messages WHERE user_id = ?1 ORDER BY at LIMIT ?2)", params![user, MAX_LEARNED / 10])?;
        }
        t.commit()?;
        Ok(true)
    }
    /// (opened, ignored) of each known word, and of all messages counted.
    pub fn habits<'a>(
        &self,
        user: &str,
        words: impl Iterator<Item = &'a Vec<u8>>,
    ) -> Outcome<(HashMap<Vec<u8>, (i64, i64)>, (i64, i64))> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT opened, ignored FROM habit_words WHERE user_id = ? AND word = ?")?;
        let mut one = |p: &[u8]| q.query_row(params![user, p], |r| Ok((r.get(0)?, r.get(1)?))).optional();
        let totals = one(&[])?.unwrap_or_default();
        let mut o = HashMap::new();
        for p in words {
            if let Some(x) = one(p)? {
                o.insert(p.clone(), x);
            }
        }
        Ok((o, totals))
    }

    pub fn mark_unsubscription(&self, user: &str, mailbox: &str, address: &str) -> Outcome<()> {
        self.execute(
            "INSERT INTO unsubscriptions VALUES (?,?,?,?) ON CONFLICT (account_id, address) DO UPDATE SET at = excluded.at",
            params![user, mailbox, address.to_lowercase(), right_now()],
        )
        .map(drop)
    }
}
