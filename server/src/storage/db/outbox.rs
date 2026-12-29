//! Snoozed, outgoing and unfinished messages.
use super::*;

impl Archivio {
    pub fn posticipa(&self, casella: &str, cartella: &str, validita: &str, uids: &[u32], fino: i64) -> Esito<()> {
        for u in uids {
            self.esegui("INSERT INTO snoozes VALUES (?,?,?,?,?) ON CONFLICT DO UPDATE SET until = excluded.until", params![casella, cartella, validita, u, fino])?;
        }
        Ok(())
    }
    pub fn posticipati(&self, casella: &str, cartella: &str, validita: &str) -> Esito<HashMap<u32, i64>> {
        Ok(self.elenco("SELECT uid, until FROM snoozes WHERE account_id = ? AND folder = ? AND uid_validity = ?", [casella, cartella, validita], |r| Ok((r.get(0)?, r.get(1)?)))?.into_iter().collect())
    }
    pub fn togli_posticipati(&self, casella: &str, cartella: &str, validita: &str, uids: &[u32]) -> Esito<()> {
        for u in uids {
            self.esegui("DELETE FROM snoozes WHERE account_id = ? AND folder = ? AND uid_validity = ? AND uid = ?", params![casella, cartella, validita, u])?;
        }
        Ok(())
    }
    pub fn posticipati_scaduti(&self, ora: i64) -> Esito<Vec<Sospeso>> {
        self.elenco("SELECT a.user_id, s.account_id, s.folder, s.uid_validity, s.uid FROM snoozes s JOIN accounts a ON a.id = s.account_id WHERE s.until <= ? ORDER BY s.until LIMIT 500", [ora],
            |r| Ok(Sospeso { user_id: r.get(0)?, account_id: r.get(1)?, folder: r.get(2)?, uid_validity: r.get(3)?, uid: r.get(4)? }))
    }
    pub fn prossimo_posticipato(&self) -> Esito<Option<i64>> {
        Ok(self.db().query_row("SELECT MIN(until) FROM snoozes", [], |r| r.get(0))?)
    }

