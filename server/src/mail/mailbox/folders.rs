//! Folders and what each is for.
use super::*;

/// How long the folder names of a mailbox are taken for good.
const FOLDERS_GOOD: Duration = Duration::from_secs(600);

pub(super) fn short_name(v: &ListedFolder) -> &str {
    if v.delim.is_empty() { &v.path } else { v.path.rsplit(v.delim.as_str()).next().unwrap_or(&v.path) }
}
pub(super) fn declared_use(v: &ListedFolder) -> Option<FolderUse> {
    if v.path == "INBOX" {
        return Some(FolderUse::Inbox);
    }
    [
        ("\\sent", FolderUse::Sent),
        ("\\drafts", FolderUse::Drafts),
        ("\\trash", FolderUse::Trash),
        ("\\archive", FolderUse::Archive),
        ("\\junk", FolderUse::Junk),
        ("\\all", FolderUse::All),
        ("\\flagged", FolderUse::Flagged),
        ("\\snoozed", FolderUse::Snoozed),
    ]
    .into_iter()
    .find(|(a, _)| v.attr.contains(*a))
    .map(|x| x.1)
}
pub(super) fn by_name(v: &ListedFolder) -> Option<FolderUse> {
    use_of_name(short_name(v))
}
pub fn use_of_name(name: &str) -> Option<FolderUse> {
    Some(match name.to_lowercase().as_str() {
        "sent" | "sent items" | "sent mail" | "sent messages" | "inviati" | "inviata" | "posta inviata"
        | "gesendet" | "gesendete objekte" | "gesendete elemente" | "envoyés" => FolderUse::Sent,
        "draft" | "drafts" | "bozze" | "entwürfe" | "brouillons" => FolderUse::Drafts,
        "trash"
        | "deleted"
        | "deleted items"
        | "deleted messages"
        | "bin"
        | "cestino"
        | "posta eliminata"
        | "papierkorb"
        | "gelöschte objekte"
        | "gelöschte elemente"
        | "corbeille" => FolderUse::Trash,
        "archive" | "archives" | "archivio" | "archiv" => FolderUse::Archive,
        "junk" | "spam" | "junk e-mail" | "junk email" | "bulk mail" | "posta indesiderata" | "indesiderata" => {
            FolderUse::Junk
        }
        "snoozed" | "posticipati" | "zurückgestellt" => FolderUse::Snoozed,
        _ => return None,
    })
}
/// One use, one folder: the name counts only if the server doesn't already declare another (Archive and Archivio together).
pub fn use_of(l: &[ListedFolder], v: &ListedFolder) -> Option<FolderUse> {
    declared_use(v).or_else(|| by_name(v).filter(|u| folder_for(l, *u).is_some_and(|x| x.path == v.path)))
}
pub fn folder_for(l: &[ListedFolder], usage: FolderUse) -> Option<&ListedFolder> {
    l.iter()
        .find(|v| declared_use(v) == Some(usage))
        .or_else(|| l.iter().find(|v| can_open(v) && declared_use(v).is_none() && by_name(v) == Some(usage)))
}
/// Spam and trash, including their subfolders and duplicates recognised only by name. `None`: unknown folder.
pub(super) fn suspicious(l: &[ListedFolder], folder: &str) -> Option<bool> {
    l.iter().any(|v| v.path == folder).then(|| {
        l.iter().any(|v| {
            matches!(declared_use(v).or_else(|| by_name(v)), Some(FolderUse::Junk | FolderUse::Trash))
                && folder
                    .strip_prefix(v.path.as_str())
                    .is_some_and(|r| r.is_empty() || !v.delim.is_empty() && r.starts_with(v.delim.as_str()))
        })
    })
}
pub fn can_open(v: &ListedFolder) -> bool {
    !v.attr.contains("\\noselect") && !v.attr.contains("\\nonexistent")
}
/// Some servers refuse complicated searches: try simpler and simpler ones.
/// The folders searched for starred messages. Gmail's "All mail" has everything the labels have.
pub(super) fn with_stars(l: &[ListedFolder]) -> Vec<String> {
    if let Some(t) = l.iter().find(|x| can_open(x) && use_of(l, x) == Some(FolderUse::All) && gmail_all(&x.path)) {
        return vec!["INBOX".into(), t.path.clone()];
    }
    let mut v: Vec<(bool, &str)> = l
        .iter()
        .filter(|x| can_open(x) && x.path != "INBOX" && suspicious(l, &x.path) != Some(true))
        .filter_map(|x| {
            let u = use_of(l, x);
            (!matches!(u, Some(FolderUse::All | FolderUse::Flagged | FolderUse::Drafts)))
                .then_some((u.is_none(), x.path.as_str()))
        })
        .collect();
    v.sort_unstable();
    std::iter::once("INBOX".to_string()).chain(v.into_iter().take(MAX_WARMED).map(|x| x.1.to_string())).collect()
}

