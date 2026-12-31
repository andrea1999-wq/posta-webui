//! Connections to the mail servers, kept open and lent out.
use super::*;

pub(super) struct Marking<'a>(&'a Mutex<HashMap<String, usize>>, String);
impl Drop for Marking<'_> {
    fn drop(&mut self) {
        let mut m = lock(self.0);
        if let Some(n) = m.get_mut(&self.1) {
            *n -= 1;
            if *n == 0 {
                m.remove(&self.1);
            }
        }
    }
}
pub(super) fn list_line(mailbox: &str) -> String {
    format!("{mailbox}\0elenco")
}
pub(super) fn star_criterion(i: &Imap, folder: &str) -> &'static str {
    if folder != "INBOX" && gmail_all(folder) && i.supports("X-GM-EXT-1") {
        "FLAGGED X-GM-RAW \"-in:inbox -in:drafts\" "
    } else {
        "FLAGGED "
    }
}
pub(super) fn gmail_all(folder: &str) -> bool {
    folder.starts_with("[Gmail]/") || folder.starts_with("[Google Mail]/")
}
/// Lists and messages prepared ahead, and marking everything as read: long jobs nobody must queue behind.
pub(super) fn background_line(mailbox: &str) -> String {
    format!("{mailbox}\0fondo")
}
/// Marking everything as read.
pub(super) fn seen_line(mailbox: &str) -> String {
    format!("{mailbox}\0letti")
}
/// "mailbox.rs:123", for the log.
pub(super) fn target(l: &Location<'_>) -> String {
    format!("{}:{}", l.file().rsplit('/').next().unwrap_or(""), l.line())
}
pub(super) fn line_for(mailbox: &str, background: bool) -> String {
    if background { background_line(mailbox) } else { list_line(mailbox) }
}
/// Jobs that can wait: rest of the conversations and folder counts.
pub(super) fn threads_line(mailbox: &str) -> String {
    format!("{mailbox}\0fili")
}

impl<'a> Marking<'a> {
    pub(super) fn new(m: &'a Mutex<HashMap<String, usize>>, mailbox: &str) -> Self {
        *lock(m).entry(mailbox.into()).or_default() += 1;
        Marking(m, mailbox.into())
    }
}

impl Mail {
    pub(super) fn line(&self, mailbox: &str) -> Arc<Line> {
        lock(&self.lines).entry(mailbox.into()).or_default().clone()
    }

    /// The mailbox connection, after verifying it belongs to the user.
    #[track_caller]
    pub fn lease<'a>(&'a self, user: &'a str, mailbox: &'a str) -> impl Future<Output = Outcome<Lease>> + Send + 'a {
        self.lease_on(user, mailbox, mailbox)
    }
    /// `line` tells apart connections of the same mailbox: the reader's and the conversations'.
    #[track_caller]
    pub fn lease_on<'a>(
        &'a self,
        user: &'a str,
        mailbox: &'a str,
        line: &'a str,
    ) -> impl Future<Output = Outcome<Lease>> + Send + 'a {
        self.lease_for(user, mailbox, line, Location::caller())
    }
    pub(super) async fn lease_for(
        &self,
        user: &str,
        mailbox: &str,
        line: &str,
        who: &'static Location<'static>,
    ) -> Outcome<Lease> {
        self.db.must_own(user, mailbox)?;
        let (l, now) = (self.line(line), Instant::now());
        let ahead = lock(&l.keeps).map(|x| target(x.0)).unwrap_or_default();
        let mut g = timeout(Duration::from_secs(60), l.imap.clone().lock_owned()).await.map_err(|_| {
            tracing::warn!(mailbox, who = %target(who), ahead, right_now = lock(&l.keeps).map(|x| target(x.0)).unwrap_or_default(), "casella occupata: rinuncio dopo 60 secondi");
            AppError::Time(tr!("La casella è occupata, riprova tra poco."))
        })?;
        let tail = now.elapsed();
        // Idle for a while: it may have dropped silently.
        if let Some((i, t)) = g.as_mut()
            && t.elapsed() > Duration::from_secs(20)
            && !matches!(timeout(Duration::from_secs(4), i.noop()).await, Ok(Ok(())))
        {
            *g = None
        }
        if g.is_none() {
            let a = self.db.mailbox(user, mailbox)?;
            *g = Some((Imap::connect(&a.imap, self.internal).await?, Instant::now()));
        }
        if now.elapsed() > SLOW {
            tracing::info!(mailbox, who = %target(who), ahead, ms_queue = tail.as_millis() as u64, ms_link = (now.elapsed() - tail).as_millis() as u64, "collegamento lento")
        }
        *lock(&l.keeps) = Some((who, Instant::now()));
        Ok(Lease { g, line: l, mailbox: mailbox.into() })
    }
    /// Mailbox changed or deleted: away with the connection and everything remembered about it.
    pub fn forget(&self, mailbox: &str) {
        {
            let mut l = lock(&self.lines);
            l.remove(mailbox);
            l.remove(&threads_line(mailbox));
            l.remove(&list_line(mailbox));
            l.remove(&background_line(mailbox));
            l.remove(&seen_line(mailbox));
            l.remove(&crate::subscriptions::line(mailbox));
        }
        self.subscriptions.forget(mailbox);
        self.forget_saved(mailbox);
        lock(&self.known).retain(|k, _| k.0 != mailbox);
        lock(&self.dates).retain(|k, _| k.0 != mailbox);
        lock(&self.resting).remove(mailbox);
        lock(&self.starred).retain(|k, _| k.0 != mailbox);
        self.forget_ready(mailbox);
        lock(&self.stock).remove(|k| k.0 == mailbox);
        lock(&self.memories).forget_mailbox(mailbox);
        lock(&self.views).retain(|k, _| k.0 != mailbox);
        lock(&self.index).retain(|k, _| k.0 != mailbox);
    }
    /// The inbox, open on the connection of jobs that can wait.
    pub async fn calm_arrival(&self, user: &str, mailbox: &str) -> Outcome<Lease> {
        let mut i = self.lease_on(user, mailbox, &threads_line(mailbox)).await?;
        i.reopen("INBOX").await?;
        Ok(i)
    }
    /// For the log: connections open and in use.
    pub fn hyperlinks(&self) -> (usize, usize) {
        let l = lock(&self.lines);
        l.values().fold((0, 0), |(a, u), l| match l.imap.try_lock() {
            Ok(g) => (a + g.is_some() as usize, u),
            Err(_) => (a + 1, u + 1),
        })
    }
    /// Who wrote what is on the lists kept ready, newest list first: their pictures are looked up before anyone sees them.
    pub fn senders(&self, user: &str) -> Vec<String> {
        let mut seen = HashSet::new();
        self.incoming(user)
            .iter()
            .filter_map(|m| m.from.first())
            .map(|a| a.address.trim().to_lowercase())
            .filter(|a| seen.insert(a.clone()))
            .collect()
    }
    pub async fn close_idle(&self, stop: Duration) {
        let l: Vec<_> = lock(&self.lines).values().cloned().collect();
        for l in l {
            if let Ok(mut g) = l.imap.try_lock()
                && g.as_ref().is_some_and(|x| x.1.elapsed() >= stop)
                && let Some((i, _)) = g.take()
            {
                i.sign_out().await
            }
        }
    }
}
