//! A page of one folder, and the rest of its conversations.
use super::*;

impl Mail {
    pub(super) async fn page(
        &self,
        user: &str,
        s: usize,
        source: &ListSource,
        cursor: Option<&Position>,
        limit: usize,
        filter: &Filter,
    ) -> Outcome<Page> {
        let line = line_for(&source.mailbox, filter.at_bottom());
        let k = format!(
            "{user}\0{line}\0{}\0{}\0{limit}\0{}\0{}",
            source.key(),
            cursor.map(|c| serde_json::to_string(c).unwrap_or_default()).unwrap_or_default(),
            filter.unread_count,
            filter.text
        );
        if !filter.text.is_empty() {
            let cell = {
                let mut m = lock(&self.searched);
                // Those still looking are kept longer.
                m.retain(|_, x| x.0.elapsed() < if x.2.initialized() { SEARCHED } else { SEARCHED * 4 });
                m.entry(k).or_insert_with(|| (Instant::now(), source.mailbox.clone(), Default::default())).2.clone()
            };
            let p = cell
                .get_or_try_init(|| async {
                    let now = Instant::now();
                    let i = self.lease_on(user, &source.mailbox, &line).await?;
                    let p = self.read_page(i, s, source, cursor, limit, filter).await?;
                    tracing::info!(
                        mailbox = source.mailbox,
                        ms = now.elapsed().as_millis() as u64,
                        matches = p.items.len(),
                        "cercato in una casella"
                    );
                    Ok::<_, AppError>(p)
                })
                .await?;
            return Ok(renumber(p.clone(), s));
        }
        let already = {
            let mut f = lock(&self.in_line);
            match f.get(&k) {
                Some(t) => Some(t.subscribe()),
                None => {
                    f.insert(k.clone(), broadcast::channel(1).0);
                    None
                }
            }
        };
        // If that one fails, each tries on its own.
        let (lease, announce) = match already {
            Some(mut r) => {
                if let Ok(p) = r.recv().await {
                    return Ok(renumber(p, s));
                }
                (self.lease_on(user, &source.mailbox, &line).await, None)
            }
            // Once reading starts, latecomers trigger another one: there may already be something new.
            None => {
                let p = self.lease_on(user, &source.mailbox, &line).await;
                let t = lock(&self.in_line).remove(&k);
                (p, t)
            }
        };
        let p = self.read_page(lease?, s, source, cursor, limit, filter).await?;
        if let Some(t) = announce {
            let _ = t.send(p.clone());
        }
        Ok(p)
    }
    pub(super) async fn read_page(
        &self,
        mut i: Lease,
        s: usize,
        source: &ListSource,
        cursor: Option<&Position>,
        limit: usize,
        filter: &Filter,
    ) -> Outcome<Page> {
        // Reopened every time: only then do we notice it was deleted and recreated elsewhere. Gmail's inbox can't be, and
        // with tens of thousands of messages opening it takes a second: asking what's new is enough.
        let a = if source.folder == "INBOX" && i.supports("X-GM-EXT-1") {
            i.open("INBOX").await?
        } else {
            i.reopen(&source.folder).await?
        };
        let reset = cursor.is_some_and(|c| !c.uid_validity.is_empty() && c.uid_validity != a.validity);
        let cursor = cursor.filter(|_| !reset);
        let mut p = Page { s, validity: a.validity.clone(), items: vec![], exhausted: true, reset, by_date: false };
        if a.exist == 0 || cursor.is_some_and(|c| c.done) {
            return Ok(p);
        }
        if self.db.mixed(&source.mailbox, &source.folder)? {
            return self.by_date(i, a, p, source, cursor, limit, filter).await;
        }
        if cursor.is_some_and(|c| c.before_uid <= 1) {
            return Ok(p);
        }
        let below = cursor.filter(|c| c.before_uid != u32::MAX).map(|c| c.before_uid);

        let (set, by_uid) = if !filter.text.is_empty() || filter.unread_count || source.star {
            // Gmail's "All mail" repeats the inbox, which is listed on its own.
            let star = source.star.then(|| star_criterion(&i, &source.folder));
            let mut uid = search_with_fallbacks(&mut i, filter, star.unwrap_or_default(), below).await?;
            uid.sort_unstable();
            uid.dedup();
            p.exhausted = uid.len() <= limit;
            let u = &uid[uid.len().saturating_sub(limit)..];
            if u.is_empty() {
                return Ok(p);
            }
            (compact_set(u), true)
        } else {
            let top = match below {
                None => a.exist,
                // Sequence number of the newest message below the bookmark.
                Some(b) => match i.search(&[P::C(&format!("UID {b}"))], false).await?.first() {
                    Some(n) => n - 1,
                    None => i.search(&[P::C(&format!("UID 1:{}", b - 1))], false).await?.into_iter().max().unwrap_or(0),
                },
            };
            if top < 1 {
                return Ok(p);
            }
            let from = top.saturating_sub(limit as u32 - 1).max(1);
            p.exhausted = from == 1;
            (format!("{from}:{top}"), false)
        };
        p.items = i
            .fetch(&set, "UID FLAGS INTERNALDATE", by_uid)
            .await?
            .into_iter()
            .filter(|m| below.is_none_or(|b| m.uid < b))
            .map(|m| Entry { s, uid: m.uid, arrival: m.arrival.unwrap_or(0), flag: m.flag })
            .collect();
        p.items.sort_by_key(|v| std::cmp::Reverse(v.uid));
        p.items.dedup_by_key(|v| v.uid);
        Ok(p)
    }

