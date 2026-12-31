//! Who sends newsletters and lists, mailbox by mailbox. Taken from the headers of inbox mail, a chunk at
//! a time from the newest and on a separate connection, so the reader doesn't wait. It's done in the background, every
//! so often, not when the page opens. Stays only in memory: after a restart it's read again, then only what changed is looked at.
use crate::{
    corrections::{self, Clues, Corrected},
    error::{AppError, Outcome},
    imap::{P, values::compact_set},
    language,
    mailbox::Mail,
    message::{self as msg, Unsubscribe},
    types::*,
};
use futures::future::join_all;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use tokio::{task::JoinHandle, time::timeout};

/// Past this many messages per mailbox the oldest aren't looked at, and we say so.
const MAX_SEEN: usize = 50_000;
const BY_PIECES: usize = 300;
/// How long to wait for the reading before answering with what is already known.
const WAIT: Duration = Duration::from_millis(1500);
const TIME_LIMIT: Duration = Duration::from_secs(15 * 60);
/// How long a failed or partial reading holds before whoever opens the page has it tried again.
const FRESH: Duration = Duration::from_secs(20);
/// How often each mailbox is read again in the background. Longer than idle connections last, so none stays open just for this.
const PERIOD: Duration = Duration::from_secs(30 * 60);
/// After a start the mailboxes on screen come first.
const BEFORE: Duration = Duration::from_secs(15);
const ROUND: Duration = Duration::from_secs(60);
/// Only the mail of the last three months (in ms) is looked at: whoever hasn't written since has already stopped.
const STALE_AFTER: i64 = 92 * 24 * 3600 * 1000;

/// After the request what was already leaving may still arrive: the apps say "still writing" past the same days.
const PATIENCE: i64 = 3 * 24 * 3600 * 1000;

/// Asked to stop: out of the list, unless they still write days later.
pub fn has_stopped(asked: Option<i64>, latest: i64) -> bool {
    asked.is_some_and(|t| latest - t <= PATIENCE)
}
/// A message sent to these people with this subject is the one the list wants to stop writing (`mailto` of its headers).
fn asks(mailto: &str, a: &[MailAddress], subject: &str) -> bool {
    let Ok(u) = url::Url::parse(mailto) else { return false };
    let target = percent_encoding::percent_decode_str(u.path()).decode_utf8_lossy().to_lowercase();
    // A plus is a space for some programs and a plus for others.
    let plan = |s: &str| s.replace('+', " ").trim().to_lowercase();
    let wanted = u.query_pairs().find(|(k, _)| k.eq_ignore_ascii_case("subject")).map(|(_, v)| plan(&v));
    target.split(',').any(|d| a.iter().any(|x| x.address.to_lowercase() == d.trim()))
        && wanted.is_none_or(|v| v.is_empty() || v == plan(subject))
}

struct Entry {
    from: MailAddress,
    arrival: i64,
    unsubscription: Option<Unsubscribe>,
    category: Category,
    /** For the model that learns from the corrections. */
    clues: Clues,
}
impl Entry {
    /// Recent list mail. What the user said about the sender counts more than the headers.
    fn counts(&self, corrected: &Corrected) -> bool {
        self.arrival >= right_now() - STALE_AFTER
            && corrected.category(Some(&self.from), || self.clues.clone(), self.category) == Category::Newsletter
    }
}
/// A day as IMAP searches write it: "05-Mar-2026".
fn imap_day(ms: i64) -> String {
    let t = time::OffsetDateTime::from_unix_timestamp(ms / 1000).unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    format!("{:02}-{}-{}", t.day(), &t.month().to_string()[..3], t.year())
}
#[derive(Default)]
struct Collection {
    validity: String,
    seen: HashSet<u32>,
    items: HashMap<u32, Entry>,
    total: usize,
    cut: bool,
    in_progress: bool,
    finished: Option<Instant>,
    error: Option<String>,
    /// Read in full at least once: only then "all their mail" is really all of it.
    complete: bool,
    /// Mail arrived since the last reading: whoever opens the page has it read again. The background round doesn't hurry for it.
    arrivals: bool,
}
#[derive(Default)]
pub struct Subscriptions(Mutex<HashMap<String, Collection>>);
impl Subscriptions {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Collection>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn forget(&self, mailbox: &str) {
        self.lock().remove(mailbox);
    }
    /// Messages no longer in the inbox.
    pub fn remove(&self, mailbox: &str, uids: &[u32]) {
        if let Some(r) = self.lock().get_mut(mailbox) {
            for u in uids {
                r.items.remove(u);
                r.seen.remove(u);
            }
        }
    }
    pub fn arrived(&self, mailbox: &str) {
        if let Some(r) = self.lock().get_mut(mailbox) {
            r.arrivals = true
        }
    }
    /// Something came back to the inbox: read again right away next time.
    pub fn age_out(&self, mailbox: &str) {
        if let Some(r) = self.lock().get_mut(mailbox) {
            r.finished = None
        }
    }
}
pub fn line(mailbox: &str) -> String {
    format!("{mailbox}\0liste")
}

