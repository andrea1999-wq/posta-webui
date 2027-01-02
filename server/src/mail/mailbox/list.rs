//! The list as it is asked for: one or more folders together.
use super::*;

impl Mail {
    /// Why an incoming message looks like spam. Its row is usually in memory already; if we can't know, we keep quiet.
    pub async fn looks_like_spam(&self, user: &str, r: &Ref) -> Option<Vec<String>> {
        if r.folder != "INBOX" {
            return None;
        }
        let mut l = timeout(Duration::from_secs(5), self.summaries(user, r, &[r.uid])).await.ok()?.ok()?;
        crate::spam::mark(&self.db, user, &mut l).ok()?;
        l.pop()?.spam.clone()
    }
    /// The rows of these messages, if still there. Flags don't matter.
    pub async fn summaries(&self, user: &str, r: &Ref, uids: &[u32]) -> Outcome<Vec<Row>> {
        let s = ListSource::new(&r.account_id, &r.folder);
        let mut o = self.rows_of(user, &s, &r.uid_validity, uids, false).await?;
        if let Some(c) = self.db.categories(user).ok() {
            for x in o.values_mut() {
                if let Some(c) =
                    x.from.first().and_then(|f| c.get(&f.address.to_lowercase())).filter(|c| **c != x.category)
                {
                    Arc::make_mut(x).category = *c
                }
            }
        }
        Ok(o.into_values().collect())
    }
    /// The latest read messages of a folder (all of them, if `include_unread`), to learn from.
    pub async fn examples(
        &self,
        user: &str,
        mailbox: &str,
        folder: &str,
        how_many: usize,
        include_unread: bool,
    ) -> Outcome<Vec<Row>> {
        let s = ListSource::new(mailbox, folder);
        let p = self.page(user, 0, &s, None, how_many, &Filter::default()).await?;
        let uid: Vec<u32> =
            p.items.iter().filter(|v| include_unread || v.flag.contains("\\seen")).map(|v| v.uid).collect();
        if uid.is_empty() {
            return Ok(vec![]);
        }
        self.summaries(
            user,
            &Ref { account_id: mailbox.into(), folder: folder.into(), uid: 0, uid_validity: p.validity },
            &uid,
        )
        .await
    }
    /// Looks up the tracked messages nothing is known about yet.
    pub async fn complete_tracked(&self, user: &str) -> Outcome<()> {
        let mut are_missing: HashMap<String, Vec<String>> = Default::default();
        for (c, m, _, d, _) in self.db.tracked(user)? {
            if d.is_none() {
                are_missing.entry(c).or_default().push(m)
            }
        }
        futures::future::join_all(are_missing.iter().map(|(c, ids)| async move {
            match timeout(SEARCH_SENT, self.find_sent_again(user, c, ids)).await {
                Ok(Err(e)) => tracing::info!(mailbox = c, error = %e, "inviati seguiti non ritrovati"),
                _ => {}
            }
        }))
        .await;
        Ok(())
    }
    /// The sent message with this Message-ID.
    pub async fn find_sent(&self, user: &str, mailbox: &str, id: &str) -> Outcome<Option<Ref>> {
        let Some(c) = self.special(user, mailbox, FolderUse::Sent).await? else { return Ok(None) };
        let mut i = self.lease_on(user, mailbox, &crate::subscriptions::line(mailbox)).await?;
        let a = i.reopen(&c).await?;
        if a.exist == 0 {
            return Ok(None);
        }
        let (uid_validity, uid) = (a.validity.clone(), by_id(&mut i, id).await?);
        Ok(uid.map(|uid| Ref { account_id: mailbox.into(), folder: c, uid, uid_validity }))
    }
    /// Subject and recipients of messages already sent, looked up in Sent and remembered. One no longer there has no subject.
    pub async fn find_sent_again(&self, user: &str, mailbox: &str, ids: &[String]) -> Outcome<()> {
        let c = self.special(user, mailbox, FolderUse::Sent).await?;
        let mut i = self.lease_on(user, mailbox, &crate::subscriptions::line(mailbox)).await?;
        let empty = match &c {
            Some(c) => i.reopen(c).await?.exist == 0,
            None => true,
        };
        for id in ids {
            let uid = if empty { None } else { by_id(&mut i, id).await? };
            let r = match uid {
                Some(u) => i
                    .fetch(&u.to_string(), &format!("UID {}", msg::HEADERS), true)
                    .await?
                    .iter()
                    .find(|p| p.uid == u)
                    .and_then(|p| Some(msg::summary(p.sections.first()?, None, 0, None))),
                None => None,
            };
            self.db.describe_trace(
                user,
                mailbox,
                id,
                &r.map_or(json!({"subject": null, "to": []}), |r| json!({"subject": r.subject, "to": r.to})),
            )?;
        }
        Ok(())
    }
    /// Also keeps ready the lists nobody is looking at: "Unread", sent mail and the other folders. So a
    /// click doesn't wait for the mail server. One at a time: readers pass in between.
    /// `arrivals`: only the inbox, which changes continuously; otherwise everything else.
    pub async fn warm_up(self: &Arc<Self>, user: &str, mailboxes: &[String], limit: usize, arrivals: bool) {
        let arrival = |l: &[String]| -> Vec<ListSource> { l.iter().map(|c| ListSource::new(c, "INBOX")).collect() };
        // (sources, unread only, redone even if recent)
        let mut l: Vec<(Vec<ListSource>, bool, bool)> = vec![];
        if arrivals {
            if mailboxes.len() > 1 {
                l.push((arrival(mailboxes), true, true))
            }
            for c in mailboxes {
                for unread_count in [true, false] {
                    l.push((arrival(std::slice::from_ref(c)), unread_count, true))
                }
            }
        } else {
            l.push((self.starred_folders(user, mailboxes).await, false, false));
            if mailboxes.len() > 1 {
                for s in [
                    self.sent(user, mailboxes).await,
                    self.spam(user, mailboxes).await,
                    self.trash(user, mailboxes).await,
                    self.drafts(user, mailboxes).await,
                ] {
                    l.push((s, false, false))
                }
            }
        }
        for c in mailboxes.iter().filter(|_| !arrivals) {
            let Ok(v) = self.items(user, c, false).await else { continue };
            let mut v: Vec<(bool, &str)> = v
                .iter()
                .filter(|x| can_open(x) && x.path != "INBOX")
                .filter_map(|x| {
                    let u = use_of(&v, x);
                    (!matches!(u, Some(FolderUse::All | FolderUse::Flagged))).then_some((u.is_none(), x.path.as_str()))
                })
                .collect();
            v.sort();
            l.extend(v.into_iter().take(MAX_WARMED).map(|(_, p)| (vec![ListSource::new(c, p)], false, false)));
        }
        for (s, unread_count, always) in l {
            let key = ready_key(user, &s, limit, unread_count);
            if s.is_empty()
                || !always && lock(&self.prepared).get(&key).is_some_and(|p| p.when.elapsed() < REFRESH_AFTER)
            {
                continue;
            }
            let marks = timeout(Duration::from_secs(60), self.marks_of(user, &s)).await.ok().flatten();
            if marks.as_ref().is_some_and(|m| self.still_the_same(&key, m)) {
                continue;
            }
            let f = Filter { unread_count, keep: true, in_turns: true, ..Default::default() };
            let started = Instant::now();
            let time_limit = self.turns.time_limit(s.len());
            match timeout(time_limit, self.list_all(user, &s, None, limit, &f, false, false)).await {
                // The marks are those from before reading: if something changed meanwhile, next time they'll differ.
                // An incomplete answer isn't kept: the list still there would be the old one.
                Ok(Ok(_)) => {
                    if let Some(p) = lock(&self.prepared).get_mut(&key).filter(|p| p.when >= started) {
                        p.read_at = marks.map(|m| (started, m))
                    }
                }
                Ok(Err(e)) => tracing::info!(error = %e, "elenco non preparato"),
                Err(_) => tracing::info!(mailbox = s[0].mailbox, "elenco non preparato: casella lenta"),
            }
        }
    }
    /// Whether nothing has changed in its folders since this list was read: then it's as good as new.
    fn still_the_same(&self, key: &str, marks: &[FolderMark]) -> bool {
        let mut ready = lock(&self.prepared);
        let Some(list) = ready.get_mut(key) else { return false };
        let same = list.read_at.as_ref().is_some_and(|(when, then)| when.elapsed() < UNCHANGED_GOOD && then == marks);
        if same {
            list.when = Instant::now()
        }
        same
    }
    /// Reads the page after the one just shown, conversations included, so everything is already in memory when whoever scrolls gets there.
    pub fn bring_forward(
        self: &Arc<Self>,
        user: &str,
        list_sources: &[ListSource],
        cursor: &str,
        limit: usize,
        unread_count: bool,
    ) {
        let k = format!("{}\0{cursor}", ready_key(user, list_sources, limit, unread_count));
        {
            let mut a = lock(&self.anticipate);
            a.retain(|_, t| t.elapsed() < STILL_WARM);
            if a.insert(k, Instant::now()).is_some() {
                return;
            }
        }
        let (me, u, s, c) = (self.clone(), user.to_string(), list_sources.to_vec(), cursor.to_string());
        crate::language::spawn(async move {
            let f = Filter { unread_count, advance: true, ..Default::default() };
            match timeout(Duration::from_secs(60), me.list_all(&u, &s, Some(&c), limit, &f, true, false)).await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => tracing::info!(error = %e, "pagina dopo non preparata"),
                Err(_) => tracing::info!("pagina dopo non preparata: casella lenta"),
            }
        });
    }
    /// `threads_of_mail`: the rest of the conversations too. Assistants don't need it.
    /// `quick`: slow mailboxes don't hold the others back. They stay at their bookmark, listed in `pending`:
    /// their messages come with the next page, which waits for them.
    #[allow(clippy::too_many_arguments)]
    pub async fn list_all(
        self: &Arc<Self>,
        user: &str,
        list_sources: &[ListSource],
        cursor: Option<&str>,
        limit: usize,
        filter: &Filter,
        threads_of_mail: bool,
        quick: bool,
    ) -> Outcome<Value> {
        let (now, before) = (Instant::now(), read_cursor(cursor));
        // Searching, what is found is shown bit by bit: the late ones go on, and the next request joins them (see `searched`).
        let search = !filter.text.is_empty();
        // Few rows at a time, so they show sooner, and without looking up the rest of the conversations: here one looks for a message.
        let (limit, threads_of_mail) =
            if search { (if quick { limit.min(SEARCH_ROWS) } else { limit }, false) } else { (limit, threads_of_mail) };
        let patience = (quick && list_sources.len() > 1 && (search || !filter.unread_count)).then_some(if search {
            SEARCH_PATIENCE
        } else {
            PATIENCE
        });
        let late = |n: usize| before.get(&list_sources[n].key()).is_some_and(|p| p.late);
        let wait = |n: usize| !search && late(n);
        // While some mailboxes are still searching only those are asked: the older results of the others can wait.
        let late_only = search && quick && (0..list_sources.len()).any(late);
        // Nobody is looking: a few mailboxes at a time.
        let turns = (filter.in_turns && self.turns.needed(list_sources.len())).then(|| self.turns.clone());
        let mut errors = vec![];
        let jobs = list_sources
            .iter()
            .enumerate()
            .filter(|(n, _)| !late_only || late(*n))
            .map(|(n, s)| {
                let (me, u, s, c, f) =
                    (self.clone(), user.to_string(), s.clone(), before.get(&s.key()).cloned(), filter.clone());
                let turns = turns.clone();
                (
                    n,
                    wait(n),
                    crate::language::spawn(async move {
                        let _turn = match &turns {
                            Some(t) => Some(t.take().await),
                            None => None,
                        };
                        let now = Instant::now();
                        let e = retry!(me.page(&u, n, &s, c.as_ref(), limit, &f).await);
                        mark_slow(&s, "indice", now);
                        e
                    }),
                )
            })
            .collect();
        let (outcomes, mut late_messages) = collect_all(jobs, patience, |p| !p.items.is_empty()).await;
        let mut pages = vec![];
        for (n, e) in outcomes {
            match e {
                Ok(p) => pages.push(p),
                Err(e) => errors.push(json!({"accountId": list_sources[n].mailbox, "error": e.to_string()})),
            }
        }
        pages.sort_by_key(|p| p.s);
        let ms_index = now.elapsed().as_millis() as u64;
        let reset = cursor.is_some() && pages.iter().any(|p| p.reset);
        let validity: HashMap<usize, String> = pages.iter().map(|p| (p.s, p.validity.clone())).collect();
        let (choices, mut new, mut other) = merge_into(pages, list_sources, limit, &before);
        // A mailbox that doesn't answer keeps its bookmark, so it can be retried.
        for s in list_sources {
            let k = s.key();
            if !new.contains_key(&k)
                && let Some(p) = before.get(&k)
            {
                other |= late_only && !p.done;
                new.insert(k, p.clone());
            }
        }
        if search {
            for p in new.values_mut() {
                p.late = false
            }
        }

        let order: Vec<(usize, u32)> = choices.iter().map(|v| (v.s, v.uid)).collect();
        let mut by_mailbox: HashMap<usize, Vec<Entry>> = HashMap::new();
        for v in choices {
            by_mailbox.entry(v.s).or_default().push(v)
        }
        let jobs = by_mailbox
            .into_iter()
            .map(|(n, items)| {
                let (me, u, s, val, advance) =
                    (self.clone(), user.to_string(), list_sources[n].clone(), validity[&n].clone(), filter.at_bottom());
                let turns = turns.clone();
                (
                    n,
                    wait(n),
                    crate::language::spawn(async move {
                        let _turn = match &turns {
                            Some(t) => Some(t.take().await),
                            None => None,
                        };
                        let now = Instant::now();
                        let e = me.complete(&u, &s, &val, &items, threads_of_mail, advance).await;
                        mark_slow(&s, "messaggi", now);
                        e
                    }),
                )
            })
            .collect();
        let (complete, late_ones2) = collect_all(jobs, patience, |(r, _)| !r.is_empty()).await;
        late_messages.extend(late_ones2);
        let (mut rows, mut connected) = (HashMap::new(), vec![]);
        for (n, e) in complete {
            match e {
                Ok((r, c)) => {
                    rows.extend(r.into_iter().map(|(u, r)| ((n, u), r)));
                    connected.extend(c)
                }
                Err(e) => errors.push(json!({"accountId": list_sources[n].mailbox, "error": e.to_string()})),
            }
        }
        // Nothing came out of the late ones: the bookmark goes back where it was.
        let mut incoming = vec![];
        for n in late_messages {
            let k = list_sources[n].key();
            let mut p = before.get(&k).cloned().unwrap_or(Position {
                uid_validity: validity.get(&n).cloned().unwrap_or_default(),
                before_uid: u32::MAX,
                before_arrived: None,
                done: false,
                late: false,
            });
            if !p.done {
                p.late = true;
                other = true;
                incoming.push(list_sources[n].mailbox.clone())
            }
            new.insert(k, p);
        }
        let mut messages: Vec<Row> = order.iter().filter_map(|k| rows.remove(k)).collect();
        if list_sources.iter().any(|s| s.star) {
            // The same message under several labels is one.
            let mut seen = HashSet::new();
            messages.retain(|m| {
                m.thread.message_id.as_ref().is_none_or(|id| seen.insert((m.account_id.clone(), id.clone())))
            });
        }
        let cursor_after = other.then(|| write_cursor(&new));
        // If a mailbox didn't answer the list is incomplete: it isn't the one to find again next time.
        if (threads_of_mail || filter.keep)
            && cursor.is_none()
            && filter.text.is_empty()
            && errors.is_empty()
            && incoming.is_empty()
        {
            let all_of_it = !filter.unread_count
                && list_sources.iter().all(|s| s.folder == "INBOX" && !s.star)
                && (list_sources.len() > 1 || self.db.mailboxes(user)?.len() == 1);
            if all_of_it && let Err(e) = self.save_list(user, &ready_key(user, list_sources, limit, false), &messages) {
                tracing::warn!(error = %e, "elenco non salvato")
            }
            let mut p = lock(&self.prepared);
            if p.len() >= MAX_PREPARED
                && let Some(k) = p.iter().min_by_key(|(_, p)| p.when).map(|(k, _)| k.clone())
            {
                p.remove(&k);
            }
            p.insert(
                ready_key(user, list_sources, limit, filter.unread_count),
                Ready {
                    when: Instant::now(),
                    unread_count: filter.unread_count,
                    list_sources: list_sources.to_vec(),
                    messages: messages.clone(),
                    cursor: cursor_after.clone(),
                    read_at: None,
                },
            );
        }
        self.apply_user_choices(user, &mut messages)?;
        self.apply_user_choices(user, &mut connected)?;
        let ms = now.elapsed().as_millis() as u64;
        if search {
            tracing::info!(
                ms,
                ms_index,
                mailboxes = list_sources.len(),
                matches = messages.len(),
                incoming = incoming.len(),
                errors = errors.len(),
                "ricerca"
            )
        } else if ms > 1000 {
            tracing::info!(
                ms,
                ms_index,
                mailboxes = list_sources.len(),
                background = filter.at_bottom(),
                incoming = incoming.len(),
                "elenco lento"
            )
        }
        Ok(json!({
            "messages": messages,
            "related": connected,
            "cursor": cursor_after,
            "errors": errors,
            "reset": reset,
            "pending": incoming,
        }))
    }
}
