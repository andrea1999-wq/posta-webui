//! Watching the mailboxes for new mail.
use super::*;

/// How long a preparation waits for the one before it.
const PREPARING_LIMIT: Duration = Duration::from_secs(15 * 60);

impl Hub {
    pub(super) fn with_push(&self, user: &str) -> bool {
        self.to_announce(user) > 0
    }
    /// Starts or stops watching: needed while there's an open browser or a phone to alert.
    pub fn guards(self: &Arc<Self>, user: &str) {
        let serve =
            b(&self.present).get(user).is_some_and(|l| !l.is_empty()) || self.with_push(user) || self.away_on(user);
        let mailboxes: Vec<String> = if serve {
            self.db.mailboxes(user).unwrap_or_default().into_iter().map(|a| a.id).collect()
        } else {
            vec![]
        };
        let mut g = b(&self.guards);
        g.retain(|(u, c), h| {
            let wanted = u != user || mailboxes.contains(c);
            if !wanted {
                h.abort()
            }
            wanted && !h.is_finished()
        });
        for c in mailboxes {
            g.entry((user.into(), c.clone())).or_insert_with(|| {
                let (s, u) = (self.clone(), user.to_string());
                tokio::spawn(async move { s.watch_mailbox(u, c).await }).abort_handle()
            });
        }
    }
    /// The mailbox changed (password, server) or was deleted.
    pub fn mailbox_changed(self: &Arc<Self>, user: &str, mailbox: &str) {
        self.mail.forget(mailbox);
        if let Some(h) = b(&self.guards).remove(&(user.to_string(), mailbox.to_string())) {
            h.abort()
        }
        self.guards(user);
    }
    /// Keeps the list ready for the next opening. With an open page the page takes care of it.
    pub(super) fn prepare(self: &Arc<Self>, user: &str) {
        if !b(&self.to_prepare).insert(user.into()) {
            return;
        }
        let (c, u) = (self.clone(), user.to_string());
        tokio::spawn(async move {
            sleep(Duration::from_secs(2)).await;
            // One running and at most one waiting, which will see everything that arrived meanwhile: after a restart every
            // mailbox that connects asks for this, and one after the other they'd all start from scratch together.
            let one_at_a_time = b(&c.preparing).entry(u.clone()).or_default().clone();
            // Should that one get stuck, the lists don't stay old forever.
            let running = tokio::time::timeout(PREPARING_LIMIT, one_at_a_time.lock()).await.ok();
            b(&c.to_prepare).remove(&u);
            let opened = b(&c.present).get(&u).is_some_and(|l| l.values().any(|p| !p.device));
            let (Ok(Some(me)), Ok(l)) = (c.db.user(&u), c.db.mailboxes(&u)) else { return };
            let ids: Vec<String> = l.into_iter().map(|a| a.id).collect();
            if ids.is_empty() {
                return;
            }
            let s: Vec<ListSource> = ids.iter().map(|c| ListSource::new(c, "INBOX")).collect();
            let in_turns = Filter { in_turns: true, ..Default::default() };
            if !opened
                && let Err(e) = c
                    .mail
                    .list_all(&u, &s, None, me.preferences.page_size as usize, &in_turns, true, false)
                    .await
            {
                tracing::info!(error = %e, "elenco non preparato")
            }
            // Before the lists, for whoever is already looking, and after, for what has just arrived.
            let prepare_reads = || async {
                if let Err(e) = c.mail.prepare_reads(&u).await {
                    tracing::info!(error = %e, "messaggi non preparati")
                }
            };
            prepare_reads().await;
            c.mail.warm_up(&u, &ids, me.preferences.page_size as usize, true).await;
            prepare_reads().await;
            c.mail.prepare_images(&u, me.preferences.images(), me.preferences.block_trackers, &c.images).await;
            if me.preferences.contact_photos {
                c.images.prepare_photo(&u, c.mail.senders(&u)).await
            }
            drop(running);
            // The other lists even with the page open, which only watches its own. One running and at most one waiting.
            static ROW: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
            if !b(&c.to_warm).insert(u.clone()) {
                return;
            }
            let _f = ROW.lock().await;
            b(&c.to_warm).remove(&u);
            c.mail.warm_up(&u, &ids, me.preferences.page_size as usize, false).await;
        });
    }
    pub(super) async fn watch_mailbox(self: Arc<Self>, user: String, mailbox: String) {
        let (mut validity, mut wait) = (None, 5);
        loop {
            match self.look_at(&user, &mailbox, &mut validity, &mut wait).await {
                Err(AppError::Missing(_)) => return,
                Err(e) => tracing::info!(mailbox, error = %e, "sorveglianza interrotta, riprovo"),
                Ok(()) => {}
            }
            sleep(Duration::from_secs(wait)).await;
            wait = (wait * 2).min(300);
        }
    }
    pub(super) async fn look_at(
        self: &Arc<Self>,
        user: &str,
        mailbox: &str,
        validity: &mut Option<String>,
        wait: &mut u64,
    ) -> Outcome<()> {
        let a = self.db.mailbox(user, mailbox)?;
        let mut i = Imap::connect(&a.imap, self.cfg.internal_hosts).await?;
        let ap = i.open("INBOX").await?;
        let ev = |kind: &str| self.event(user, json!({"type": kind, "accountId": mailbox, "folder": "INBOX"}));
        self.prepare(user);
        // Nobody was watching until now.
        self.mail.folders_changed(mailbox);
        self.mail.subscriptions.arrived(mailbox);
        if let Some(v) = validity.as_ref() {
            if *v != ap.validity {
                self.mail.forget_ready(mailbox)
            }
            ev(if *v == ap.validity { "mailbox" } else { "reset" });
            self.changed_arrival(user, mailbox);
        }
        *validity = Some(ap.validity);
        self.new_mail(user, &a, &mut i).await?;
        self.away_arrivals(user, &a, &mut i).await?;
        if self.arrival_rules(user, mailbox, &mut i).await? > 0 {
            ev("mailbox")
        }
        self.awaited_arrivals(user, mailbox, &mut i).await?;
        // Only now: a server refusing what we ask must be tried less and less often, since every attempt makes the open pages reload.
        *wait = 5;
        let mut exists = ap.exist;
        loop {
            // What arrived while running other commands no longer comes through IDLE.
            // Some servers only tell that a message was read elsewhere once we stop waiting:
            // while a notification is visible we ask more often.
            let current = i.opened.as_ref().map_or(0, |a| a.exist);
            let n = if current != exists {
                Some((current > exists, current < exists))
            } else {
                i.await_turn(Duration::from_secs(if self.show(user, mailbox) { 30 } else { 9 * 60 }))
                    .await?
                    .map(|n| (n.arrivals, n.changes))
            };
            exists = i.opened.as_ref().map_or(0, |a| a.exist);
            let Some((arrivals, changes)) = n else { continue };
            // One notice per imported message would make every open page reload without pause.
            if self.import_now(mailbox) {
                for _ in 0..20 {
                    sleep(Duration::from_secs(1)).await;
                    if !self.import_now(mailbox) {
                        break;
                    }
                }
                i.noop().await?;
                exists = i.opened.as_ref().map_or(0, |a| a.exist)
            }
            // Our own changes, one notice per message: the page is told once, at the end.
            self.mail.folders_changed(mailbox);
            if !arrivals && self.mail.mark_in_progress(mailbox) {
                continue;
            }
            ev("mailbox");
            self.prepare(user);
            if arrivals {
                self.mail.subscriptions.arrived(mailbox);
                self.new_mail(user, &a, &mut i).await?;
                self.away_arrivals(user, &a, &mut i).await?;
                self.awaited_arrivals(user, mailbox, &mut i).await?;
                if self.arrival_rules(user, mailbox, &mut i).await? > 0 {
                    ev("mailbox");
                    self.prepare(user)
                }
            }
            if changes {
                self.changed_arrival(user, mailbox)
            }
        }
    }
    /// Alerts about messages past the last one announced. The first time it only sets the mark.
    pub(super) async fn new_mail(self: &Arc<Self>, user: &str, a: &Account, i: &mut Imap) -> Outcome<()> {
        if !self.with_push(user) {
            return Ok(());
        }
        let ap = i.opened.clone().ok_or_else(|| AppError::Internal("nessuna cartella aperta".into()))?;
        let marker = self.db.arrivals_marker(&a.id)?.filter(|s| s.0 == ap.validity);
        let Some((_, last)) = marker else {
            let u = if ap.exist > 0 { i.last_uid().await? } else { ap.next.saturating_sub(1) };
            return self.db.set_mark(&a.id, &ap.validity, u);
        };
        if ap.exist == 0 {
            return Ok(());
        }
        let Some(u) = self.db.user(user)? else { return Ok(()) };
        let (with_text, smallest) =
            (u.preferences.notification_content == "preview", u.preferences.notification_content == "minimal");
        let m: Vec<_> = i
            .fetch(
                &format!("{}:*", last + 1),
                &format!("UID FLAGS INTERNALDATE {}{}", if smallest { "" } else { "BODYSTRUCTURE " }, msg::HEADERS),
                true,
            )
            .await?
            .into_iter()
            .filter(|m| m.uid > last)
            .collect();
        let Some(max) = m.iter().map(|m| m.uid).max() else { return Ok(()) };
        self.db.set_mark(&a.id, &ap.validity, max)?;
        let mut parts: HashMap<u32, msg::Part> =
            m.iter().filter_map(|m| Some((m.uid, msg::preview_part(m.structure.as_ref()?)?))).collect();
        let corrected = crate::corrections::Corrected::of(&self.db, user)?;
        let mut fresh: Vec<News> = m
            .into_iter()
            .filter(|m| !m.flag.contains("\\seen"))
            .filter_map(|m| {
                let r = msg::summary(m.sections.first()?, m.arrival, 0, None);
                if r.thread
                    .message_id
                    .as_ref()
                    .is_some_and(|id| self.resurfaced(&a.id, id) || self.is_imported(&a.id, id))
                {
                    return None;
                }
                let c = corrected.of_message(r.from.first(), &r.subject, r.category);
                if u.preferences.notify_people_only && c != Category::Person {
                    return None;
                }
                Some(News {
                    uid: Some(m.uid),
                    validity: ap.validity.clone(),
                    from: r.from.into_iter().next(),
                    subject: r.subject,
                    ..Default::default()
                })
            })
            .collect();
        fresh.sort_by_key(|n| std::cmp::Reverse(n.uid));
        // The text gives the preview and the one-time code. Past a certain number there's a single notification, without
        // either. If it can't be read we alert all the same.
        if fresh.len() <= MAX_SINGLE {
            for n in &mut fresh {
                // In an HTML message the styles come first, and a plain one may be mostly addresses: a few KB wouldn't reach the words.
                if let Some((u, p)) = n.uid.and_then(|u| parts.remove_entry(&u))
                    && let Ok(t) = i
                        .fetch(
                            &u.to_string(),
                            &format!(
                                "UID BODY.PEEK[{}]<0.{}>",
                                p.number,
                                if p.kind == "text/html" { 32_768 } else { 16_384 }
                            ),
                            true,
                        )
                        .await
                    && let Some(b) = t.iter().find(|t| t.uid == u).and_then(|t| t.sections.first())
                {
                    let text = msg::text_of(b, &p);
                    n.code = crate::codes::find(&n.subject, &text);
                    if with_text {
                        n.preview = msg::without_quote(&msg::words_only(&text)).chars().take(PREVIEW + 1).collect()
                    }
                }
            }
        }
        if !fresh.is_empty() {
            let (s, u, a) = (self.clone(), u, a.clone());
            tokio::spawn(async move { s.notify(&u.id, &a.id, fresh, false).await });
        }
        Ok(())
    }
}
