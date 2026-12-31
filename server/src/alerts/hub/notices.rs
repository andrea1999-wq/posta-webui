//! Notifications: what they say, and to whom they go.
use super::*;

pub(super) fn truncate(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > n { s.chars().take(n - 1).chain(['…']).collect() } else { s }
}
pub(super) fn sender(a: &Option<MailAddress>) -> String {
    let n = a.as_ref().map_or("", |a| if a.name.is_empty() { &a.address } else { &a.name });
    if n.is_empty() { tr!("Mittente sconosciuto") } else { truncate(n, 80) }
}
pub(super) fn subject(s: &str, n: usize) -> String {
    let t = truncate(s, n);
    if t.is_empty() { tr!("(senza oggetto)") } else { t }
}

/// One notification per mailbox. With "minimal" content it never says who wrote or what.
pub(super) fn send_notice(a: &Account, l: &[News], complete: bool, resurfaced: bool) -> Value {
    let mailbox = truncate(&a.name, 80);
    if let [m] = l {
        let (tag, url) = m.uid.map_or((format!("{}:snooze", a.id), "/".into()), |u| {
            (format!("{}:{u}", a.id), format!("/?open={}.{}.{u}", a.id, m.validity))
        });
        let (title, body) = match (resurfaced, complete) {
            (true, c) => (
                tr!("Di nuovo in arrivo"),
                if c { format!("{}: {}", sender(&m.from), subject(&m.subject, 150)) } else { mailbox },
            ),
            // On two lines: the first is the subject, the second the start of the message.
            (false, true) if !m.preview.is_empty() => {
                (sender(&m.from), format!("{}\n{}", subject(&m.subject, 200), truncate(&m.preview, PREVIEW)))
            }
            (false, true) => (sender(&m.from), subject(&m.subject, 200)),
            (false, false) => (tr!("Nuovo messaggio"), mailbox),
        };
        let mut v = json!({"title": title, "body": body, "tag": tag, "url": url});
        if complete && !resurfaced && !m.preview.is_empty() {
            v["preview"] = true.into()
        }
        if let Some(c) = m.code.as_ref().filter(|_| complete && !resurfaced) {
            v["code"] = c.clone().into()
        }
        return v;
    }
    let n = l.len();
    let mut rows: Vec<String> = l
        .iter()
        .take(5)
        .map(|m| {
            let r = format!("{}: {}", sender(&m.from), subject(&m.subject, 100));
            if m.preview.is_empty() { r } else { format!("{r} – {}", truncate(&m.preview, 90)) }
        })
        .collect();
    if n > 5 {
        rows.push(tr!("e altri {0}", n - 5))
    }
    let title = match (resurfaced, complete) {
        (true, _) => tr!("{0} messaggi di nuovo in arrivo", n),
        (_, true) => tr!("{0} nuovi messaggi in {1}", n, mailbox),
        _ => tr!("{0} nuovi messaggi", n),
    };
    json!({
        "title": title,
        "body": if complete { rows.join("\n") } else { mailbox },
        "tag": format!("{}:{}", a.id, if resurfaced { "snooze" } else { "batch" }),
        "url": "/",
    })
}
/// The apps show several messages one by one, grouped by mailbox: each gets its own notification. Browsers keep the single one.
pub(super) fn one_by(a: &Account, l: &[News], complete: bool, resurfaced: bool) -> Vec<Value> {
    if !complete || resurfaced || l.len() < 2 || l.len() > MAX_SINGLE || l.iter().any(|n| n.uid.is_none()) {
        return vec![];
    }
    l.iter().map(|n| send_notice(a, std::slice::from_ref(n), true, false)).collect()
}