/// If it's list mail: who sends it and, if possible, how to stop receiving it.
fn item(headers: &[u8], arrival: Option<i64>) -> Option<Entry> {
    let r = msg::summary(headers, None, 0, None);
    // In a mailbox copied from another provider everything arrived on the day of the copy: the date written in the message counts.
    let arrival = match arrival {
        Some(a) if r.arrival > 0 => a.min(r.arrival),
        Some(a) => a,
        None => r.arrival,
    };
    let l = msg::read(headers);
    // With a forged sender, asking to leave only confirms the address is alive.
    let forged = msg::sender_domain(&l).is_some_and(|d| msg::dmarc_failed(&l, &d));
    let unsubscription = l.unsubscription.filter(|_| !forged);
    if unsubscription.is_none() && r.category != Category::Newsletter {
        return None;
    }
    Some(Entry {
        clues: corrections::clues(r.from.first(), &r.subject),
        from: r.from.into_iter().next().filter(|a| a.address.contains('@'))?,
        arrival,
        unsubscription,
        category: r.category,
    })
}

impl Mail {
    async fn read_lists(&self, user: &str, mailbox: &str) -> Outcome<()> {
        let mut i = self.lease_on(user, mailbox, &line(mailbox)).await?;
        let a = i.reopen("INBOX").await?;
        // A day more: servers count days in their own time zone.
        let since_when = format!("SINCE {}", imap_day(right_now() - STALE_AFTER - 24 * 3600 * 1000));
        let mut uids = if a.exist == 0 { vec![] } else { i.search(&[P::C(&since_when)], true).await? };
        uids.sort_unstable_by(|a, b| b.cmp(a));
        uids.dedup();
        let cut = uids.len() > MAX_SEEN;
        uids.truncate(MAX_SEEN);
        let are_missing: Vec<u32> = {
            let mut l = self.subscriptions.lock();
            let Some(r) = l.get_mut(mailbox) else { return Ok(()) };
            if r.validity != a.validity {
                (r.validity, r.complete) = (a.validity.clone(), false);
                r.seen.clear();
                r.items.clear();
            }
            let any_present: HashSet<u32> = uids.iter().copied().collect();
            r.seen.retain(|u| any_present.contains(u));
            r.items.retain(|u, _| any_present.contains(u));
            (r.total, r.cut) = (uids.len(), cut);
            uids.into_iter().filter(|u| !r.seen.contains(u)).collect()
        };
        for piece in are_missing.chunks(BY_PIECES) {
            let taken = i.fetch(&compact_set(piece), &format!("UID INTERNALDATE {}", msg::LIST_HEADERS), true).await?;
            let entries: Vec<(u32, Entry)> =
                taken.iter().filter_map(|p| Some((p.uid, item(p.sections.first()?, p.arrival)?))).collect();
            let mut l = self.subscriptions.lock();
            // Mailbox removed or changed meanwhile.
            let Some(r) = l.get_mut(mailbox).filter(|r| r.validity == a.validity) else { return Ok(()) };
            r.seen.extend(piece);
            r.items.extend(entries);
        }
        Ok(())
    }
    /// Keeps the lists of every mailbox ready, one mailbox at a time.
    pub async fn ready_lists(self: Arc<Self>) {
        tokio::time::sleep(BEFORE).await;
        loop {
            match self.db.all_mailboxes() {
                Ok(l) => {
                    for (user, mailbox) in l {
                        let r =
                            language::sync_scope(self.db.language(&user), || self.start_lists(&user, &mailbox, PERIOD));
                        if let Some(r) = r {
                            let _ = r.await;
                            // On the same connection, one job after the other.
                            self.update_address_book(&user, &mailbox).await;
                        }
                    }
                }
                Err(e) => tracing::warn!(error = %e, "iscrizioni non preparate"),
            }
            tokio::time::sleep(ROUND).await;
        }
    }
    /// Starts reading, unless it's already under way or was done less than `after` ago.
    fn start_lists(self: &Arc<Self>, user: &str, mailbox: &str, after: Duration) -> Option<JoinHandle<()>> {
        {
            let mut l = self.subscriptions.lock();
            let r = l.entry(mailbox.into()).or_default();
            if r.in_progress || !(r.arrivals && after == FRESH) && r.finished.is_some_and(|t| t.elapsed() < after) {
                return None;
            }
            (r.in_progress, r.arrivals) = (true, false);
        }
        let (me, user, mailbox) = (self.clone(), user.to_string(), mailbox.to_string());
        Some(language::spawn(async move {
            let now = Instant::now();
            let (io2, u, c) = (me.clone(), user, mailbox.clone());
            // In a task of its own: even if a message made it crash, we still get to the end here.
            let r = language::spawn(async move {
                timeout(TIME_LIMIT, io2.read_lists(&u, &c))
                    .await
                    .unwrap_or_else(|_| Err(AppError::Time(tr!("La casella è troppo lenta: riprova più tardi."))))
            })
            .await
            .unwrap_or_else(|e| Err(AppError::Internal(format!("iscrizioni: {e}"))));
            let ms = now.elapsed().as_millis() as u64;
            match &r {
                Err(e) => tracing::warn!(mailbox, ms, error = %e, "iscrizioni non lette"),
                Ok(()) if ms > 3000 => tracing::info!(mailbox, ms, "iscrizioni lette"),
                Ok(()) => {}
            }
            if let Some(x) = me.subscriptions.lock().get_mut(&mailbox) {
                (x.in_progress, x.finished) = (false, Some(Instant::now()));
                x.complete |= r.is_ok();
                x.error = r.err().map(|e| e.to_string());
            }
        }))
    }
    /// List senders of these mailboxes who wrote in the last year, with all their mail, older too. Usually it's all ready;
    /// if a mailbox still has to be read we answer with what is there, and the caller tries again.
    pub async fn list_senders(self: &Arc<Self>, user: &str, mailboxes: &[String]) -> Outcome<Value> {
        for c in mailboxes {
            self.db.must_own(user, c)?
        }
        let unread: Vec<&String> = {
            let l = self.subscriptions.lock();
            mailboxes
                .iter()
                .filter(|c| {
                    l.get(*c).is_none_or(|r| !r.complete || r.arrivals || r.error.is_some() || r.finished.is_none())
                })
                .collect()
        };
        let _ = timeout(WAIT, join_all(unread.into_iter().filter_map(|c| self.start_lists(user, c, FRESH)))).await;
        let (unsubscriptions, corrected) = (self.db.unsubscriptions(user)?, Corrected::of(&self.db, user)?);
        let l = self.subscriptions.lock();
        let (mut senders, mut state) = (vec![], vec![]);
        for c in mailboxes {
            let Some(r) = l.get(c) else { continue };
            state.push(json!({
                "accountId": c,
                "scanned": r.seen.len(),
                "total": r.total,
                "scanning": r.in_progress,
                "complete": r.complete,
                "limited": r.cut,
                "error": r.error,
            }));
            let mut by_sender: HashMap<String, Vec<(u32, &Entry)>> = HashMap::new();
            for (u, v) in r.items.iter().filter(|(_, v)| v.counts(&corrected)) {
                by_sender.entry(v.from.address.to_lowercase()).or_default().push((*u, v))
            }
            for (address, mut v) in by_sender {
                v.sort_unstable_by_key(|(u, x)| std::cmp::Reverse((x.arrival, *u)));
                let latest = v[0].1;
                let asked = unsubscriptions.get(&(c.clone(), address.clone())).copied();
                if has_stopped(asked, latest.arrival) {
                    continue;
                }
                // The newest message that tells how wins: its link is the most likely to still work.
                let how = v.iter().find_map(|(u, x)| Some((*u, x.unsubscription.as_ref()?)));
                senders.push((v.len(), latest.arrival, json!({
                    "accountId": c,
                    "address": address,
                    "name": v.iter().map(|x| x.1.from.name.as_str()).find(|n| !n.is_empty()).unwrap_or(""),
                    "count": v.len(),
                    "last": iso(latest.arrival),
                    "message": how.map(|(uid, _)| Ref { account_id: c.clone(), folder: "INBOX".into(), uid, uid_validity: r.validity.clone() }),
                    "unsubscribe": how.map(|x| x.1),
                    "unsubscribedAt": asked.map(iso),
                })));
            }
        }
        senders.sort_by_key(|m| std::cmp::Reverse((m.0, m.1)));
        Ok(json!({"senders": senders.into_iter().map(|m| m.2).collect::<Vec<_>>(), "mailboxes": state}))
    }
    /// A message has left: if it asks a list to stop, its senders are written down as with the one-click request.
    pub fn mail_unsubscriptions(&self, user: &str, mailbox: &str, a: &[MailAddress], subject: &str) -> Outcome<()> {
        let who: HashSet<String> = self
            .subscriptions
            .lock()
            .get(mailbox)
            .into_iter()
            .flat_map(|r| r.items.values())
            .filter(|v| matches!(&v.unsubscription, Some(Unsubscribe::Mail { mailto }) if asks(mailto, a, subject)))
            .map(|v| v.from.address.to_lowercase())
            .collect();
        for c in who {
            self.db.mark_unsubscription(user, mailbox, &c)?
        }
        Ok(())
    }
    /// A sender's list messages still in the inbox, newest first.
    pub fn list_messages(&self, user: &str, mailbox: &str, address: &str) -> Outcome<Vec<Ref>> {
        self.db.must_own(user, mailbox)?;
        let corrected = Corrected::of(&self.db, user)?;
        let l = self.subscriptions.lock();
        let Some(r) = l.get(mailbox).filter(|r| r.complete) else {
            return Err(AppError::Data(tr!("Sto ancora leggendo questa casella: riprova fra poco.")));
        };
        let mut u: Vec<u32> = r
            .items
            .iter()
            .filter(|(_, v)| v.from.address.eq_ignore_ascii_case(address) && v.counts(&corrected))
            .map(|(u, _)| *u)
            .collect();
        u.sort_unstable_by(|a, b| b.cmp(a));
        Ok(u.into_iter()
            .map(|uid| Ref {
                account_id: mailbox.into(),
                folder: "INBOX".into(),
                uid,
                uid_validity: r.validity.clone(),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_recent_and_the_user_is_right() {
        let v = |days: i64, category| Entry {
            from: MailAddress { name: String::new(), address: "Ciao@negozio.it".into() },
            arrival: right_now() - days * 24 * 3600 * 1000,
            unsubscription: None,
            category,
            clues: vec![],
        };
        let (nothing, said) = (Corrected::default(), |c| Corrected::said("ciao@negozio.it", c));
        assert!(
            v(5, Category::Newsletter).counts(&nothing)
                && !v(120, Category::Newsletter).counts(&nothing)
                && !v(5, Category::Notification).counts(&nothing)
        );
        assert!(
            !v(5, Category::Newsletter).counts(&said(Category::Notification))
                && v(5, Category::Notification).counts(&said(Category::Newsletter))
        );
        assert_eq!(imap_day(1_772_668_800_000), "05-Mar-2026");
    }
    #[test]
    fn who_has_stopped() {
        assert!(has_stopped(Some(10), 9) && has_stopped(Some(10), 11) && has_stopped(Some(10), 10 + PATIENCE));
        assert!(!has_stopped(Some(10), 11 + PATIENCE) && !has_stopped(None, 9));
    }
    #[test]
    fn the_mail_that_asks_to_stop() {
        let a = |x: &str| {
            vec![
                MailAddress { name: String::new(), address: "altri@x.it".into() },
                MailAddress { name: String::new(), address: x.into() },
            ]
        };
        assert!(asks("mailto:via@x.it", &a("Via@X.it"), "qualunque"));
        assert!(asks("mailto:via%2B1@x.it?subject=Basta%20cos%C3%AC", &a("via+1@x.it"), "basta così"));
        assert!(asks("mailto:via@x.it?subject=basta+grazie", &a("via@x.it"), "basta+grazie"));
        assert!(
            !asks("mailto:via@x.it?subject=basta", &a("via@x.it"), "Re: novità")
                && !asks("mailto:via@x.it", &a("news@x.it"), "basta")
                && !asks("boh", &a("via@x.it"), "")
        );
    }
    #[test]
    fn only_list_mail() {
        let v = |h: &str| item(format!("{h}\r\n\r\n").as_bytes(), Some(5));
        let x = v("From: Negozio <Ciao@negozio.it>\r\nList-Unsubscribe: <https://negozio.it/via>").unwrap();
        assert!(
            x.from.name == "Negozio" && x.arrival == 5 && matches!(x.unsubscription, Some(Unsubscribe::Page { .. }))
        );
        // Copied from another mailbox: the date it was written counts, unless it's in the future or missing.
        let dated = |d: &str, arrival| {
            item(format!("From: news@negozio.it\r\nDate: {d}\r\n\r\n").as_bytes(), arrival).unwrap().arrival
        };
        assert_eq!(dated("Wed, 01 Jan 2020 00:00:00 +0000", Some(1_790_000_000_000)), 1_577_836_800_000);
        assert_eq!(dated("Fri, 01 Jan 2100 00:00:00 +0000", Some(1_790_000_000_000)), 1_790_000_000_000);
        assert_eq!(dated("boh", Some(7)), 7);
        // Newsletter that doesn't tell how to stop: listed, but without a button.
        assert!(v("From: newsletter@negozio.it").unwrap().unsubscription.is_none());
        assert!(v("From: Anna <anna@example.com>").is_none());
        assert!(v("From: no-reply@negozio.it").is_none());
        assert!(v("Authentication-Results: mx.x.it; dmarc=fail header.from=negozio.it\r\nFrom: no-reply@negozio.it\r\nList-Unsubscribe: <https://negozio.it/via>").is_none_or(|x| x.unsubscription.is_none()));
        assert!(v("List-Unsubscribe: <https://negozio.it/via>").is_none(), "senza mittente non c'è a chi attribuirla");
    }
}