    /// List rows for these UIDs: those already seen from memory, the others from the server.
    pub(super) async fn rows(
        &self,
        i: &mut Imap,
        s: &ListSource,
        validity: &str,
        uids: &[u32],
    ) -> Outcome<HashMap<u32, Row>> {
        self.rows_and(i, s, validity, uids, true).await
    }
    /// Without `keep` nothing stays in memory or on disk: going through years of mail must not push out what is really used.
    pub(super) async fn rows_and(
        &self,
        i: &mut Imap,
        s: &ListSource,
        validity: &str,
        uids: &[u32],
        keep: bool,
    ) -> Outcome<HashMap<u32, Row>> {
        let key = folder_key(s, validity);
        if keep {
            self.rows_from_disk(s, validity, uids)
        }
        let mut out = {
            let mut known = lock(&self.memories);
            known.next_round();
            known.get_many(&key, uids)
        };
        let are_missing: Vec<u32> = uids.iter().copied().filter(|u| !out.contains_key(u)).collect();
        for piece in are_missing.chunks(100) {
            let taken = i
                .fetch(
                    &compact_set(piece),
                    &format!("UID FLAGS INTERNALDATE RFC822.SIZE BODYSTRUCTURE {}", msg::HEADERS),
                    true,
                )
                .await?;
            // One command per part number: usually there are one or two.
            let mut by_part: HashMap<String, Vec<(u32, Part)>> = HashMap::new();
            for p in &taken {
                if let Some(x) = p.structure.as_ref().and_then(msg::preview_part) {
                    by_part.entry(x.number.clone()).or_default().push((p.uid, x))
                }
            }
            let mut previews = HashMap::new();
            for (n, l) in by_part {
                let uid: Vec<u32> = l.iter().map(|x| x.0).collect();
                match i.fetch(&compact_set(&uid), &format!("UID BODY.PEEK[{n}]<0.3072>"), true).await {
                    Ok(t) => {
                        for t in t {
                            if let (Some((_, x)), Some(b)) = (l.iter().find(|x| x.0 == t.uid), t.sections.first()) {
                                previews.insert(t.uid, msg::preview(b, x));
                            }
                        }
                    }
                    Err(AppError::Server(_)) => {}
                    Err(e) => return Err(e),
                }
                // Some start with pages of styles: only for those it's worth reading further.
                let empty: Vec<u32> = l
                    .iter()
                    .filter(|(u, x)| x.size > 3072 && previews.get(u).is_some_and(String::is_empty))
                    .map(|x| x.0)
                    .collect();
                for u in empty.chunks(20) {
                    match i.fetch(&compact_set(u), &format!("UID BODY.PEEK[{n}]<0.65536>"), true).await {
                        Ok(t) => {
                            for t in t {
                                if let (Some((_, x)), Some(b)) = (l.iter().find(|x| x.0 == t.uid), t.sections.first()) {
                                    previews.insert(t.uid, msg::preview(b, x));
                                }
                            }
                        }
                        Err(AppError::Server(_)) => {}
                        Err(e) => return Err(e),
                    }
                }
            }
            let mut arrived = vec![];
            for p in taken {
                let mut x =
                    msg::summary(p.sections.first().map_or(&[][..], |b| b), p.arrival, p.size, p.structure.as_ref());
                (x.account_id, x.folder, x.uid, x.uid_validity) =
                    (s.mailbox.clone(), s.folder.clone(), p.uid, validity.into());
                x.snippet = previews.remove(&p.uid).unwrap_or_default();
                let mut x = Arc::new(x);
                with_flag(&mut x, &p.flag);
                arrived.push(x.clone());
                out.insert(p.uid, x);
            }
            if keep {
                let mut known = lock(&self.memories);
                known.keep(&key, arrived.iter().cloned());
                known.shrink();
            }
            if let Some(c) = self.cache.clone().filter(|_| keep) {
                let l = arrived.clone();
                tokio::task::spawn_blocking(move || {
                    if let Err(e) = c.put_rows(&l, right_now()) {
                        tracing::warn!(error = %e, "righe non tenute in cache")
                    }
                });
            }
            if keep {
                // New mail gets its category right away. Whoever asked for the list doesn't wait for it.
                let (a, db, c) = (self.topics.clone(), self.db.clone(), s.mailbox.clone());
                tokio::task::spawn_blocking(move || {
                    if let Err(e) = db.owner(&c).and_then(|u| u.map_or(Ok(()), |u| a.arrived(&db, &u, &arrived))) {
                        tracing::warn!(error = %e, "categorie non scritte")
                    }
                });
            }
        }
        Ok(out)
    }

