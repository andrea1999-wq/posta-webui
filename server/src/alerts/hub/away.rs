//! Automatic answers while someone is away: which absence holds, and sending them. Whom they go to is decided in mail/away.rs.
use super::*;
use crate::{away::{self, Away, Question}, db::AwayMark, sanitize::{scappa, uscita_a_parte}};

/// After the server was off for a long time: the latest ones are enough, and what is older no longer waits for an answer.
const AT_ONCE: usize = 50;
const TOO_OLD: i64 = 3 * 86_400_000;

impl Centro {
    /// What holds today for this mailbox, and which absence it is: the user's own, or else what whoever manages the server set for its address.
    pub fn away_for(&self, user: &str, a: &Account) -> Esito<Option<(Away, String)>> {
        let day = chrono::Utc::now().with_timezone(&self.db.fuso_di(user)?).format("%Y-%m-%d").to_string();
        let own = self.db.away(user)?;
        if own.holds(&day) && (own.accounts.is_empty() || own.accounts.contains(&a.id)) { let w = own.which("own"); return Ok(Some((own, w))) }
        let email = a.email.to_lowercase();
        Ok(self.db.office_away()?.into_iter().find(|x| x.email == email && x.away.holds(&day)).map(|x| { let w = x.away.which("office"); (x.away, w) }))
    }
    pub(super) fn away_on(&self, user: &str) -> bool { self.db.caselle(user).is_ok_and(|l| l.iter().any(|a| matches!(self.away_for(user, a), Ok(Some(_))))) }
    /// An absence begins from the messages that arrive after it, and leaves nothing behind when it's over. Called when it's written, and every
    /// few minutes for the days that come and go.
    pub async fn away_round(self: &Arc<Self>, user: &str) -> Esito<()> {
        let mut watch = false;
        for a in self.db.caselle(user)? {
            let Some((_, which)) = self.away_for(user, &a)? else { watch |= self.db.end_away(&a.id)?; continue };
            watch = true;
            if self.db.away_mark(&a.id)?.is_some_and(|m| m.which == which) { continue }
            let start = async {
                let mut i = self.posta.arrivo_con_calma(user, &a.id).await?;
                let ap = i.aperta.clone().ok_or_else(|| Errore::Interno("nessuna cartella aperta".into()))?;
                let last = if ap.esistono > 0 { i.ultimo_uid().await? } else { ap.prossimo.saturating_sub(1) };
                self.db.set_away_mark(&a.id, &AwayMark { which, validity: ap.validita, last })
            };
            // This mailbox doesn't answer: the others begin all the same, and this one at the next round.
            if let Err(e) = start.await { tracing::info!(casella = a.id, errore = %e, "risposta automatica non ancora avviata") }
        }
        if watch { self.guardie(user) }
        Ok(())
    }
    /// What arrived since the last look. `i` has the inbox open.
    pub(super) async fn away_arrivals(self: &Arc<Self>, user: &str, a: &Account, i: &mut Imap) -> Esito<()> {
        let Some((away, which)) = self.away_for(user, a)? else { return Ok(()) };
        let Some(m) = self.db.away_mark(&a.id)?.filter(|m| m.which == which) else { return Ok(()) };
        let Some(ap) = i.aperta.clone() else { return Ok(()) };
        if m.validity != ap.validita {
            let last = if ap.esistono > 0 { i.ultimo_uid().await? } else { ap.prossimo.saturating_sub(1) };
            return self.db.set_away_mark(&a.id, &AwayMark { which, validity: ap.validita, last });
        }
        if ap.esistono == 0 { return Ok(()) }
        let mut l: Vec<_> = i.prendi(&format!("{}:*", m.last.saturating_add(1)), &format!("UID INTERNALDATE {}", away::HEAD), true).await?.into_iter().filter(|x| x.uid > m.last).collect();
        l.sort_by_key(|x| std::cmp::Reverse(x.uid));
        let Some(last) = l.first().map(|x| x.uid) else { return Ok(()) };
        // Before sending: better one answer too few than the same one twice.
        self.db.set_away_mark(&a.id, &AwayMark { which, validity: ap.validita, last })?;
        let mine = self.db.miei_indirizzi(user)?;
        for x in l.into_iter().take(AT_ONCE).filter(|x| x.arrivo.is_none_or(|t| adesso() - t < TOO_OLD)) {
            let Some(q) = x.sezioni.first().and_then(|h| away::asks(h, &mine)) else { continue };
            if q.id.as_ref().is_some_and(|id| self.riemerso(&a.id, id) || self.e_importato(&a.id, id)) || !self.db.tell_away(&a.id, &q.to.address)? { continue }
            let (c, a, away) = (self.clone(), a.clone(), away.clone());
            tokio::spawn(language::con(self.db.lingua(user), async move {
                if let Err(e) = c.answer_away(&a, &away, &q).await {
                    tracing::warn!(casella = a.id, errore = %e, "risposta automatica non partita");
                    let _ = c.db.untell_away(&a.id, &q.to.address);
                }
            }));
        }
        Ok(())
    }
    /// It counts among what one may send in a day. No copy in Sent: it would fill up with the same message.
    async fn answer_away(&self, a: &Account, away: &Away, q: &Question) -> Esito<()> {
        let subject = if away.subject.is_empty() { tr!("Risposta automatica: {0}", oggetto(&q.subject, 150)) } else { away.subject.clone() };
        let body = uscita_a_parte(&format!("<p>{}</p>", scappa(&away.text).replace('\n', "<br>"))).await?;
        let b = Bozza { account_id: a.id.clone(), to: q.to.address.clone(), cc: String::new(), bcc: String::new(), subject, html: String::new(), in_reply_to: q.id.clone(), references: q.references.clone(), forward_from: None, replace_draft: None, answering: None,
            send_at: None, undo_seconds: 0, autosave: None, track: false, track_notice: false, await_until: None };
        let raw = [away::MARKS.as_bytes(), &compose::componi(a, &b, body, &[])?.0.crudo].concat();
        let busta = serde_json::to_vec(&Busta { crudo: crypto::b64(&raw), answering: None, assistente: None }).map_err(|e| Errore::Interno(e.to_string()))?;
        let _place = self.posto().await;
        let Some(id) = self.db.accoda_subito(&a.id, &busta, 1)? else { return Ok(()) };
        match compose::spedisci(a, &raw, adesso(), self.cfg.host_interni).await {
            Ok(_) => self.db.togli_uscita(&id),
            Err(e) => { self.db.ritira_uscita(&id)?; Err(e) }
        }
    }
}
