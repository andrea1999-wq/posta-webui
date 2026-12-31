//! Categories ("Lavoro", "Banca", "Bollette"…): which one each received message belongs to. In order: what the user said about
//! that message, their rules, what they said about the sender, the built-in clues, and finally a Bayesian model for what the
//! clues don't recognise. Each message is read once, when it arrives or when the server has nothing better to do
//! (`update_topics` in `mailbox/background.rs`); what stays is the link between message and category (`links.rs`) and what the model
//! learned from it, never the message.
use crate::{
    cache::blocking,
    crypto::Keys,
    db::Database,
    error::{AppError, Outcome},
    links::{self, Known, Link, New},
    mailbox::Mail,
    rules::{Rule, fold},
    spam,
    types::{Category, Ref, Row, Summary},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, LazyLock, Mutex, MutexGuard},
};

mod defaults;
mod model;
mod requests;
#[cfg(test)]
mod tests;

use defaults::*;
pub(crate) use model::hash;
use model::*;

pub const MAXIMUM: usize = 40;
/// What the user said, remembered at most: the oldest go.
const MAX_TOLD: usize = 3000;
/// Words the model remembers at most: past these the rarest go.
const MAX_WORDS: usize = 30_000;
/// After learning from this many messages, those left without a clear category are looked at once more.
const SCHOOL: u32 = 2000;
/// Senders without a category that are remembered, to propose one.
const MAX_ALONE: usize = 400;
/// After a change of rules, this many messages are looked at right away, if their rows are at hand.
const AT_ONCE: usize = 1000;
/// A message the user moved by hand counts as this many.
const BY_HAND: f32 = 6.0;
/// The folder that means "the messages of this category", followed by its id.
pub const FOLDER: &str = "\\Topic:";
/// How sure the clues must be to decide, and to teach the model.
const DECIDE: f32 = 2.0;
const TEACHES: f32 = 3.0;
/// How sure the model must be.
const SAFE: f32 = 0.85;

