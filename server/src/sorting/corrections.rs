//! What the user says Posta got wrong, and the model that learns from it: a sender taken for a newsletter, a warning of the check
//! that wasn't true. What they said holds at once, for that sender, that message, that file. Then a small linear classifier is
//! trained again on all they ever said, next to ordinary examples that keep it from going too far, and corrects what is alike.
//! The built-in rules stay the starting point: with nothing said, nothing changes. Only the server sees it, encrypted, per user.
use crate::{
    check::{About, Level, Report},
    db::Database,
    error::Outcome,
    message as msg,
    topics::{COMMON, hash},
    types::{Category, MailAddress, Row},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
};

/// What the user said is kept up to here; the oldest go.
const MAX_TOLD: usize = 400;
/// Ordinary mail the model is trained against.
const MAX_ORDINARY: usize = 300;
/// How sure the built-in rules are, before anything is learned. The model must outweigh it.
const RULES: f32 = 2.5;
/// Rounds over the examples: they settle long before.
const ROUNDS: usize = 200;

/// What describes a message or a warning: fingerprints of words with their weight, of length one all together.
pub type Clues = Vec<(u32, f32)>;

fn unit(l: impl IntoIterator<Item = (String, f32)>) -> Clues {
    let m: HashMap<u32, f32> = l.into_iter().map(|(k, w)| (hash(&k), w)).collect();
    let long = m.values().map(|w| w * w).sum::<f32>().sqrt().max(f32::MIN_POSITIVE);
    let mut o: Clues = m.into_iter().map(|(k, w)| (k, w / long)).collect();
    o.sort_unstable_by_key(|x| x.0);
    o
}
/// Who writes and the subject: the same wherever a message is met, in the list, opened or among the subscriptions.
fn describe(from: Option<&MailAddress>, subject: &str) -> Vec<(String, f32)> {
    let words = |s: &str| -> Vec<String> {
        s.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|p| (3..=24).contains(&p.chars().count()) && !p.chars().all(|c| c.is_ascii_digit()))
            .take(30)
            .map(String::from)
            .collect()
    };
    let mut o: Vec<(String, f32)> = words(subject).into_iter().map(|p| (format!("o:{p}"), 1.0)).collect();
    if let Some(a) = from {
        o.extend(words(&a.name).into_iter().map(|p| (format!("n:{p}"), 1.5)));
        let address = a.address.to_lowercase();
        if let Some(d) = msg::normal_domain(&address) {
            // Everybody writes from there: it says nothing about who does.
            let weight = if COMMON.contains(&d.as_str()) { 0.2 } else { 3.0 };
            o.push((format!("d:{}", crate::check::registrable_domain(&d)), weight));
        }
        o.push((format!("l:{}", address.split('@').next().unwrap_or("")), 2.0));
    }
    o
}
pub fn clues(from: Option<&MailAddress>, subject: &str) -> Clues {
    unit(describe(from, subject))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Example {
    /// Whom or what it is about: a sender, or a message.
    who: String,
    /// The attachment the warning was about, by its fingerprint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file: Option<String>,
    clues: Clues,
    /// What the built-in rules say, and what is right.
    rules: f32,
    right: bool,
}
/// How much an example counts: how clear its answer must become, and how far it may be missed (more: it matters less).
#[derive(Clone, Copy)]
struct Weight {
    margin: f32,
    slack: f32,
}
const SAID: Weight = Weight { margin: 1.5, slack: 0.05 };
const ORDINARY: Weight = Weight { margin: 0.5, slack: 0.5 };

/// The examples and what came out of them.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct School {
    told: Vec<Example>,
    ordinary: Vec<Example>,
    model: HashMap<u32, f32>,
}
impl School {
    fn score(&self, clues: &Clues, rules: f32) -> f32 {
        rules + clues.iter().filter_map(|(k, v)| Some(self.model.get(k)? * v)).sum::<f32>()
    }
    fn told(&self, what: &str) -> bool {
        self.told.iter().any(|e| e.who == what || e.file.as_deref() == Some(what))
    }
    /// From the beginning, on every example: a linear support vector machine, one example at a time until nothing moves. What
    /// was taken back leaves no trace, and the same examples always give the same model.
    fn train(&mut self) {
        let l: Vec<(&Example, Weight)> =
            self.told.iter().map(|e| (e, SAID)).chain(self.ordinary.iter().map(|e| (e, ORDINARY))).collect();
        let (mut model, mut push): (HashMap<u32, f32>, Vec<f32>) = (HashMap::new(), vec![0.0; l.len()]);
        if !self.told.is_empty() {
            for _ in 0..ROUNDS {
                let mut moved = 0f32;
                for (i, (e, w)) in l.iter().enumerate() {
                    let sign = if e.right { 1.0 } else { -1.0 };
                    let score = e.rules
                        + e.clues.iter().map(|(k, v)| model.get(k).copied().unwrap_or_default() * v).sum::<f32>();
                    let new =
                        (push[i] + (w.margin - sign * score - w.slack * push[i]) / (1.0 + w.slack)).clamp(0.0, 50.0);
                    let step = new - push[i];
                    if step.abs() > 1e-4 {
                        for (k, v) in &e.clues {
                            *model.entry(*k).or_default() += sign * step * v
                        }
                        push[i] = new;
                        moved = moved.max(step.abs())
                    }
                }
                if moved < 1e-3 {
                    break;
                }
            }
        }
        model.retain(|_, w| w.abs() > 1e-4);
        self.model = model
    }
}

