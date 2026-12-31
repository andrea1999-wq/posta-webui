//! Outgoing messages, with their retries and the copy among the sent ones.
use super::*;

impl Hub {
    pub fn enqueue(
        &self,
        user: &str,
        mailbox: &str,
        when: i64,
        scheduled: bool,
        envelope: &Envelope,
    ) -> Outcome<String> {
        let id = self
            .db
            .enqueue(
                mailbox,
                when,
                scheduled,
                &serde_json::to_vec(envelope).map_err(|e| AppError::Internal(e.to_string()))?,
                compose::recipients_of(&crypto::from_b64(&envelope.raw).unwrap_or_default()).len(),
            )?
            .ok_or_else(|| AppError::Data(tr!("Ci sono già troppi messaggi in attesa di partire")))?;
        self.wake_outbox.notify_one();
        self.event(user, json!({"type": "outbox"}));
        Ok(id)
    }
    pub fn envelope(&self, u: &Outgoing) -> Outcome<(Vec<u8>, Envelope)> {
        use base64::Engine;
        let x: Envelope =
            serde_json::from_slice(&self.db.open_outgoing(u)?).map_err(|e| AppError::Internal(e.to_string()))?;
        Ok((
            base64::engine::general_purpose::STANDARD.decode(&x.raw).map_err(|e| AppError::Internal(e.to_string()))?,
            x,
        ))
    }
    /// An assistant queued a message: the minute to stop it is only useful if the user knows.
    pub async fn notify_assistant(
        &self,
        user: &str,
        id: &str,
        name: &str,
        to: &str,
        subject_text: &str,
        duration: u32,
    ) {
        self.event(user, json!({"type": "outbox", "assistant": name}));
        let smallest =
            self.db.user(user).ok().flatten().is_none_or(|u| u.preferences.notification_content == "minimal");
        let explanation = if smallest {
            String::new()
        } else {
            format!("\n{}", tr!("A {0}: {1}", truncate(to, 100), subject(subject_text, 100)))
        };
        self.push_to(
            user,
            &json!({
                "title": tr!("“{0}” sta per spedire un messaggio", name),
                "body": tr!("Parte fra un minuto: apri per fermarlo.") + &explanation,
                "tag": format!("uscita:{id}"),
                "url": "/?outbox=1",
            }),
            duration,
            true,
        )
        .await;
    }
    /// The assistant's message no longer leaves: remove the alert.
    pub async fn remove_outgoing_notice(&self, user: &str, id: &str) {
        self.push_to(user, &json!({"type": "clear", "tags": [format!("uscita:{id}")]}), NOTICE_LIFETIME, false).await;
    }
    pub fn wake(&self) {
        self.wake_outbox.notify_one()
    }
    pub(super) async fn outbox_round(self: &Arc<Self>) {
        let expired = self.db.outgoing_expired(right_now()).unwrap_or_else(|e| {
            tracing::error!(error = %e, "la posta in uscita non si legge");
            vec![]
        });
        for id in expired {
            // First the slot, then the message: at most as many are in memory as are leaving.
            let slot = self.slot().await;
            let Ok(Some(u)) = self.db.one_outgoing(&id) else { continue };
            // Whoever manages to change the state is the only one that sends, or saves the copy.
            let copy = u.state == "sent";
            let (from, a) = if copy { ("sent", "saving") } else { ("waiting", "sending") };
            if !self.db.outgoing_state(&id, from, a, None, None).unwrap_or(false) {
                continue;
            }
            let s = self.clone();
            tokio::spawn(language::scope(self.db.language(&u.user_id), async move {
                let _slot = slot;
                if copy { s.retry_copy(u).await } else { s.dispatch_waiting(u).await }
            }));
        }
        let between = self.db.next_outgoing().ok().flatten().map_or(60_000, |t| (t - right_now()).clamp(20, 60_000));
        tokio::select! { _ = sleep(Duration::from_millis(between as u64)) => {}, _ = self.wake_outbox.notified() => {} }
    }
    /// Permission to send: a few at a time, and none after `stop`.
    pub(super) async fn slot(&self) -> tokio::sync::OwnedSemaphorePermit {
        self.sends.clone().acquire_owned().await.expect("mai chiuso")
    }
    /// The server is shutting down: nothing leaves any more and we wait for what is already leaving, so no send is left uncertain.
    pub async fn stop(&self) {
        if let Ok(p) = self.sends.acquire_many(PARALLEL_SENDS).await {
            p.forget()
        }
    }
    /// The result of a send must be written: a full or busy disk usually passes. If it doesn't the row stays as is, and as is it doesn't leave again.
    pub(super) async fn retry_write<T>(&self, f: impl Fn(&Database) -> Outcome<T>) -> Outcome<T> {
        let mut waits = [1, 5, 15].into_iter();
        loop {
            match (f(&self.db), waits.next()) {
                (Err(e), Some(s)) => {
                    tracing::warn!(error = %e, "esito di un invio non scritto, riprovo");
                    sleep(Duration::from_secs(s)).await
                }
                (Err(e), None) => {
                    tracing::error!(error = %e, "esito di un invio non scritto");
                    return Err(e);
                }
                (ok, _) => return ok,
            }
        }
    }
    /// Sends right away and tells how it went: copy saved and warning. The send completes even if the requester goes away; if
    /// it then fails, and there's nobody left to tell, the message stays in the queue.
    pub async fn dispatch_now(
        self: &Arc<Self>,
        user: &str,
        a: Account,
        envelope: Envelope,
        raw: Vec<u8>,
    ) -> Outcome<(bool, Option<String>)> {
        let (tell, outcome) = tokio::sync::oneshot::channel();
        let (c, user) = (self.clone(), user.to_string());
        language::spawn(async move {
            let _slot = c.slot().await;
            let id = match serde_json::to_vec(&envelope)
                .map_err(|e| AppError::Internal(e.to_string()))
                .and_then(|x| c.db.enqueue_now(&a.id, &x, compose::recipients_of(&raw).len()))
                .and_then(|x| x.ok_or_else(|| AppError::Missing(tr!("Casella non trovata"))))
            {
                Ok(id) => id,
                Err(e) => {
                    let _ = tell.send(Err(e));
                    return;
                }
            };
            match compose::dispatch(&a, &raw, right_now(), c.cfg.internal_hosts).await {
                Ok(sent) => {
                    let _ = tell.send(Ok(c.after_send(&user, &a, &sent, envelope.answering.as_ref(), &id).await));
                }
                Err(e) => {
                    let m = e.to_string();
                    if tell.send(Err(e)).is_ok() {
                        let _ = c.retry_write(|db| db.withdraw_outgoing(&id)).await;
                    } else {
                        let _ = c.retry_write(|db| db.outgoing_state(&id, "sending", "failed", None, Some(&m))).await;
                    }
                }
            }
            c.event(&user, json!({"type": "outbox"}));
        });
        outcome.await.unwrap_or_else(|_| Err(AppError::Internal("invio interrotto".into())))
    }
    pub(super) async fn dispatch_waiting(self: Arc<Self>, u: Outgoing) {
        let outcome = async {
            let (raw, envelope) = self.envelope(&u)?;
            let a = self.db.mailbox(&u.user_id, &u.account_id)?;
            let sent = compose::dispatch(&a, &raw, right_now(), self.cfg.internal_hosts).await?;
            Ok::<_, AppError>((a, sent, envelope))
        }
        .await;
        match outcome {
            Ok((a, sent, envelope)) => {
                let (_, notice) = self.after_send(&u.user_id, &a, &sent, envelope.answering.as_ref(), &u.id).await;
                self.event(&u.user_id, json!({"type": "outbox", "sent": u.id, "warning": notice}));
                // Replaces the earlier alert: whoever wasn't there must know what left in their name.
                if let Some(n) = envelope.assistant {
                    self.push_to(
                        &u.user_id,
                        &json!({
                            "title": tr!("“{0}” ha spedito un messaggio", n),
                            "body": tr!("Lo trovi in Inviati."),
                            "tag": format!("uscita:{}", u.id),
                            "url": "/",
                        }),
                        NOTICE_LIFETIME,
                        false,
                    )
                    .await;
                }
            }
            Err(AppError::Network(m)) if u.attempts + 1 < MAX_ATTEMPTS => {
                let between = (30_000i64 << u.attempts).min(3_600_000);
                tracing::info!(mailbox = u.account_id, error = m, between, "invio rimandato");
                let _ = self
                    .retry_write(|db| {
                        db.outgoing_state(&u.id, "sending", "waiting", Some(right_now() + between), Some(&m))
                    })
                    .await;
                self.event(&u.user_id, json!({"type": "outbox"}));
                self.wake_outbox.notify_one();
            }
            Err(e) => {
                let _ = self
                    .retry_write(|db| db.outgoing_state(&u.id, "sending", "failed", None, Some(&e.to_string())))
                    .await;
                self.event(&u.user_id, json!({"type": "outbox", "failed": u.id, "error": e.to_string()}));
                self.push_elsewhere(
                    &u.user_id,
                    &json!({
                        "title": tr!("Messaggio non inviato"),
                        "body": tr!("Apri Posta per vedere il motivo e riprovare."),
                        "tag": format!("uscita:{}", u.id),
                        "url": "/",
                    }),
                )
                .await;
            }
        }
    }
    /// The message has left: from here on problems are warnings, not errors. The copy for Sent stays in the queue until
    /// it's saved; `id` is its row.
    pub async fn after_send(
        &self,
        user: &str,
        a: &Account,
        sent: &[u8],
        answering: Option<&Ref>,
        id: &str,
    ) -> (bool, Option<String>) {
        let (mut saved, mut notice) = (false, None);
        // Whether it is followed or not: from now on somebody may open it.
        let seen = msg::read(sent);
        if let Err(e) = self.mail.mail_unsubscriptions(user, &a.id, &seen.a, &seen.subject) {
            tracing::warn!(error = %e, "disiscrizione non segnata")
        }
        if let Some(m) = seen.thread.message_id
            && let Err(e) = self.db.mark_left(user, &a.id, &m)
        {
            tracing::warn!(error = %e, "partenza non segnata")
        }
        if a.append_sent {
            let envelope = serde_json::to_vec(&Envelope { raw: crypto::b64(sent), answering: None, assistant: None })
                .unwrap_or_default();
            let written = self.retry_write(|db| db.mark_sent(id, &envelope)).await;
            match self.save_copy(user, &a.id, sent, false).await {
                Ok(c) => {
                    saved = c;
                    if !c {
                        notice = Some(tr!("Questa casella non ha una cartella Inviati: la copia non c'è."))
                    }
                    let _ = self.retry_write(|db| db.remove_outgoing(id)).await;
                }
                Err(e) => {
                    notice = Some(match written {
                        Ok(()) => {
                            self.postpone_copy(id, 1, &e).await;
                            tr!("La copia in Inviati non è riuscita, ci riprovo da solo: {0}", e)
                        }
                        Err(_) => tr!("La copia in Inviati non è riuscita: {0}", e),
                    })
                }
            }
        } else {
            let _ = self.retry_write(|db| db.remove_outgoing(id)).await;
        }
        if let Some(r) = answering {
            self.mail.mark_answered(user, r).await
        }
        (saved, notice)
    }
    /// False if the mailbox has no Sent folder. `maybe`: an earlier attempt may have succeeded silently, so first we check whether the copy is already there.
    pub(super) async fn save_copy(&self, user: &str, mailbox: &str, sent: &[u8], maybe: bool) -> Outcome<bool> {
        let Some(c) = self.mail.special(user, mailbox, FolderUse::Sent).await? else { return Ok(false) };
        if maybe
            && let Some(id) = msg::read(sent).thread.message_id
            && self.mail.contains(user, mailbox, &c, &id).await?
        {
            return Ok(true);
        }
        self.mail.add(user, mailbox, &c, sent, "\\Seen").await?;
        self.event(user, json!({"type": "mailbox", "accountId": mailbox, "folder": c}));
        Ok(true)
    }
    pub(super) async fn postpone_copy(&self, id: &str, attempts: u32, e: &AppError) {
        let between = (60_000i64 << attempts.min(6)).min(3_600_000);
        let _ = self
            .retry_write(|db| {
                db.outgoing_state(id, "saving", "sent", Some(right_now() + between), Some(&e.to_string()))
            })
            .await;
        self.wake_outbox.notify_one();
    }
    pub(super) async fn retry_copy(self: Arc<Self>, u: Outgoing) {
        let outcome = async {
            let (sent, _) = self.envelope(&u)?;
            self.save_copy(&u.user_id, &u.account_id, &sent, true).await
        }
        .await;
        match outcome {
            Ok(_) => {
                let _ = self.retry_write(|db| db.remove_outgoing(&u.id)).await;
            }
            Err(e) => self.postpone_copy(&u.id, u.attempts + 1, &e).await,
        }
        self.event(&u.user_id, json!({"type": "outbox"}));
    }
}