/// `name` empty: a built-in category with its own name, in the reader's language.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Topic {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub rules: Vec<Rule>,
    /** Kept, but out of the menu. */
    #[serde(default)]
    pub hidden: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choices {
    pub on: bool,
    pub topics: Vec<Topic>,
    /// Fingerprint of a message or of a sender -> category; empty: none.
    #[serde(default)]
    pub said: Vec<(String, String)>,
}
impl Default for Choices {
    fn default() -> Self {
        Choices {
            on: true,
            topics: DEFAULTS
                .iter()
                .map(|s| Topic { id: s.id.into(), name: String::new(), rules: vec![], hidden: false })
                .collect(),
            said: vec![],
        }
    }
}
impl Choices {
    /// Built-in categories that were deleted come back, where they were at first; the others stay.
    fn put_back(&mut self) {
        let (mut restored, mut current): (Vec<_>, Vec<_>) =
            (Choices::default().topics, std::mem::take(&mut self.topics));
        for n in &mut restored {
            if let Some(i) = current.iter().position(|m| m.id == n.id) {
                *n = current.remove(i)
            }
        }
        restored.extend(current);
        self.topics = restored;
    }
    fn says(&mut self, who: String, what: &str) {
        self.said.retain(|x| x.0 != who);
        self.said.push((who, what.into()));
        let too_many = self.said.len().saturating_sub(MAX_TOLD);
        self.said.drain(..too_many);
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn short(i: &[u8]) -> u64 {
    i.iter().take(8).fold(0, |n, b| n << 8 | *b as u64)
}
/// The same from how it is written among the choices.
fn short_from(s: &str) -> u64 {
    s.get(..16).and_then(|s| u64::from_str_radix(s, 16).ok()).unwrap_or(0)
}

/// Category and sender as numbers, for the links. Zero is no category.
fn number(k: &Keys, u: &str, id: &str) -> i64 {
    if id.is_empty() { 0 } else { short(&spam::fingerprint(k, u, &format!("topic:{id}"))) as i64 | 1 }
}
/// Common mail services: the domain says nothing about who writes.
pub(crate) const COMMON: &[&str] = &[
    "gmail.com",
    "outlook.com",
    "hotmail.com",
    "yahoo.com",
    "icloud.com",
    "libero.it",
    "duck.com",
    "live.com",
    "virgilio.it",
];

/// What is needed of a message to choose its category.
struct Entry {
    domain: String,
    /// Fingerprints of the message and of its sender, as in what the user said.
    this: u64,
    sender: u64,
    own: bool,
    answered: bool,
    /// Categories given by a rule or, for those added by hand without rules, by their name in the subject.
    rule: Option<String>,
    name: Option<String>,
    hint: Option<(u8, f32, f32)>,
    words: Vec<u32>,
}
/// What stays of the messages read, for the next ones.
#[derive(Default, Serialize, Deserialize)]
struct Learned {
    #[serde(rename = "modello")]
    model: Model,
    /// Domains whose mail is in no category, and how much of it.
    #[serde(rename = "soli")]
    lone: HashMap<String, u32>,
    #[serde(rename = "lezioni")]
    lessons: u32,
    /// The messages read when little was known were looked at once more.
    #[serde(rename = "maturo")]
    ripe: bool,
    /// All the mail has been gone through at least once.
    #[serde(rename = "completo")]
    full: bool,
}
/// Everything known about a user's categories.
pub struct Status {
    choices: Choices,
    told: HashMap<u64, String>,
    mine: HashSet<String>,
    learned: Learned,
    /** Something learned, not on disk yet. */
    changed: bool,
}
impl Status {
    fn new(choices: Choices, mine: HashSet<String>, learned: Learned) -> Self {
        Status { told: Self::told(&choices), choices, mine, learned, changed: false }
    }
    fn told(s: &Choices) -> HashMap<u64, String> {
        s.said.iter().map(|x| (short_from(&x.0), x.1.clone())).collect()
    }
    fn ce(&self, id: &str) -> bool {
        self.choices.topics.iter().any(|t| t.id == id)
    }
    fn item(&self, db: &Database, u: &str, r: &Summary) -> Entry {
        let own = r.draft || r.from.first().is_some_and(|a| self.mine.contains(&a.address.to_lowercase()));
        let d = domain(r);
        let (rule, name) = self.rules(r);
        Entry {
            own,
            answered: r.answered && r.category == Category::Person,
            this: short(&spam::message_fingerprint(db.keys(), u, r)),
            sender: spam::sender(db.keys(), u, r).map_or(0, |m| short(&m)),
            rule,
            name,
            hint: if own { None } else { hints(r, &d) },
            words: if own { vec![] } else { Model::words_of(r) },
            domain: d,
        }
    }
    fn rules(&self, r: &Summary) -> (Option<String>, Option<String>) {
        if !self.choices.topics.iter().any(Topic::look_at) {
            return (None, None);
        }
        let (subject, text) = (fold(&r.subject), fold(&r.snippet));
        (
            self.choices
                .topics
                .iter()
                .find(|t| t.rules.iter().any(|x| x.is_valid(r, Some(&text)) == Some(true)))
                .map(|t| t.id.clone()),
            self.choices
                .topics
                .iter()
                .find(|t| t.by_name() && starts_with_words(&subject, &fold(&t.name)))
                .map(|t| t.id.clone()),
        )
    }
    /// What the user said, or what the rules say, and which of the two. Empty: said to be in none.
    fn decided<'a>(&'a self, v: &'a Entry) -> Option<(&'a str, u8)> {
        let said = |k: u64| self.told.get(&k).filter(|t| t.is_empty() || self.ce(t)).map(String::as_str);
        said(v.this)
            .map(|t| (t, links::TOLD))
            .or_else(|| v.rule.as_deref().map(|t| (t, links::RULE)))
            .or_else(|| said(v.sender).map(|t| (t, links::SENDER)))
            .or_else(|| v.name.as_deref().map(|t| (t, links::NAME)))
    }
    /// The category and the reason. It may be one the user deleted: it still takes its messages, which must not end up in the
    /// second best, and has them back at once if it returns. Whoever shows it checks that it's there.
    fn choose<'a>(&'a self, v: &'a Entry) -> (&'a str, u8) {
        if v.own {
            return ("", links::OWN);
        }
        if let Some(x) = self.decided(v) {
            return x;
        }
        let i = v.hint.map(|(s, n, gap)| (DEFAULTS[s as usize].id, n, gap));
        if let Some((id, n, gap)) = i
            && n >= TEACHES
            && gap >= 1.0
        {
            return (id, links::HINTS);
        }
        // Someone writing in person isn't put away on a hunch.
        if v.answered {
            return ("", links::NOTHING);
        }
        self.learned
            .model
            .predict(&v.words)
            .or_else(|| i.filter(|(_, n, gap)| *n >= DECIDE && *gap > 0.5).map(|x| x.0))
            .map_or(("", links::NOTHING), |t| (t, links::GUESSES))
    }
    fn classify(&self, db: &Database, u: &str, r: &Summary) -> Option<String> {
        let v = self.item(db, u, r);
        Some(self.choose(&v).0).filter(|t| self.ce(t)).map(Into::into)
    }
    /// What a message teaches: only those that are sure do.
    fn lesson(&self, v: &Entry) -> Option<(String, f32)> {
        if v.own {
            return None;
        }
        match (self.decided(v), v.hint) {
            // A rule already says it all, and what it taught would outlive it.
            (Some((_, links::RULE | links::NAME)), _) => None,
            (Some((t, _)), _) => Some((t.into(), BY_HAND)),
            (None, Some((s, n, gap))) if n >= TEACHES && gap >= 1.0 => Some((DEFAULTS[s as usize].id.into(), 1.0)),
            // Hardly any clue: probably none of these. It counts less, it may just be a category not recognised yet.
            (None, None | Some((_, ..1.0, _))) => Some((String::new(), 0.4)),
            _ => None,
        }
    }
    fn learn(&mut self, v: &Entry, sign: f32) {
        let Some((t, weight)) = self.lesson(v) else { return };
        self.learned.model.learn(&t, &v.words, weight * sign);
        self.changed = true;
    }
    /// A sender with one message more, or less, in no category.
    fn only(&mut self, domain: &str, one_more: bool) {
        if domain.is_empty() || COMMON.contains(&domain) {
            return;
        }
        let l = &mut self.learned.lone;
        if !one_more {
            if let Some(n) = l.get_mut(domain) {
                *n = n.saturating_sub(1)
            }
            return;
        }
        *l.entry(domain.into()).or_default() += 1;
        if l.len() > MAX_ALONE * 2 {
            let mut n: Vec<u32> = l.values().copied().collect();
            n.sort_unstable();
            let threshold = n[n.len() - MAX_ALONE];
            // Among the equal ones, those of the message in hand stay.
            l.retain(|d, x| *x > threshold || d == domain);
        }
    }
    /// The link for a message, unless there is already a good one. Learns from it the first time.
    fn assign(&mut self, db: &Database, u: &str, r: &Summary, known: Option<Known>) -> Option<New> {
        if known.is_some_and(|n| !n.again) {
            return None;
        }
        let v = self.item(db, u, r);
        let (id, how) = {
            let (t, c) = self.choose(&v);
            (t.to_string(), c)
        };
        match known {
            None => {
                self.learn(&v, 1.0);
                self.learned.lessons = self.learned.lessons.saturating_add(1);
                if how == links::NOTHING {
                    self.only(&v.domain, true)
                }
            }
            Some(n) => {
                // The rule that decided is gone: only now it has something to teach.
                if matches!(n.how, links::NAME | links::RULE) {
                    self.learn(&v, 1.0)
                }
                if n.how == links::NOTHING && how != links::NOTHING {
                    self.only(&v.domain, false)
                }
            }
        }
        Some(New {
            uid: r.uid,
            arrival: r.arrival,
            seen: r.seen,
            topic: number(db.keys(), u, &id),
            sender: v.sender as i64,
            how,
        })
    }
    /// Senders with a lot of mail in no category: one of their own can be proposed.
    fn suggestions(&self) -> Vec<Value> {
        let already = |d: &str| {
            self.choices
                .topics
                .iter()
                .flat_map(|t| &t.rules)
                .flat_map(|r| &r.conditions)
                .any(|c| c.words.to_lowercase().contains(d))
        };
        let mut l: Vec<(&str, u32)> =
            self.learned.lone.iter().map(|(d, n)| (d.as_str(), *n)).filter(|(d, n)| *n >= 8 && !already(d)).collect();
        l.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        l.into_iter()
            .take(4)
            .map(|(d, n)| {
                let pieces: Vec<&str> = d.split('.').collect();
                let name = pieces[pieces.len().saturating_sub(2)];
                let mut c = name.chars();
                json!({
                    "name": c.next().map(|p| p.to_uppercase().chain(c).collect::<String>()).unwrap_or_default(),
                    "words": d,
                    "count": n,
                })
            })
            .collect()
    }
}
impl Topic {
    /// A category added by hand works by its name too, until it has rules.
    fn by_name(&self) -> bool {
        self.rules.is_empty() && name_of(&self.id).is_none() && self.name.chars().count() >= 4
    }
    fn look_at(&self) -> bool {
        !self.rules.is_empty() || self.by_name()
    }
}