    pub(super) const USCITA: &str = "SELECT o.id, a.user_id, o.account_id, o.due, o.state, o.scheduled, o.attempts, o.error, o.sealed FROM outbox o JOIN accounts a ON a.id = o.account_id";
    pub(super) fn riga_uscita(r: &Row) -> rusqlite::Result<InUscita> {
        Ok(InUscita { id: r.get(0)?, user_id: r.get(1)?, account_id: r.get(2)?, due: r.get(3)?, state: r.get(4)?, scheduled: r.get(5)?, attempts: r.get(6)?, error: r.get(7)?, sigillato: r.get(8)? })
    }
    /// Nothing if the user already has too many. Count and insert are a single command: two simultaneous requests can't exceed the limit.
    pub fn accoda(&self, casella: &str, quando: i64, programmato: bool, contenuto: &[u8], destinatari: usize) -> Esito<Option<String>> { self.metti_in_uscita(casella, quando, programmato, contenuto, destinatari, "waiting", MAX_IN_USCITA) }
    /// A message leaving right away, while the user waits. Born `sending`: if the server stops something is known about it, but it doesn't leave again by itself.
    pub fn accoda_subito(&self, casella: &str, contenuto: &[u8], destinatari: usize) -> Esito<Option<String>> { self.metti_in_uscita(casella, adesso(), false, contenuto, destinatari, "sending", i64::MAX) }
    /// The day's count and the message go in together, or not at all.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn metti_in_uscita(&self, casella: &str, quando: i64, programmato: bool, contenuto: &[u8], destinatari: usize, stato: &str, massimo: i64) -> Esito<Option<String>> {
        let id = crypto::nuovo_id();
        let s = crypto::cifra(&self.chiavi.uscita, contenuto, &format!("uscita:{id}"));
        let tetto = self.tetto_invii(casella)?;
        let mut db = self.db();
        let t = db.transaction()?;
        let n = t.execute("INSERT INTO outbox (id, account_id, due, state, scheduled, sealed, created_at, recipients) SELECT ?1,?2,?3,?4,?5,?6,?7,?9
            WHERE (SELECT count(*) FROM outbox o JOIN accounts a ON a.id = o.account_id WHERE o.state != 'sent' AND a.user_id = (SELECT user_id FROM accounts WHERE id = ?2)) < ?8",
            params![id, casella, quando, stato, programmato, s, adesso(), massimo, destinatari as i64])?;
        if n == 0 { return Ok(None) }
        if let Some((utente, max)) = tetto { crate::users::conta_invio(&t, &utente, max, destinatari as i64)? }
        t.commit()?;
        Ok(Some(id))
    }
    pub fn apri_uscita(&self, u: &InUscita) -> Esito<Vec<u8>> {
        crypto::decifra(&self.chiavi.uscita, &u.sigillato, &format!("uscita:{}", u.id))
    }
    /// The data went back in time (copy restored, update cancelled): what was waiting to leave
    /// may have left after the copy, so it doesn't leave again by itself. `tutti`: also what was scheduled for later.
    pub fn uscita_dopo_ritorno(&self, perche: fn() -> String, tutti: bool) -> Esito<usize> {
        self.incerti(perche, |motivo, copia, l| self.esegui("UPDATE outbox SET state = 'failed', error = ?1 WHERE state = 'waiting' AND (?2 OR due <= ?3) AND account_id IN (SELECT a.id FROM accounts a JOIN users u ON u.id = a.user_id WHERE a.append_sent = ?4 AND u.lingua = ?5)",
            params![motivo, tutti, adesso(), copia, l]))
    }
    /// The reason written next to a message whose sending is uncertain, in each user's language.
    pub(super) fn incerti(&self, perche: fn() -> String, segna: impl Fn(String, bool, &str) -> Esito<usize>) -> Esito<usize> {
        let mut n = 0;
        for l in LINGUE { for copia in [true, false] { n += segna(language::qui(l, || format!("{} {}", perche(), crate::compose::incerto(copia))), copia, l.sigla())?; } }
        Ok(n)
    }

    /// The text being written, encrypted: if the window closes suddenly we resume from here.
    pub fn salva_a_meta(&self, utente: &str, id: &str, contenuto: &[u8]) -> Esito<()> {
        let s = crypto::cifra(&self.chiavi.bozze, contenuto, &format!("bozza:{utente}:{id}"));
        self.esegui("INSERT INTO autosaves VALUES (?,?,?,?) ON CONFLICT DO UPDATE SET updated_at = excluded.updated_at, sealed = excluded.sealed", params![utente, id, adesso(), s])?;
        self.esegui("DELETE FROM autosaves WHERE updated_at < ?1 OR (user_id = ?2 AND id NOT IN (SELECT id FROM autosaves WHERE user_id = ?2 ORDER BY updated_at DESC LIMIT ?3))", params![adesso() - DURATA_SALVATI, utente, MAX_SALVATI]).map(drop)
    }
    /// Id, time and content, newest first.
    pub fn a_meta(&self, utente: &str) -> Esito<Vec<(String, i64, Vec<u8>)>> {
        self.elenco("SELECT id, updated_at, sealed FROM autosaves WHERE user_id = ? AND updated_at >= ? ORDER BY updated_at DESC", params![utente, adesso() - DURATA_SALVATI], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get::<_, Vec<u8>>(2)?)))?
            .into_iter().map(|(id, t, s)| { let c = crypto::decifra(&self.chiavi.bozze, &s, &format!("bozza:{utente}:{id}"))?; Ok((id, t, c)) }).collect()
    }
    pub fn togli_a_meta(&self, utente: &str, id: &str) -> Esito<()> {
        self.esegui("DELETE FROM autosaves WHERE user_id = ? AND id = ?", [utente, id]).map(drop)
    }

    pub fn uscita(&self, utente: &str) -> Esito<Vec<InUscita>> {
        self.elenco(&format!("{} WHERE a.user_id = ? ORDER BY o.due", Self::USCITA), [utente], Self::riga_uscita)
    }
    pub fn una_uscita(&self, id: &str) -> Esito<Option<InUscita>> {
        Ok(self.elenco(&format!("{} WHERE o.id = ?", Self::USCITA), [id], Self::riga_uscita)?.pop())
    }
    pub fn quanti_in_uscita(&self, utente: &str, casella: &str) -> Esito<i64> {
        Ok(self.db().query_row("SELECT count(*) FROM outbox o JOIN accounts a ON a.id = o.account_id WHERE a.user_id = ? AND a.id = ?", [utente, casella], |r| r.get(0))?)
    }
    /// To be sent (`waiting`) or already sent but missing the copy in Sent (`sent`). Only the ids: messages are read one at a time.
    pub fn uscita_scaduta(&self, ora: i64) -> Esito<Vec<String>> {
        self.elenco("SELECT id FROM outbox WHERE state IN ('waiting', 'sent') AND due <= ? ORDER BY due LIMIT 20", [ora], |r| r.get(0))
    }
    pub fn prossima_uscita(&self) -> Esito<Option<i64>> {
        Ok(self.db().query_row("SELECT MIN(due) FROM outbox WHERE state IN ('waiting', 'sent')", [], |r| r.get(0))?)
    }
    /// Moves from one state to another only if nobody changed it meanwhile: that's what prevents
    /// cancelling a message already leaving or sending it twice.
    pub fn stato_uscita(&self, id: &str, da: &str, a: &str, quando: Option<i64>, errore: Option<&str>) -> Esito<bool> {
        Ok(self.esegui("UPDATE outbox SET state = ?3, due = COALESCE(?4, due), error = ?5, attempts = attempts + (?3 IN ('sending', 'saving')) WHERE id = ?1 AND state = ?2", params![id, da, a, quando, errore])? > 0)
    }
    pub fn togli_uscita(&self, id: &str) -> Esito<()> {
        self.esegui("DELETE FROM outbox WHERE id = ?", [id]).map(drop)
    }
    /// The message has left but still has to be copied to Sent: from here it can no longer be sent. We keep what
    /// really left, so the copy is identical even if saved hours later.
    pub fn spedito(&self, id: &str, contenuto: &[u8]) -> Esito<()> {
        let s = crypto::cifra(&self.chiavi.uscita, contenuto, &format!("uscita:{id}"));
        self.esegui("UPDATE outbox SET state = 'saving', attempts = 1, error = NULL, due = ?2, sealed = ?3 WHERE id = ?1", params![id, adesso(), s]).map(drop)
    }
    /// At startup: if the server stopped during a send we don't know whether it left, so no retry. A copy to
    /// Sent left halfway is resumed instead.
    pub fn uscita_interrotta(&self) -> Esito<usize> {
        self.esegui("UPDATE outbox SET state = 'sent', due = ? WHERE state = 'saving'", [adesso()])?;
        self.incerti(|| tr!("Il server si è fermato durante l'invio."), |motivo, copia, l| self.esegui("UPDATE outbox SET state = 'failed', error = ?1 WHERE state = 'sending' AND account_id IN (SELECT a.id FROM accounts a JOIN users u ON u.id = a.user_id WHERE a.append_sent = ?2 AND u.lingua = ?3)",
            params![motivo, copia, l]))
    }
}
