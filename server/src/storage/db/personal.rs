//! What each user writes for themselves: ready-made replies and their absence, encrypted. And whom the automatic answer already went to.
use super::*;
use crate::{away::Away, replies::ReadyReply};

const REPLIES: &str = "replies";
const AWAY: &str = "away";

/// How far the automatic answer has looked in a mailbox, and for which absence.
pub struct AwayMark { pub which: String, pub validity: String, pub last: u32 }

impl Archivio {
    /// As for the signatures of the office: what can't be read is an error, or writing over it would lose everything.
    fn personal<T: serde::de::DeserializeOwned + Default>(&self, user: &str, name: &str) -> Esito<T> {
        let b: Option<Vec<u8>> = self.db().query_row("SELECT data FROM personal WHERE user_id = ? AND name = ?", [user, name], |r| r.get(0)).optional()?;
        let Some(b) = b else { return Ok(T::default()) };
        serde_json::from_slice(&crypto::decifra(&self.chiavi.credenziali, &b, &format!("personal:{user}:{name}"))?).map_err(|e| Errore::Interno(e.to_string()))
    }
    fn save_personal(&self, user: &str, name: &str, x: &impl serde::Serialize) -> Esito<()> {
        let b = crypto::cifra(&self.chiavi.credenziali, &serde_json::to_vec(x).map_err(|e| Errore::Interno(e.to_string()))?, &format!("personal:{user}:{name}"));
        self.esegui("INSERT INTO personal VALUES (?1, ?2, ?3) ON CONFLICT DO UPDATE SET data = excluded.data", params![user, name, b]).map(drop)
    }
    pub fn replies(&self, user: &str) -> Esito<Vec<ReadyReply>> { self.personal(user, REPLIES) }
    pub(super) fn save_replies(&self, user: &str, l: &[ReadyReply]) -> Esito<()> { self.save_personal(user, REPLIES, &l) }
    pub fn away(&self, user: &str) -> Esito<Away> { self.personal(user, AWAY) }
    pub fn save_away(&self, user: &str, a: &Away) -> Esito<()> { self.save_personal(user, AWAY, a) }

    pub fn away_mark(&self, account: &str) -> Esito<Option<AwayMark>> {
        Ok(self.db().query_row("SELECT which, uid_validity, last_uid FROM away_state WHERE account_id = ?", [account], |r| Ok(AwayMark { which: r.get(0)?, validity: r.get(1)?, last: r.get(2)? })).optional()?)
    }
    /// Another absence starts from nothing: whoever writes again gets an answer again.
    pub fn set_away_mark(&self, account: &str, m: &AwayMark) -> Esito<()> {
        if self.away_mark(account)?.is_some_and(|x| x.which != m.which) { self.end_away(account)?; }
        self.esegui("INSERT INTO away_state SELECT id, ?2, ?3, ?4 FROM accounts WHERE id = ?1 ON CONFLICT DO UPDATE SET which = excluded.which, uid_validity = excluded.uid_validity, last_uid = excluded.last_uid", params![account, m.which, m.validity, m.last]).map(drop)
    }
    /// True if there was one.
    pub fn end_away(&self, account: &str) -> Esito<bool> {
        self.esegui("DELETE FROM away_told WHERE account_id = ?", [account])?;
        Ok(self.esegui("DELETE FROM away_state WHERE account_id = ?", [account])? > 0)
    }
    fn away_print(&self, account: &str, who: &str) -> Vec<u8> { crypto::sha256(&[&self.chiavi.spam[..], account.as_bytes(), b"\0", who.trim().to_lowercase().as_bytes()].concat()) }
    /// False if this one has already been answered.
    pub fn tell_away(&self, account: &str, who: &str) -> Esito<bool> { Ok(self.esegui("INSERT INTO away_told VALUES (?, ?) ON CONFLICT DO NOTHING", params![account, self.away_print(account, who)])? > 0) }
    /// The answer didn't leave after all.
    pub fn untell_away(&self, account: &str, who: &str) -> Esito<()> { self.esegui("DELETE FROM away_told WHERE account_id = ? AND who = ?", params![account, self.away_print(account, who)]).map(drop) }
}