/// One state per user, made when first needed. Whoever holds it may ask the store, never the other way round.
#[derive(Default)]
pub struct Topics {
    states: Mutex<HashMap<String, Arc<Mutex<Option<Status>>>>>,
}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn mine(db: &Database, u: &str) -> Outcome<HashSet<String>> {
    Ok(db.mailboxes(u)?.iter().map(|c| c.email.to_lowercase()).collect())
}
type Folder = (String, String, String);
fn by_folder<'a>(l: impl Iterator<Item = &'a Row>) -> HashMap<Folder, Vec<&'a Row>> {
    let mut o: HashMap<Folder, Vec<&Row>> = HashMap::new();
    for r in l {
        o.entry((r.account_id.clone(), r.folder.clone(), r.uid_validity.clone())).or_default().push(r)
    }
    o
}
impl Topics {
    fn with<T>(&self, db: &Database, u: &str, f: impl FnOnce(&mut Status) -> Outcome<T>) -> Outcome<T> {
        blocking(|| {
            let s = lock(&self.states).entry(u.into()).or_default().clone();
            let mut s = lock(&s);
            if s.is_none() {
                *s = Some(Status::new(
                    db.topics(u)?.unwrap_or_default(),
                    mine(db, u)?,
                    db.learned(u).unwrap_or_default(),
                ))
            }
            f(s.as_mut().expect("appena fatto"))
        })
    }
    /// The category of each row: the one it was given, or for those not looked at yet the one it would get.
    pub fn mark(&self, db: &Database, u: &str, l: &mut [Row]) -> Outcome<()> {
        self.with(db, u, |s| {
            if !s.choices.on || l.is_empty() {
                return Ok(());
            }
            let names: HashMap<i64, &str> =
                s.choices.topics.iter().map(|t| (number(db.keys(), u, &t.id), t.id.as_str())).collect();
            let mut known: HashMap<(String, String, u32), i64> = HashMap::new();
            for ((c, f, v), rows) in by_folder(l.iter()) {
                let Some(n) = db.place(&c, &f, &v)? else { continue };
                for (uid, x) in db.links(n, &rows.iter().map(|r| r.uid).collect::<Vec<_>>())? {
                    known.insert((c.clone(), f.clone(), uid), x.topic);
                }
            }
            for r in l {
                let topic = match known.get(&(r.account_id.clone(), r.folder.clone(), r.uid)) {
                    Some(t) => names.get(t).map(|t| t.to_string()),
                    None => s.classify(db, u, r),
                };
                if r.topic != topic {
                    Arc::make_mut(r).topic = topic
                }
            }
            Ok(())
        })
    }
    /// Rows just read: those in a folder that is being sorted get their link.
    pub fn arrived(&self, db: &Database, u: &str, l: &[Row]) -> Outcome<()> {
        self.with(db, u, |s| {
            if !s.choices.on {
                return Ok(());
            }
            for ((c, f, v), rows) in by_folder(l.iter()) {
                let Some(n) = db.place(&c, &f, &v)? else { continue };
                let known = db.links(n, &rows.iter().map(|r| r.uid).collect::<Vec<_>>())?;
                let fresh: Vec<New> =
                    rows.iter().filter_map(|r| s.assign(db, u, r, known.get(&r.uid).copied())).collect();
                db.put_links(n, &fresh)?;
            }
            Ok(())
        })
    }
    /// Turned on? Its own addresses may have changed since the last time.
    pub fn enabled(&self, db: &Database, u: &str) -> Outcome<bool> {
        self.with(db, u, |s| {
            s.mine = mine(db, u)?;
            Ok(s.choices.on)
        })
    }
    /// Those read when little was known have to be looked at again, once: true if this is the moment. `finished`: there is nothing left to read.
    pub fn ripen(&self, db: &Database, u: &str, finished: bool) -> Outcome<bool> {
        self.with(db, u, |s| {
            if s.learned.ripe || !finished && s.learned.lessons < SCHOOL {
                return Ok(false);
            }
            db.mark_to_review(u, links::NOTHING, links::GUESSES)?;
            (s.learned.ripe, s.changed) = (true, true);
            Ok(true)
        })
    }
    /// What was learned goes to disk, if there is something new.
    pub fn keep(&self, db: &Database, u: &str, finished: bool) -> Outcome<()> {
        self.with(db, u, |s| {
            if finished && !s.learned.full {
                (s.learned.full, s.changed) = (true, true)
            }
            if s.changed {
                db.save_learned(u, &s.learned)?;
                s.changed = false
            }
            Ok(())
        })
    }
}
