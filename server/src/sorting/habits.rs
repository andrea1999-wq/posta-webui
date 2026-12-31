//! Which messages the user is likely to open, so they can be downloaded before the click. A small Bayesian classifier
//! learns from two things: what was opened, and what stayed unread in the list for a day. It looks at the same clues as
//! the spam filter (sender, subject, preview) and keeps keyed fingerprints, never words.
use crate::{
    db::Database,
    error::Outcome,
    spam,
    types::{Category, Row, Summary},
};
use std::collections::{HashMap, HashSet, VecDeque};

const DAY: f64 = 86_400_000.0;
/// Unread for this long, it counts as "not interested". Opening it later corrects that.
pub const IGNORED: i64 = 86_400_000;
/// How many messages are downloaded ahead, and how large at most.
pub const HOW_MANY: usize = 15;
pub const MAXIMUM: u64 = 400 * 1024;
/// All of them together, for all users: the server may be a small one.
const MEMORY: usize = 24 * 1024 * 1024;
/// Below this it isn't worth the download.
const THRESHOLD: f64 = -2.0;

/// The user opened it, or left it there. False if it was already known.
pub fn learn(db: &Database, u: &str, r: &Summary, is_open: bool) -> Outcome<bool> {
    let k = db.keys();
    let which = spam::message_fingerprint(k, u, r);
    // Nearly always already known: no need to work out all the clues.
    if db.habit(u, &which)?.is_some_and(|before| before || !is_open) {
        return Ok(false);
    }
    db.learn_habit(u, &which, &spam::words(k, u, r), is_open)
}
/// What stayed unread in the list for a day.
pub fn learn_ignored(db: &Database, u: &str, l: &[Row], now: i64) -> Outcome<()> {
    for r in l.iter().filter(|r| !r.seen && r.arrival > 0 && now - r.arrival > IGNORED) {
        learn(db, u, r, false)?;
    }
    Ok(())
}
/// Before there is anything to learn from: unread, recent and written by a person.
fn initial(r: &Summary, now: i64) -> f64 {
    let days = ((now - r.arrival) as f64 / DAY).clamp(0.0, 10.0);
    let who = match r.category {
        Category::Person => 1.0,
        Category::Notification => 0.0,
        Category::Newsletter => -1.0,
    };
    who + if r.seen { -1.5 } else { 1.5 } - days * 0.3
}
/// The messages worth downloading ahead, the most likely first.
pub fn choose<'a>(db: &Database, u: &str, l: &'a [Row], now: i64) -> Outcome<Vec<&'a Row>> {
    let k = db.keys();
    let l: Vec<&Row> = l.iter().filter(|r| !r.draft && r.size <= MAXIMUM).collect();
    let words: Vec<_> = l.iter().map(|r| spam::words(k, u, r)).collect();
    let all: HashSet<&Vec<u8>> = words.iter().flatten().collect();
    let (weights, totals) = db.habits(u, all.into_iter())?;
    let mut o: Vec<(f64, &Row)> = l
        .into_iter()
        .zip(&words)
        .map(|(r, p)| (initial(r, now) + spam::resemblance(p, &weights, totals), r))
        .filter(|x| x.0 > THRESHOLD)
        .collect();
    o.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.arrival.cmp(&a.1.arrival)));
    Ok(o.into_iter().take(HOW_MANY).map(|x| x.1).collect())
}

