//! What is remembered to answer at once, and how it is corrected when something changes.
use super::*;

pub(super) fn search_key(user: &str, s: &[ListSource], f: &Filter) -> String {
    format!(
        "{user}\0{}\0{}\0{}",
        f.unread_count,
        f.text.trim().to_lowercase(),
        s.iter().map(ListSource::key).collect::<Vec<_>>().join("\0")
    )
}
pub(super) fn ready_key(user: &str, s: &[ListSource], limit: usize, unread_count: bool) -> String {
    format!("{user}\0{limit}\0{unread_count}\0{}", s.iter().map(ListSource::key).collect::<Vec<_>>().join("\0"))
}

impl Mail {
    /// Deleted, or it became another one: its mail doesn't stay here.
    pub fn empty_mailbox(&self, mailbox: &str) {
        lock(&self.gone_over).retain(|k, _| k.0 != mailbox);
        if let Some(d) = &self.cache
            && let Err(e) = d.remove_mailbox(mailbox)
        {
            tracing::warn!(error = %e, "mail della casella non tolte dalla cache")
        }
        if let Err(e) = self.db.places_only(mailbox, &HashSet::new()) {
            tracing::warn!(error = %e, "categorie della casella non tolte")
        }
    }
    /// How many bytes each mailbox, and each user for their searches and pictures, keeps on disk.
    pub fn cached_weights(&self) -> HashMap<String, i64> {
        self.cache
            .as_ref()
            .map(|c| {
                c.weights().unwrap_or_else(|e| {
                    tracing::warn!(error = %e, "spazio della cache non letto");
                    HashMap::new()
                })
            })
            .unwrap_or_default()
    }
    /// Within `mb` for this user: what they haven't opened for longest goes.
    pub fn thin_out(&self, user: &str, mb: u32) {
        let Some(c) = &self.cache else { return };
        let owners: Vec<String> =
            self.db.mailboxes(user).unwrap_or_default().into_iter().map(|c| c.id).chain([user.to_string()]).collect();
        if let Err(e) = c.thin_out(&owners, mb as i64 * 1024 * 1024) {
            tracing::warn!(error = %e, "cache di un utente non sfoltita")
        }
    }
    /// Rows wanted and not in memory: back from the disk, if they are there.
    pub(super) fn rows_from_disk(&self, s: &ListSource, validity: &str, uids: &[u32]) {
        let Some(c) = &self.cache else { return };
        let key = folder_key(s, validity);
        let missing = lock(&self.memories).missing(&key, uids);
        if missing.is_empty() {
            return;
        }
        let rows = c.rows(&s.mailbox, &s.folder, validity, &missing, right_now());
        if !rows.is_empty() {
            lock(&self.memories).restore(key, rows)
        }
    }
    pub(super) fn body_from_disk(&self, r: &Ref) -> Option<(Vec<u8>, Option<i64>)> {
        let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid);
        let x = self.cache.as_ref().and_then(|c| c.mail(&k, right_now()))?;
        // The check for fraud asks for it right after.
        lock(&self.stock).put(k, x.0.clone(), x.1);
        Some(x)
    }
    /// To the small cache, without anybody waiting for the disk.
    pub(super) fn in_cache(&self, l: Vec<(crate::habits::MessageKey, Option<i64>, Vec<u8>)>) {
        let Some(c) = self.cache.clone().filter(|_| !l.is_empty()) else { return };
        tokio::task::spawn_blocking(move || {
            for (k, arrival, b) in l {
                if let Err(e) = c.put_mail(&k, arrival, &b, right_now()) {
                    tracing::warn!(error = %e, "messaggio non tenuto in cache")
                }
            }
        });
    }
    /// The whole message, if it was already downloaded: it never changes. Whoever asks has just seen that it still exists.
    pub(super) fn already_read(&self, r: &Ref) -> Option<Vec<u8>> {
        let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid);
        let ready = lock(&self.stock).get(&k);
        ready.or_else(|| self.body_from_disk(r)).map(|x| x.0)
    }
    /// Just downloaded whole: next time it comes from memory (the check for fraud asks for it right after), or from the disk.
    pub(super) fn keep_body(&self, r: &Ref, arrival: Option<i64>, b: &[u8]) {
        if b.len() as u64 > msg::LIGHT {
            return;
        }
        lock(&self.stock).put(
            (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid),
            b.to_vec(),
            arrival,
        );
        self.in_cache(vec![(
            (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid),
            arrival,
            b.to_vec(),
        )]);
    }
    /// What the same search found last time, at once: whoever shows it asks the mail servers right after (`stale`).
    pub fn previous_search(&self, user: &str, list_sources: &[ListSource], f: &Filter) -> Outcome<Option<Value>> {
        Ok(self.kept_search(user, list_sources, f)?.map(
            |m| json!({"messages": m, "related": [], "cursor": null, "errors": [], "reset": false, "stale": true}),
        ))
    }
    /// The same search as last time, if any: without what has left since, and with today's marks.
    pub(super) fn kept_search(
        &self,
        user: &str,
        list_sources: &[ListSource],
        f: &Filter,
    ) -> Outcome<Option<Vec<Value>>> {
        let Some(c) = &self.cache else { return Ok(None) };
        for s in list_sources {
            self.db.must_own(user, &s.mailbox)?
        }
        let Some(mut m) = c
            .search(&search_key(user, list_sources, f), right_now())
            .and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok())
        else {
            return Ok(None);
        };
        let (gone, views) = (lock(&self.gone), lock(&self.views));
        m.retain_mut(|r| {
            let t = |k: &str| r[k].as_str().unwrap_or("").to_string();
            let (mailbox, folder, validity, uid) =
                (t("accountId"), t("folder"), t("uidValidity"), r["uid"].as_u64().unwrap_or(0) as u32);
            if gone.contains(&(mailbox.clone(), folder.clone(), uid)) {
                return false;
            }
            if let Some(v) = views.get(&(mailbox, folder, validity, uid)) {
                (r["seen"], r["flagged"]) = (v.1.into(), v.2.into())
            }
            !(f.unread_count && r["seen"] == true)
        });
        Ok((!m.is_empty()).then_some(m))
    }
    /// The answer to a search (`before`: its first page), to show it at once the next time. Pages come in as the slower
    /// mailboxes answer: it's written once, when they all have.
    pub fn keep_search(&self, user: &str, list_sources: &[ListSource], f: &Filter, before: bool, v: &Value) {
        let Some(c) = self.cache.clone() else { return };
        let k = search_key(user, list_sources, f);
        let mut l = {
            let mut a = lock(&self.half_done);
            a.retain(|_, x| x.0.elapsed() < HALF_DONE_SEARCH);
            let messages = v["messages"].as_array().cloned().unwrap_or_default();
            if before {
                a.insert(k.clone(), (Instant::now(), messages));
            } else if let Some(x) = a.get_mut(&k) {
                x.1.extend(messages)
            } else {
                return;
            }
            // A mailbox didn't answer: better what was known before.
            if v["errors"].as_array().is_some_and(|e| !e.is_empty()) {
                a.remove(&k);
                return;
            }
            if v["pending"].as_array().is_some_and(|p| !p.is_empty()) {
                return;
            }
            let Some(x) = a.remove(&k) else { return };
            x.1
        };
        l.sort_by(|a, b| b["date"].as_str().cmp(&a["date"].as_str()));
        l.truncate(KEPT_SEARCH);
        let u = user.to_string();
        tokio::task::spawn_blocking(move || {
            if let Err(e) = c.put_search(&u, &k, Value::Array(l).to_string().as_bytes(), right_now()) {
                tracing::warn!(error = %e, "ricerca non tenuta")
            }
        });
    }
    /// Ready lists containing this mailbox are no longer valid.
    pub fn forget_ready(&self, mailbox: &str) {
        lock(&self.prepared).retain(|_, p| p.list_sources.iter().all(|s| s.mailbox != mailbox));
        self.forget_saved(mailbox)
    }
    pub(super) fn forget_saved(&self, mailbox: &str) {
        lock(&self.saved).retain(|_, s| !s.contains(mailbox));
        if let Err(e) = self.db.forget_list(mailbox) {
            tracing::warn!(error = %e, "elenco salvato non cancellato")
        }
    }
    /// The first rows of the unified inbox go to the store, encrypted: after a restart they are on screen before the mail servers answer.
    pub(super) fn save_list(&self, user: &str, key: &str, l: &[Row]) -> Outcome<()> {
        // What isn't sent to the page (reply address, failed check) is kept next to each row.
        let rows: Vec<_> = l.iter().take(SAVED_ROWS).map(|r| (r, &r.reply_to, r.forged)).collect();
        let s = json!({"key": key, "rows": rows}).to_string();
        if lock(&self.saved).get(user) == Some(&s) {
            return Ok(());
        }
        self.db.save_list(user, &s)?;
        lock(&self.saved).insert(user.into(), s);
        Ok(())
    }
    /// After a restart: back in memory, as if just read. Only the very same list.
    pub(super) fn resume_list(&self, user: &str, list_sources: &[ListSource], key: &str) -> Option<()> {
        #[derive(serde::Deserialize)]
        struct Saved {
            key: String,
            rows: Vec<(Summary, Option<MailAddress>, bool)>,
        }
        let s: Saved = serde_json::from_str(&self.db.saved_list(user).ok()??).ok()?;
        if s.key != key {
            return None;
        }
        let messages = s
            .rows
            .into_iter()
            .map(|(mut r, a, f)| {
                (r.reply_to, r.forged) = (a, f);
                Arc::new(r)
            })
            .collect();
        // Already old: whoever prepares lists must not take it for good.
        let when = Instant::now().checked_sub(STILL_WARM).unwrap_or_else(Instant::now);
        lock(&self.prepared).entry(key.into()).or_insert(Ready {
            when,
            unread_count: false,
            list_sources: list_sources.to_vec(),
            messages,
            cursor: None,
            read_at: None,
        });
        Some(())
    }
    /// Starred by a rule.
    pub fn starred(&self, mailbox: &str, uids: &[u32]) {
        if !uids.is_empty() {
            self.apply_change(mailbox, "INBOX", uids, Change::Star(true))
        }
    }
    /// One of our actions applies right away to what is remembered too.
    pub(super) fn apply_change(&self, mailbox: &str, folder: &str, uids: &[u32], c: Change) {
        if let Err(e) = match c {
            Change::Read(v) => self.db.fix_links(mailbox, folder, uids, Some(v)),
            Change::Removed => self.db.fix_links(mailbox, folder, uids, None),
            Change::Star(_) => Ok(()),
        } {
            tracing::warn!(error = %e, "categorie non aggiornate")
        }
        if matches!(c, Change::Removed)
            && let Some(d) = &self.cache
            && let Err(e) = d.remove(mailbox, folder, uids)
        {
            tracing::warn!(error = %e, "mail in cache non tolte")
        }
        self.folders_changed(mailbox);
        lock(&self.searched).retain(|_, x| x.1 != mailbox);
        let u: HashSet<u32> = uids.iter().copied().collect();
        // False if the message must be removed.
        let stays = |m: &mut Row| {
            if m.account_id != mailbox || m.folder != folder || !u.contains(&m.uid) {
                return true;
            }
            match c {
                Change::Read(v) if m.seen != v => Arc::make_mut(m).seen = v,
                Change::Star(v) if m.flagged != v => Arc::make_mut(m).flagged = v,
                Change::Read(_) | Change::Star(_) => {}
                Change::Removed => return false,
            }
            true
        };
        lock(&self.views).retain(|k, v| {
            if k.0 != mailbox || k.1 != folder || !u.contains(&k.3) {
                return true;
            }
            match c {
                Change::Read(x) => v.1 = x,
                Change::Star(x) => v.2 = x,
                Change::Removed => return false,
            }
            true
        });
        if matches!(c, Change::Removed) {
            let mut a = lock(&self.gone);
            if a.len() > MAX_GONE {
                a.clear()
            }
            a.extend(uids.iter().map(|&x| (mailbox.to_string(), folder.to_string(), x)));
        }
        // Just starred: straight into the starred list, without waiting for the mail server.
        let mut starred: Vec<Row> =
            if !matches!(c, Change::Star(true)) { vec![] } else { lock(&self.memories).of_folder(mailbox, folder, &u) };
        for r in starred.iter_mut().filter(|r| !r.flagged) {
            Arc::make_mut(r).flagged = true
        }
        for p in lock(&self.prepared).values_mut() {
            let (fresh, here) =
                (p.unread_count, p.list_sources.iter().any(|s| s.star && s.mailbox == mailbox && s.folder == folder));
            let stars = p.list_sources.iter().any(|s| s.star);
            p.messages.retain_mut(|m| stays(m) && !(fresh && m.seen) && !(stars && !m.flagged));
            if here && !fresh {
                for r in &starred {
                    if !p
                        .messages
                        .iter()
                        .any(|m| m.account_id == r.account_id && m.folder == r.folder && m.uid == r.uid)
                    {
                        p.messages.push(r.clone())
                    }
                }
                p.messages.sort_by_key(|m| std::cmp::Reverse(m.arrival));
            }
        }
        if matches!(c, Change::Removed) {
            lock(&self.stock).remove(|k| k.0 == mailbox && k.1 == folder && u.contains(&k.3))
        }
        for n in lock(&self.known).values_mut() {
            n.retain(|_, m| stays(m))
        }
        if folder == "INBOX" && matches!(c, Change::Removed) {
            self.subscriptions.remove(mailbox, uids)
        }
    }
    /// The first page as it was last time, if any: whoever shows it requests the real one right after (`stale`).
    pub fn ready(
        &self,
        user: &str,
        list_sources: &[ListSource],
        limit: usize,
        unread_count: bool,
    ) -> Outcome<Option<Value>> {
        let k = ready_key(user, list_sources, limit, unread_count);
        let already = lock(&self.prepared).contains_key(&k);
        if !already && !unread_count && list_sources.iter().all(|s| s.folder == "INBOX" && !s.star) {
            self.resume_list(user, list_sources, &k);
        }
        let Some((mut m, c)) = lock(&self.prepared).get(&k).map(|p| (p.messages.clone(), p.cursor.clone())) else {
            return Ok(None);
        };
        let mut others = vec![];
        for s in list_sources {
            let in_source: Vec<&Row> = m.iter().filter(|r| r.account_id == s.mailbox && r.folder == s.folder).collect();
            if s.star {
                continue;
            }
            others.extend(self.known_connected(
                s,
                &in_source.iter().map(|r| r.uid).collect(),
                &in_source.iter().flat_map(|r| terms(&r.thread)).collect(),
            ));
        }
        self.apply_user_choices(user, &mut m)?;
        self.apply_user_choices(user, &mut others)?;
        Ok(Some(json!({"messages": m, "related": others, "cursor": c, "errors": [], "reset": false, "stale": true})))
    }
}
