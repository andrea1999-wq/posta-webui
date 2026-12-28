//! What the spam filter and the reading habits have learnt.
use super::*;

impl Archivio {
    pub fn chiavi(&self) -> &Chiavi { &self.chiavi }
    /// False if this message was already known. The total number of messages is stored under the empty word.
    pub fn spam_impara(&self, utente: &str, messaggio: &[u8], parole: &[Vec<u8>], mittente: Option<&Vec<u8>>, spam: bool, di_mano: bool) -> Esito<bool> {
        let mut db = self.db();
        let t = db.transaction()?;
        let ora = adesso();
        if let Some(m) = mittente { t.execute("INSERT INTO spam_senders VALUES (?,?,?,?) ON CONFLICT DO UPDATE SET spam = excluded.spam, at = excluded.at", params![utente, m, spam, ora])?; }
        let prima: Option<bool> = t.query_row("SELECT spam FROM spam_messages WHERE user_id = ? AND message = ?", params![utente, messaggio], |r| r.get(0)).optional()?;
        let nuovo = prima.is_none() || di_mano && prima != Some(spam);
        if nuovo {
            let (s, b) = (i64::from(spam), i64::from(!spam));
            // If the user changed their mind, what was learnt is removed from the other side.
            let (via_s, via_b) = if prima.is_some() { (b, s) } else { (0, 0) };
            let mut q = t.prepare_cached("INSERT INTO spam_words VALUES (?1,?2,?3,?4) ON CONFLICT DO UPDATE SET spam = max(0, spam + ?3 - ?5), ham = max(0, ham + ?4 - ?6)")?;
            for p in parole.iter().map(Vec::as_slice).chain([&[][..]]) { q.execute(params![utente, p, s, b, via_s, via_b])?; }
        }
        if nuovo || di_mano { t.execute("INSERT INTO spam_messages VALUES (?,?,?,?,?) ON CONFLICT DO UPDATE SET spam = excluded.spam, by_hand = excluded.by_hand, at = excluded.at", params![utente, messaggio, spam, di_mano, ora])?; }
        let conta = |tabella: &str| t.query_row(&format!("SELECT COUNT(*) FROM {tabella} WHERE user_id = ?"), [utente], |r| r.get::<_, i64>(0));
        if conta("spam_words")? > MAX_PAROLE { t.execute("DELETE FROM spam_words WHERE user_id = ? AND spam + ham <= 1 AND word <> x''", [utente])?; }
        for (tabella, chiave) in [("spam_messages", "message"), ("spam_senders", "sender")] {
            if conta(tabella)? > MAX_IMPARATI { t.execute(&format!("DELETE FROM {tabella} WHERE user_id = ?1 AND {chiave} IN (SELECT {chiave} FROM {tabella} WHERE user_id = ?1 ORDER BY at LIMIT ?2)"), params![utente, MAX_IMPARATI / 10])?; }
        }
        t.commit()?;
        Ok(nuovo)
    }
    /// (spam, good) of each known word, and of all learnt messages.
    pub fn spam_pesi<'a>(&self, utente: &str, parole: impl Iterator<Item = &'a Vec<u8>>) -> Esito<(HashMap<Vec<u8>, (i64, i64)>, (i64, i64))> {
        let totali = self.spam_quanti(utente)?;
        let mut o = HashMap::new();
        if totali.0 == 0 || totali.1 == 0 { return Ok((o, totali)) }
        let db = self.db();
        let mut q = db.prepare_cached("SELECT spam, ham FROM spam_words WHERE user_id = ? AND word = ?")?;
        for p in parole { if let Some(x) = q.query_row(params![utente, p], |r| Ok((r.get(0)?, r.get(1)?))).optional()? { o.insert(p.clone(), x); } }
        Ok((o, totali))
    }
    pub fn spam_quanti(&self, utente: &str) -> Esito<(i64, i64)> {
        Ok(self.db().query_row("SELECT spam, ham FROM spam_words WHERE user_id = ? AND word = x''", [utente], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.unwrap_or_default())
    }
    pub(super) fn spam_si_no<'a>(&self, sql: &str, utente: &str, l: impl Iterator<Item = &'a Vec<u8>>) -> Esito<HashMap<Vec<u8>, bool>> {
        let db = self.db();
        let mut q = db.prepare_cached(sql)?;
        let mut o = HashMap::new();
        for x in l { if let Some(s) = q.query_row(params![utente, x], |r| r.get(0)).optional()? { o.insert(x.clone(), s); } }
        Ok(o)
    }
    /// Only what the user said, not examples picked up automatically.
    pub fn spam_detti<'a>(&self, utente: &str, l: impl Iterator<Item = &'a Vec<u8>>) -> Esito<HashMap<Vec<u8>, bool>> { self.spam_si_no("SELECT spam FROM spam_messages WHERE user_id = ? AND message = ? AND by_hand = 1", utente, l) }
    pub fn spam_mittenti<'a>(&self, utente: &str, l: impl Iterator<Item = &'a Vec<u8>>) -> Esito<HashMap<Vec<u8>, bool>> { self.spam_si_no("SELECT spam FROM spam_senders WHERE user_id = ? AND sender = ?", utente, l) }
    pub fn spam_dimentica(&self, utente: &str) -> Esito<()> {
        for t in ["spam_words", "spam_messages", "spam_senders"] { self.esegui(&format!("DELETE FROM {t} WHERE user_id = ?"), [utente])?; }
        Ok(())
    }
    /// Whether this message was opened or ignored, if already counted.
    pub fn abitudine(&self, utente: &str, messaggio: &[u8]) -> Esito<Option<bool>> {
        Ok(self.db().query_row("SELECT opened FROM habit_messages WHERE user_id = ? AND message = ?", params![utente, messaggio], |r| r.get(0)).optional()?)
    }
    /// Totals are stored under the empty word. Something ignored and then opened changes side; never the other way round.
    pub fn impara_abitudine(&self, utente: &str, messaggio: &[u8], parole: &[Vec<u8>], aperto: bool) -> Esito<bool> {
        let mut db = self.db();
        let t = db.transaction()?;
        let prima: Option<bool> = t.query_row("SELECT opened FROM habit_messages WHERE user_id = ? AND message = ?", params![utente, messaggio], |r| r.get(0)).optional()?;
        if prima.is_some_and(|p| p || !aperto) { return Ok(false) }
        {
            let mut q = t.prepare_cached("INSERT INTO habit_words VALUES (?1,?2,?3,?4) ON CONFLICT DO UPDATE SET opened = opened + ?3, ignored = max(0, ignored + ?4 - ?5)")?;
            for p in parole.iter().map(Vec::as_slice).chain([&[][..]]) { q.execute(params![utente, p, i64::from(aperto), i64::from(!aperto), i64::from(prima.is_some())])?; }
        }
        t.execute("INSERT INTO habit_messages VALUES (?,?,?,?) ON CONFLICT DO UPDATE SET opened = excluded.opened, at = excluded.at", params![utente, messaggio, aperto, adesso()])?;
        let conta = |tabella: &str| t.query_row(&format!("SELECT COUNT(*) FROM {tabella} WHERE user_id = ?"), [utente], |r| r.get::<_, i64>(0));
        if conta("habit_words")? > MAX_PAROLE { t.execute("DELETE FROM habit_words WHERE user_id = ? AND opened + ignored <= 1 AND word <> x''", [utente])?; }
        if conta("habit_messages")? > MAX_IMPARATI { t.execute("DELETE FROM habit_messages WHERE user_id = ?1 AND message IN (SELECT message FROM habit_messages WHERE user_id = ?1 ORDER BY at LIMIT ?2)", params![utente, MAX_IMPARATI / 10])?; }
        t.commit()?;
        Ok(true)
    }
    /// (opened, ignored) of each known word, and of all messages counted.
    pub fn abitudini<'a>(&self, utente: &str, parole: impl Iterator<Item = &'a Vec<u8>>) -> Esito<(HashMap<Vec<u8>, (i64, i64)>, (i64, i64))> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT opened, ignored FROM habit_words WHERE user_id = ? AND word = ?")?;
        let mut una = |p: &[u8]| q.query_row(params![utente, p], |r| Ok((r.get(0)?, r.get(1)?))).optional();
        let totali = una(&[])?.unwrap_or_default();
        let mut o = HashMap::new();
        for p in parole { if let Some(x) = una(p)? { o.insert(p.clone(), x); } }
        Ok((o, totali))
    }

    /// The addresses the user wrote to recently, lowercase.
    pub fn gia_scritti(&self, utente: &str) -> Esito<std::collections::HashSet<String>> {
        Ok(self.elenco("SELECT lower(address) FROM recent_recipients WHERE user_id = ?", [utente], |r| r.get(0))?.into_iter().collect())
    }

    pub fn segna_disdetta(&self, utente: &str, casella: &str, indirizzo: &str) -> Esito<()> {
        self.esegui("INSERT INTO unsubscriptions VALUES (?,?,?,?) ON CONFLICT (account_id, address) DO UPDATE SET at = excluded.at", params![utente, casella, indirizzo.to_lowercase(), adesso()]).map(drop)
    }
}
