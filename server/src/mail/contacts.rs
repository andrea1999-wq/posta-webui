//! Address book for the suggestions while writing: who writes to the user and whom the user writes to, read in the
//! background from the headers of the inbox and of Sent. Encrypted, one per mailbox; newsletters and automatic mail stay out.
use crate::{
    error::Outcome,
    imap::values::compact_set,
    mailbox::Mail,
    message as msg,
    rules::fold,
    types::{Category, MailAddress, right_now},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Duration,
};

/// How far back the first reading goes, in each folder.
const LOOK_BACK: usize = 3000;
const BY_PIECES: usize = 200;
const TIME_LIMIT: Duration = Duration::from_secs(300);
/// The least useful ones are forgotten beyond this.
const MAX_PEOPLE: usize = 5000;
const FIELDS: &str = "INTERNALDATE BODY.PEEK[HEADER.FIELDS (DATE FROM TO CC SUBJECT LIST-ID LIST-UNSUBSCRIBE PRECEDENCE AUTO-SUBMITTED REPLY-TO)]";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Person {
    name: String,
    #[serde(default)]
    to: u32,
    #[serde(default)]
    from: u32,
    last: i64,
}
impl Person {
    /// Whom the user writes to matters much more than who writes; then the most recent.
    fn weight(&self, now: i64) -> i64 {
        let days = (now - self.last).max(0) / 86_400_000;
        i64::from(self.to.min(100)) * 5
            + i64::from(self.from.min(50))
            + if days < 30 {
                10
            } else if days < 180 {
                4
            } else {
                0
            }
    }
}
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct AddressBook {
    /// Folder -> validity and last message read.
    folders: HashMap<String, (String, u32)>,
    people: HashMap<String, Person>,
}
impl AddressBook {
    fn mark(&mut self, a: &MailAddress, written: bool, when: i64) {
        let k = a.address.trim().to_lowercase();
        if k.len() > 254 || !crate::compose::valid_address(&k) {
            return;
        }
        let p = self.people.entry(k.clone()).or_default();
        if written {
            p.to += 1
        } else {
            p.from += 1
        }
        // The most recent name; an address repeated as a name says nothing.
        let n: String = a.name.trim().chars().filter(|c| !c.is_control()).take(100).collect();
        if !n.is_empty() && n.to_lowercase() != k && (when >= p.last || p.name.is_empty()) {
            p.name = n
        }
        p.last = p.last.max(when);
    }
    fn thin_out(&mut self, now: i64) {
        if self.people.len() <= MAX_PEOPLE {
            return;
        }
        let mut l: Vec<(i64, i64, String)> =
            self.people.iter().map(|(k, p)| (p.weight(now), p.last, k.clone())).collect();
        l.sort_unstable_by(|a, b| b.cmp(a));
        for (_, _, k) in l.split_off(MAX_PEOPLE) {
            self.people.remove(&k);
        }
    }
}
/// The best addresses for what was typed: first where a word begins that way ("ros" -> "Anna Rossi"), then the rest.
/// `recent`: whom the user wrote to from here, already in order. The user's own addresses come last.
pub fn suggest_people(
    q: &str,
    recent: Vec<MailAddress>,
    address_books: &[AddressBook],
    mine: &HashSet<String>,
    now: i64,
) -> Vec<MailAddress> {
    let q = fold(q);
    if q.is_empty() {
        return vec![];
    }
    let mut l: HashMap<String, (i64, String)> = HashMap::new();
    for (i, a) in recent.into_iter().enumerate() {
        l.insert(a.address.to_lowercase(), (60 - (i as i64).min(50), a.name));
    }
    for (k, p) in address_books.iter().flat_map(|r| &r.people) {
        let v = l.entry(k.clone()).or_default();
        v.0 += p.weight(now);
        if v.1.is_empty() {
            v.1.clone_from(&p.name)
        }
    }
    let mut l: Vec<(bool, bool, i64, String, String)> = l
        .into_iter()
        .filter_map(|(k, (weight, shown_name))| {
            let target = format!("{} {k}", fold(&shown_name));
            if !target.contains(&q) {
                return None;
            }
            let start = target
                .match_indices(&q)
                .any(|(i, _)| !target[..i].chars().next_back().is_some_and(char::is_alphanumeric));
            Some((!mine.contains(&k), start, weight, k, shown_name))
        })
        .collect();
    l.sort_unstable_by(|a, b| (b.0, b.1, b.2).cmp(&(a.0, a.1, a.2)).then_with(|| a.3.cmp(&b.3)));
    l.into_iter().take(8).map(|(_, _, _, address, name)| MailAddress { name, address }).collect()
}

