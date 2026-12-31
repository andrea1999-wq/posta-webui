//! What is asked of the server: folders, messages, flags, waiting for news.
use super::*;
use std::collections::HashMap;

/// Without a single command for all of them, only this many folders get their counts.
const MAX_COUNTED: usize = 200;

/// The inbox is written the same way everywhere, whatever the server's capitals.
fn folder_name(raw: &[u8]) -> String {
    let path = from_utf7(raw);
    if path.eq_ignore_ascii_case("INBOX") { "INBOX".into() } else { path }
}
fn listed_folder(r: &ApiResult) -> Option<ListedFolder> {
    let [kind, attributes, delimiter, name, ..] = &r.values[..] else { return None };
    if !kind.is("LIST") {
        return None;
    }
    Some(ListedFolder {
        path: folder_name(name.bytes().unwrap_or(b"NIL")),
        delim: delimiter.text().unwrap_or_default(),
        attr: attributes.list()?.iter().filter_map(V::text).map(|s| s.to_lowercase()).collect(),
        unread_count: None,
        total: None,
        mark: None,
    })
}
fn status_command(path: &str, wanted: &str) -> Vec<u8> {
    let mut command = b"STATUS ".to_vec();
    quote(&mut command, &to_utf7(path));
    command.push(b' ');
    command.extend_from_slice(wanted.as_bytes());
    command
}

#[derive(Default)]
struct Counts {
    total: Option<u32>,
    unread: Option<u32>,
    validity: Option<u64>,
    changes: Option<u64>,
}
impl Counts {
    /// 0 and 1 are what servers say when they don't really keep count.
    fn mark(&self) -> Option<FolderMark> {
        Some(FolderMark {
            validity: self.validity?,
            changes: self.changes.filter(|n| *n > 1)?,
            total: self.total?,
            unread: self.unread?,
        })
    }
}
fn folder_counts(r: &ApiResult) -> Option<(String, Counts)> {
    let [kind, name, values, ..] = &r.values[..] else { return None };
    if !kind.is("STATUS") {
        return None;
    }
    let mut counts = Counts::default();
    for pair in values.list()?.chunks_exact(2) {
        let n = pair[1].number();
        if pair[0].is("MESSAGES") {
            counts.total = n.map(|n| n as u32)
        }
        if pair[0].is("UNSEEN") {
            counts.unread = n.map(|n| n as u32)
        }
        if pair[0].is("UIDVALIDITY") {
            counts.validity = n
        }
        if pair[0].is("HIGHESTMODSEQ") {
            counts.changes = n
        }
    }
    Some((folder_name(name.bytes().unwrap_or_default()), counts))
}

impl Imap {
    pub fn is_usable(&self) -> bool {
        !self.half_done
    }

    pub async fn noop(&mut self) -> Outcome<()> {
        self.command(&[P::C("NOOP")]).await.map(drop)
    }
    pub async fn sign_out(mut self) {
        let _ = timeout(Duration::from_secs(3), self.command(&[P::C("LOGOUT")])).await;
    }

    /// Opens a folder; if already open it only asks for news.
    pub async fn open(&mut self, folder: &str) -> Outcome<Open> {
        if self.opened.as_ref().is_some_and(|a| a.name == folder) {
            self.noop().await?;
            return Ok(self.opened.clone().expect("appena controllata"));
        }
        self.reopen(folder).await
    }
    pub async fn reopen(&mut self, folder: &str) -> Outcome<Open> {
        self.opened = None;
        let (r, _) = self.command(&[P::C("SELECT "), P::S(&to_utf7(folder))]).await.map_err(|e| match e {
            AppError::Server(m) => AppError::Server(tr!("Impossibile aprire la cartella \"{0}\": {1}", folder, m)),
            e => e,
        })?;
        let mut a = Open { name: folder.into(), validity: String::new(), exist: 0, next: 0 };
        for x in &r {
            if let [n, t, ..] = &x.values[..]
                && t.is("EXISTS")
            {
                a.exist = n.number().unwrap_or(0) as u32
            }
            if let Some(s) = &x.state
                && let [k, v, ..] = &s.code[..]
            {
                if k.is("UIDVALIDITY") {
                    a.validity = v.text().unwrap_or_default()
                }
                if k.is("UIDNEXT") {
                    a.next = v.number().unwrap_or(0) as u32
                }
            }
        }
        if a.validity.is_empty() {
            a.validity = "0".into()
        }
        self.opened = Some(a.clone());
        Ok(a)
    }