// ---- where it is kept -----------------------------------------------------------------------------------------

/// The two things that are learned, each by itself.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Subject {
    Newsletters,
    Warnings,
}
impl Subject {
    pub fn name(self) -> &'static str {
        match self {
            Subject::Newsletters => "wrong-newsletters",
            Subject::Warnings => "wrong-warnings",
        }
    }
}
/// Those in use: read from the disk once.
#[derive(Default)]
pub struct Schools(Mutex<HashMap<(String, Subject), Arc<School>>>);

fn school(db: &Database, user: &str, s: Subject) -> Outcome<Arc<School>> {
    let k = (user.to_string(), s);
    let mut l = crate::cache::lock(&db.schools.0);
    if let Some(x) = l.get(&k) {
        return Ok(x.clone());
    }
    let x = Arc::new(db.school(user, s)?);
    l.insert(k, x.clone());
    Ok(x)
}
/// Changes the examples and learns them all again. One at a time: two corrections together must both count.
fn change(db: &Database, user: &str, s: Subject, f: impl FnOnce(&mut School)) -> Outcome<Arc<School>> {
    static TURN: Mutex<()> = Mutex::new(());
    let _one = crate::cache::lock(&TURN);
    let mut x = (*school(db, user, s)?).clone();
    f(&mut x);
    let too_many = x.told.len().saturating_sub(MAX_TOLD);
    x.told.drain(..too_many);
    x.train();
    db.save_school(user, s, &x)?;
    let x = Arc::new(x);
    crate::cache::lock(&db.schools.0).insert((user.to_string(), s), x.clone());
    Ok(x)
}

// ---- newsletters ----------------------------------------------------------------------------------------------