    /// Messages of a folder belonging to these conversations. The index remembers what was already searched:
    /// from the second time only mail that arrived meanwhile is looked at. Saved at every step, so an interrupted
    /// search doesn't start over. The second value tells whether the server refused something.
    pub(super) async fn by_terms(&self, i: &mut Imap, s: &ListSource, t: &[SearchTerm]) -> Outcome<(Vec<Row>, bool)> {
        let a = i.reopen(&s.folder).await?;
        if a.exist == 0 {
            return Ok((vec![], false));
        }
        let next = i.last_uid().await? + 1;
        let k = (s.mailbox.clone(), s.folder.clone());
        let mut by_start = HashMap::<u32, Vec<&SearchTerm>>::new();
        {
            let mut x = lock(&self.index);
            let f = x.entry(k.clone()).or_default();
            if f.0 != a.validity {
                *f = (a.validity.clone(), HashMap::new())
            }
            if f.1.len() > 5000 {
                f.1.clear()
            }
            for t in t {
                let from = f.1.get(t).map_or(1, |v| v.0);
                if from < next {
                    by_start.entry(from).or_default().push(t)
                }
            }
        }
        let mut refused = false;
        for (from, l) in by_start {
            for l in l.chunks(20) {
                let scope = format!("UID {from}:* ");
                let mut c = vec![P::C(&scope)];
                for _ in 1..l.len() {
                    c.push(P::C("OR "))
                }
                for (n, (field, id)) in l.iter().enumerate() {
                    if n > 0 {
                        c.push(P::C(" "))
                    }
                    c.push(P::C(match field {
                        Field::References => "HEADER REFERENCES ",
                        Field::InReplyTo => "HEADER IN-REPLY-TO ",
                        Field::Id => "HEADER MESSAGE-ID ",
                    }));
                    c.push(P::S(id));
                }
                // "n:*" always includes the last message, even if it's older than n.
                let mut u: Vec<u32> = match i.search(&c, true).await {
                    Ok(r) => r.into_iter().filter(|u| *u >= from).collect(),
                    Err(AppError::Server(_)) => {
                        refused = true;
                        continue;
                    }
                    Err(e) => return Err(e),
                };
                u.sort_unstable_by(|a, b| b.cmp(a));
                u.truncate(MAX_CONNECTED);
                let rows = if u.is_empty() { HashMap::new() } else { self.rows(i, s, &a.validity, &u).await? };
                let mut x = lock(&self.index);
                let Some(f) = x.get_mut(&k).filter(|f| f.0 == a.validity) else { continue };
                for t in l {
                    let v = f.1.entry((*t).clone()).or_insert((from, vec![]));
                    v.0 = next;
                    v.1.extend(rows.values().filter(|r| matches_term(t, &r.thread)).map(|r| r.uid));
                    v.1.sort_unstable();
                    v.1.dedup();
                }
            }
        }
        let mut u: Vec<u32> = lock(&self.index)
            .get(&k)
            .filter(|f| f.0 == a.validity)
            .map(|f| {
                t.iter()
                    .filter_map(|t| f.1.get(t))
                    .flat_map(|v| v.1.iter().copied())
                    .collect::<HashSet<_>>()
                    .into_iter()
                    .collect()
            })
            .unwrap_or_default();
        Ok((self.with_flags(i, s, &a.validity, &mut u).await?, refused))
    }
    /// Current rows and flags for these UIDs; those gone meanwhile are skipped.
    pub(super) async fn with_flags(
        &self,
        i: &mut Imap,
        s: &ListSource,
        validity: &str,
        u: &mut Vec<u32>,
    ) -> Outcome<Vec<Row>> {
        u.sort_unstable_by(|a, b| b.cmp(a));
        u.truncate(MAX_CONNECTED);
        if u.is_empty() {
            return Ok(vec![]);
        }
        let flag: HashMap<u32, HashSet<String>> =
            i.fetch(&compact_set(u), "UID FLAGS", true).await?.into_iter().map(|m| (m.uid, m.flag)).collect();
        u.retain(|u| flag.contains_key(u));
        if u.is_empty() {
            return Ok(vec![]);
        }
        Ok(self
            .rows(i, s, validity, u)
            .await?
            .into_iter()
            .map(|(uid, mut r)| {
                with_flag(&mut r, &flag[&uid]);
                r
            })
            .collect())
    }
    /// Searches for the rest of these messages' conversations, in their folder and in Sent, and keeps it in memory.
    pub(super) async fn search_connected(
        &self,
        user: &str,
        s: &ListSource,
        uids: &[u32],
        t: &HashSet<SearchTerm>,
    ) -> Outcome<bool> {
        let sent = self.special(user, &s.mailbox, FolderUse::Sent).await.ok().flatten();
        let folders: Vec<String> =
            [Some(s.folder.clone()), sent.filter(|c| *c != s.folder)].into_iter().flatten().collect();
        let mut i = self.lease_on(user, &s.mailbox, &threads_line(&s.mailbox)).await?;
        let (mut matches, mut refused) = (vec![], false);
        if i.supports("X-GM-EXT-1") {
            // Gmail numbers conversations and finds them right away; searching headers there is extremely slow instead.
            i.reopen(&s.folder).await?;
            let mut threads_of_mail: Vec<u64> = i
                .fetch(&compact_set(uids), "UID X-GM-THRID", true)
                .await?
                .into_iter()
                .map(|m| m.gm_thread)
                .filter(|f| *f > 0)
                .collect();
            threads_of_mail.sort_unstable();
            threads_of_mail.dedup();
            for c in &folders {
                let x = ListSource::new(&s.mailbox, c);
                let a = i.open(c).await?;
                if a.exist == 0 {
                    continue;
                }
                let mut u = vec![];
                for l in threads_of_mail.chunks(20) {
                    u.extend(
                        i.search(
                            &[P::C(&format!(
                                "{}{}",
                                "OR ".repeat(l.len() - 1),
                                l.iter().map(|f| format!("X-GM-THRID {f}")).collect::<Vec<_>>().join(" ")
                            ))],
                            true,
                        )
                        .await?,
                    )
                }
                matches.extend(self.with_flags(&mut i, &x, &a.validity, &mut u).await?);
            }
        } else {
            let l: Vec<SearchTerm> = t.iter().cloned().collect();
            for c in &folders {
                let (r, no) = self.by_terms(&mut i, &ListSource::new(&s.mailbox, c), &l).await?;
                matches.extend(r);
                refused |= no;
            }
        }
        drop(i);
        let mut n = lock(&self.known);
        let n = n.entry((s.mailbox.clone(), s.folder.clone())).or_default();
        if n.len() > MAX_KNOWN {
            n.clear()
        }
        n.retain(|_, r| !touches(t, &r.thread));
        n.extend(matches.into_iter().filter(|r| touches(t, &r.thread)).map(|r| ((r.folder.clone(), r.uid), r)));
        Ok(refused)
    }
    /// What is already known of these messages' conversations, except themselves.
    pub(super) fn known_connected(&self, s: &ListSource, listed: &HashSet<u32>, t: &HashSet<SearchTerm>) -> Vec<Row> {
        let n = lock(&self.known);
        let mut l: Vec<Row> = n
            .get(&(s.mailbox.clone(), s.folder.clone()))
            .into_iter()
            .flat_map(|n| n.values())
            .filter(|r| !(r.folder == s.folder && listed.contains(&r.uid)) && touches(t, &r.thread))
            .cloned()
            .collect();
        l.sort_by(|a, b| (&a.folder, a.uid).cmp(&(&b.folder, b.uid)));
        l
    }
    /// The rest of the conversations: if the server is quick it comes with the list, otherwise later.
    /// `advance`: a page nobody is looking at yet. It gives way to the others, and when it's late there's no one to tell.
    pub(super) async fn connected(
        self: &Arc<Self>,
        user: &str,
        s: &ListSource,
        listed: HashSet<u32>,
        t: HashSet<SearchTerm>,
        advance: bool,
    ) -> Vec<Row> {
        let before = self.known_connected(s, &listed, &t);
        if t.is_empty() || lock(&self.resting).get(&s.mailbox).is_some_and(|q| q.elapsed() < REST) {
            return before;
        }
        {
            let mut c = lock(&self.queued);
            let n = c.entry(s.mailbox.clone()).or_default();
            if *n >= if advance { 1 } else { MAX_QUEUE } {
                return before;
            }
            *n += 1;
        }
        let (done, ready) = oneshot::channel();
        let (me, user, s2, us) = (self.clone(), user.to_string(), s.clone(), (listed.clone(), t.clone()));
        tokio::spawn(async move {
            let now = Instant::now();
            let u: Vec<u32> = {
                let mut u: Vec<u32> = us.0.iter().copied().collect();
                u.sort_unstable();
                u
            };
            let r = timeout(CONNECTED_TIME, async { retry!(me.search_connected(&user, &s2, &u, &us.1).await) })
                .await
                .unwrap_or_else(|_| Err(AppError::Time("conversazioni".into())));
            if let Some(n) = lock(&me.queued).get_mut(&s2.mailbox) {
                *n = n.saturating_sub(1)
            }
            let ms = now.elapsed().as_millis() as u64;
            match &r {
                Err(e) => tracing::warn!(mailbox = s2.mailbox, ms, error = %e, "conversazioni non completate"),
                Ok(true) => {
                    tracing::warn!(mailbox = s2.mailbox, ms, "il server rifiuta la ricerca delle conversazioni")
                }
                Ok(false) if ms > 3000 => tracing::info!(mailbox = s2.mailbox, ms, "conversazioni lente"),
                Ok(false) => {}
            }
            if !matches!(r, Ok(false)) {
                lock(&me.resting).insert(s2.mailbox.clone(), Instant::now());
            }
            // Nobody is waiting any more: the page must be told, but only if something is really different.
            if done.send(()).is_err()
                && !advance
                && !equal(&before, &me.known_connected(&s2, &us.0, &us.1))
                && let Some(f) = me.notice.get()
            {
                f(&user)
            }
        });
        let _ = timeout(CONNECTED_WAIT, ready).await;
        self.known_connected(s, &listed, &t)
    }

