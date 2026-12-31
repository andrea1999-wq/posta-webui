//! Whom the user wrote to recently: one encrypted list per user, for the suggestions and for the spam filter.
use super::*;

const MAX_RECENT: usize = 500;
const MAX_SUGGESTED: usize = 8;
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Recent {
    pub address: String,
    pub name: String,
    pub last: i64,
    pub uses: i64,
}

impl Database {
    pub(super) fn recent(&self, user: &str) -> Outcome<Vec<Recent>> {
        let b: Option<Vec<u8>> =
            self.db().one("SELECT data FROM recents WHERE user_id = ?", [user], |r| r.get(0)).optional()?;
        Ok(b.and_then(|b| crypto::decrypt(&self.keys.credentials, &b, &format!("recenti:{user}")).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default())
    }
    fn close_recent(&self, user: &str, l: &[Recent]) -> Vec<u8> {
        crypto::encrypt(&self.keys.credentials, &serde_json::to_vec(l).unwrap_or_default(), &format!("recenti:{user}"))
    }
    pub fn remember_recipients(&self, user: &str, fresh: &[MailAddress]) -> Outcome<()> {
        // Two messages leaving together must not lose each other's people.
        static ONE: Mutex<()> = Mutex::new(());
        let _first = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut l = self.recent(user)?;
        for a in fresh {
            let k = a.address.to_lowercase();
            match l.iter_mut().find(|r| r.address == k) {
                Some(r) => {
                    if !a.name.is_empty() {
                        r.name.clone_from(&a.name)
                    }
                    r.last = right_now();
                    r.uses += 1
                }
                None => l.push(Recent { address: k, name: a.name.clone(), last: right_now(), uses: 1 }),
            }
        }
        l.sort_by_key(|r| std::cmp::Reverse(r.last));
        l.truncate(MAX_RECENT);
        self.execute("INSERT INTO recents SELECT id, ?2 FROM users WHERE id = ?1 ON CONFLICT(user_id) DO UPDATE SET data = excluded.data", params![user, self.close_recent(user, &l)])
            .map(drop)
    }
    pub fn search_recipients(&self, user: &str, q: &str) -> Outcome<Vec<MailAddress>> {
        let q = q.to_lowercase();
        let mut l = self.recent(user)?;
        l.retain(|r| r.address.contains(&q) || r.name.to_lowercase().contains(&q));
        l.sort_by_key(|r| std::cmp::Reverse((r.uses, r.last)));
        Ok(l.into_iter().take(MAX_SUGGESTED).map(|r| MailAddress { name: r.name, address: r.address }).collect())
    }
    /// The addresses the user wrote to recently, lowercase.
    pub fn already_written(&self, user: &str) -> Outcome<std::collections::HashSet<String>> {
        Ok(self.recent(user)?.into_iter().map(|r| r.address).collect())
    }

    /// Up to 0.35 these lists were in clear. The recent ones are converted; the address book is read again from the mailboxes.
    pub(super) fn encrypt_recent(&self) -> Outcome<()> {
        if !self.db().one("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name = 'recent_recipients')", [], |r| {
            r.get::<_, bool>(0)
        })? {
            return Ok(());
        }
        let mut by_user: HashMap<String, Vec<Recent>> = HashMap::new();
        for (u, r) in
            self.listing("SELECT user_id, address, name, last_used, uses FROM recent_recipients", [], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    Recent { address: r.get(1)?, name: r.get(2)?, last: r.get(3)?, uses: r.get(4)? },
                ))
            })?
        {
            by_user.entry(u).or_default().push(r)
        }
        let closed: Vec<_> = by_user
            .into_iter()
            .map(|(u, l)| {
                let b = self.close_recent(&u, &l);
                (u, b)
            })
            .collect();
        let mut db = self.db();
        let t = db.transaction()?;
        for (u, b) in closed {
            t.run("INSERT OR REPLACE INTO recents VALUES (?,?)", params![u, b])?;
        }
        t.execute_batch(
            "DROP TABLE IF EXISTS contacts_plain; DROP TABLE IF EXISTS contact_state; DROP TABLE recent_recipients;",
        )?;
        t.commit()?;
        // Nothing in clear stays in the write-ahead file either.
        let _ = db.one("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        Ok(())
    }
}
