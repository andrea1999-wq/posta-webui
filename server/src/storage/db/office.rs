//! What whoever manages the server decides for everybody: signatures, the details of the people, shared replies and absences. Encrypted. And how
//! often the links of those signatures are followed.
use super::*;
use crate::{
    away::OfficeAway,
    office::{OfficeSignature, People},
    replies::ReadyReply,
};

const SIGNATURES: &str = "signatures";
const PEOPLE: &str = "people";
const REPLIES: &str = "replies";
const AWAY: &str = "away";

impl Database {
    /// What can't be read is an error, not an empty list: writing over it would lose everything.
    pub(super) fn office<T: serde::de::DeserializeOwned + Default>(&self, name: &str) -> Outcome<T> {
        let b: Option<Vec<u8>> =
            self.db().one("SELECT data FROM office WHERE name = ?", [name], |r| r.get(0)).optional()?;
        let Some(b) = b else { return Ok(T::default()) };
        serde_json::from_slice(&crypto::decrypt(&self.keys.credentials, &b, &format!("office:{name}"))?)
            .map_err(|e| AppError::Internal(e.to_string()))
    }
    pub(super) fn save_office(&self, name: &str, x: &impl serde::Serialize) -> Outcome<()> {
        let b = crypto::encrypt(
            &self.keys.credentials,
            &serde_json::to_vec(x).map_err(|e| AppError::Internal(e.to_string()))?,
            &format!("office:{name}"),
        );
        self.execute(
            "INSERT INTO office VALUES (?1, ?2) ON CONFLICT (name) DO UPDATE SET data = excluded.data",
            params![name, b],
        )
        .map(drop)
    }
    /// In the order they are tried.
    pub fn office_signatures(&self) -> Outcome<Vec<OfficeSignature>> {
        self.office(SIGNATURES)
    }
    /// Two managers changing them together don't lose each other's work.
    pub fn change_office_signatures<T>(&self, f: impl FnOnce(&mut Vec<OfficeSignature>) -> Outcome<T>) -> Outcome<T> {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut l = self.office_signatures()?;
        let r = f(&mut l)?;
        self.save_office(SIGNATURES, &l)?;
        Ok(r)
    }
    /// The ready-made replies of a user, or with `None` those shared with everybody. One change at a time here too.
    pub fn change_replies<T>(
        &self,
        user: Option<&str>,
        f: impl FnOnce(&mut Vec<ReadyReply>) -> Outcome<T>,
    ) -> Outcome<T> {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let mut l = match user {
            Some(u) => self.replies(u)?,
            None => self.office_replies()?,
        };
        let r = f(&mut l)?;
        match user {
            Some(u) => self.save_replies(u, &l)?,
            None => self.save_office_replies(&l)?,
        }
        Ok(r)
    }
    pub fn office_people(&self) -> Outcome<People> {
        self.office(PEOPLE)
    }
    pub fn save_office_people(&self, p: &People) -> Outcome<()> {
        self.save_office(PEOPLE, p)
    }
    pub fn office_replies(&self) -> Outcome<Vec<ReadyReply>> {
        self.office(REPLIES)
    }
    fn save_office_replies(&self, l: &[ReadyReply]) -> Outcome<()> {
        self.save_office(REPLIES, &l)
    }
    pub fn office_away(&self) -> Outcome<Vec<OfficeAway>> {
        self.office(AWAY)
    }
    pub fn save_office_away(&self, l: &[OfficeAway]) -> Outcome<()> {
        self.save_office(AWAY, &l)
    }

    /// The mark of a link in a signature: always the same for the same two, so its clicks add up.
    pub fn office_link(&self, signature: &str, url: &str) -> Outcome<String> {
        self.execute(
            "INSERT INTO office_links VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
            params![crypto::b64u(&crypto::random::<16>()), signature, url],
        )?;
        Ok(self
            .db()
            .one("SELECT token FROM office_links WHERE signature = ? AND url = ?", [signature, url], |r| r.get(0))?)
    }
    pub fn office_url(&self, token: &str) -> Outcome<Option<String>> {
        Ok(self.db().one("SELECT url FROM office_links WHERE token = ?", [token], |r| r.get(0)).optional()?)
    }
    /// `what`: the mark of a link, or the id of a signature that has just left.
    pub fn office_count(&self, what: &str) -> Outcome<()> {
        self.execute(
            "INSERT INTO office_counts VALUES (?1, ?2, 1) ON CONFLICT DO UPDATE SET n = n + 1",
            [what, &iso(right_now())[..10]],
        )
        .map(drop)
    }
    /// Of a signature: how many times it left; its links with their clicks; the clicks of each of the latest days. `since`: the first day of the recent ones.
    pub fn office_clicks(
        &self,
        signature: &str,
        since: &str,
    ) -> Outcome<(i64, Vec<(String, i64, i64)>, Vec<(String, i64)>)> {
        let sent =
            self.db().one("SELECT coalesce(sum(n), 0) FROM office_counts WHERE what = ?", [signature], |r| r.get(0))?;
        let links = self.listing("SELECT l.url, coalesce(sum(c.n), 0), coalesce(sum(iif(c.day >= ?2, c.n, 0)), 0) FROM office_links l LEFT JOIN office_counts c ON c.what = l.token WHERE l.signature = ?1 GROUP BY l.token ORDER BY 2 DESC, l.url LIMIT 200", [signature, since], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?;
        let days = self.listing("SELECT c.day, sum(c.n) FROM office_counts c JOIN office_links l ON l.token = c.what WHERE l.signature = ?1 AND c.day >= ?2 GROUP BY c.day ORDER BY c.day", [signature, since], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })?;
        Ok((sent, links, days))
    }
}