    /// The folders with their counts and, where the server can tell, the mark of their last change.
    pub async fn listing(&mut self) -> Outcome<Vec<ListedFolder>> {
        match self.list_folders().await {
            // It said it numbers the changes, but doesn't want to be asked: without them, from now on.
            Err(AppError::Server(_)) if self.capabilities.remove("CONDSTORE") => self.list_folders().await,
            r => r,
        }
    }
    async fn list_folders(&mut self) -> Outcome<Vec<ListedFolder>> {
        let wanted = if self.supports("CONDSTORE") {
            "(MESSAGES UNSEEN UIDVALIDITY HIGHESTMODSEQ)"
        } else {
            "(MESSAGES UNSEEN)"
        };
        let together = self.supports("LIST-STATUS");
        let command = match (together, self.supports("SPECIAL-USE")) {
            (true, true) => format!("LIST \"\" \"*\" RETURN (SPECIAL-USE STATUS {wanted})"),
            (true, false) => format!("LIST \"\" \"*\" RETURN (STATUS {wanted})"),
            (false, _) => "LIST \"\" \"*\"".to_string(),
        };
        let (mut answers, _) = self.command(&[P::C(&command)]).await?;
        let mut folders: Vec<ListedFolder> = answers.iter().filter_map(listed_folder).collect();
        folders.dedup_by(|a, b| a.path == b.path);
        if !together {
            let openable =
                folders.iter().filter(|f| !f.attr.contains("\\noselect") && !f.attr.contains("\\nonexistent"));
            let questions: Vec<Vec<u8>> = openable.take(MAX_COUNTED).map(|f| status_command(&f.path, wanted)).collect();
            answers = self.pipeline(&questions).await?;
        }
        let mut by_path: HashMap<String, usize> = HashMap::new();
        for (n, f) in folders.iter().enumerate() {
            by_path.entry(f.path.clone()).or_insert(n);
        }
        for (path, counts) in answers.iter().filter_map(folder_counts) {
            let Some(f) = by_path.get(&path).map(|n| &mut folders[*n]) else { continue };
            (f.unread_count, f.total, f.mark) = (counts.unread, counts.total, counts.mark());
        }
        Ok(folders)
    }
    /// Prefix of personal folders (some servers want everything under "INBOX.").
    pub async fn prefix(&mut self) -> String {
        if !self.supports("NAMESPACE") {
            return String::new();
        }
        let Ok((r, _)) = self.command(&[P::C("NAMESPACE")]).await else { return String::new() };
        r.iter()
            .find(|x| x.values.first().is_some_and(|v| v.is("NAMESPACE")))
            .and_then(|x| x.values.get(1)?.list()?.first()?.list()?.first()?.bytes().map(from_utf7))
            .unwrap_or_default()
    }
    pub async fn create(&mut self, name: &str) -> Outcome<String> {
        let path = format!("{}{name}", self.prefix().await);
        self.command(&[P::C("CREATE "), P::S(&to_utf7(&path))]).await?;
        let _ = self.command(&[P::C("SUBSCRIBE "), P::S(&to_utf7(&path))]).await;
        Ok(path)
    }