impl Mail {
    /// The folders of a mailbox. `fresh`: asked to the server now; otherwise those of the last ten minutes will do.
    pub(super) async fn items(&self, user: &str, mailbox: &str, fresh: bool) -> Outcome<Arc<Vec<ListedFolder>>> {
        let oldest = Instant::now().checked_sub(if fresh { Duration::ZERO } else { FOLDERS_GOOD });
        self.folders_since(user, mailbox, |asked, _| oldest.is_none_or(|o| asked >= o)).await
    }
    /// The folders with counts that take into account everything that is known to have happened.
    pub(super) async fn counted_folders(&self, user: &str, mailbox: &str) -> Outcome<Arc<Vec<ListedFolder>>> {
        let oldest = Instant::now().checked_sub(COUNTS_GOOD);
        self.folders_since(user, mailbox, |asked, changed| {
            oldest.is_none_or(|o| asked >= o) && changed.is_none_or(|c| asked > c)
        })
        .await
    }
    /// `good`: whether folders asked for at that moment will do, given the last known change.
    async fn folders_since(
        &self,
        user: &str,
        mailbox: &str,
        good: impl Fn(Instant, Option<Instant>) -> bool,
    ) -> Outcome<Arc<Vec<ListedFolder>>> {
        self.db.must_own(user, mailbox)?;
        let l = self.line(mailbox);
        let known = || {
            let changed = *lock(&l.changed);
            lock(&l.folders).as_ref().filter(|(asked, _)| good(*asked, changed)).map(|(_, v)| v.clone())
        };
        if let Some(v) = known() {
            return Ok(v);
        }
        let mut i = self.lease_on(user, mailbox, &list_line(mailbox)).await?;
        // While waiting for the connection someone else may have asked the same thing.
        if let Some(v) = known() {
            return Ok(v);
        }
        let asked = Instant::now();
        let v = Arc::new(i.listing().await?);
        *lock(&l.folders) = Some((asked, v.clone()));
        Ok(v)
    }
    /// Something changed in this mailbox: the counts from before no longer hold.
    pub fn folders_changed(&self, mailbox: &str) {
        *lock(&self.line(mailbox).changed) = Some(Instant::now())
    }
    pub async fn folders(&self, user: &str, mailbox: &str) -> Value {
        match self.items(user, mailbox, true).await {
            Err(e) => json!({"accountId": mailbox, "folders": [], "error": e.to_string()}),
            Ok(l) => {
                let f: Vec<Folder> = l
                    .iter()
                    .map(|v| {
                        let n = short_name(v);
                        let parent =
                            v.path.strip_suffix(n).and_then(|p| p.strip_suffix(v.delim.as_str())).unwrap_or("");
                        Folder {
                            path: v.path.clone(),
                            name: n.into(),
                            delimiter: v.delim.clone(),
                            parent_path: parent.into(),
                            special_use: use_of(&l, v),
                            selectable: can_open(v),
                            unread: v.unread_count,
                            total: v.total,
                        }
                    })
                    .collect();
                json!({"accountId": mailbox, "folders": f})
            }
        }
    }
    /// A special folder: first the one declared by the server, then the one with the right name.
    pub async fn special(&self, user: &str, mailbox: &str, usage: FolderUse) -> Outcome<Option<String>> {
        let l = self.items(user, mailbox, false).await?;
        Ok(folder_for(&l, usage).map(|v| v.path.clone()))
    }
    /// As above, but creates it if missing. True if it's new.
    pub async fn ensure(&self, user: &str, mailbox: &str, usage: FolderUse) -> Outcome<(String, bool)> {
        if let Some(p) = self.special(user, mailbox, usage).await? {
            return Ok((p, false));
        }
        // Gmail has no archive: archiving means leaving the message in "All mail".
        if usage == FolderUse::Archive
            && let Some(p) = self.special(user, mailbox, FolderUse::All).await?
        {
            return Ok((p, false));
        }
        let name = if usage == FolderUse::Archive { "Archive" } else { "Snoozed" };
        let p = self.lease(user, mailbox).await?.create(name).await.map_err(|e| {
            AppError::Server(tr!("In questa casella manca la cartella {0} e non si è potuta creare: {1}", name, e))
        })?;
        let _ = self.items(user, mailbox, true).await;
        Ok((p, true))
    }
    pub async fn usage(&self, user: &str, mailbox: &str, folder: &str) -> Option<FolderUse> {
        let l = self.items(user, mailbox, false).await.ok()?;
        l.iter().find(|v| v.path == folder).and_then(|v| use_of(&l, v))
    }
    /// The sent folder of each mailbox. A mailbox that doesn't answer stays in the list, so the error is visible.
    pub async fn sent(&self, user: &str, mailboxes: &[String]) -> Vec<ListSource> {
        self.of_all(user, mailboxes, FolderUse::Sent, "Sent").await
    }
    /// As above, for spam.
    pub async fn spam(&self, user: &str, mailboxes: &[String]) -> Vec<ListSource> {
        self.of_all(user, mailboxes, FolderUse::Junk, "Junk").await
    }
    pub async fn trash(&self, user: &str, mailboxes: &[String]) -> Vec<ListSource> {
        self.of_all(user, mailboxes, FolderUse::Trash, "Trash").await
    }
    pub async fn drafts(&self, user: &str, mailboxes: &[String]) -> Vec<ListSource> {
        self.of_all(user, mailboxes, FolderUse::Drafts, "Drafts").await
    }
    /// Every folder where a starred message may be, except spam, trash and drafts.
    pub async fn starred_folders(&self, user: &str, mailboxes: &[String]) -> Vec<ListSource> {
        futures::future::join_all(mailboxes.iter().map(|c| async move {
            let l = self.known(user, c).await;
            // A mailbox that doesn't answer stays in the list, so the error is visible.
            let folders = l.map_or_else(|_| vec!["INBOX".into()], |l| with_stars(&l));
            folders.into_iter().map(|p| ListSource { mailbox: c.clone(), folder: p, star: true }).collect::<Vec<_>>()
        }))
        .await
        .into_iter()
        .flatten()
        .collect()
    }
    /// How many starred messages are still unread. A mailbox that doesn't answer isn't counted.
    pub async fn unread_stars(&self, user: &str, mailboxes: &[String]) -> usize {
        futures::future::join_all(mailboxes.iter().map(|c| async move {
            timeout(Duration::from_secs(30), self.count_starred(user, c)).await.ok().and_then(Result::ok).unwrap_or(0)
        }))
        .await
        .into_iter()
        .sum()
    }
    /// Only the folders that changed since the last count are searched again.
    async fn count_starred(&self, user: &str, mailbox: &str) -> Outcome<usize> {
        let folders = self.counted_folders(user, mailbox).await?;
        let (mut count, mut to_search) = (0, vec![]);
        for path in with_stars(&folders) {
            let folder = folders.iter().find(|f| f.path == path);
            // Where nothing is unread there's nothing to look for.
            if folder.is_none_or(|f| f.unread_count == Some(0)) && path != "INBOX" {
                continue;
            }
            let mark = folder.and_then(|f| f.mark);
            let known = mark.and_then(|m| {
                lock(&self.starred)
                    .get(&(mailbox.to_string(), path.clone()))
                    .filter(|(when, then, _)| *then == m && when.elapsed() < STARRED_GOOD)
                    .map(|x| x.2)
            });
            match known {
                Some(n) => count += n,
                None => to_search.push((path, mark)),
            }
        }
        if to_search.is_empty() {
            return Ok(count);
        }
        let mut i = self.lease_on(user, mailbox, &threads_line(mailbox)).await?;
        for (path, mark) in to_search {
            let found = if i.reopen(&path).await?.exist == 0 {
                0
            } else {
                let star = star_criterion(&i, &path);
                search_with_fallbacks(&mut i, &Filter { unread_count: true, ..Default::default() }, star, None)
                    .await?
                    .len()
            };
            count += found;
            if let Some(m) = mark {
                lock(&self.starred).insert((mailbox.to_string(), path), (Instant::now(), m, found));
            }
        }
        Ok(count)
    }
    /// The marks of all the folders a list comes from. `None` if even one can't be told.
    pub(super) async fn marks_of(&self, user: &str, sources: &[ListSource]) -> Option<Vec<FolderMark>> {
        let mut marks = Vec::with_capacity(sources.len());
        for s in sources {
            let folders = self.counted_folders(user, &s.mailbox).await.ok()?;
            marks.push(folders.iter().find(|f| f.path == s.folder)?.mark?);
        }
        Some(marks)
    }
    /// Folder names, even if not so recent: a click must not wait for the mail server to list them again.
    pub(super) async fn known(&self, user: &str, mailbox: &str) -> Outcome<Arc<Vec<ListedFolder>>> {
        self.db.must_own(user, mailbox)?;
        let known_names = lock(&self.line(mailbox).folders).as_ref().map(|(_, v)| v.clone());
        match known_names {
            Some(v) => Ok(v),
            None => self.items(user, mailbox, false).await,
        }
    }
    pub(super) async fn of_all(
        &self,
        user: &str,
        mailboxes: &[String],
        usage: FolderUse,
        usually: &str,
    ) -> Vec<ListSource> {
        futures::future::join_all(mailboxes.iter().map(|c| async move {
            let folder = match self.known(user, c).await {
                Ok(l) => folder_for(&l, usage)?.path.clone(),
                Err(_) => usually.into(),
            };
            Some(ListSource::new(c, folder))
        }))
        .await
        .into_iter()
        .flatten()
        .collect()
    }
}