impl Hub {
    pub(super) async fn notify(self: &Arc<Self>, user: &str, mailbox: &str, l: Vec<News>, resurfaced: bool) {
        if l.is_empty() {
            return;
        }
        let (Ok(Some(u)), Ok(mailboxes)) = (self.db.user(user), self.db.mailboxes(user)) else { return };
        if !u.preferences.mail_alerts {
            return;
        }
        let Some(a) = mailboxes.iter().find(|a| a.id == mailbox) else { return };
        let mut v = language::sync_scope(u.language, || {
            send_notice(a, &l, u.preferences.notification_content != "minimal", resurfaced)
        });
        v["account"] = a.email.clone().into();
        if let Some(s) = u.preferences.account_sounds.get(mailbox) {
            v["sound"] = s.as_str().into()
        }
        let single = one_by(a, &l, u.preferences.notification_content != "minimal", resurfaced);
        if !single.is_empty() {
            v["items"] = single.clone().into()
        }
        if let Some(n) = self.mail.unread(user).await {
            v["badge"] = n.into()
        }
        if self.push_elsewhere(user, &v).await == 0 {
            return;
        }
        let tag = v["tag"].as_str().unwrap_or("").to_string();
        let mut m = b(&self.shown);
        let waiting = m.entry(user.into()).or_default();
        // A notification that also covers messages without a known UID can't close by itself.
        let expires = Instant::now() + Duration::from_secs(NOTICE_LIFETIME as u64);
        for (n, x) in l.iter().zip(&single) {
            if let (Some(uid), Some(tag)) = (n.uid, x["tag"].as_str()) {
                waiting.insert(
                    tag.into(),
                    Shown {
                        mailbox: mailbox.into(),
                        validity: n.validity.clone(),
                        uids: [uid].into(),
                        expires,
                        app_only: true,
                    },
                );
            }
        }
        if l.iter().all(|n| n.uid.is_some()) {
            waiting.insert(
                tag,
                Shown {
                    mailbox: mailbox.into(),
                    validity: l[0].validity.clone(),
                    uids: l.iter().filter_map(|n| n.uid).collect(),
                    expires,
                    app_only: false,
                },
            );
        } else {
            waiting.remove(&tag);
        }
        drop(m);
        // Not all servers report what is read elsewhere: we check now and then.
        let k = (user.to_string(), mailbox.to_string());
        if !b(&self.rechecks).insert(k.clone()) {
            return;
        }
        let s = self.clone();
        tokio::spawn(async move {
            while s.show(&k.0, &k.1) {
                sleep(Duration::from_secs(120)).await;
                s.close_read(&k.0, &k.1).await
            }
            b(&s.rechecks).remove(&k);
        });
    }
    pub(super) fn show(&self, user: &str, mailbox: &str) -> bool {
        let mut m = b(&self.shown);
        let Some(l) = m.get_mut(user) else { return false };
        l.retain(|_, s| s.expires > Instant::now());
        l.values().any(|s| s.mailbox == mailbox)
    }
    /// Something in the inbox was read or removed: notifications no longer needed close shortly.
    pub fn changed_arrival(self: &Arc<Self>, user: &str, mailbox: &str) {
        let k = (user.to_string(), mailbox.to_string());
        if !self.show(user, mailbox) || !b(&self.checks).insert(k.clone()) {
            return;
        }
        let s = self.clone();
        tokio::spawn(async move {
            sleep(Duration::from_secs(2)).await;
            b(&s.checks).remove(&k);
            s.close_read(&k.0, &k.1).await
        });
    }
    pub(super) async fn close_read(&self, user: &str, mailbox: &str) {
        let l: Vec<(String, String, Vec<u32>)> = b(&self.shown)
            .get(user)
            .into_iter()
            .flatten()
            .filter(|(_, s)| s.mailbox == mailbox)
            .map(|(t, s)| (t.clone(), s.validity.clone(), s.uids.iter().copied().collect()))
            .collect();
        let (mut finite, mut single) = (vec![], vec![]);
        for (tag, validity, uids) in l {
            let Ok(again) = self.mail.still_unread(user, mailbox, &validity, &uids).await else { return };
            let mut m = b(&self.shown);
            let Some(waiting) = m.get_mut(user) else { return };
            let Some(s) = waiting.get_mut(&tag) else { continue };
            // Meanwhile it may have been replaced by a newer notification: only the checked ones are removed.
            s.uids.retain(|u| again.contains(u) || !uids.contains(u));
            if s.uids.is_empty() {
                if waiting.remove(&tag).is_some_and(|s| s.app_only) { single.push(tag) } else { finite.push(tag) }
            }
        }
        // A push that shows nothing costs a browser's trust: what only the apps showed is closed only there.
        if !single.is_empty() {
            self.to_apps(user, &json!({"type": "clear", "tags": single}));
        }
        if finite.is_empty() {
            return;
        }
        finite.truncate(50);
        let mut v = json!({"type": "clear", "tags": finite});
        if let Some(n) = self.mail.unread(user).await {
            v["badge"] = n.into()
        }
        self.push_to(user, &v, NOTICE_LIFETIME, false).await;
    }
    pub async fn push_to(&self, user: &str, v: &Value, duration: u32, urgent: bool) -> usize {
        self.send_out(user, self.wrap(user, v), duration, urgent).await
    }
    /// Only to the browsers, not to the apps.
    pub async fn to_browsers(&self, user: &str, v: &Value, duration: u32) -> usize {
        let l = self.db.subscriptions(user).unwrap_or_default();
        self.send_out(user, (v.clone(), l, 0), duration, true).await
    }
    /// With the page open in front of the user, browsers stay quiet: it's already there. The phone in a pocket doesn't
    /// know that, so the apps are always told; what gets read meanwhile closes by itself.
    pub(super) async fn push_elsewhere(&self, user: &str, v: &Value) -> usize {
        let mut envelope = self.wrap(user, v);
        if self.in_front(user) {
            envelope.1.clear()
        }
        self.send_out(user, envelope, NOTICE_LIFETIME, true).await
    }
    /// First half of `push_to`: delivers to the apps and picks recipients right away, before the caller disconnects them.
    pub fn wrap(&self, user: &str, v: &Value) -> (Value, Vec<PushSubscription>, usize) {
        let mut v = v.clone();
        // Only the apps use them, and a push has little room.
        let single = v.as_object_mut().and_then(|o| o.remove("items"));
        if v.to_string().len() > MAX_CONTENT
            && let Some(c) = v["body"].as_str()
        {
            v["body"] = c.chars().take(400).collect::<String>().into()
        }
        // Apple revokes senders of notifications that show nothing: closings aren't sent to it.
        let silent = v["type"] == "clear";
        let l: Vec<PushSubscription> = self
            .db
            .subscriptions(user)
            .unwrap_or_default()
            .into_iter()
            .filter(|i| !(silent && i.endpoint.contains(".push.apple.com/")))
            .collect();
        let app = match single {
            Some(s) => {
                let mut x = v.clone();
                x["items"] = s;
                self.to_apps(user, &x)
            }
            None => self.to_apps(user, &v),
        };
        (v, l, app)
    }
    pub async fn send_out(
        &self,
        user: &str,
        (v, l, app): (Value, Vec<PushSubscription>, usize),
        duration: u32,
        urgent: bool,
    ) -> usize {
        let outcomes = futures::future::join_all(l.iter().map(|i| self.push.deliver(i, &v, duration, urgent))).await;
        for (i, e) in l.iter().zip(&outcomes) {
            if *e == Delivery::Vanished {
                let _ = self.db.remove_subscription(user, &i.endpoint);
            }
        }
        app + outcomes.iter().filter(|e| **e == Delivery::Done).count()
    }
    /// Delivers to connected apps and keeps a copy for those coming back shortly.
    pub fn to_apps(&self, user: &str, v: &Value) -> usize {
        let p = b(&self.present);
        let mut r = b(&self.recent);
        let l = r.entry(user.into()).or_default();
        // The number is the time: it grows even after a server restart.
        let id = right_now().max(l.back().map_or(0, |x| x.0 + 1));
        l.retain(|x| x.0 > id - NOTICE_LIFETIME as i64 * 1000);
        // A notification already closed is no longer announced to whoever reconnects.
        if let Some(t) = v["tags"].as_array() {
            l.retain(|x| !t.contains(&x.1["tag"]))
        }
        l.push_back((id, v.clone()));
        while l.len() > MAX_RECENT {
            l.pop_front();
        }
        p.get(user)
            .into_iter()
            .flat_map(|l| l.values())
            .filter(|p| {
                p.device
                    && (p.reminders || v["event"] != true)
                    && p.send.try_send(PushMessage::Event(json!({"id": id, "data": v}))).is_ok()
            })
            .count()
    }
}
