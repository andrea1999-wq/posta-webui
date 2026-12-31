//! Snoozed messages, coming back when it is time.
use super::*;

impl Hub {
    pub(super) fn wait_for_resurfaced(&self, mailbox: &str, id: &str) {
        let mut r = b(&self.resurfaced);
        r.retain(|_, t| *t > Instant::now());
        r.insert((mailbox.into(), id.into()), Instant::now() + Duration::from_secs(600));
    }
    pub(super) fn resurfaced(&self, mailbox: &str, id: &str) -> bool {
        b(&self.resurfaced).get(&(mailbox.to_string(), id.to_string())).is_some_and(|t| *t > Instant::now())
    }

    pub async fn snooze(&self, user: &str, r: &Ref, uids: &[u32], until: &str) -> Outcome<ActionOutcome> {
        let until = future_time(until)?;
        let (target, new) = self.mail.ensure(user, &r.account_id, FolderUse::Snoozed).await?;
        let created = new.then(|| target.clone());
        let mut e = if r.folder == target {
            self.mail.verify_validity(user, r).await?;
            self.db.snooze(&r.account_id, &r.folder, &r.uid_validity, uids, until)?;
            ActionOutcome::default()
        } else {
            let e = self.mail.action(user, r, uids, &Action::Move { destination: target.clone() }).await?;
            let u = e
                .undo
                .as_ref()
                .ok_or_else(|| AppError::Server(tr!("Il server non ha detto dove sono finiti i messaggi in \"{0}\": non potranno tornare da soli, vanno rimessi a mano.", target)))?;
            self.db.snooze(&r.account_id, &u.folder, &u.uid_validity, &u.uids, until)?;
            e
        };
        e.created = created;
        self.wake_snoozes.notify_one();
        Ok(e)
    }
    pub async fn wake_snoozed(&self, user: &str, r: &Ref, uids: &[u32]) -> Outcome<ActionOutcome> {
        self.mail.verify_validity(user, r).await?;
        for &uid in uids {
            self.mail
                .resurface(user, &Ref { uid, ..r.clone() }, false, |id| self.wait_for_resurfaced(&r.account_id, id))
                .await?;
            self.db.remove_snoozed(&r.account_id, &r.folder, &r.uid_validity, &[uid])?;
        }
        Ok(ActionOutcome::default())
    }
    pub(super) async fn snooze_round(self: &Arc<Self>) {
        let now = right_now();
        let mut by_mailbox: HashMap<String, Vec<Suspended>> = HashMap::new();
        for s in self.db.due_snoozed(now).unwrap_or_default() {
            if b(&self.retry).get(&s.account_id).is_none_or(|r| r.0 <= now) {
                by_mailbox.entry(s.account_id.clone()).or_default().push(s)
            }
        }
        futures::future::join_all(by_mailbox.into_values().map(|l| self.wake_mailbox(l))).await;
        let now = right_now();
        let mut between = self.db.next_snoozed().ok().flatten().map_or(60_000, |t| t - now);
        if between <= 0 {
            between = b(&self.retry).values().map(|r| r.0 - now).filter(|t| *t > 0).min().unwrap_or(1000)
        }
        tokio::select! { _ = sleep(Duration::from_millis(between.clamp(50, 60_000) as u64)) => {}, _ = self.wake_snoozes.notified() => {} }
    }
    pub(super) async fn wake_mailbox(self: &Arc<Self>, l: Vec<Suspended>) {
        let (user, mailbox) = (l[0].user_id.clone(), l[0].account_id.clone());
        let (mut came_back, mut folders) = (vec![], HashSet::from(["INBOX".to_string()]));
        let mut error = None;
        for s in &l {
            let r = Ref {
                account_id: mailbox.clone(),
                folder: s.folder.clone(),
                uid: s.uid,
                uid_validity: s.uid_validity.clone(),
            };
            match self.mail.resurface(&user, &r, true, |id| self.wait_for_resurfaced(&mailbox, id)).await {
                Ok(m) => {
                    // If it's gone (moved or deleted elsewhere) just forget it.
                    let _ = self.db.remove_snoozed(&mailbox, &s.folder, &s.uid_validity, &[s.uid]);
                    folders.insert(s.folder.clone());
                    if let Some(m) = m {
                        came_back.push(News {
                            uid: m.uid,
                            validity: m.validity.unwrap_or_default(),
                            from: m.from,
                            subject: m.subject,
                            ..Default::default()
                        })
                    }
                }
                Err(e) => {
                    error = Some(e);
                    break;
                }
            }
        }
        match error {
            None => {
                b(&self.retry).remove(&mailbox);
            }
            Some(e) => {
                // Folder deleted by the user elsewhere: don't retry forever.
                let c = self.mail.folders(&user, &mailbox).await;
                if c.get("error").is_none()
                    && let Some(f) = c["folders"].as_array()
                {
                    for s in l.iter().filter(|s| !f.iter().any(|f| f["path"] == s.folder.as_str())) {
                        let _ = self.db.remove_snoozed(&mailbox, &s.folder, &s.uid_validity, &[s.uid]);
                    }
                }
                let mut r = b(&self.retry);
                let d = r.get(&mailbox).map_or(30_000, |r| (r.1 * 2).min(3_600_000));
                r.insert(mailbox.clone(), (right_now() + d, d));
                tracing::warn!(mailbox, error = %e, "messaggi posticipati non ancora riportati, riprovo");
            }
        }
        if came_back.is_empty() {
            return;
        }
        for c in folders {
            self.event(&user, json!({"type": "mailbox", "accountId": mailbox, "folder": c}))
        }
        for m in &came_back {
            self.event(
                &user,
                json!({
                    "type": "snoozeEnded",
                    "accountId": mailbox,
                    "uid": m.uid,
                    "uidValidity": m.validity,
                    "from": m.from.as_ref().map_or("", |a| if a.name.is_empty() { &a.address } else { &a.name }),
                    "subject": m.subject,
                }),
            )
        }
        self.notify(&user, &mailbox, came_back, true).await;
    }
}
