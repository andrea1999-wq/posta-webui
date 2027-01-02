//! One message: from the cache or the server, with its images and attachments.
use super::*;

pub struct Resurfaced {
    pub uid: Option<u32>,
    pub validity: Option<String>,
    pub from: Option<MailAddress>,
    pub subject: String,
}

pub(super) async fn open_valid(i: &mut Imap, folder: &str, validity: &str) -> Outcome<Open> {
    let a = i.open(folder).await?;
    if a.validity == validity { Ok(a) } else { Err(AppError::Expired) }
}
pub(super) async fn fetch_one(i: &mut Imap, uid: u32, what: &str) -> Outcome<Taken> {
    i.fetch(&uid.to_string(), what, true)
        .await?
        .into_iter()
        .find(|p| p.uid == uid)
        .ok_or_else(|| AppError::Missing(tr!("Il messaggio non c'è più")))
}
pub(super) async fn section(i: &mut Imap, uid: u32, which: &str) -> Outcome<Vec<u8>> {
    fetch_one(i, uid, &format!("UID BODY.PEEK{which}"))
        .await?
        .sections
        .into_iter()
        .next()
        .ok_or_else(|| AppError::Missing(tr!("Il messaggio non c'è più")))
}
pub(super) async fn by_id(i: &mut Imap, id: &str) -> Outcome<Option<u32>> {
    Ok(i.search(&[P::C("HEADER MESSAGE-ID "), P::S(id)], true).await?.into_iter().max())
}