    pub(super) async fn rows_of(
        &self,
        user: &str,
        s: &ListSource,
        validity: &str,
        uid: &[u32],
        background: bool,
    ) -> Outcome<HashMap<u32, Row>> {
        // All in memory, or on disk, already: no queue.
        self.rows_from_disk(s, validity, uid);
        {
            let mut known = lock(&self.memories);
            known.next_round();
            let note = known.get_many(&folder_key(s, validity), uid);
            if note.len() == uid.len() {
                self.db.must_own(user, &s.mailbox)?;
                return Ok(note);
            }
        }
        let mut i = self.lease_on(user, &s.mailbox, &line_for(&s.mailbox, background)).await?;
        open_valid(&mut i, &s.folder, validity).await?;
        self.rows(&mut i, s, validity, uid).await
    }
    /// Full rows of a source and the rest of their conversations (replies in Sent, older messages).
    pub(super) async fn complete(
        self: &Arc<Self>,
        user: &str,
        s: &ListSource,
        validity: &str,
        items: &[Entry],
        threads_of_mail: bool,
        advance: bool,
    ) -> Outcome<(HashMap<u32, Row>, Vec<Row>)> {
        let uid: Vec<u32> = items.iter().map(|v| v.uid).collect();
        let mut rows = retry!(self.rows_of(user, s, validity, &uid, advance).await)?;
        for v in items {
            if let Some(r) = rows.get_mut(&v.uid) {
                with_flag(r, &v.flag)
            }
        }
        lock(&self.memories).replace(&folder_key(s, validity), rows.values());
        {
            let (mut n, now) = (lock(&self.views), Instant::now());
            if n.len() + rows.len() > MAX_VIEWS {
                n.retain(|_, v| now.duration_since(v.0) < VIEW)
            }
            if n.len() + rows.len() > MAX_VIEWS {
                n.clear()
            }
            for r in rows.values() {
                n.insert(
                    (s.mailbox.clone(), s.folder.clone(), validity.to_string(), r.uid),
                    (now, r.seen, r.flagged, r.arrival),
                );
            }
        }
        if !threads_of_mail
            || s.star
            || s.folder != "INBOX"
                && self.special(user, &s.mailbox, FolderUse::Drafts).await.ok().flatten().as_deref() == Some(&s.folder)
        {
            return Ok((rows, vec![]));
        }
        let t = rows.values().flat_map(|r| terms(&r.thread)).collect();
        let others = self.connected(user, s, rows.keys().copied().collect(), t, advance).await;
        Ok((rows, others))
    }

    /// Categories corrected by the user and snoozes: they live in the store, not in the mailbox.
    pub(crate) fn apply_user_choices(&self, user: &str, l: &mut [Row]) -> Outcome<()> {
        let corrected = self.db.categories(user)?;
        let mut suspended: HashMap<(String, String, String), HashMap<u32, i64>> = HashMap::new();
        for r in l.iter_mut() {
            let category =
                r.from.first().and_then(|f| corrected.get(&f.address.to_lowercase())).copied().unwrap_or(r.category);
            let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone());
            if !suspended.contains_key(&k) {
                suspended.insert(k.clone(), self.db.snoozed(&k.0, &k.1, &k.2)?);
            }
            let snoozed_until = suspended[&k].get(&r.uid).map(|t| iso(*t));
            if (category, &snoozed_until) != (r.category, &r.snoozed_until) {
                let r = Arc::make_mut(r);
                (r.category, r.snoozed_until) = (category, snoozed_until);
            }
        }
        self.topics.mark(&self.db, user, l)?;
        crate::spam::mark(&self.db, user, l)
    }
}
