//! Mailboxes, with their passwords encrypted.
use super::*;

impl Database {
    pub(super) fn context(u: &str, a: &str, kind: &str) -> String {
        format!("casella:{u}:{a}:{kind}")
    }
    pub(super) const MAILBOX: &str = "SELECT id, name, display_name, email, color, imap, smtp, append_sent, imap_password, smtp_password, oauth FROM accounts WHERE user_id = ?";
    pub(super) fn mailbox_row(r: &Row) -> rusqlite::Result<(Account, Vec<u8>, Vec<u8>)> {
        let server = |i: usize| -> rusqlite::Result<Server> {
            serde_json::from_str(&r.get::<_, String>(i)?)
                .map_err(|e| rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e)))
        };
        Ok((
            Account {
                id: r.get(0)?,
                name: r.get(1)?,
                display_name: r.get(2)?,
                email: r.get(3)?,
                color: r.get(4)?,
                imap: server(5)?,
                smtp: server(6)?,
                append_sent: r.get(7)?,
                oauth: r.get::<_, Option<String>>(10)?.as_deref().and_then(Provider::from),
            },
            r.get(8)?,
            r.get(9)?,
        ))
    }
    /// Without passwords.
    pub fn mailboxes(&self, user: &str) -> Outcome<Vec<Account>> {
        self.listing(&format!("{} ORDER BY position, created_at", Self::MAILBOX), [user], |r| {
            Ok(Self::mailbox_row(r)?.0)
        })
    }
    /// The mailboxes meant by "casella:…" in a search.
    pub fn mailboxes_only(&self, user: &str, names: &[String]) -> Outcome<std::collections::HashSet<String>> {
        let l = self.mailboxes(user)?;
        Ok(crate::query::matching_mailboxes(
            names,
            &l.iter().map(|c| (c.id.as_str(), c.email.as_str(), c.name.as_str())).collect::<Vec<_>>(),
        ))
    }
    /// (user, mailbox) of the whole server.
    pub fn all_mailboxes(&self) -> Outcome<Vec<(String, String)>> {
        self.listing("SELECT user_id, id FROM accounts ORDER BY user_id, position, created_at", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
    }
    pub fn must_own(&self, user: &str, mailbox: &str) -> Outcome<()> {
        let c: bool = self.db().one(
            "SELECT EXISTS(SELECT 1 FROM accounts WHERE user_id = ? AND id = ?)",
            [user, mailbox],
            |r| r.get(0),
        )?;
        c.then_some(()).ok_or_else(|| AppError::Missing(tr!("Casella non trovata")))
    }
    /// Passwords in clear, without the app of Google or Microsoft: enough to know they can be read, not to connect.
    pub(super) fn mailbox_in_clear(&self, user: &str, id: &str) -> Outcome<Account> {
        let r = self.db().one(&format!("{} AND id = ?", Self::MAILBOX), [user, id], Self::mailbox_row).optional()?;
        let (mut a, i, s) = r.ok_or_else(|| AppError::Missing(tr!("Casella non trovata")))?;
        let open = |b: &[u8], t| {
            crypto::decrypt(&self.keys.credentials, b, &Self::context(user, id, t))
                .map(|v| String::from_utf8_lossy(&v).into_owned())
        };
        a.imap.password = open(&i, "imap")?;
        a.smtp.password = open(&s, "smtp")?;
        Ok(a)
    }
    /// With passwords in clear: only for connecting.
    pub fn mailbox(&self, user: &str, id: &str) -> Outcome<Account> {
        let mut a = self.mailbox_in_clear(user, id)?;
        if let Some(who) = a.oauth {
            let mut c = self.client(who)?;
            let (db, keys, u, k) = (self.db.clone(), self.keys.clone(), user.to_string(), id.to_string());
            c.save = Some(Arc::new(move |old, new| {
                let outcome = (|| -> Outcome<()> {
                    let db = db.lock().unwrap_or_else(|e| e.into_inner());
                    let c: Option<Vec<u8>> = db
                        .one(
                            "SELECT imap_password FROM accounts WHERE user_id = ? AND id = ? AND oauth = ?",
                            [&u, &k, who.short_code()],
                            |r| r.get(0),
                        )
                        .optional()?;
                    // If the mailbox was reconnected meanwhile, the token of that sign-in wins.
                    let Some(c) = c else { return Ok(()) };
                    if crypto::decrypt(&keys.credentials, &c, &Self::context(&u, &k, "imap"))? != old.as_bytes() {
                        return Ok(());
                    }
                    let close = |t| crypto::encrypt(&keys.credentials, new.as_bytes(), &Self::context(&u, &k, t));
                    db.run(
                        "UPDATE accounts SET imap_password = ?, smtp_password = ? WHERE user_id = ? AND id = ?",
                        params![close("imap"), close("smtp"), u, k],
                    )?;
                    Ok(())
                })();
                if let Err(e) = outcome {
                    tracing::error!(error = %e, "gettone di {} non salvato", who.name())
                }
            }));
            (a.imap.oauth, a.smtp.oauth) = (Some(c.clone()), Some(c));
        }
        Ok(a)
    }
    /// Creates (empty id) or updates a mailbox. Passwords must already be complete.
    pub fn save_mailbox(&self, user: &str, a: &Account) -> Outcome<Account> {
        let new = a.id.is_empty();
        let id = if new { crypto::new_id() } else { a.id.clone() };
        let close = |p: &str, t| crypto::encrypt(&self.keys.credentials, p.as_bytes(), &Self::context(user, &id, t));
        let (ip, sp) = (close(&a.imap.password, "imap"), close(&a.smtp.password, "smtp"));
        let (i, s) =
            (serde_json::to_string(&a.imap).unwrap_or_default(), serde_json::to_string(&a.smtp).unwrap_or_default());
        if new {
            self.slot_per_mailbox(user)?;
            self.execute(
                "INSERT INTO accounts SELECT ?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11, COALESCE(MAX(position),-1)+1, ?12, ?13 FROM accounts WHERE user_id = ?2",
                params![
                    id,
                    user,
                    a.name,
                    a.display_name,
                    a.email,
                    a.color,
                    i,
                    ip,
                    s,
                    sp,
                    a.append_sent,
                    right_now(),
                    a.oauth.map(Provider::short_code)
                ],
            )?;
        } else {
            self.execute(
                "UPDATE accounts SET name=?3, display_name=?4, email=?5, color=?6, imap=?7, imap_password=?8, smtp=?9, smtp_password=?10, append_sent=?11, oauth=?12 WHERE id=?1 AND user_id=?2",
                params![
                    id,
                    user,
                    a.name,
                    a.display_name,
                    a.email,
                    a.color,
                    i,
                    ip,
                    s,
                    sp,
                    a.append_sent,
                    a.oauth.map(Provider::short_code)
                ],
            )?;
        }
        Ok(Account { id, ..a.clone() })
    }
    /// False if it doesn't exist or still has outgoing mail: those messages would vanish with it, and may be the only copy.
    pub fn delete_mailbox(&self, user: &str, id: &str) -> Outcome<bool> {
        let removed = self.execute("DELETE FROM accounts WHERE user_id = ? AND id = ? AND NOT EXISTS (SELECT 1 FROM outbox WHERE account_id = accounts.id)", [user, id])? > 0;
        if removed {
            self.execute("DELETE FROM last_list WHERE user_id = ?", [user])?;
        }
        Ok(removed)
    }
    /// The unified inbox as it was last time (see `Mail::save_list`).
    pub fn save_list(&self, user: &str, v: &str) -> Outcome<()> {
        let s = crypto::encrypt(&self.keys.credentials, v.as_bytes(), &format!("elenco:{user}"));
        self.execute(
            "INSERT INTO last_list VALUES (?1, ?2) ON CONFLICT(user_id) DO UPDATE SET data = ?2",
            params![user, s],
        )
        .map(drop)
    }
    /// The outcome of a check already done (see `api::check_message`).
    pub fn check_result(&self, mailbox: &str, message: &str) -> Outcome<Option<String>> {
        let s = self
            .listing("SELECT data FROM checks WHERE account_id = ? AND message = ?", [mailbox, message], |r| {
                r.get::<_, Vec<u8>>(0)
            })?
            .pop();
        Ok(s.and_then(|b| crypto::decrypt(&self.keys.credentials, &b, &format!("controllo:{mailbox}:{message}")).ok())
            .and_then(|b| String::from_utf8(b).ok()))
    }
    pub fn mark_check(&self, mailbox: &str, message: &str, outcome: &str) -> Outcome<()> {
        let s = crypto::encrypt(&self.keys.credentials, outcome.as_bytes(), &format!("controllo:{mailbox}:{message}"));
        self.execute("INSERT INTO checks VALUES (?1, ?2, ?3, ?4) ON CONFLICT(account_id, message) DO UPDATE SET data = ?3, at = ?4", params![mailbox, message, s, right_now()])?;
        self.execute("DELETE FROM checks WHERE account_id = ?1 AND rowid NOT IN (SELECT rowid FROM checks WHERE account_id = ?1 ORDER BY at DESC, rowid DESC LIMIT ?2)", params![mailbox, MAX_CHECKS]).map(drop)
    }
    /// From now on this folder is listed by date (see `mixed_folders`).
    pub fn mark_mixed(&self, mailbox: &str, folder: &str) -> Outcome<()> {
        self.execute(
            "INSERT OR IGNORE INTO mixed_folders SELECT id, ?2 FROM accounts WHERE id = ?1",
            params![mailbox, folder],
        )
        .map(drop)
    }
    pub fn mixed(&self, mailbox: &str, folder: &str) -> Outcome<bool> {
        Ok(self
            .db()
            .one("SELECT 1 FROM mixed_folders WHERE account_id = ? AND folder = ?", [mailbox, folder], |_| Ok(()))
            .optional()?
            .is_some())
    }
    pub fn saved_list(&self, user: &str) -> Outcome<Option<String>> {
        let s = self.listing("SELECT data FROM last_list WHERE user_id = ?", [user], |r| r.get::<_, Vec<u8>>(0))?.pop();
        Ok(s.and_then(|b| crypto::decrypt(&self.keys.credentials, &b, &format!("elenco:{user}")).ok())
            .and_then(|b| String::from_utf8(b).ok()))
    }
    /// The mailbox changed: the list with its messages is no longer good.
    pub fn forget_list(&self, mailbox: &str) -> Outcome<()> {
        self.execute("DELETE FROM last_list WHERE user_id = (SELECT user_id FROM accounts WHERE id = ?)", [mailbox])
            .map(drop)
    }
}
