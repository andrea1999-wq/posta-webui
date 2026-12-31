//! Snoozed, outgoing and unfinished messages.
use super::*;

impl Database {
    pub fn snooze(&self, mailbox: &str, folder: &str, validity: &str, uids: &[u32], until: i64) -> Outcome<()> {
        for u in uids {
            self.execute(
                "INSERT INTO snoozes VALUES (?,?,?,?,?) ON CONFLICT DO UPDATE SET until = excluded.until",
                params![mailbox, folder, validity, u, until],
            )?;
        }
        Ok(())
    }
    pub fn snoozed(&self, mailbox: &str, folder: &str, validity: &str) -> Outcome<HashMap<u32, i64>> {
        Ok(self
            .listing(
                "SELECT uid, until FROM snoozes WHERE account_id = ? AND folder = ? AND uid_validity = ?",
                [mailbox, folder, validity],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?
            .into_iter()
            .collect())
    }
    pub fn remove_snoozed(&self, mailbox: &str, folder: &str, validity: &str, uids: &[u32]) -> Outcome<()> {
        for u in uids {
            self.execute(
                "DELETE FROM snoozes WHERE account_id = ? AND folder = ? AND uid_validity = ? AND uid = ?",
                params![mailbox, folder, validity, u],
            )?;
        }
        Ok(())
    }
    pub fn due_snoozed(&self, now: i64) -> Outcome<Vec<Suspended>> {
        self.listing("SELECT a.user_id, s.account_id, s.folder, s.uid_validity, s.uid FROM snoozes s JOIN accounts a ON a.id = s.account_id WHERE s.until <= ? ORDER BY s.until LIMIT 500", [now], |r| {
            Ok(Suspended {
                user_id: r.get(0)?,
                account_id: r.get(1)?,
                folder: r.get(2)?,
                uid_validity: r.get(3)?,
                uid: r.get(4)?,
            })
        })
    }
    pub fn next_snoozed(&self) -> Outcome<Option<i64>> {
        Ok(self.db().one("SELECT MIN(until) FROM snoozes", [], |r| r.get(0))?)
    }

    pub(super) const OUTGOING: &str = "SELECT o.id, a.user_id, o.account_id, o.due, o.state, o.scheduled, o.attempts, o.error, o.sealed FROM outbox o JOIN accounts a ON a.id = o.account_id";
    pub(super) fn outgoing_row(r: &Row) -> rusqlite::Result<Outgoing> {
        Ok(Outgoing {
            id: r.get(0)?,
            user_id: r.get(1)?,
            account_id: r.get(2)?,
            due: r.get(3)?,
            state: r.get(4)?,
            scheduled: r.get(5)?,
            attempts: r.get(6)?,
            error: r.get(7)?,
            sealed: r.get(8)?,
        })
    }
    /// Nothing if the user already has too many. Count and insert are a single command: two simultaneous requests can't exceed the limit.
    pub fn enqueue(
        &self,
        mailbox: &str,
        when: i64,
        scheduled: bool,
        content: &[u8],
        recipients: usize,
    ) -> Outcome<Option<String>> {
        self.put_outgoing(mailbox, when, scheduled, content, recipients, "waiting", MAX_OUTGOING)
    }
    /// A message leaving right away, while the user waits. Born `sending`: if the server stops something is known about it, but it doesn't leave again by itself.
    pub fn enqueue_now(&self, mailbox: &str, content: &[u8], recipients: usize) -> Outcome<Option<String>> {
        self.put_outgoing(mailbox, right_now(), false, content, recipients, "sending", i64::MAX)
    }
    /// The day's count and the message go in together, or not at all.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn put_outgoing(
        &self,
        mailbox: &str,
        when: i64,
        scheduled: bool,
        content: &[u8],
        recipients: usize,
        state: &str,
        maximum: i64,
    ) -> Outcome<Option<String>> {
        let id = crypto::new_id();
        let s = crypto::encrypt(&self.keys.outgoing, content, &format!("uscita:{id}"));
        let quota = self.send_quota(mailbox)?;
        let mut db = self.db();
        let t = db.transaction()?;
        let n = t.run("INSERT INTO outbox (id, account_id, due, state, scheduled, sealed, created_at, recipients) SELECT ?1,?2,?3,?4,?5,?6,?7,?9
            WHERE (SELECT count(*) FROM outbox o JOIN accounts a ON a.id = o.account_id WHERE o.state != 'sent' AND a.user_id = (SELECT user_id FROM accounts WHERE id = ?2)) < ?8",
            params![id, mailbox, when, state, scheduled, s, right_now(), maximum, recipients as i64])?;
        if n == 0 {
            return Ok(None);
        }
        if let Some((user, max)) = quota {
            crate::users::count_send(&t, &user, max, recipients as i64)?
        }
        t.commit()?;
        Ok(Some(id))
    }
    pub fn open_outgoing(&self, u: &Outgoing) -> Outcome<Vec<u8>> {
        crypto::decrypt(&self.keys.outgoing, &u.sealed, &format!("uscita:{}", u.id))
    }
    /// The data went back in time (copy restored, update cancelled): what was waiting to leave
    /// may have left after the copy, so it doesn't leave again by itself. `include_all`: also what was scheduled for later.
    pub fn outgoing_after_return(&self, why: fn() -> String, include_all: bool) -> Outcome<usize> {
        self.mark_uncertain(why, |reason, copy, l| {
            self.execute(
                "UPDATE outbox SET state = 'failed', error = ?1 WHERE state = 'waiting' AND (?2 OR due <= ?3) AND account_id IN (SELECT a.id FROM accounts a JOIN users u ON u.id = a.user_id WHERE a.append_sent = ?4 AND u.lingua = ?5)",
                params![reason, include_all, right_now(), copy, l],
            )
        })
    }
    /// The reason written next to a message whose sending is uncertain, in each user's language.
    pub(super) fn mark_uncertain(
        &self,
        why: fn() -> String,
        mark: impl Fn(String, bool, &str) -> Outcome<usize>,
    ) -> Outcome<usize> {
        let mut n = 0;
        for l in LANGUAGES {
            for copy in [true, false] {
                n += mark(
                    language::sync_scope(l, || format!("{} {}", why(), crate::compose::uncertain_text(copy))),
                    copy,
                    l.short_code(),
                )?;
            }
        }
        Ok(n)
    }