impl Mail {
    pub fn too_large(&self, m: u64) -> Outcome<()> {
        if m as usize > self.max_message {
            return Err(AppError::Server(tr!(
                "Il messaggio è troppo grande per essere mostrato ({0} MB)",
                m / 1048576
            )));
        }
        Ok(())
    }
    /// How to unsubscribe and from whom, read from the headers alone. Nothing if the sender turns out to be forged, unless whoever
    /// reads was told and goes on: then nobody is remembered as unsubscribed, because it isn't known who wrote.
    pub async fn unsubscription(
        &self,
        user: &str,
        r: &Ref,
        false_i_know: bool,
    ) -> Outcome<Option<(msg::Unsubscribe, String)>> {
        let mut i = self.lease(user, &r.account_id).await?;
        open_valid(&mut i, &r.folder, &r.uid_validity).await?;
        let m = msg::read(&section(&mut i, r.uid, "[HEADER]").await?);
        let forged = msg::sender_domain(&m).is_some_and(|d| msg::dmarc_failed(&m, &d));
        if forged && !false_i_know {
            return Ok(None);
        }
        let from = m.from.first().filter(|_| !forged).map(|a| a.address.to_lowercase()).unwrap_or_default();
        Ok(m.unsubscription.map(|d| (d, from)))
    }
    pub async fn raw(&self, user: &str, r: &Ref) -> Outcome<Vec<u8>> {
        self.raw_on(user, r, &r.account_id).await
    }
    /// On the connection of jobs that can wait: whoever opens the next message doesn't queue behind a large download.
    pub async fn raw_calmly(&self, user: &str, r: &Ref) -> Outcome<Vec<u8>> {
        self.raw_on(user, r, &threads_line(&r.account_id)).await
    }
    pub(super) async fn raw_on(&self, user: &str, r: &Ref, line: &str) -> Outcome<Vec<u8>> {
        let mut i = self.lease_on(user, &r.account_id, line).await?;
        open_valid(&mut i, &r.folder, &r.uid_validity).await?;
        self.too_large(fetch_one(&mut i, r.uid, "UID RFC822.SIZE").await?.size)?;
        if let Some(b) = self.already_read(r) {
            return Ok(b);
        }
        let b = section(&mut i, r.uid, "[]").await?;
        drop(i);
        self.keep_body(r, None, &b);
        Ok(b)
    }
    /// The inbox rows on the lists kept ready, once each, as they were last time.
    pub(super) fn incoming(&self, user: &str) -> Vec<Row> {
        let (start, p) = (format!("{user}\0"), lock(&self.prepared));
        let mut l: Vec<&Ready> = p.iter().filter(|(k, _)| k.starts_with(&start)).map(|x| x.1).collect();
        l.sort_by_key(|p| std::cmp::Reverse(p.when));
        let mut seen = HashSet::new();
        l.iter()
            .flat_map(|p| &p.messages)
            .filter(|m| m.folder == "INBOX" && seen.insert((&m.account_id, m.uid)))
            .cloned()
            .collect()
    }
    /// The row of a message in the inbox, if it is on a list: asking the server just for this isn't worth it.
    /// Nor is it trusted if the latest complete list, which should have it, doesn't: it was moved or deleted elsewhere.
    pub fn note_row(&self, user: &str, r: &Ref) -> Option<Row> {
        if r.folder != "INBOX" {
            return None;
        }
        let m = {
            let (start, p) = (format!("{user}\0"), lock(&self.prepared));
            let own = |p: &Ready| {
                p.messages
                    .iter()
                    .find(|m| m.uid == r.uid && m.folder == r.folder && m.account_id == r.account_id)
                    .cloned()
            };
            // Only the newest list that has it counts.
            p.iter()
                .filter(|(k, _)| k.starts_with(&start))
                .filter_map(|(_, p)| Some((p.when, own(p)?)))
                .max_by_key(|x| x.0)?
                .1
        };
        if m.uid_validity != r.uid_validity {
            return None;
        }
        (self.in_last(user, r, m.arrival) == Some(true)).then_some(m)
    }
    /// Whether the latest complete list of its folder has it, or is too short to tell. Nothing if there is no such list.
    pub(super) fn in_last(&self, user: &str, r: &Ref, arrival: i64) -> Option<bool> {
        let (start, p) = (format!("{user}\0"), lock(&self.prepared));
        let last = p
            .iter()
            .filter(|(k, p)| {
                k.starts_with(&start)
                    && !p.unread_count
                    && p.list_sources.iter().any(|s| !s.star && s.mailbox == r.account_id && s.folder == r.folder)
            })
            .map(|x| x.1)
            .max_by_key(|p| p.when)?;
        let same_folder = |x: &&Row| x.account_id == r.account_id && x.folder == r.folder;
        let lacks = !last.messages.iter().any(|x| same_folder(&x) && x.uid == r.uid)
            && (last.cursor.is_none() || last.messages.iter().any(|x| x.arrival <= arrival));
        Some(!lacks)
    }
    /// Read and starred, if it was on a list a moment ago and the latest one doesn't say it left.
    pub(super) fn known_state(&self, user: &str, r: &Ref) -> Option<(bool, bool)> {
        if let Some(m) = self.note_row(user, r) {
            return Some((m.seen, m.flagged));
        }
        let v = lock(&self.views)
            .get(&(r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid))
            .copied()
            .filter(|v| v.0.elapsed() < VIEW)?;
        (self.in_last(user, r, v.3) != Some(false)).then_some((v.1, v.2))
    }
    /// Downloads the messages the user is most likely to open. Nothing is marked as read and no image is requested.
    pub async fn prepare_reads(&self, user: &str) -> Outcome<()> {
        let (mut rows, now) = (self.incoming(user), right_now());
        crate::habits::learn_ignored(&self.db, user, &rows, now)?;
        if let Err(e) = self.apply_user_choices(user, &mut rows) {
            tracing::info!(error = %e, "righe non rifinite")
        }
        let mut by_mailbox: HashMap<(String, String), Vec<u32>> = HashMap::new();
        // Whatever arrived in the last day goes to the disk, likely to be opened or not.
        if let Some(c) = &self.cache {
            for r in rows
                .iter()
                .filter(|r| !r.draft && r.size <= crate::habits::MAXIMUM && now - r.arrival < RECENT)
                .take(MAX_RECENT)
            {
                if !c.has(&(r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid)) {
                    by_mailbox.entry((r.account_id.clone(), r.uid_validity.clone())).or_default().push(r.uid)
                }
            }
        }
        {
            let s = lock(&self.stock);
            for r in crate::habits::choose(&self.db, user, &rows, now)? {
                if !s.has(&(r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid)) {
                    {
                        let l = by_mailbox.entry((r.account_id.clone(), r.uid_validity.clone())).or_default();
                        if !l.contains(&r.uid) {
                            l.push(r.uid)
                        }
                    }
                }
            }
        }
        // Already on disk: no need for the network.
        for ((mailbox, validity), uids) in &mut by_mailbox {
            uids.retain(|&uid| {
                match self.body_from_disk(&Ref {
                    account_id: mailbox.clone(),
                    folder: "INBOX".into(),
                    uid,
                    uid_validity: validity.clone(),
                }) {
                    Some(_) => false,
                    None => true,
                }
            });
        }
        by_mailbox.retain(|_, u| !u.is_empty());
        futures::future::join_all(by_mailbox.into_iter().map(|((mailbox, validity), uids)| async move {
            let download = async {
                // A few at a time, letting others pass in between.
                for uids in uids.chunks(5) {
                    let mut i = self.lease_on(user, &mailbox, &background_line(&mailbox)).await?;
                    open_valid(&mut i, "INBOX", &validity).await?;
                    let taken = i.fetch(&compact_set(uids), "UID INTERNALDATE BODY.PEEK[]", true).await?;
                    drop(i);
                    let mut on_disk = vec![];
                    {
                        let mut s = lock(&self.stock);
                        for m in taken {
                            if let Some(b) = m.sections.into_iter().next().filter(|b| b.len() as u64 <= msg::LIGHT) {
                                let k = (mailbox.clone(), "INBOX".to_string(), validity.clone(), m.uid);
                                if self.cache.is_some() {
                                    on_disk.push((k.clone(), m.arrival, b.clone()))
                                }
                                s.put(k, b, m.arrival)
                            }
                        }
                    }
                    self.in_cache(on_disk);
                }
                Ok::<_, AppError>(())
            };
            match timeout(Duration::from_secs(60), download).await {
                Ok(Ok(())) => {}
                Ok(Err(e)) => tracing::info!(mailbox, error = %e, "messaggi non preparati"),
                Err(_) => tracing::info!(mailbox, "messaggi non preparati: casella lenta"),
            }
        }))
        .await;
        Ok(())
    }
    /// Already downloaded, if it's still on a list: the flags are those of the list, which is always up to date.
    pub(super) fn from_stock(&self, user: &str, r: &Ref) -> Outcome<Option<(Read, HashSet<String>, Option<i64>)>> {
        self.db.must_own(user, &r.account_id)?;
        let Some((seen, star)) = self.known_state(user, r) else { return Ok(None) };
        let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid);
        let ready = lock(&self.stock).get(&k);
        Ok(ready.or_else(|| self.body_from_disk(r)).map(|(b, arrival)| {
            let flag =
                [(seen, "\\seen"), (star, "\\flagged")].into_iter().filter(|x| x.0).map(|x| x.1.to_string()).collect();
            (msg::read(&b), flag, arrival)
        }))
    }
    /// Message, flags, arrival date and, if large, the parts to download only when needed.
    /// `ahead`: nobody is waiting for it, so it stays off the reader's connection.
    pub(super) async fn attach_part(
        &self,
        user: &str,
        r: &Ref,
        ahead: bool,
    ) -> Outcome<(Read, HashSet<String>, Option<i64>, Option<Vec<Part>>)> {
        if let Some((l, f, a)) = self.from_stock(user, r)? {
            return Ok((l, f, a, None));
        }
        let line = if ahead { background_line(&r.account_id) } else { r.account_id.clone() };
        let mut i = self.lease_on(user, &r.account_id, &line).await?;
        open_valid(&mut i, &r.folder, &r.uid_validity).await?;
        // Known from the list to be small: everything in one command, without asking first what is inside.
        let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone());
        let small = lock(&self.memories).get(&k, r.uid).is_some_and(|x| x.size > 0 && x.size <= msg::LIGHT);
        if small && self.already_read(r).is_none() {
            let m = fetch_one(&mut i, r.uid, "UID FLAGS INTERNALDATE BODY.PEEK[]").await?;
            if let Some(b) = m.sections.into_iter().next().filter(|b| !b.is_empty() && b.len() as u64 <= msg::LIGHT) {
                drop(i);
                self.keep_body(r, m.arrival, &b);
                return Ok((msg::read(&b), m.flag, m.arrival, None));
            }
        }
        let m = fetch_one(&mut i, r.uid, "UID FLAGS INTERNALDATE RFC822.SIZE BODYSTRUCTURE").await?;
        let Some(s) = m.structure.as_ref().filter(|_| m.size > msg::LIGHT) else {
            self.too_large(m.size)?;
            let b = match self.already_read(r) {
                Some(b) => b,
                None => {
                    let b = section(&mut i, r.uid, "[]").await?;
                    self.keep_body(r, m.arrival, &b);
                    b
                }
            };
            drop(i);
            return Ok((msg::read(&b), m.flag, m.arrival, None));
        };
        let plan = msg::plan(s);
        let mut l = msg::read(&section(&mut i, r.uid, "[HEADER]").await?);
        let mut bodies = [None, None];
        for (c, parts) in bodies.iter_mut().zip([&plan.html, &plan.text]) {
            let mut pieces = vec![];
            for p in parts {
                pieces.push(msg::text(
                    &msg::decode(
                        &section(&mut i, r.uid, &format!("[{}]<0.{}>", p.number, msg::MAX_BODY)).await?,
                        &p.encode,
                    ),
                    &p.charset,
                ))
            }
            if !pieces.is_empty() {
                *c = Some(pieces.join("\n"))
            }
        }
        [l.html, l.text] = bodies;
        l.attachments.clear();
        Ok((l, m.flag, m.arrival, Some(plan.attachments)))
    }
    /// When in doubt (list not readable, folder missing) the folder counts as spam.
    pub(super) async fn from_spam(&self, user: &str, r: &Ref) -> bool {
        for fresh in [false, true] {
            match self.items(user, &r.account_id, fresh).await {
                Err(_) => return true,
                Ok(l) => {
                    if let Some(s) = suspicious(&l, &r.folder) {
                        return s;
                    }
                }
            }
        }
        true
    }
    /// The pictures of what arrived in the last day, before anyone opens it: the same rules as opening it (trusted senders,
    /// tracking pixels kept out), and nothing for what looks like spam, which would learn that the address is alive.
    pub async fn prepare_images(&self, user: &str, always: Images, stop_pixels: bool, images: &ImageStore) {
        if self.cache.is_none() {
            return;
        }
        // One at a time, for everybody: the server may be a small one.
        static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _first = ONE.lock().await;
        let (mut rows, now) = (self.incoming(user), right_now());
        // Without knowing what is spam, better not.
        if self.apply_user_choices(user, &mut rows).is_err() {
            return;
        }
        for r in rows
            .into_iter()
            .filter(|r| !r.draft && r.spam.is_none() && r.size <= crate::habits::MAXIMUM && now - r.arrival < RECENT)
            .take(MAX_RECENT)
        {
            let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid);
            {
                let mut p = lock(&self.ready);
                if p.len() > MAX_READY {
                    p.clear()
                }
                if !p.insert(k) {
                    continue;
                }
            }
            let q = Ref {
                account_id: r.account_id.clone(),
                folder: r.folder.clone(),
                uid: r.uid,
                uid_validity: r.uid_validity.clone(),
            };
            if let Ok(Err(e)) =
                timeout(Duration::from_secs(60), self.compose(user, &q, None, always, stop_pixels, false, images, true))
                    .await
            {
                tracing::info!(error = %e, "immagini non preparate")
            }
        }
    }
    /// `is_remote`: true = load images, false = keep them blocked, absent = `always` and the list of trusted domains decide.
    /// `always`: from everyone; unless it says `All`, not in spam and trash, without a valid sender or if the sender is forged.
    /// `stop_pixels`: tracking ones stay out even with images on.
    /// `pixels_now`: but this time the user wants to let them through.
    #[allow(clippy::too_many_arguments)]
    pub async fn message(
        &self,
        user: &str,
        r: &Ref,
        is_remote: Option<bool>,
        always: Images,
        stop_pixels: bool,
        pixels_now: bool,
        images: &ImageStore,
    ) -> Outcome<Value> {
        self.compose(user, r, is_remote, always, stop_pixels, pixels_now, images, false).await
    }
    /// To be kept on the device and read later: images stay blocked, and nobody opening a message queues behind it.
    pub async fn message_to_keep(&self, user: &str, r: &Ref, stop_pixels: bool, images: &ImageStore) -> Outcome<Value> {
        self.compose(user, r, Some(false), Images::Trusted, stop_pixels, false, images, true).await
    }
    /// `advance`: nobody has opened it yet.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn compose(
        &self,
        user: &str,
        r: &Ref,
        is_remote: Option<bool>,
        always: Images,
        stop_pixels: bool,
        pixels_now: bool,
        images: &ImageStore,
        advance: bool,
    ) -> Outcome<Value> {
        let now = Instant::now();
        let (m, flag, arrival, parts) = self.attach_part(user, r, advance).await?;
        let ms_upload = now.elapsed().as_millis() as u64;
        let domain = msg::sender_domain(&m);
        let permission = match (&domain, is_remote) {
            (Some(d), None) => msg::allowed_domain(d, &self.db.domains(user)?),
            _ => None,
        };
        let show_images = always != Images::Trusted
            && is_remote.is_none()
            && permission.is_none()
            && (always == Images::All || domain.is_some() && !self.from_spam(user, r).await);
        let distrusted = always != Images::All
            && (permission.is_some() || show_images)
            && msg::dmarc_failed(&m, domain.as_deref().unwrap_or(""));
        let load_remote = is_remote.unwrap_or((permission.is_some() || show_images) && !distrusted);
        // Who is allowed to know when it's opened. A forged sender doesn't inherit it.
        let pixel_from = match (&domain, m.from.first()) {
            (Some(d), Some(a)) if stop_pixels && !msg::dmarc_failed(&m, d) => {
                msg::allowed_sender(&a.address, &self.db.allowed_pixels(user)?)
            }
            _ => None,
        };
        let stop_pixels = stop_pixels && !pixels_now && pixel_from.is_none();
        // If the sender is forged, asking to leave the list only confirms the address is alive.
        let forged = domain.as_deref().is_some_and(|d| msg::dmarc_failed(&m, d));
        let code = msg::code(&m.subject, m.text.as_deref(), m.html.as_deref());
        let mut p = None;
        if let Some(html) = &m.html {
            let mut sources = Sources {
                ours: self.ours.clone(),
                leave_pixels: !stop_pixels,
                ..msg::sources(&m, parts.as_deref(), false, HashMap::new())
            };
            p = clean_apart(html, &sources).await;
            // Expressly without pictures: that's how a message is asked for to be quoted. Nothing is downloaded, but those already seen stay.
            if let Some(first) = &p
                && (load_remote || is_remote == Some(false))
                && !first.remote.is_empty()
            {
                let wanted = first.remote.clone();
                let found = if load_remote {
                    images.download_all(user, wanted).await
                } else {
                    images.already_downloaded(user, wanted)
                };
                // Without any picture it would come out just as it is.
                if found.values().any(Option::is_some) {
                    (sources.remote, sources.downloaded) = (true, found);
                    p = clean_apart(html, &sources).await;
                }
            }
        }
        // Many give no address in the headers and only write a link at the bottom of their text: it's a way out, and it
        // says what the headers left undecided.
        let link = p.as_ref().and_then(|p| msg::unsubscribe_link(&p.html));
        let rules = if m.undecided && link.is_some() { Category::Newsletter } else { m.category };
        // It's offered only for newsletters: whoever writes about orders or accounts isn't a list, and the user has the last word.
        let category = crate::corrections::Corrected::of(&self.db, user)?.of_message(m.from.first(), &m.subject, rules);
        let unsubscription = m.unsubscription.clone().or(link).filter(|_| category == Category::Newsletter);
        // Already asked: the apps say so instead of offering it. Whoever still writes days later can be asked again.
        let already = match m.from.first() {
            Some(a) if unsubscription.is_some() && !forged => {
                self.db.unsubscriptions(user)?.get(&(r.account_id.clone(), a.address.to_lowercase())).copied()
            }
            _ => None,
        }
        .filter(|t| crate::subscriptions::has_stopped(Some(*t), arrival.or(m.date).unwrap_or(0)));
        let attachments = msg::attachments(&m, parts.as_deref(), p.as_ref());
        // Without a readable version we say why, instead of showing an empty page.
        let text = m.text.or_else(|| {
            (m.html.is_some() && p.is_none()).then(|| tr!("Questo messaggio non si può mostrare: è costruito in modo anomalo, forse apposta per bloccare i programmi di posta."))
        });
        let mut v = json!({
            "accountId": r.account_id,
            "folder": r.folder,
            "uid": r.uid,
            "uidValidity": r.uid_validity,
            "messageId": m.thread.message_id,
            "inReplyTo": m.thread.in_reply_to,
            "references": m.thread.references,
            "subject": m.subject,
            "from": m.from,
            "to": m.a,
            "cc": m.cc,
            "bcc": m.bcc,
            "replyTo": m.reply_to,
            "date": iso(m.date.or(arrival).unwrap_or(0)),
            "seen": flag.contains("\\seen"),
            "flagged": flag.contains("\\flagged"),
            "text": text,
            "html": p.as_ref().map(|p| &p.html),
            "css": p.as_ref().map_or("", |p| &p.css),
            "htmlStyle": p.as_ref().map(|p| if p.elaborate { "designed" } else { "simple" }),
            "remoteContentBlocked": p.as_ref().map_or(0, |p| p.blocked),
            "remoteContentLoaded": load_remote,
            "senderDomain": domain.as_deref().map(msg::domain_seen),
            "imagesAllowedBy": permission.as_deref().filter(|_| !distrusted).map(msg::domain_seen),
            "allowlistSkipped": distrusted.then_some("dmarc-fail"),
            "attachments": attachments,
        });
        v["category"] = serde_json::to_value(category).unwrap_or_default();
        if let Some(p) = &m.pec {
            v["pec"] = serde_json::to_value(p).unwrap_or_default()
        }
        if let Some(c) = code {
            v["code"] = c.into()
        }
        if parts.is_some() {
            v["partial"] = true.into()
        }
        if let Some(p) = p.as_ref().filter(|p| p.pixel + p.passed.len() > 0) {
            v["trackers"] = json!({
                "count": p.pixel,
                "names": p.trace,
                "blocked": stop_pixels,
                "passed": p.passed,
                "allowedBy": pixel_from,
            })
        }
        if let Some(d) = &unsubscription {
            v["unsubscribe"] = serde_json::to_value(d).unwrap_or_default();
            if forged {
                v["unsubscribeForged"] = true.into()
            }
            if let Some(t) = already {
                v["unsubscribedAt"] = iso(t).into()
            }
        }
        if let Some(t) = self.db.snoozed(&r.account_id, &r.folder, &r.uid_validity)?.get(&r.uid) {
            v["snoozedUntil"] = iso(*t).into()
        }
        // `ms_upload`: from the mail server or from memory. The rest is cleaning it and downloading its pictures.
        tracing::info!(
            mailbox = r.account_id,
            uid = r.uid,
            ms = now.elapsed().as_millis() as u64,
            ms_upload,
            images = load_remote,
            large = parts.is_some(),
            advance,
            "messaggio aperto"
        );
        Ok(v)
    }
    pub async fn attachment(&self, user: &str, r: &Ref, index: usize) -> Outcome<crate::compose::File> {
        let a = msg::read(&self.raw(user, r).await?)
            .attachments
            .into_iter()
            .nth(index)
            .ok_or_else(|| AppError::Missing(tr!("Allegato non trovato")))?;
        Ok(crate::compose::File {
            name: msg::attachment_name(a.name.as_deref(), &a.kind, index),
            kind: a.kind,
            data: a.data,
        })
    }
    pub async fn part_attachment(&self, user: &str, r: &Ref, part: &str) -> Outcome<crate::compose::File> {
        let missing = || AppError::Missing(tr!("Allegato non trovato"));
        if !crate::sanitize::valid_part(part) {
            return Err(AppError::Data(tr!("Allegato non valido")));
        }
        let mut i = self.lease(user, &r.account_id).await?;
        open_valid(&mut i, &r.folder, &r.uid_validity).await?;
        let s = fetch_one(&mut i, r.uid, "UID BODYSTRUCTURE").await?.structure.ok_or_else(missing)?;
        let (n, p) = msg::parts(&s).into_iter().enumerate().find(|(_, p)| p.number == part).ok_or_else(missing)?;
        self.too_large(p.size)?;
        let b = section(&mut i, r.uid, &format!("[{part}]<0.{}>", self.max_message * 14 / 10 + 4096)).await?;
        Ok(crate::compose::File {
            name: msg::attachment_name(p.name.as_deref(), &p.kind, n),
            data: msg::decode(&b, &p.encode),
            kind: p.kind,
        })
    }
    /// What there is to read in an attached message. No tracking pixels, ever, and nobody to trust: whoever attached it could have written anything.
    pub async fn attached_message(&self, user: &str, raw: &[u8], is_remote: bool, images: &ImageStore) -> Value {
        let m = msg::read(raw);
        let sources = |is_remote, downloaded| Sources {
            ours: self.ours.clone(),
            ..msg::sources(&m, None, is_remote, downloaded)
        };
        let mut p = match &m.html {
            Some(h) => clean_apart(h, &sources(false, HashMap::new())).await,
            None => None,
        };
        if is_remote && let (Some(h), Some(before)) = (&m.html, &p) {
            let found = images.download_all(user, before.remote.clone()).await;
            if found.values().any(Option::is_some) {
                p = clean_apart(h, &sources(true, found)).await
            }
        }
        let text = m.text.clone().or_else(|| {
            (m.html.is_some() && p.is_none()).then(|| tr!("Questo messaggio non si può mostrare: è costruito in modo anomalo, forse apposta per bloccare i programmi di posta."))
        });
        json!({
            "subject": m.subject,
            "from": m.from,
            "to": m.a,
            "cc": m.cc,
            "date": m.date.map(iso),
            "text": text,
            "html": p.as_ref().map(|p| &p.html),
            "css": p.as_ref().map_or("", |p| &p.css),
            "htmlStyle": p.as_ref().map(|p| if p.elaborate { "designed" } else { "simple" }),
            "remoteContentBlocked": p.as_ref().map_or(0, |p| p.blocked),
            "remoteContentLoaded": is_remote,
            "attachments": msg::attachments(&m, None, p.as_ref()),
        })
    }
}
