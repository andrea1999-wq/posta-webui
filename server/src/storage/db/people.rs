//! Recipients, the address book, and what is known of each sender.
use super::*;

impl Database {
    pub fn address_book(&self, mailbox: &str) -> Outcome<Option<String>> {
        let s = self
            .listing("SELECT data FROM contacts WHERE account_id = ?", [mailbox], |r| r.get::<_, Vec<u8>>(0))?
            .pop();
        Ok(s.and_then(|b| crypto::decrypt(&self.keys.credentials, &b, &format!("rubrica:{mailbox}")).ok())
            .and_then(|b| String::from_utf8(b).ok()))
    }
    pub fn address_books(&self, user: &str) -> Outcome<Vec<String>> {
        let l = self.listing(
            "SELECT c.account_id FROM contacts c JOIN accounts a ON a.id = c.account_id WHERE a.user_id = ?",
            [user],
            |r| r.get::<_, String>(0),
        )?;
        l.iter().filter_map(|c| self.address_book(c).transpose()).collect()
    }
    /// Nothing happens if the mailbox was removed meanwhile.
    pub fn save_address_book(&self, mailbox: &str, v: &str) -> Outcome<()> {
        let s = crypto::encrypt(&self.keys.credentials, v.as_bytes(), &format!("rubrica:{mailbox}"));
        self.execute("INSERT INTO contacts SELECT id, ?2 FROM accounts WHERE id = ?1 ON CONFLICT(account_id) DO UPDATE SET data = excluded.data", params![mailbox, s]).map(drop)
    }
    pub fn my_addresses(&self, user: &str) -> Outcome<std::collections::HashSet<String>> {
        Ok(self
            .listing("SELECT lower(email) FROM accounts WHERE user_id = ?", [user], |r| r.get(0))?
            .into_iter()
            .collect())
    }

    pub fn domains(&self, user: &str) -> Outcome<Vec<String>> {
        self.listing("SELECT domain FROM image_domains WHERE user_id = ? ORDER BY domain", [user], |r| r.get(0))
    }
    pub fn add_domain(&self, user: &str, d: &str) -> Outcome<()> {
        self.execute("INSERT INTO image_domains VALUES (?,?) ON CONFLICT DO NOTHING", [user, d]).map(drop)
    }
    pub fn remove_domain(&self, user: &str, d: &str) -> Outcome<bool> {
        Ok(self.execute("DELETE FROM image_domains WHERE user_id = ? AND domain = ?", [user, d])? > 0)
    }
    pub fn allowed_pixels(&self, user: &str) -> Outcome<Vec<String>> {
        self.listing("SELECT who FROM pixel_allowed WHERE user_id = ? ORDER BY who", [user], |r| r.get(0))
    }
    pub fn allow_pixels(&self, user: &str, who: &str) -> Outcome<()> {
        self.execute("INSERT INTO pixel_allowed VALUES (?,?) ON CONFLICT DO NOTHING", [user, who]).map(drop)
    }
    pub fn forbid_pixels(&self, user: &str, who: &str) -> Outcome<bool> {
        Ok(self.execute("DELETE FROM pixel_allowed WHERE user_id = ? AND who = ?", [user, who])? > 0)
    }
    pub fn categories(&self, user: &str) -> Outcome<HashMap<String, Category>> {
        Ok(self
            .listing("SELECT address, category FROM sender_categories WHERE user_id = ?", [user], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?
            .into_iter()
            .filter_map(|(a, c)| Some((a, serde_json::from_value(c.into()).ok()?)))
            .collect())
    }
    pub fn set_category(&self, user: &str, address: &str, c: Option<Category>) -> Outcome<()> {
        let a = address.to_lowercase();
        match c {
            None => self.execute("DELETE FROM sender_categories WHERE user_id = ? AND address = ?", [user, &a]),
            Some(c) => self.execute(
                "INSERT INTO sender_categories VALUES (?,?,?) ON CONFLICT (user_id, address) DO UPDATE SET category = excluded.category",
                params![user, a, serde_json::to_value(c).ok().and_then(|v| v.as_str().map(String::from))],
            ),
        }
        .map(drop)
    }

    /// Accepted unsubscribe requests: (mailbox, sender) -> when.
    pub fn unsubscriptions(&self, user: &str) -> Outcome<HashMap<(String, String), i64>> {
        Ok(self
            .listing("SELECT account_id, address, at FROM unsubscriptions WHERE user_id = ?", [user], |r| {
                Ok(((r.get(0)?, r.get(1)?), r.get(2)?))
            })?
            .into_iter()
            .collect())
    }
}
