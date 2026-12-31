//! Notifications, categories, latest searches, rules that star.
use super::*;

impl Database {
    /// The subscription belongs to the session: closing the session the device no longer gets anything.
    pub fn add_subscription(&self, user: &str, session: &str, i: &PushSubscription) -> Outcome<()> {
        self.execute(
            "INSERT INTO push_subscriptions VALUES (?,?,?,?,?) ON CONFLICT (endpoint) DO UPDATE SET session_id = excluded.session_id, p256dh = excluded.p256dh, auth = excluded.auth, created_at = excluded.created_at",
            params![i.endpoint, session, i.keys.p256dh, i.keys.auth, right_now()],
        )?;
        self.execute("DELETE FROM push_subscriptions WHERE session_id IN (SELECT id FROM sessions WHERE user_id = ?1) AND endpoint NOT IN
            (SELECT endpoint FROM push_subscriptions WHERE session_id IN (SELECT id FROM sessions WHERE user_id = ?1) ORDER BY created_at DESC LIMIT ?2)", params![user, MAX_SUBSCRIPTIONS]).map(drop)
    }
    pub fn subscriptions(&self, user: &str) -> Outcome<Vec<PushSubscription>> {
        self.listing(
            "SELECT p.endpoint, p.p256dh, p.auth FROM push_subscriptions p JOIN sessions s ON s.id = p.session_id WHERE s.user_id = ? AND s.last_used >= ? AND s.created_at >= ? ORDER BY p.created_at",
            params![user, right_now() - SESSION_LIFETIME, right_now() - MAX_LIFETIME],
            |r| Ok(PushSubscription { endpoint: r.get(0)?, keys: PushKeys { p256dh: r.get(1)?, auth: r.get(2)? } }),
        )
    }
    pub fn remove_subscription(&self, user: &str, endpoint: &str) -> Outcome<bool> {
        Ok(self.execute("DELETE FROM push_subscriptions WHERE endpoint = ? AND session_id IN (SELECT id FROM sessions WHERE user_id = ?)", [endpoint, user])? > 0)
    }
    pub fn users_with_push(&self) -> Outcome<Vec<String>> {
        self.listing(
            "SELECT DISTINCT s.user_id FROM push_subscriptions p JOIN sessions s ON s.id = p.session_id",
            [],
            |r| r.get(0),
        )
    }
    /// `None`: never touched, the initial ones apply.
    pub fn topics(&self, user: &str) -> Outcome<Option<crate::topics::Choices>> {
        let b: Option<Vec<u8>> =
            self.db().one("SELECT data FROM topics WHERE user_id = ?", [user], |r| r.get(0)).optional()?;
        Ok(b.and_then(|b| {
            serde_json::from_slice(&crypto::decrypt(&self.keys.credentials, &b, &format!("categorie:{user}")).ok()?)
                .ok()
        }))
    }
    pub fn set_topics(&self, user: &str, s: &crate::topics::Choices) -> Outcome<()> {
        let b = crypto::encrypt(
            &self.keys.credentials,
            &serde_json::to_vec(s).unwrap_or_default(),
            &format!("categorie:{user}"),
        );
        self.execute(
            "INSERT INTO topics VALUES (?,?) ON CONFLICT (user_id) DO UPDATE SET data = excluded.data",
            params![user, b],
        )
        .map(drop)
    }
    /// Latest searches, newest first.
    pub fn searches(&self, user: &str) -> Outcome<Vec<String>> {
        self.searches_in(&self.db(), user)
    }
    pub(super) fn searches_in(&self, db: &Connection, user: &str) -> Outcome<Vec<String>> {
        let b: Option<Vec<u8>> =
            db.one("SELECT data FROM searches WHERE user_id = ?", [user], |r| r.get(0)).optional()?;
        Ok(b.and_then(|b| {
            serde_json::from_slice(&crypto::decrypt(&self.keys.credentials, &b, &format!("ricerche:{user}")).ok()?).ok()
        })
        .unwrap_or_default())
    }
    /// `change` works on the list as it is now, with nobody else in between: two devices may search at the same moment.
    pub(super) fn change_searches(&self, user: &str, change: impl FnOnce(&mut Vec<String>)) -> Outcome<Vec<String>> {
        let db = self.db();
        let mut l = self.searches_in(&db, user)?;
        change(&mut l);
        let b = crypto::encrypt(
            &self.keys.credentials,
            &serde_json::to_vec(&l).unwrap_or_default(),
            &format!("ricerche:{user}"),
        );
        db.run(
            "INSERT INTO searches VALUES (?,?) ON CONFLICT (user_id) DO UPDATE SET data = excluded.data",
            params![user, b],
        )?;
        Ok(l)
    }
    /// Done again, a search goes back to the top instead of being there twice.
    pub fn remember_search(&self, user: &str, q: &str) -> Outcome<Vec<String>> {
        let q: String = q.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
        if q.is_empty() {
            return self.searches(user);
        }
        self.change_searches(user, |l| {
            l.retain(|x| x.to_lowercase() != q.to_lowercase());
            l.insert(0, q);
            l.truncate(MAX_SEARCHES)
        })
    }
    /// One, or all of them.
    pub fn remove_search(&self, user: &str, q: Option<&str>) -> Outcome<Vec<String>> {
        self.change_searches(user, |l| match q {
            Some(q) => l.retain(|x| x != q),
            None => l.clear(),
        })
    }
    pub fn rules(&self, user: &str) -> Outcome<Vec<crate::rules::Rule>> {
        let l = self.listing("SELECT id, data FROM star_rules WHERE user_id = ? ORDER BY at, rowid", [user], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?))
        })?;
        Ok(l.into_iter()
            .filter_map(|(id, b)| {
                let b = crypto::decrypt(&self.keys.credentials, &b, &format!("regola:{user}:{id}")).ok()?;
                Some(crate::rules::Rule { id, ..serde_json::from_slice(&b).ok()? })
            })
            .collect())
    }
    pub fn add_rule(&self, user: &str, r: &crate::rules::Rule) -> Outcome<()> {
        let s = crypto::encrypt(
            &self.keys.credentials,
            &serde_json::to_vec(r).unwrap_or_default(),
            &format!("regola:{user}:{}", r.id),
        );
        self.execute("INSERT INTO star_rules VALUES (?,?,?,?)", params![r.id, user, s, right_now()]).map(drop)
    }
    pub fn remove_rule(&self, user: &str, id: &str) -> Outcome<bool> {
        Ok(self.execute("DELETE FROM star_rules WHERE user_id = ? AND id = ?", [user, id])? > 0)
    }
    pub fn rules_marker(&self, mailbox: &str) -> Outcome<Option<(String, u32)>> {
        Ok(self
            .db()
            .one("SELECT uid_validity, last_uid FROM star_state WHERE account_id = ?", [mailbox], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?)
    }
    pub fn set_rules_mark(&self, mailbox: &str, validity: &str, last: u32) -> Outcome<()> {
        self.execute("INSERT INTO star_state SELECT id, ?2, ?3 FROM accounts WHERE id = ?1 ON CONFLICT (account_id) DO UPDATE SET uid_validity = excluded.uid_validity, last_uid = excluded.last_uid", params![mailbox, validity, last]).map(drop)
    }
    pub fn forget_rule_marks(&self, user: &str) -> Outcome<()> {
        self.execute("DELETE FROM star_state WHERE account_id IN (SELECT id FROM accounts WHERE user_id = ?)", [user])
            .map(drop)
    }

    pub fn arrivals_marker(&self, mailbox: &str) -> Outcome<Option<(String, u32)>> {
        Ok(self
            .db()
            .one("SELECT uid_validity, last_uid FROM inbox_state WHERE account_id = ?", [mailbox], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?)
    }
    pub fn set_mark(&self, mailbox: &str, validity: &str, last: u32) -> Outcome<()> {
        self.execute("INSERT INTO inbox_state SELECT id, ?2, ?3 FROM accounts WHERE id = ?1 ON CONFLICT (account_id) DO UPDATE SET uid_validity = excluded.uid_validity, last_uid = excluded.last_uid", params![mailbox, validity, last]).map(drop)
    }
    pub fn forget_marks(&self, user: &str) -> Outcome<()> {
        self.execute("DELETE FROM inbox_state WHERE account_id IN (SELECT id FROM accounts WHERE user_id = ?)", [user])
            .map(drop)
    }
}
