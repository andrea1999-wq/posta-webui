//! Work done while nobody is using the mail: filling the categories.
use super::*;

/// Lists have their own connection: opening a message doesn't wait for them to finish.
/// The machine has little to spare: seven tenths of its processors were busy in the last minute.
pub(super) fn high_load() -> bool {
    let Some(n) = std::fs::read_to_string("/proc/loadavg").ok().and_then(|s| s.split(' ').next()?.parse::<f32>().ok())
    else {
        return false;
    };
    n > 0.7 * std::thread::available_parallelism().map_or(1.0, |n| n.get() as f32)
}
/// By mailbox, folder and UIDVALIDITY.
pub(super) fn group_up(l: &[Link]) -> HashMap<(String, String, String), Vec<u32>> {
    let mut o: HashMap<_, Vec<u32>> = HashMap::new();
    for x in l {
        o.entry((x.mailbox.clone(), x.folder.clone(), x.validity.clone())).or_default().push(x.uid)
    }
    o
}

impl Mail {
    pub fn mark_used(&self) {
        *lock(&self.used) = Some(Instant::now())
    }
    /// Work that can wait stands aside while someone is using the mail.
    pub(super) async fn wait_until_idle(&self, calm: Duration) {
        while lock(&self.used).is_some_and(|t| t.elapsed() < calm) {
            tokio::time::sleep(Duration::from_secs(3)).await
        }
    }
    /// The same, and not while the machine is busy with something else either: at most half an hour, or it would never be done.
    pub(super) async fn when_not_busy(&self, calm: Duration) {
        let from = Instant::now();
        loop {
            self.wait_until_idle(calm).await;
            if calm.is_zero() || !high_load() || from.elapsed() > Duration::from_secs(30 * 60) {
                return;
            }
            tokio::time::sleep(Duration::from_secs(20)).await;
        }
    }
    /// Puts in its category the mail that has none yet, newest first, one mailbox at a time and only when nobody has asked for
    /// anything for `calm`; and follows what was read, moved or deleted elsewhere.
    pub async fn update_topics(&self, mailboxes: &[(String, String)], calm: Duration) {
        let users: std::collections::BTreeSet<&str> = mailboxes.iter().map(|c| c.0.as_str()).collect();
        for u in users {
            if !self.topics.enabled(&self.db, u).unwrap_or(false) {
                continue;
            }
            // Twice only when enough was just learned to look again at the first ones.
            for _ in 0..2 {
                let (now, mut finished, mut read) = (Instant::now(), true, 0);
                for (_, c) in mailboxes.iter().filter(|c| c.0 == u) {
                    match self.update_mailbox(u, c, calm, &mut read).await {
                        Ok(f) => finished &= f,
                        // One that doesn't answer must not keep the others waiting forever.
                        Err(e) => tracing::info!(mailbox = c, error = %e, "mail non divise in categorie"),
                    }
                }
                let again = self.topics.ripen(&self.db, u, finished).unwrap_or(false);
                if let Err(e) = self.topics.keep(&self.db, u, finished) {
                    tracing::warn!(error = %e, "categorie: quello che hanno imparato non è salvato")
                }
                if read > 0 {
                    tracing::info!(read, finished, seconds = now.elapsed().as_secs(), "mail divise in categorie")
                }
                if !again {
                    break;
                }
            }
        }
    }
    /// True if nothing is left to do.
    pub(super) async fn update_mailbox(
        &self,
        user: &str,
        mailbox: &str,
        calm: Duration,
        read: &mut usize,
    ) -> Outcome<bool> {
        self.when_not_busy(calm).await;
        let end = Instant::now() + LINKS_TURN;
        let v = self.items(user, mailbox, false).await?;
        // Inbox and sent mail first. Not what is about to be thrown away, drafts, or Gmail's "All mail", which repeats the others.
        let mut folders: Vec<(u8, &str)> = v
            .iter()
            .filter(|x| can_open(x) && suspicious(&v, &x.path) != Some(true))
            .filter_map(|x| {
                Some((
                    match use_of(&v, x) {
                        Some(FolderUse::Inbox) => 0,
                        Some(FolderUse::Sent) => 1,
                        None | Some(FolderUse::Archive) => 2,
                        _ => return None,
                    },
                    x.path.as_str(),
                ))
            })
            .collect();
        folders.sort_unstable();
        self.db.places_only(mailbox, &folders.iter().map(|x| x.1.to_string()).collect())?;
        for (_, folder) in folders {
            let (s, who) = (ListSource::new(mailbox, folder), (mailbox.to_string(), folder.to_string()));
            let full_pass = lock(&self.gone_over).get(&who).is_none_or(|t| t.elapsed() > GOOD_LINKS);
            let mut i = self.lease_on(user, mailbox, &background_line(mailbox)).await?;
            let a = i.open(folder).await?;
            let place = self.db.open_place(mailbox, folder, &a.validity)?;
            let before = a.exist.saturating_sub(if full_pass { MAX_LINKS } else { RECENT_LINKS } - 1).max(1);
            let l = if a.exist == 0 { vec![] } else { i.fetch(&format!("{before}:*"), "UID FLAGS", false).await? };
            drop(i);
            let has = self.db.links_in(place)?;
            let ci: HashSet<u32> = l.iter().map(|m| m.uid).collect();
            let minimum = if before == 1 { 0 } else { ci.iter().copied().min().unwrap_or(0) };
            // Deleted or moved elsewhere. Below the first one looked at nothing is known.
            self.db.remove_links(
                place,
                &has.keys().copied().filter(|u| *u >= minimum && !ci.contains(u)).collect::<Vec<_>>(),
            )?;
            self.db.read_links(
                place,
                &l.iter()
                    .map(|m| (m.uid, m.flag.contains("\\seen")))
                    .filter(|(u, seen)| has.get(u).is_some_and(|x| x.seen != *seen))
                    .collect::<Vec<_>>(),
            )?;
            // Those to be looked at again may be further down than where it looked this time.
            let mut are_missing: Vec<u32> = ci
                .iter()
                .copied()
                .filter(|u| !has.contains_key(u))
                .chain(has.iter().filter(|(u, x)| x.again && (**u < minimum || ci.contains(u))).map(|x| *x.0))
                .collect();
            are_missing.sort_unstable_by(|a, b| b.cmp(a));
            for (n, uids) in are_missing.chunks(LINKS_TOGETHER).enumerate() {
                self.when_not_busy(calm).await;
                if Instant::now() > end {
                    return Ok(false);
                }
                let now = Instant::now();
                let mut i = self.lease_on(user, mailbox, &background_line(mailbox)).await?;
                open_valid(&mut i, folder, &a.validity).await?;
                let rows: Vec<Row> = self.rows_and(&mut i, &s, &a.validity, uids, false).await?.into_values().collect();
                drop(i);
                // Gone in the meantime: it isn't waited for.
                self.db.remove_links(
                    place,
                    &uids.iter().copied().filter(|u| !rows.iter().any(|r| r.uid == *u)).collect::<Vec<_>>(),
                )?;
                self.topics.arrived(&self.db, user, &rows)?;
                *read += rows.len();
                if n % 20 == 19 {
                    self.topics.keep(&self.db, user, false)?
                }
                // It rests as long as it worked: never more than half of a processor.
                if !calm.is_zero() {
                    tokio::time::sleep(now.elapsed().clamp(Duration::from_millis(300), Duration::from_secs(5))).await
                }
            }
            if full_pass {
                lock(&self.gone_over).insert(who, Instant::now());
            }
        }
        Ok(true)
    }
    /// Rows for these links, only if they are at hand: nothing is asked of the mail servers.
    pub(crate) fn known_rows(&self, l: &[Link]) -> Vec<Row> {
        let mut o = vec![];
        for ((c, f, v), uids) in group_up(l) {
            self.rows_from_disk(&ListSource::new(&c, &f), &v, &uids);
            let (key, known) = ((c, f, v), lock(&self.memories));
            o.extend(uids.iter().filter_map(|u| known.get(&key, *u)).cloned());
        }
        o
    }
    /// The rows of these links as they are now, newest first, and which mailboxes didn't answer. Links to messages that are gone go too.
    pub(crate) async fn rows_of_links(&self, user: &str, l: Vec<Link>) -> (Vec<Row>, Vec<Value>) {
        let jobs = group_up(&l).into_iter().map(|((c, f, v), uids)| async move {
            let s = ListSource::new(&c, &f);
            let e = retry!(self.true_rows(user, &s, &v, &uids).await);
            (c, f, uids, e)
        });
        let (mut rows, mut errors) = (vec![], vec![]);
        for (c, f, uids, e) in futures::future::join_all(jobs).await {
            match e {
                Ok(l) => {
                    let gone: Vec<u32> = uids.into_iter().filter(|u| !l.iter().any(|r| r.uid == *u)).collect();
                    if let Err(e) = self.db.fix_links(&c, &f, &gone, None) {
                        tracing::warn!(error = %e, "categorie non aggiornate")
                    }
                    rows.extend(l);
                }
                // The folder was made again: the next round starts over with it.
                Err(AppError::Expired) => {}
                Err(e) => {
                    let e = json!({"accountId": c, "error": e.to_string()});
                    if !errors.contains(&e) {
                        errors.push(e)
                    }
                }
            }
        }
        rows.sort_by_key(|r| std::cmp::Reverse((r.arrival, r.uid)));
        let mut n = lock(&self.views);
        let now = Instant::now();
        if n.len() + rows.len() > MAX_VIEWS {
            n.clear()
        }
        for r in &rows {
            n.insert(
                (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid),
                (now, r.seen, r.flagged, r.arrival),
            );
        }
        (rows, errors)
    }
    pub(super) async fn true_rows(
        &self,
        user: &str,
        s: &ListSource,
        validity: &str,
        uids: &[u32],
    ) -> Outcome<Vec<Row>> {
        let mut i = self.lease_on(user, &s.mailbox, &list_line(&s.mailbox)).await?;
        open_valid(&mut i, &s.folder, validity).await?;
        self.with_flags(&mut i, s, validity, &mut uids.to_vec()).await
    }
    /// Which messages of these folders match, by place, and which mailboxes didn't answer.
    pub(crate) async fn search_in_places(
        &self,
        user: &str,
        l: Vec<Link>,
        text: &str,
        unread_count: bool,
    ) -> (HashMap<i64, HashSet<u32>>, Vec<Value>) {
        let f = &Filter { text: text.trim().into(), unread_count, ..Default::default() };
        let jobs = l.into_iter().map(|x| async move {
            let e = retry!(
                async {
                    let mut i = self.lease_on(user, &x.mailbox, &list_line(&x.mailbox)).await?;
                    open_valid(&mut i, &x.folder, &x.validity).await?;
                    search_with_fallbacks(&mut i, f, "", None).await
                }
                .await
            );
            (x, e)
        });
        let (mut o, mut errors) = (HashMap::new(), vec![]);
        for (x, e) in futures::future::join_all(jobs).await {
            match e {
                Ok(u) => {
                    o.insert(x.place, u.into_iter().collect());
                }
                Err(AppError::Expired) => {}
                Err(e) => {
                    let e = json!({"accountId": x.mailbox, "error": e.to_string()});
                    if !errors.contains(&e) {
                        errors.push(e)
                    }
                }
            }
        }
        (o, errors)
    }
}
