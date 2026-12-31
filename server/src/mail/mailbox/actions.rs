//! What is done to messages: read, star, move, delete, append.
use super::*;

impl Mail {
    /// Action on messages of the same folder. For moves it tells where they ended up, so it can be undone.
    pub async fn action(&self, user: &str, r: &Ref, uids: &[u32], action: &Action) -> Outcome<ActionOutcome> {
        let mut e = ActionOutcome::default();
        let mailbox = &r.account_id;
        let target = match action {
            Action::Seen { value } | Action::Flagged { value } => {
                let mut i = self.lease(user, mailbox).await?;
                open_valid(&mut i, &r.folder, &r.uid_validity).await?;
                i.mark(uids, *value, if matches!(action, Action::Seen { .. }) { "\\Seen" } else { "\\Flagged" })
                    .await?;
                self.apply_change(
                    mailbox,
                    &r.folder,
                    uids,
                    if matches!(action, Action::Seen { .. }) { Change::Read(*value) } else { Change::Star(*value) },
                );
                return Ok(e);
            }
            Action::Move { destination } => destination.clone(),
            Action::Archive => {
                let (p, new) = self.ensure(user, mailbox, FolderUse::Archive).await?;
                e.created = new.then(|| p.clone());
                p
            }
            Action::Delete => {
                let c = self
                    .special(user, mailbox, FolderUse::Trash)
                    .await?
                    .ok_or_else(|| AppError::Server(tr!("In questa casella non c'è un cestino")))?;
                // Only what is already in the trash is really deleted.
                if c == r.folder {
                    let mut i = self.lease(user, mailbox).await?;
                    open_valid(&mut i, &r.folder, &r.uid_validity).await?;
                    i.delete(uids).await?;
                    self.apply_change(mailbox, &r.folder, uids, Change::Removed);
                    e.permanent = true;
                    return Ok(e);
                }
                c
            }
            Action::Snooze { .. } | Action::Unsnooze => {
                return Err(AppError::Internal("il posticipo passa dal suo servizio".into()));
            }
        };
        if target == r.folder {
            return Ok(e);
        }
        let mut i = self.lease(user, mailbox).await?;
        open_valid(&mut i, &r.folder, &r.uid_validity).await?;
        // Without UIDPLUS the server doesn't tell the new UIDs: messages are found again by Message-ID.
        let ids: Vec<String> = if i.supports("UIDPLUS") {
            vec![]
        } else {
            i.fetch(&compact_set(uids), "UID BODY.PEEK[HEADER.FIELDS (MESSAGE-ID)]", true)
                .await?
                .iter()
                .filter_map(|m| msg::summary(m.sections.first()?, None, 0, None).thread.message_id)
                .collect()
        };
        let fresh = match i.move_to(uids, &target).await? {
            Some(n) => n,
            None => {
                let a = i.open(&target).await?;
                let mut l = vec![];
                for id in &ids {
                    l.extend(by_id(&mut i, id).await?)
                }
                (a.validity, l)
            }
        };
        self.apply_change(mailbox, &r.folder, uids, Change::Removed);
        if target == "INBOX" {
            self.subscriptions.age_out(mailbox)
        }
        if !fresh.1.is_empty() {
            e.undo = Some(Cancel {
                account_id: mailbox.clone(),
                folder: target,
                uid_validity: fresh.0,
                uids: fresh.1,
                restore_to: r.folder.clone(),
            })
        }
        Ok(e)
    }
    /// Marks as read everything unread in the folder right now, and tells what it touched (to undo).
    pub async fn all_read(&self, user: &str, s: &ListSource) -> Outcome<(String, Vec<u32>)> {
        let (mailbox, folder) = (s.mailbox.as_str(), s.folder.as_str());
        // On a connection of its own: with tens of thousands of messages it takes minutes, and nobody must queue behind it,
        // not even the lists being prepared.
        let mut i = self.lease_on(user, mailbox, &seen_line(mailbox)).await?;
        let _marker = Marking::new(&self.marking, mailbox);
        let a = i.open(folder).await?;
        let mut uids = i.search(&[P::C(if s.star { "UNSEEN FLAGGED" } else { "UNSEEN" })], true).await?;
        uids.sort_unstable();
        // In pieces: a command with thousands of scattered numbers would be too long for some servers.
        for piece in uids.chunks(500) {
            i.mark(piece, true, "\\Seen").await?;
            self.apply_change(mailbox, folder, piece, Change::Read(true));
        }
        Ok((a.validity, uids))
    }
    /// While everything is being marked as read the server reports each message: reloading every time would be pointless.
    pub fn mark_in_progress(&self, mailbox: &str) -> bool {
        lock(&self.marking).contains_key(mailbox)
    }
    pub async fn verify_validity(&self, user: &str, r: &Ref) -> Outcome<()> {
        let mut i = self.lease(user, &r.account_id).await?;
        open_valid(&mut i, &r.folder, &r.uid_validity).await.map(drop)
    }
    /// Puts a message back in the inbox as if it had just arrived. `None` if it's gone.
    /// `before` gets the Message-ID in advance, so it isn't announced as new mail.
    pub async fn resurface(
        &self,
        user: &str,
        r: &Ref,
        unread: bool,
        before: impl FnOnce(&str),
    ) -> Outcome<Option<Resurfaced>> {
        let mut i = self.lease(user, &r.account_id).await?;
        if i.open(&r.folder).await?.validity != r.uid_validity {
            return Ok(None);
        }
        let m =
            match fetch_one(&mut i, r.uid, "UID FLAGS RFC822.SIZE BODY.PEEK[HEADER.FIELDS (FROM SUBJECT MESSAGE-ID)]")
                .await
            {
                Ok(m) => m,
                Err(AppError::Missing(_)) => return Ok(None),
                Err(e) => return Err(e),
            };
        let x = msg::summary(m.sections.first().map_or(&[][..], |b| b), None, 0, None);
        let id = x.thread.message_id;
        if let Some(id) = &id {
            before(id)
        }
        let mut out = Resurfaced { uid: None, validity: None, from: x.from.into_iter().next(), subject: x.subject };
        let new = if m.size as usize <= self.max_message {
            let b = section(&mut i, r.uid, "[]").await?;
            let f: Vec<&str> = m
                .flag
                .iter()
                .map(String::as_str)
                .filter(|f| !(["\\deleted", "\\recent"].contains(f) || unread && *f == "\\seen"))
                .collect();
            let n = i.add("INBOX", &f.join(" "), Some(right_now()), &b).await?;
            i.delete(&[r.uid]).await?;
            n
        } else {
            if unread {
                i.mark(&[r.uid], false, "\\Seen").await?
            }
            i.move_to(&[r.uid], "INBOX").await?.map(|n| (n.0, n.1[0]))
        };
        (out.validity, out.uid) = match (new, id) {
            (Some((v, u)), _) => (Some(v), Some(u)),
            (None, Some(id)) => {
                let a = i.open("INBOX").await?;
                (Some(a.validity), by_id(&mut i, &id).await?)
            }
            _ => (None, None),
        };
        self.apply_change(&r.account_id, &r.folder, &[r.uid], Change::Removed);
        Ok(Some(out))
    }
    /// Marks as answered: if it fails it doesn't matter.
    pub async fn mark_answered(&self, user: &str, r: &Ref) {
        if let Ok(mut i) = self.lease(user, &r.account_id).await
            && open_valid(&mut i, &r.folder, &r.uid_validity).await.is_ok()
        {
            let _ = i.mark(&[r.uid], true, "\\Answered").await;
        }
        // A search just made would still show it as before.
        lock(&self.searched).retain(|_, x| x.1 != r.account_id);
    }
    pub async fn add(
        &self,
        user: &str,
        mailbox: &str,
        folder: &str,
        raw: &[u8],
        flag: &str,
    ) -> Outcome<Option<(String, u32)>> {
        self.lease(user, mailbox).await?.add(folder, flag, None, raw).await
    }
    /// Whether that folder already has a message with this Message-ID.
    pub async fn contains(&self, user: &str, mailbox: &str, folder: &str, id: &str) -> Outcome<bool> {
        let mut i = self.lease(user, mailbox).await?;
        i.open(folder).await?;
        Ok(by_id(&mut i, id).await?.is_some())
    }
    pub async fn remove_draft(&self, user: &str, r: &Ref) -> Outcome<()> {
        let mut i = self.lease(user, &r.account_id).await?;
        if i.open(&r.folder).await?.validity == r.uid_validity {
            i.delete(&[r.uid]).await?
        }
        Ok(())
    }
    /// How many unread messages in the inbox, across all mailboxes. `None` if one doesn't answer.
    pub async fn unread(&self, user: &str) -> Option<u32> {
        let mut n = 0;
        for a in self.db.mailboxes(user).ok()? {
            let mut i = self.lease(user, &a.id).await.ok()?;
            i.open("INBOX").await.ok()?;
            n += i.search(&[P::C("UNSEEN")], true).await.ok()?.len() as u32;
        }
        Some(n)
    }
    /// Which of these messages are still unread in the inbox.
    pub async fn still_unread(&self, user: &str, mailbox: &str, validity: &str, uids: &[u32]) -> Outcome<HashSet<u32>> {
        let mut i = self.lease(user, mailbox).await?;
        if uids.is_empty() || i.open("INBOX").await?.validity != validity {
            return Ok(HashSet::new());
        }
        Ok(i.fetch(&compact_set(uids), "UID FLAGS", true)
            .await?
            .into_iter()
            .filter(|m| !m.flag.contains("\\seen"))
            .map(|m| m.uid)
            .collect())
    }
}