    /// The text being written, encrypted: if the window closes suddenly we resume from here.
    pub fn save_half_done(&self, user: &str, id: &str, content: &[u8]) -> Outcome<()> {
        let s = crypto::encrypt(&self.keys.drafts, content, &format!("bozza:{user}:{id}"));
        self.execute("INSERT INTO autosaves VALUES (?,?,?,?) ON CONFLICT DO UPDATE SET updated_at = excluded.updated_at, sealed = excluded.sealed", params![user, id, right_now(), s])?;
        self.execute(
            "DELETE FROM autosaves WHERE updated_at < ?1 OR (user_id = ?2 AND id NOT IN (SELECT id FROM autosaves WHERE user_id = ?2 ORDER BY updated_at DESC LIMIT ?3))",
            params![right_now() - SAVED_LIFETIME, user, MAX_SAVED],
        )
        .map(drop)
    }
    /// Id, time and content, newest first.
    pub fn half_done(&self, user: &str) -> Outcome<Vec<(String, i64, Vec<u8>)>> {
        self.listing(
            "SELECT id, updated_at, sealed FROM autosaves WHERE user_id = ? AND updated_at >= ? ORDER BY updated_at DESC",
            params![user, right_now() - SAVED_LIFETIME],
            |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get::<_, Vec<u8>>(2)?)),
        )?
        .into_iter()
        .map(|(id, t, s)| {
            let c = crypto::decrypt(&self.keys.drafts, &s, &format!("bozza:{user}:{id}"))?;
            Ok((id, t, c))
        })
        .collect()
    }
    pub fn remove_half_done(&self, user: &str, id: &str) -> Outcome<()> {
        self.execute("DELETE FROM autosaves WHERE user_id = ? AND id = ?", [user, id]).map(drop)
    }

    pub fn outgoing(&self, user: &str) -> Outcome<Vec<Outgoing>> {
        self.listing(&format!("{} WHERE a.user_id = ? ORDER BY o.due", Self::OUTGOING), [user], Self::outgoing_row)
    }
    pub fn one_outgoing(&self, id: &str) -> Outcome<Option<Outgoing>> {
        Ok(self.listing(&format!("{} WHERE o.id = ?", Self::OUTGOING), [id], Self::outgoing_row)?.pop())
    }
    pub fn how_many_outgoing(&self, user: &str, mailbox: &str) -> Outcome<i64> {
        Ok(self.db().one(
            "SELECT count(*) FROM outbox o JOIN accounts a ON a.id = o.account_id WHERE a.user_id = ? AND a.id = ?",
            [user, mailbox],
            |r| r.get(0),
        )?)
    }
    /// To be sent (`waiting`) or already sent but missing the copy in Sent (`sent`). Only the ids: messages are read one at a time.
    pub fn outgoing_expired(&self, now: i64) -> Outcome<Vec<String>> {
        self.listing(
            "SELECT id FROM outbox WHERE state IN ('waiting', 'sent') AND due <= ? ORDER BY due LIMIT 20",
            [now],
            |r| r.get(0),
        )
    }
    pub fn next_outgoing(&self) -> Outcome<Option<i64>> {
        Ok(self.db().one("SELECT MIN(due) FROM outbox WHERE state IN ('waiting', 'sent')", [], |r| r.get(0))?)
    }
    /// Moves from one state to another only if nobody changed it meanwhile: that's what prevents
    /// cancelling a message already leaving or sending it twice.
    pub fn outgoing_state(
        &self,
        id: &str,
        from: &str,
        a: &str,
        when: Option<i64>,
        error: Option<&str>,
    ) -> Outcome<bool> {
        Ok(self.execute("UPDATE outbox SET state = ?3, due = COALESCE(?4, due), error = ?5, attempts = attempts + (?3 IN ('sending', 'saving')) WHERE id = ?1 AND state = ?2", params![id, from, a, when, error])? > 0)
    }
    pub fn remove_outgoing(&self, id: &str) -> Outcome<()> {
        self.execute("DELETE FROM outbox WHERE id = ?", [id]).map(drop)
    }
    /// The message has left but still has to be copied to Sent: from here it can no longer be sent. We keep what
    /// really left, so the copy is identical even if saved hours later.
    pub fn mark_sent(&self, id: &str, content: &[u8]) -> Outcome<()> {
        let s = crypto::encrypt(&self.keys.outgoing, content, &format!("uscita:{id}"));
        self.execute(
            "UPDATE outbox SET state = 'saving', attempts = 1, error = NULL, due = ?2, sealed = ?3 WHERE id = ?1",
            params![id, right_now(), s],
        )
        .map(drop)
    }
    /// At startup: if the server stopped during a send we don't know whether it left, so no retry. A copy to
    /// Sent left halfway is resumed instead.
    pub fn outgoing_interrupted(&self) -> Outcome<usize> {
        self.execute("UPDATE outbox SET state = 'sent', due = ? WHERE state = 'saving'", [right_now()])?;
        self.mark_uncertain(
            || tr!("Il server si è fermato durante l'invio."),
            |reason, copy, l| {
                self.execute("UPDATE outbox SET state = 'failed', error = ?1 WHERE state = 'sending' AND account_id IN (SELECT a.id FROM accounts a JOIN users u ON u.id = a.user_id WHERE a.append_sent = ?2 AND u.lingua = ?3)", params![reason, copy, l])
            },
        )
    }
}
