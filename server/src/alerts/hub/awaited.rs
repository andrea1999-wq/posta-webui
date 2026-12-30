//! Messages one is waiting an answer to: who answered is noticed as it arrives; when the time has passed and nobody has, the writer is told.
use super::*;

/// How many of the latest arrivals are looked at each time.
const LATEST: u32 = 30;
const TRY_AGAIN: i64 = 10 * 60_000;

impl Centro {
    pub fn await_answer(&self, account: &str, message: &str, due: i64, data: &Value) -> Esito<()> {
        self.db.await_answer(account, message, due, data)?;
        self.wake_awaited.notify_one();
        Ok(())
    }
    pub fn await_until(&self, id: &str, due: i64) -> Esito<bool> { let r = self.db.await_until(id, due)?; self.wake_awaited.notify_one(); Ok(r) }
    /// `i` has the inbox open.
    pub(super) async fn awaited_arrivals(&self, user: &str, account: &str, i: &mut Imap) -> Esito<()> {
        let waiting = self.db.awaited_in(account)?;
        let n = i.aperta.as_ref().map_or(0, |a| a.esistono);
        if waiting.is_empty() || n == 0 { return Ok(()) }
        let mine = self.db.miei_indirizzi(user)?;
        let l = i.prendi(&format!("{}:{n}", n.saturating_sub(LATEST - 1).max(1)), &format!("UID {}", msg::INTESTAZIONI), false).await?;
        let mut any = false;
        for w in waiting { if l.iter().filter_map(|m| m.sezioni.first()).any(|h| crate::mailbox::answers(h, &w.message, &mine)) { any |= self.db.stop_awaiting(&w.id)? } }
        if any { self.evento(user, json!({"type": "awaited"})) }
        Ok(())
    }
    pub(super) async fn awaited_round(self: &Arc<Self>) {
        for w in self.db.awaited_due(adesso()).unwrap_or_else(|e| { tracing::error!(errore = %e, "le risposte attese non si leggono"); vec![] }) {
            let r = match self.posta.answered(&w.user, &w.account, &w.message).await {
                Ok(true) | Err(Errore::Assente(_)) => self.db.stop_awaiting(&w.id).map(|_| self.evento(&w.user, json!({"type": "awaited"}))),
                Ok(false) => match self.db.awaited_late(&w.id) { Ok(true) => { self.nobody_answered(&w).await; Ok(()) } r => r.map(drop) },
                Err(e) => { tracing::info!(casella = w.account, errore = %e, "risposta attesa non controllata, riprovo"); self.db.await_until(&w.id, adesso() + TRY_AGAIN).map(drop) }
            };
            if let Err(e) = r { tracing::error!(errore = %e, "risposta attesa non aggiornata") }
        }
        let next = self.db.next_awaited().ok().flatten().map_or(60_000, |t| (t - adesso()).clamp(1000, 60_000));
        tokio::select! { _ = sleep(Duration::from_millis(next as u64)) => {}, _ = self.wake_awaited.notified() => {} }
    }
    async fn nobody_answered(&self, w: &crate::db::Awaited) {
        self.evento(&w.user, json!({"type": "awaited", "late": w.id}));
        let Ok(Some(u)) = self.db.utente(&w.user) else { return };
        if !u.preferenze.mail_alerts { return }
        let v = language::qui(u.lingua, || {
            let to = w.data["to"].as_array().into_iter().flatten().find_map(|a| a["name"].as_str().filter(|x| !x.is_empty()).or(a["address"].as_str())).unwrap_or_default();
            let body = if u.preferenze.notification_content == "minimal" { tr!("Apri Posta per vedere quale.") } else { format!("{}: {}", taglia(to, 80), oggetto(w.data["subject"].as_str().unwrap_or(""), 150)) };
            json!({"title": tr!("Nessuno ha ancora risposto"), "body": body, "tag": format!("awaited:{}", w.id), "url": "/?awaited=1"})
        });
        self.spingi_altrove(&w.user, &v).await;
    }
}
