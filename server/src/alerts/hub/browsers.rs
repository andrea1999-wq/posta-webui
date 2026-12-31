//! Connected browsers and devices: who is there, and who is looking.
use super::*;

impl Hub {
    pub fn connect(self: &Arc<Self>, user: &str, session: &str) -> (u64, mpsc::Receiver<PushMessage>) {
        let (send, receive) = mpsc::channel(256);
        let n = self.n.fetch_add(1, Ordering::Relaxed);
        b(&self.present)
            .entry(user.into())
            .or_default()
            .insert(n, Present { send, session: session.into(), active: false, device: false, reminders: false });
        self.guards(user);
        (n, receive)
    }
    /// Connects an app: it immediately gets the alerts after number `from`, then the new ones; those of the appointments only
    /// with `reminders`, because older apps have no way to turn them off.
    pub fn enter_device(
        self: &Arc<Self>,
        user: &str,
        session: &str,
        from: Option<i64>,
        reminders: bool,
    ) -> Outcome<(u64, mpsc::Receiver<PushMessage>)> {
        // First connection ever: starts from now, no alerts for mail that already arrived.
        if from.is_none() && !self.with_push(user) {
            self.db.forget_marks(user)?
        }
        let (send, receive) = mpsc::channel(256);
        let n = self.n.fetch_add(1, Ordering::Relaxed);
        {
            // With both lists locked no alert is lost or arrives twice.
            let mut p = b(&self.present);
            let r = b(&self.recent);
            let l = p.entry(user.into()).or_default();
            if l.values().filter(|p| p.device).count() >= MAX_DEVICES {
                return Err(AppError::Code(429, tr!("Troppi dispositivi collegati")));
            }
            if let Some(from) = from {
                for (id, v) in
                    r.get(user).into_iter().flatten().filter(|x| x.0 > from && (reminders || x.1["event"] != true))
                {
                    let _ = send.try_send(PushMessage::Event(json!({"id": id, "data": v})));
                }
            }
            l.insert(n, Present { send, session: session.into(), active: false, device: true, reminders });
        }
        // From now on there is someone to tell: the calendars are read at once, not at the next round.
        if reminders && b(&self.reminder_apps).insert(user.into()) {
            self.calendars.moved(user)
        }
        // If the watcher was running with nobody to alert, it restarts: it announces what arrived meanwhile.
        let g: Vec<String> = b(&self.guards).keys().filter(|k| k.0 == user).map(|k| k.1.clone()).collect();
        for c in g {
            if self.to_announce(user) == 1 {
                self.mailbox_changed(user, &c)
            }
        }
        self.guards(user);
        Ok((n, receive))
    }
    /// How many receive alerts: browser subscriptions and connected apps.
    pub(super) fn to_announce(&self, user: &str) -> usize {
        self.db.subscriptions(user).map_or(0, |l| l.len())
            + b(&self.present).get(user).map_or(0, |l| l.values().filter(|p| p.device).count())
    }
    /// Someone to tell about an appointment: an app that shows them, a subscribed browser, or an open page.
    pub fn hears_reminders(&self, user: &str) -> bool {
        b(&self.reminder_apps).contains(user)
            || self.db.subscriptions(user).is_ok_and(|l| !l.is_empty())
            || b(&self.present).get(user).is_some_and(|l| l.values().any(|p| !p.device))
    }
    pub fn page_closed(self: &Arc<Self>, user: &str, n: u64) {
        let mut p = b(&self.present);
        if let Some(l) = p.get_mut(user) {
            l.remove(&n);
            if l.is_empty() {
                p.remove(user);
            }
        }
        drop(p);
        // Reloading the page must not restart all the connections.
        let (c, u) = (self.clone(), user.to_string());
        tokio::spawn(async move {
            sleep(Duration::from_secs(20)).await;
            c.guards(&u)
        });
    }
    pub fn set_active(&self, user: &str, n: u64, active: bool) {
        if let Some(p) = b(&self.present).get_mut(user).and_then(|l| l.get_mut(&n)) {
            p.active = active
        }
    }
    /// The user no longer exists: nor do their latest alerts.
    pub fn forget_user(&self, user: &str) {
        b(&self.present).remove(user);
        b(&self.shown).remove(user);
        b(&self.recent).remove(user);
        b(&self.reminder_apps).remove(user);
    }
    pub(super) fn in_front(&self, user: &str) -> bool {
        b(&self.present).get(user).is_some_and(|l| l.values().any(|p| p.active))
    }
    pub fn event(&self, user: &str, v: Value) {
        for p in b(&self.present).get(user).into_iter().flat_map(|l| l.values()).filter(|p| !p.device) {
            let _ = p.send.try_send(PushMessage::Event(v.clone()));
        }
    }
    /// Immediately detaches the browsers of closed sessions.
    pub fn disconnect(self: &Arc<Self>, user: &str, selects: impl Fn(&str) -> bool) {
        if let Some(l) = b(&self.present).get_mut(user) {
            l.retain(|_, p| {
                let gone = selects(&p.session);
                if gone {
                    let _ = p.send.try_send(PushMessage::Close);
                }
                !gone
            })
        }
        self.guards(user);
    }
}