impl Mail {
    /// Suggestions for what is being typed, from every mailbox of the user.
    pub fn hints(&self, user: &str, q: &str) -> Outcome<Vec<MailAddress>> {
        let address_books: Vec<AddressBook> =
            self.db.address_books(user)?.iter().filter_map(|s| serde_json::from_str(s).ok()).collect();
        Ok(suggest_people(
            q,
            self.db.search_recipients(user, q)?,
            &address_books,
            &self.db.my_addresses(user)?,
            right_now(),
        ))
    }
    /// Reads what arrived and what was sent since last time. If it stops halfway, next time it goes on from there.
    pub async fn update_address_book(self: &Arc<Self>, user: &str, mailbox: &str) {
        match tokio::time::timeout(TIME_LIMIT, self.read_address_book(user, mailbox)).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => tracing::warn!(mailbox, error = %e, "rubrica non aggiornata"),
            Err(_) => tracing::info!(mailbox, "rubrica: continua la prossima volta"),
        }
    }
    async fn read_address_book(&self, user: &str, mailbox: &str) -> Outcome<()> {
        let mine = self.db.my_addresses(user)?;
        let mut folders = vec![("INBOX".to_string(), false)];
        folders.extend(self.sent(user, &[mailbox.to_string()]).await.into_iter().map(|s| (s.folder, true)));
        let mut r: AddressBook =
            self.db.address_book(mailbox)?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        for (folder, sent) in folders {
            let mut i = self.lease_on(user, mailbox, &crate::subscriptions::line(mailbox)).await?;
            let a = i.reopen(&folder).await?;
            // Numbered again by the server: only what comes from now on, or everyone would count twice.
            let last = match r.folders.get(&folder) {
                Some((v, u)) if *v == a.validity => *u,
                Some(_) => {
                    let u = i.last_uid().await?;
                    r.folders.insert(folder.clone(), (a.validity.clone(), u));
                    self.db.save_address_book(mailbox, &serde_json::to_string(&r).unwrap_or_default())?;
                    u
                }
                None => 0,
            };
            if a.exist == 0 {
                continue;
            }
            let mut uids: Vec<u32> = i
                .fetch(&format!("{}:*", last.saturating_add(1)), "UID", true)
                .await?
                .into_iter()
                .map(|m| m.uid)
                .filter(|u| *u > last)
                .collect();
            uids.sort_unstable();
            uids.dedup();
            for piece in uids[uids.len().saturating_sub(LOOK_BACK)..].chunks(BY_PIECES) {
                for p in i.fetch(&compact_set(piece), &format!("UID {FIELDS}"), true).await? {
                    let Some(h) = p.sections.first() else { continue };
                    let m = msg::read(h);
                    let when = m.date.or(p.arrival).unwrap_or(0).min(right_now());
                    if sent {
                        for x in m.a.iter().chain(&m.cc) {
                            r.mark(x, true, when)
                        }
                    } else if m.category == Category::Person
                        && let Some(x) = m.from.first().filter(|x| !mine.contains(&x.address.to_lowercase()))
                    {
                        r.mark(x, false, when)
                    }
                }
                r.folders.insert(folder.clone(), (a.validity.clone(), piece[piece.len() - 1]));
                r.thin_out(right_now());
                self.db.save_address_book(mailbox, &serde_json::to_string(&r).unwrap_or_default())?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DAY: i64 = 86_400_000;
    fn a(name: &str, address: &str) -> MailAddress {
        MailAddress { name: name.into(), address: address.into() }
    }
    fn find(q: &str, r: &[AddressBook], recent: Vec<MailAddress>) -> Vec<String> {
        suggest_people(q, recent, r, &["io@example.com".to_string()].into(), 1000 * DAY)
            .into_iter()
            .map(|x| x.address)
            .collect()
    }
    #[test]
    fn who_matters_comes_first() {
        let mut r = AddressBook::default();
        for _ in 0..9 {
            r.mark(&a("Marco Rossi", "marco@example.com"), false, 500 * DAY)
        }
        for _ in 0..3 {
            r.mark(&a("Anna Róssi", "anna@example.com"), true, 500 * DAY)
        }
        r.mark(&a("", "grossista@example.com"), true, 999 * DAY);
        r.mark(&a("Io Rossi", "IO@example.com"), true, 999 * DAY);
        // Whom one writes to first; "ros" in the middle of a word after; oneself at the end.
        assert_eq!(
            find("ros", &[r], vec![]),
            ["anna@example.com", "marco@example.com", "grossista@example.com", "io@example.com"]
        );
    }
    #[test]
    fn names_and_duplicates() {
        let mut r = AddressBook::default();
        r.mark(&a("Vecchio nome", "Carla@Example.com"), false, 10);
        r.mark(&a("Carla Bianchi", "carla@example.com"), false, 20);
        r.mark(&a("carla@example.com", "carla@example.com"), false, 30);
        r.mark(&a("Rotto", "non un indirizzo"), false, 30);
        assert_eq!(
            (r.people.len(), r.people["carla@example.com"].name.as_str(), r.people["carla@example.com"].from),
            (1, "Carla Bianchi", 3)
        );
        // The same person written to from here appears once, with the name found in the mail.
        let l = suggest_people("carla", vec![a("", "carla@example.com")], &[r], &HashSet::new(), 0);
        assert_eq!((l.len(), l[0].name.as_str()), (1, "Carla Bianchi"));
        assert!(find("", &[], vec![a("", "x@example.com")]).is_empty());
    }
    #[test]
    fn does_not_grow_forever() {
        let mut r = AddressBook::default();
        for n in 0..MAX_PEOPLE + 10 {
            r.mark(&a("", &format!("p{n}@example.com")), false, n as i64)
        }
        r.mark(&a("", "cara@example.com"), true, 0);
        r.thin_out(1000 * DAY);
        assert_eq!(r.people.len(), MAX_PEOPLE);
        assert!(r.people.contains_key("cara@example.com") && !r.people.contains_key("p0@example.com"));
    }
}