    /// UID of the newest message in the open folder, 0 if it's empty. By number and not with `*`: Outlook refuses `FETCH *`.
    pub async fn last_uid(&mut self) -> Outcome<u32> {
        let n = self.opened.as_ref().map_or(0, |a| a.exist);
        if n == 0 {
            return Ok(0);
        }
        Ok(self.fetch(&n.to_string(), "UID", false).await?.iter().map(|m| m.uid).max().unwrap_or(0))
    }
    /// `by_uid` chooses whether `set` are UIDs or sequence numbers.
    pub async fn fetch(&mut self, set: &str, what: &str, by_uid: bool) -> Outcome<Vec<Taken>> {
        let (r, _) = self
            .command(&[
                P::C(if by_uid { "UID FETCH " } else { "FETCH " }),
                P::C(set),
                P::C(" ("),
                P::C(what),
                P::C(")"),
            ])
            .await?;
        Ok(r.into_iter()
            .filter_map(|x| {
                let mut v = x.values.into_iter();
                let (_n, t, l) = (v.next()?, v.next()?, v.next()?);
                if !t.is("FETCH") {
                    return None;
                }
                let V::List(l) = l else { return None };
                let mut p = Taken::default();
                let mut l = l.into_iter();
                while let (Some(k), Some(v)) = (l.next(), l.next()) {
                    let k = k.text()?.to_uppercase();
                    match k.as_str() {
                        "UID" => p.uid = v.number()? as u32,
                        "FLAGS" => p.flag = v.list()?.iter().filter_map(V::text).map(|s| s.to_lowercase()).collect(),
                        "X-GM-THRID" => p.gm_thread = v.number().unwrap_or(0),
                        "RFC822.SIZE" => p.size = v.number().unwrap_or(0),
                        "INTERNALDATE" => p.arrival = v.text().and_then(|s| internal_date(&s)),
                        "BODYSTRUCTURE" => p.structure = Some(v),
                        _ if k.starts_with("BODY[") => {
                            if let V::Text(b) | V::Atom(b) = v {
                                p.sections.push(b)
                            }
                        }
                        _ => {}
                    }
                }
                (p.uid > 0).then_some(p)
            })
            .collect())
    }
    pub async fn search(&mut self, criteria: &[P<'_>], by_uid: bool) -> Outcome<Vec<u32>> {
        let utf8 = criteria.iter().any(|p| matches!(p, P::S(s) if !s.is_ascii()));
        let mut c = vec![P::C(if by_uid { "UID SEARCH " } else { "SEARCH " })];
        if utf8 {
            c.push(P::C("CHARSET UTF-8 "))
        }
        c.extend(criteria.iter().map(|p| match p {
            P::C(s) => P::C(s),
            P::S(s) => P::S(s),
            P::B(b) => P::B(b),
        }));
        let (r, _) = self.command(&c).await?;
        Ok(r.iter()
            .filter(|x| x.values.first().is_some_and(|v| v.is("SEARCH")))
            .flat_map(|x| x.values[1..].iter().filter_map(V::number))
            .map(|n| n as u32)
            .collect())
    }
    pub async fn mark(&mut self, uids: &[u32], add: bool, flag: &str) -> Outcome<()> {
        self.command(&[
            P::C("UID STORE "),
            P::C(&compact_set(uids)),
            P::C(if add { " +FLAGS.SILENT (" } else { " -FLAGS.SILENT (" }),
            P::C(flag),
            P::C(")"),
        ])
        .await
        .map(drop)
    }
    /// Really deletes these messages, and only these.
    pub async fn delete(&mut self, uids: &[u32]) -> Outcome<()> {
        self.mark(uids, true, "\\Deleted").await?;
        if self.supports("UIDPLUS") {
            return self.command(&[P::C("UID EXPUNGE "), P::C(&compact_set(uids))]).await.map(drop);
        }
        // A plain EXPUNGE would also remove what another program only marked: protect it.
        let others: Vec<u32> =
            self.search(&[P::C("DELETED")], true).await?.into_iter().filter(|u| !uids.contains(u)).collect();
        if !others.is_empty() {
            self.mark(&others, false, "\\Deleted").await?
        }
        let r = self.command(&[P::C("EXPUNGE")]).await.map(drop);
        if !others.is_empty() {
            self.mark(&others, true, "\\Deleted").await?
        }
        r
    }
    /// Moves and, if the server tells, returns UIDVALIDITY and the new UIDs in the destination.
    pub async fn move_to(&mut self, uids: &[u32], target: &str) -> Outcome<Option<(String, Vec<u32>)>> {
        let (q, d) = (compact_set(uids), to_utf7(target));
        let moves = self.supports("MOVE");
        let (r, s) =
            self.command(&[P::C(if moves { "UID MOVE " } else { "UID COPY " }), P::C(&q), P::C(" "), P::S(&d)]).await?;
        let fresh = r.iter().filter_map(|x| x.state.as_ref()).chain([&s]).find_map(|s| match &s.code[..] {
            [k, v, _, n, ..] if k.is("COPYUID") => Some((v.text()?, expand_set(&n.text()?, 100_000))),
            _ => None,
        });
        if !moves {
            self.delete(uids).await?
        }
        Ok(fresh.filter(|n| !n.1.is_empty()))
    }
    pub async fn add(
        &mut self,
        folder: &str,
        flag: &str,
        when: Option<i64>,
        raw: &[u8],
    ) -> Outcome<Option<(String, u32)>> {
        let date = when.map(|t| format!("\"{}\" ", write_date(t))).unwrap_or_default();
        let (_, s) = self
            .command(&[P::C("APPEND "), P::S(&to_utf7(folder)), P::C(&format!(" ({flag}) {date}")), P::B(raw)])
            .await?;
        Ok(match &s.code[..] {
            [k, v, u, ..] if k.is("APPENDUID") => v.text().zip(u.number().map(|n| n as u32)),
            _ => None,
        })
    }
    /// Waits for news in the open folder. True if something other than new arrivals changed (read, removed).
    pub async fn await_turn(&mut self, maximum: Duration) -> Outcome<Option<News>> {
        if !self.supports("IDLE") {
            tokio::time::sleep(maximum.min(Duration::from_secs(30))).await;
            let before = self.opened.as_ref().map(|a| a.exist);
            self.noop().await?;
            let after = self.opened.as_ref().map(|a| a.exist);
            return Ok((before != after).then_some(News { arrivals: after > before, changes: after < before }));
        }
        self.half_done = true;
        let tag = self.label();
        self.write(format!("{tag} IDLE\r\n").as_bytes()).await?;
        let mut n = News::default();
        let notice = |n: &mut News, r: &ApiResult| {
            if let [_, t, ..] = &r.values[..] {
                n.arrivals |= t.is("EXISTS");
                n.changes |= t.is("EXPUNGE") || t.is("FETCH") || t.is("VANISHED");
            }
        };
        loop {
            let (e, r) = self.read(WAIT).await?;
            if e == b"+" {
                break;
            }
            if e == tag.as_bytes() {
                return Err(AppError::Network(tr!("IDLE rifiutato")));
            }
            notice(&mut n, &r);
        }
        let expires = tokio::time::Instant::now() + maximum;
        while !n.arrivals && !n.changes {
            // Waits for something to arrive without consuming it, so the wait can be interrupted.
            match tokio::time::timeout_at(expires, self.me.fill_buf()).await {
                Err(_) => break,
                Ok(b) => {
                    if b.map_err(of_network)?.is_empty() {
                        return Err(AppError::Network(tr!("collegamento chiuso")));
                    }
                }
            }
            let (_, r) = self.read(WAIT).await?;
            if r.state.as_ref().is_some_and(|s| s.kind == "BYE") {
                return Err(AppError::Network(tr!("collegamento chiuso")));
            }
            notice(&mut n, &r);
        }
        self.write(b"DONE\r\n").await?;
        for r in self.up_to(&tag, vec![]).await?.0 {
            notice(&mut n, &r)
        }
        self.half_done = false;
        Ok((n.arrivals || n.changes).then_some(n))
    }
}
