//! Signatures and their templates, encrypted.
use super::*;
use crate::signatures::Signature;

impl Database {
    fn signature_context(user: &str, id: &str) -> String {
        format!("firma:{user}:{id}")
    }
    /// Oldest first.
    pub fn signatures(&self, user: &str) -> Outcome<Vec<Signature>> {
        let l = self.listing(
            "SELECT id, account_id, data FROM signatures WHERE user_id = ? ORDER BY at, rowid",
            [user],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Vec<u8>>(2)?)),
        )?;
        Ok(l.into_iter()
            .filter_map(|(id, account_id, b)| {
                let b = crypto::decrypt(&self.keys.credentials, &b, &Self::signature_context(user, &id)).ok()?;
                // The column wins: a disconnected mailbox leaves its signatures to all the others.
                Some(Signature { id, account_id, ..serde_json::from_slice(&b).ok()? })
            })
            .collect())
    }
    /// New, or in place of the one with the same id.
    pub fn save_signature(&self, user: &str, s: &Signature) -> Outcome<()> {
        if let Some(a) = &s.account_id {
            self.must_own(user, a)?
        }
        let b = crypto::encrypt(
            &self.keys.credentials,
            &serde_json::to_vec(s).unwrap_or_default(),
            &Self::signature_context(user, &s.id),
        );
        self.execute(
            "INSERT INTO signatures (id, user_id, account_id, at, data) VALUES (?1,?2,?3,?4,?5) ON CONFLICT (id) DO UPDATE SET account_id = excluded.account_id, data = excluded.data WHERE user_id = excluded.user_id",
            params![s.id, user, s.account_id, right_now(), b],
        )
        .map(drop)
    }
    pub fn remove_signature(&self, user: &str, id: &str) -> Outcome<bool> {
        Ok(self.execute("DELETE FROM signatures WHERE user_id = ? AND id = ?", [user, id])? > 0)
    }
}
