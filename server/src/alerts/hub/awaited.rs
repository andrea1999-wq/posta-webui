//! Messages one is waiting an answer to: who answered is noticed as it arrives; when the time has passed and nobody has, the writer is told.
use super::*;

/// How many of the latest arrivals are looked at each time.
const LATEST: u32 = 30;
const TRY_AGAIN: i64 = 10 * 60_000;

impl Hub {
    pub fn await_answer(&self, account: &str, message: &str, due: i64, data: &Value) -> Outcome<()> {
        self.db.await_answer(account, message, due, data)?;
        self.wake_awaited.notify_one();
        Ok(())
    }
    pub fn await_until(&self, id: &str, due: i64) -> Outcome<bool> {
        let r = self.db.await_until(id, due)?;
        self.wake_awaited.notify_one();
        Ok(r)
    }
    /// `i` has the inbox open.
    pub(super) async fn awaited_arrivals(&self, user: &str, account: &str, i: &mut Imap) -> Outcome<()> {
        let waiting = self.db.awaited_in(account)?;
        let n = i.opened.as_ref().map_or(0, |a| a.exist);
        if waiting.is_empty() || n == 0 {
            return Ok(());
        }
        let mine = self.db.my_addresses(user)?;
        let l = i
            .fetch(&format!("{}:{n}", n.saturating_sub(LATEST - 1).max(1)), &format!("UID {}", msg::HEADERS), false)
            .await?;
        let mut any = false;
        for w in waiting {
            if l.iter().filter_map(|m| m.sections.first()).any(|h| crate::mailbox::answers(h, &w.message, &mine)) {
                any |= self.db.stop_awaiting(&w.id)?
            }
        }
        if any {
            self.event(user, json!({"type": "awaited"}))
        }
        Ok(())
    }
    pub(super) async fn awaited_round(self: &Arc<Self>) {
        for w in self.db.awaited_due(right_now()).unwrap_or_else(|e| {
            tracing::error!(error = %e, "le risposte attese non si leggono");
            vec![]
        }) {
            let r = match self.mail.answered(&w.user, &w.account, &w.message).await {
                Ok(true) | Err(AppError::Missing(_)) => {
                    self.db.stop_awaiting(&w.id).map(|_| self.event(&w.user, json!({"type": "awaited"})))
                }
                Ok(false) => match self.db.awaited_late(&w.id) {
                    Ok(true) => {
                        self.nobody_answered(&w).await;
                        Ok(())
                    }
                    r => r.map(drop),
                },
                Err(e) => {
                    tracing::info!(mailbox = w.account, error = %e, "risposta attesa non controllata, riprovo");
                    self.db.await_until(&w.id, right_now() + TRY_AGAIN).map(drop)
                }
            };
            if let Err(e) = r {
                tracing::error!(error = %e, "risposta attesa non aggiornata")
            }
        }
        let next = self.db.next_awaited().ok().flatten().map_or(60_000, |t| (t - right_now()).clamp(1000, 60_000));
        tokio::select! { _ = sleep(Duration::from_millis(next as u64)) => {}, _ = self.wake_awaited.notified() => {} }
    }
    async fn nobody_answered(&self, w: &crate::db::Awaited) {
        self.event(&w.user, json!({"type": "awaited", "late": w.id}));
        let Ok(Some(u)) = self.db.user(&w.user) else { return };
        if !u.preferences.mail_alerts {
            return;
        }
        let v = language::sync_scope(u.language, || {
            let to = w.data["to"]
                .as_array()
                .into_iter()
                .flatten()
                .find_map(|a| a["name"].as_str().filter(|x| !x.is_empty()).or(a["address"].as_str()))
                .unwrap_or_default();
            let body = if u.preferences.notification_content == "minimal" {
                tr!("Apri Posta per vedere quale.")
            } else {
                format!("{}: {}", truncate(to, 80), subject(w.data["subject"].as_str().unwrap_or(""), 150))
            };
            json!({
                "title": tr!("Nessuno ha ancora risposto"),
                "body": body,
                "tag": format!("awaited:{}", w.id),
                "url": "/?awaited=1",
            })
        });
        self.push_elsewhere(&w.user, &v).await;
    }
}