/// What the user said about the senders, and what follows from it.
#[derive(Default)]
pub struct Corrected {
    said: HashMap<String, Category>,
    school: Arc<School>,
}
impl Corrected {
    pub fn of(db: &Database, user: &str) -> Outcome<Corrected> {
        Ok(Corrected { said: db.categories(user)?, school: school(db, user, Subject::Newsletters)? })
    }
    /// The group of a message. What the user said about the sender counts more than anything; people are never moved on a guess.
    pub fn category(&self, from: Option<&MailAddress>, clues: impl FnOnce() -> Clues, rules: Category) -> Category {
        if let Some(c) = from.and_then(|a| self.said.get(&a.address.to_lowercase())) {
            return *c;
        }
        if rules == Category::Person || self.school.model.is_empty() {
            return rules;
        }
        if self.school.score(&clues(), start(rules)) > 0.0 { Category::Newsletter } else { Category::Notification }
    }
    pub fn of_message(&self, from: Option<&MailAddress>, subject: &str, rules: Category) -> Category {
        self.category(from, || clues(from, subject), rules)
    }
    #[cfg(test)]
    pub fn said(address: &str, c: Category) -> Corrected {
        Corrected { said: HashMap::from([(address.into(), c)]), ..Default::default() }
    }
}
fn start(c: Category) -> f32 {
    if c == Category::Newsletter { RULES } else { -RULES }
}
/// The user moved a sender to another group. `mail`: recent messages, theirs and others', with the group they are in now.
pub fn learn_sender(db: &Database, user: &str, address: &str, to: Option<Category>, mail: &[Row]) -> Outcome<()> {
    let address = address.to_lowercase();
    let said = db.categories(user)?;
    let theirs = |r: &&Row| r.from.first().is_some_and(|a| a.address.eq_ignore_ascii_case(&address));
    change(db, user, Subject::Newsletters, |s| {
        s.told.retain(|e| e.who != address);
        let Some(to) = to else { return };
        let mut seen = HashSet::new();
        let new: Vec<Example> = mail
            .iter()
            .filter(theirs)
            .filter(|r| seen.insert(r.subject.clone()))
            .take(5)
            .map(|r| Example {
                who: address.clone(),
                file: None,
                clues: clues(r.from.first(), &r.subject),
                // The rules may have been right before they were corrected: it's the answer that is learned.
                rules: if to == Category::Newsletter { -RULES } else { RULES },
                right: to == Category::Newsletter,
            })
            .collect();
        s.told.extend(new);
        let others: Vec<Example> = mail
            .iter()
            .filter(|r| r.category != Category::Person)
            .filter(|r| r.from.first().is_some_and(|a| !said.contains_key(&a.address.to_lowercase())))
            .take(MAX_ORDINARY)
            .map(|r| Example {
                who: String::new(),
                file: None,
                clues: clues(r.from.first(), &r.subject),
                rules: start(r.category),
                right: r.category == Category::Newsletter,
            })
            .collect();
        if !others.is_empty() {
            s.ordinary = others
        }
    })
    .map(drop)
}

// ---- warnings of the check ------------------------------------------------------------------------------------