/// Mailbox, folder, UIDVALIDITY, UID.
pub type MessageKey = (String, String, String, u32);
/// Messages already downloaded. When there is no more room the oldest go.
#[derive(Default)]
pub struct Stock {
    items: HashMap<MessageKey, (Vec<u8>, Option<i64>)>,
    order: VecDeque<MessageKey>,
    weight: usize,
}
impl Stock {
    pub fn put(&mut self, k: MessageKey, b: Vec<u8>, arrival: Option<i64>) {
        if b.is_empty() || b.len() > MEMORY || self.items.contains_key(&k) {
            return;
        }
        self.weight += b.len();
        self.order.push_back(k.clone());
        self.items.insert(k, (b, arrival));
        while self.weight > MEMORY
            && let Some(v) = self.order.pop_front()
        {
            if let Some((b, _)) = self.items.remove(&v) {
                self.weight -= b.len()
            }
        }
    }
    pub fn get(&self, k: &MessageKey) -> Option<(Vec<u8>, Option<i64>)> {
        self.items.get(k).cloned()
    }
    pub fn has(&self, k: &MessageKey) -> bool {
        self.items.contains_key(k)
    }
    pub fn remove(&mut self, gone: impl Fn(&MessageKey) -> bool) {
        self.items.retain(|k, _| !gone(k));
        self.order.retain(|k| !gone(k));
        self.weight = self.items.values().map(|v| v.0.len()).sum();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{crypto::Keys, message::summary};
    use std::{path::Path, sync::Arc};

    const TIME: i64 = 100 * 86_400_000;
    fn row(n: u32, from: &str, subject: &str) -> Row {
        let mut r = summary(
            format!("From: {from}\r\nSubject: {subject}\r\nMessage-ID: <{n}-{subject}@x>\r\n\r\n").as_bytes(),
            Some(TIME - 3_600_000),
            1000,
            None,
        );
        (r.folder, r.uid) = ("INBOX".into(), n);
        Arc::new(r)
    }
    fn archive() -> (Database, String) {
        let db = Database::open(Path::new(":memory:"), Arc::new(Keys::new(&"k".repeat(40)))).unwrap();
        let u = db.create_user("anna", None).unwrap().unwrap();
        (db, u)
    }

    #[test]
    fn learns_whom_i_read() {
        let (db, u) = archive();
        let (offers, school) = (
            row(900, "Offerte <promo@negozio.example>", "Sconti del giorno"),
            row(901, "Scuola <avvisi@scuola.example>", "Circolare"),
        );
        let l = [offers, school];
        for n in 0..15 {
            assert!(learn(&db, &u, &row(n, "Scuola <avvisi@scuola.example>", "Circolare"), true).unwrap());
            learn(&db, &u, &row(100 + n, "Offerte <promo@negozio.example>", "Sconti del giorno"), false).unwrap();
        }
        assert_eq!(choose(&db, &u, &l, TIME).unwrap()[0].uid, 901);
        // What one user reads says nothing about another.
        let b = db.create_user("bruno", None).unwrap().unwrap();
        assert_eq!(db.habits(&b, [].into_iter()).unwrap().1, (0, 0));
    }
    #[test]
    fn opening_corrects_and_counts_once() {
        let (db, u) = archive();
        let r = row(1, "a@b.example", "Ciao");
        assert!(learn(&db, &u, &r, false).unwrap());
        assert!(!learn(&db, &u, &r, false).unwrap());
        assert_eq!(db.habits(&u, [].into_iter()).unwrap().1, (0, 1));
        assert!(learn(&db, &u, &r, true).unwrap());
        assert_eq!(db.habits(&u, [].into_iter()).unwrap().1, (1, 0));
        // Opened stays opened, even if marked unread again.
        assert!(!learn(&db, &u, &r, false).unwrap() && !learn(&db, &u, &r, true).unwrap());
        // Too recent to say it isn't interesting, or already read elsewhere.
        let (new, mut seen, mut old) =
            (row(2, "a@b.example", "Due"), row(3, "a@b.example", "Tre"), row(4, "a@b.example", "Quattro"));
        (Arc::make_mut(&mut seen).arrival, Arc::make_mut(&mut seen).seen, Arc::make_mut(&mut old).arrival) =
            (1, true, 1);
        learn_ignored(&db, &u, &[new, seen, old], TIME).unwrap();
        assert_eq!(db.habits(&u, [].into_iter()).unwrap().1, (1, 1));
    }
    #[test]
    fn new_ones_first_and_never_the_huge_ones() {
        let (db, u) = archive();
        let (mut seen, new, mut huge) = (
            row(1, "Marta <m@b.example>", "Uno"),
            row(2, "Marta <m@b.example>", "Due"),
            row(3, "Marta <m@b.example>", "Tre"),
        );
        (Arc::make_mut(&mut seen).seen, Arc::make_mut(&mut huge).size) = (true, MAXIMUM + 1);
        assert_eq!(
            choose(&db, &u, &[seen, new, huge], TIME).unwrap().iter().map(|r| r.uid).collect::<Vec<_>>(),
            [2, 1]
        );
    }
    #[test]
    fn the_stock_is_limited() {
        let k = |c: &str, n: u32| -> MessageKey { (c.into(), "INBOX".into(), "1".into(), n) };
        let mut s = Stock::default();
        for n in 0..4 {
            s.put(k("a", n), vec![1; MEMORY / 3], None)
        }
        assert!(!s.has(&k("a", 0)) && s.has(&k("a", 3)) && s.weight <= MEMORY);
        s.put(k("b", 1), vec![1; 10], Some(5));
        s.remove(|k| k.0 == "a");
        assert_eq!((s.weight, s.order.len(), s.get(&k("b", 1)).unwrap().1), (10, 1, Some(5)));
    }
}