/// What a check found, kept next to its outcome to be able to learn from it. Never sent to who asks.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Basis {
    /// The whole message, by its fingerprint: it stays the same in another folder.
    pub message: String,
    /// The mailbox says the sender is genuine. Otherwise anyone could borrow the good name of another.
    pub real: bool,
    pub words: Vec<(String, f32)>,
}
impl Basis {
    pub fn new(message: String, real: bool, m: &msg::Read) -> Basis {
        Basis { message, real, words: describe(m.from.first(), &m.subject) }
    }
    fn clues(&self, a: &About) -> Clues {
        unit(self.words.iter().cloned().chain(a.clues()))
    }
}
impl About {
    fn clues(&self) -> Vec<(String, f32)> {
        let mut o = vec![(format!("area:{}", self.area), 0.7)];
        if !self.what.is_empty() {
            // The name of a rule tells which rule is wrong; the kind of file says less.
            o.push((format!("what:{}", self.what), if self.area == "virus" { 3.0 } else { 0.7 }))
        }
        o
    }
}
/// The outcome as the user must see it: what they said is wrong no longer warns, what is alike warns less. A known virus is
/// never excused by likeness, only by name: that file, that message.
pub fn settle(mut r: Report, s: &School) -> Report {
    let basis = r.basis.take().unwrap_or_default();
    let said = !basis.message.is_empty() && s.told(&basis.message);
    let (mut excused, mut still) = (HashSet::new(), HashSet::new());
    for n in &mut r.notes {
        let Some(a) = n.about.take().filter(|_| n.level >= Level::Warning) else { continue };
        let told = said || a.print.as_deref().is_some_and(|p| s.told(p));
        r.reported = Some(told || r.reported == Some(true));
        if told {
            n.level = Level::Info;
            n.text = tr!("Hai segnalato questo avviso come sbagliato: {0}", n.text);
            excused.extend(a.file)
        } else if basis.real && !a.certain && s.score(&basis.clues(&a), -RULES) > 0.0 {
            n.level = if n.level == Level::Danger { Level::Warning } else { Level::Info };
            n.text = tr!("Somiglia a un avviso che hai segnalato come sbagliato: {0}", n.text);
            excused.extend(a.file)
        } else if n.level == Level::Danger {
            still.extend(a.file)
        }
    }
    r.blocked.retain(|x| still.contains(x) || !excused.contains(x));
    r.notes.sort_by_key(|x| std::cmp::Reverse(x.level));
    r.verdict = r.notes.first().map_or(Level::Good, |x| if x.level >= Level::Warning { x.level } else { Level::Good });
    r
}
pub fn settled(db: &Database, user: &str, r: Report) -> Outcome<Report> {
    let learned = school(db, user, Subject::Warnings)?;
    Ok(settle(r, &learned))
}
/// `r`: the outcome as it was found. `wrong` false takes it back.
pub fn learn_check(db: &Database, user: &str, r: &Report, wrong: bool) -> Outcome<()> {
    let Some(b) = r.basis.as_ref().filter(|b| !b.message.is_empty()) else { return Ok(()) };
    change(db, user, Subject::Warnings, |s| lesson(s, r, b, wrong)).map(drop)
}
fn lesson(s: &mut School, r: &Report, b: &Basis, wrong: bool) {
    // The same file told wrong from another message is taken back too: otherwise it would stay excused with no way out.
    let files: HashSet<&str> = r.notes.iter().filter_map(|n| n.about.as_ref()?.print.as_deref()).collect();
    s.told.retain(|e| e.who != b.message && (wrong || e.file.as_deref().is_none_or(|f| !files.contains(f))));
    if wrong {
        let mut seen = HashSet::new();
        s.told.extend(
            r.notes
                .iter()
                .filter(|n| n.level >= Level::Warning)
                .filter_map(|n| n.about.as_ref())
                .filter(|a| seen.insert((a.area.clone(), a.what.clone(), a.print.clone())))
                .take(8)
                .map(|a| Example {
                    who: b.message.clone(),
                    file: a.print.clone(),
                    clues: b.clues(a),
                    rules: -RULES,
                    right: true,
                }),
        );
    }
    // A kind of warning by itself, from nobody in particular, stays true however many were wrong.
    s.ordinary = ["sender", "links", "requests", "attachments", "virus"]
        .iter()
        .flat_map(|a| {
            let e = Example {
                who: String::new(),
                file: None,
                clues: unit([(format!("area:{a}"), 0.7)]),
                rules: -RULES,
                right: false,
            };
            std::iter::repeat_n(e, 20)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::Note;
    use Category::*;

    fn who(name: &str, address: &str) -> MailAddress {
        MailAddress { name: name.into(), address: address.into() }
    }
    fn example(a: &MailAddress, subject: &str, rules: Category, right: Category) -> Example {
        Example {
            who: a.address.clone(),
            file: None,
            clues: clues(Some(a), subject),
            rules: start(rules),
            right: right == Newsletter,
        }
    }
    fn corrected(told: Vec<Example>, ordinary: Vec<Example>) -> Corrected {
        let mut s = School { told, ordinary, ..Default::default() };
        s.train();
        Corrected { said: HashMap::new(), school: Arc::new(s) }
    }

    #[test]
    fn a_correction_reaches_what_is_alike_and_nothing_else() {
        let (orders, bills) = (who("Bottega", "ordini@bottega.example"), who("Bottega", "conti@bottega.example"));
        let offers = who("Bottega", "offerte@bottega.example");
        let other = who("Moda", "news@moda.example");
        let ordinary: Vec<Example> = ["Saldi di stagione", "Nuovi arrivi", "Sconti per te", "Il catalogo di marzo"]
            .iter()
            .flat_map(|s| [example(&offers, s, Newsletter, Newsletter), example(&other, s, Newsletter, Newsletter)])
            .collect();
        let none = corrected(vec![], ordinary.clone());
        assert!(none.school.model.is_empty() && none.of_message(Some(&orders), "x", Newsletter) == Newsletter);

        let c = corrected(
            vec![
                example(&orders, "Il tuo pacco è pronto", Newsletter, Notification),
                example(&bills, "Il tuo conto di marzo è pronto", Newsletter, Notification),
            ],
            ordinary,
        );
        // Another sender of the same shop, writing about the same things.
        let third = who("Bottega", "avvisi@bottega.example");
        assert_eq!(c.of_message(Some(&third), "Il tuo reso è pronto", Newsletter), Notification);
        // The real newsletter of that shop, and those of the others, stay where they were.
        assert_eq!(c.of_message(Some(&offers), "Saldi di primavera", Newsletter), Newsletter);
        assert_eq!(c.of_message(Some(&other), "Il tuo catalogo è pronto", Newsletter), Newsletter);
        // People are never moved on a guess, and what the user said comes before the model.
        assert_eq!(c.of_message(Some(&third), "Il tuo reso è pronto", Person), Person);
        let said = Corrected { said: HashMap::from([(third.address.clone(), Newsletter)]), ..c };
        assert_eq!(said.of_message(Some(&third), "Il tuo reso è pronto", Newsletter), Newsletter);
    }

    fn found(message: &str, from: &str, real: bool, notes: Vec<(Level, About)>) -> Report {
        let a = who("Studio", from);
        let blocked = notes.iter().filter(|n| n.0 == Level::Danger).filter_map(|n| n.1.file.clone()).collect();
        Report {
            verdict: Level::Danger,
            notes: notes
                .into_iter()
                .map(|(level, about)| Note { level, text: about.what.clone(), about: Some(about) })
                .collect(),
            blocked,
            reported: None,
            basis: Some(Basis { message: message.into(), real, words: describe(Some(&a), "Documenti di marzo") }),
            full: true,
        }
    }
    fn virus(what: &str, print: &str, certain: bool) -> About {
        About {
            area: "virus".into(),
            what: what.into(),
            file: Some("a.doc".into()),
            print: Some(print.into()),
            certain,
        }
    }
    fn say(s: &mut School, r: &Report, wrong: bool) {
        lesson(s, r, r.basis.as_ref().unwrap(), wrong);
        s.train()
    }

    #[test]
    fn a_wrong_warning_and_those_alike() {
        let mut s = School::default();
        let first = found("m1", "info@studio.example", true, vec![(Level::Warning, virus("SUSP_X", "f1", false))]);
        let r = settle(first.clone(), &s);
        assert!(r.verdict == Level::Warning && r.reported == Some(false) && r.basis.is_none());
        assert!(r.notes[0].about.is_none());

        say(&mut s, &first, true);
        let r = settle(first.clone(), &s);
        assert!(r.verdict == Level::Good && r.reported == Some(true));
        // The same rule, from the same place: another file.
        let next = found("m2", "altri@studio.example", true, vec![(Level::Warning, virus("SUSP_X", "f2", false))]);
        assert_eq!(settle(next, &s).verdict, Level::Good);
        // Whoever only says to be them gains nothing from it, and another rule from elsewhere still warns.
        let forged = found("m3", "info@studio.example", false, vec![(Level::Warning, virus("SUSP_X", "f3", false))]);
        assert_eq!(settle(forged, &s).verdict, Level::Warning);
        let other = found("m4", "x@altrove.example", true, vec![(Level::Warning, virus("SUSP_Y", "f4", false))]);
        assert_eq!(settle(other, &s).verdict, Level::Warning);

        say(&mut s, &first, false);
        assert!(s.told.is_empty() && settle(first, &s).verdict == Level::Warning);
    }
    #[test]
    fn a_known_virus_is_excused_only_by_name() {
        let mut s = School::default();
        let first = found("m1", "info@studio.example", true, vec![(Level::Danger, virus("Trojan", "f1", true))]);
        assert_eq!(settle(first.clone(), &s).blocked, ["a.doc"]);
        say(&mut s, &first, true);
        // That file, also in another message; from there it can be taken back too.
        let again = found("m2", "x@altrove.example", false, vec![(Level::Danger, virus("Trojan", "f1", true))]);
        let r = settle(again.clone(), &s);
        assert!(r.verdict == Level::Good && r.blocked.is_empty() && r.reported == Some(true));
        let r =
            settle(found("m3", "info@studio.example", true, vec![(Level::Danger, virus("Trojan", "f2", true))]), &s);
        assert!(r.verdict == Level::Danger && r.blocked == ["a.doc"]);
        say(&mut s, &again, false);
        assert_eq!(settle(first, &s).verdict, Level::Danger);
    }
    #[test]
    fn many_wrong_ones_dont_excuse_the_rest() {
        let mut s = School::default();
        let links = || About { area: "links".into(), ..Default::default() };
        for i in 0..30 {
            let r = found(&format!("m{i}"), &format!("a{i}@ditta{i}.example"), true, vec![(Level::Warning, links())]);
            say(&mut s, &r, true)
        }
        let mut r = found("nuovo", "x@altrove.example", true, vec![(Level::Danger, links())]);
        r.basis.as_mut().unwrap().words = describe(Some(&who("Banca", "x@altrove.example")), "Conferma il pagamento");
        assert_eq!(settle(r, &s).verdict, Level::Danger);
    }
}
