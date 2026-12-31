//! Rules that star messages by themselves: words in the subject, in the text or in the sender, alone or combined.
//! They look at each message of the inbox once, when it arrives: removing the star by hand is final.
use crate::{
    error::{AppError, Outcome},
    hub::Hub,
    imap::Imap,
    message as msg,
    types::Summary,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, time::Duration};

pub const MAX_RULES: usize = 100;
/// After a long absence, or when a new rule is applied to the mail already there: the most recent ones are enough.
pub const MAX_LOOK_BACK: usize = 500;
/// How much of the text is read, in bytes.
const TEXT: usize = 32 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Where {
    /** Subject or text. */
    Any,
    Subject,
    Text,
    From,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Condition {
    #[serde(rename = "in")]
    pub target: Where,
    pub words: String,
}
/// `all`: every condition must hold; otherwise one is enough.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    #[serde(default)]
    pub id: String,
    pub all: bool,
    pub conditions: Vec<Condition>,
}

/// Lowercase, without accents and with single spaces: "Perché" and "perche" are the same word.
pub(crate) fn fold(s: &str) -> String {
    let t: String = s
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            '’' | '‘' => '\'',
            c => c,
        })
        .collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// At the beginning of a word: "fattur" finds "fatture", but "arte" doesn't find "partenza".
pub(crate) fn contains_word(t: &str, p: &str) -> bool {
    let from_word = p.chars().next().is_some_and(char::is_alphanumeric);
    !p.is_empty()
        && t.match_indices(p).any(|(i, _)| !from_word || !t[..i].chars().next_back().is_some_and(char::is_alphanumeric))
}
impl Rule {
    /// Cleans what was typed; `None` if it makes no sense.
    pub fn clean(mut self) -> Option<Self> {
        for c in &mut self.conditions {
            c.words = c.words.split_whitespace().collect::<Vec<_>>().join(" ")
        }
        let all_good = (1..=10).contains(&self.conditions.len())
            && self.conditions.iter().all(|c| (2..=100).contains(&c.words.chars().count()));
        all_good.then_some(self)
    }
    /// `None`: it depends on the text, not read yet.
    pub(crate) fn is_valid(&self, r: &Summary, text: Option<&str>) -> Option<bool> {
        let outcomes = self.conditions.iter().map(|c| {
            let p = fold(&c.words);
            let in_text = || text.map(|t| contains_word(t, &p));
            match c.target {
                Where::Subject => Some(contains_word(&fold(&r.subject), &p)),
                Where::From => Some(r.from.iter().any(|f| fold(&format!("{} {}", f.name, f.address)).contains(&p))),
                Where::Text => in_text(),
                Where::Any => {
                    if contains_word(&fold(&r.subject), &p) {
                        Some(true)
                    } else {
                        in_text()
                    }
                }
            }
        });
        // `all` stops at the first false, otherwise at the first true.
        let mut unknown = false;
        for e in outcomes {
            match e {
                Some(v) if v != self.all => return Some(v),
                None => unknown = true,
                _ => {}
            }
        }
        if unknown { None } else { Some(self.all) }
    }
}
/// Does any rule hold? `None`: the text is needed.
fn one_applies(l: &[Rule], r: &Summary, text: Option<&str>) -> Option<bool> {
    let e: Vec<_> = l.iter().map(|x| x.is_valid(r, text)).collect();
    if e.contains(&Some(true)) {
        Some(true)
    } else if e.contains(&None) {
        None
    } else {
        Some(false)
    }
}

/// Stars these messages of the open folder if a rule holds, and tells which.
async fn look_at(i: &mut Imap, uids: &[u32], rules: &[Rule]) -> Outcome<Vec<u32>> {
    let mut starred = vec![];
    for piece in uids.chunks(100) {
        let taken = i
            .fetch(
                &crate::imap::values::compact_set(piece),
                &format!("UID FLAGS INTERNALDATE BODYSTRUCTURE {}", msg::HEADERS),
                true,
            )
            .await?;
        let mut stars = vec![];
        let mut doubts: HashMap<String, Vec<(u32, msg::Part, Summary)>> = HashMap::new();
        for p in taken.iter().filter(|p| !p.flag.contains("\\flagged")) {
            let r = msg::summary(p.sections.first().map_or(&[][..], |b| b), p.arrival, 0, p.structure.as_ref());
            match one_applies(rules, &r, None) {
                Some(true) => stars.push(p.uid),
                None => {
                    if let Some(x) = p.structure.as_ref().and_then(msg::preview_part) {
                        doubts.entry(x.number.clone()).or_default().push((p.uid, x, r))
                    }
                }
                Some(false) => {}
            }
        }
        for (number, l) in doubts {
            let u: Vec<u32> = l.iter().map(|x| x.0).collect();
            for t in i
                .fetch(&crate::imap::values::compact_set(&u), &format!("UID BODY.PEEK[{number}]<0.{TEXT}>"), true)
                .await?
            {
                if let (Some((_, p, r)), Some(b)) = (l.iter().find(|x| x.0 == t.uid), t.sections.first())
                    && one_applies(rules, r, Some(&fold(&msg::text_of(b, p)))) == Some(true)
                {
                    stars.push(t.uid)
                }
            }
        }
        if !stars.is_empty() {
            i.mark(&stars, true, "\\Flagged").await?;
            starred.extend(stars)
        }
    }
    Ok(starred)
}

impl Hub {
    /// The rules on what arrived in the inbox since last time. `i` has the inbox open. True if something was starred.
    pub async fn arrival_rules(&self, user: &str, mailbox: &str, i: &mut Imap) -> Outcome<usize> {
        let rules = self.db.rules(user)?;
        let Some(ap) = i.opened.clone().filter(|_| !rules.is_empty()) else { return Ok(0) };
        let Some((_, last)) = self.db.rules_marker(mailbox)?.filter(|s| s.0 == ap.validity) else {
            // The first time it only sets the mark.
            let u = i.last_uid().await?;
            self.db.set_rules_mark(mailbox, &ap.validity, u)?;
            return Ok(0);
        };
        if ap.exist == 0 {
            return Ok(0);
        }
        let mut uids: Vec<u32> = i
            .fetch(&format!("{}:*", last.saturating_add(1)), "UID", true)
            .await?
            .into_iter()
            .map(|m| m.uid)
            .filter(|u| *u > last)
            .collect();
        uids.sort_unstable();
        let Some(&max) = uids.last() else { return Ok(0) };
        self.arrived_only(mailbox, &mut uids);
        let done = match look_at(i, &uids[uids.len().saturating_sub(MAX_LOOK_BACK)..], &rules).await {
            Ok(l) => l,
            // Refused: trying again forever wouldn't help, and new messages must not wait for these.
            Err(AppError::Server(e)) => {
                tracing::info!(mailbox, error = e, "regole non applicate");
                vec![]
            }
            Err(e) => return Err(e),
        };
        self.db.set_rules_mark(mailbox, &ap.validity, max)?;
        self.mail.starred(mailbox, &done);
        Ok(done.len())
    }
    /// A new rule starts working; `also`: also on the latest messages already in the inbox.
    /// Tells how many were starred and which mailboxes didn't answer.
    pub async fn new_rule(&self, user: &str, r: &Rule, also: bool) -> Outcome<(usize, Vec<String>)> {
        // Without rules nobody moved the marks forward: from here on, not from who knows when.
        if self.db.rules(user)?.is_empty() {
            self.db.forget_rule_marks(user)?
        }
        self.db.add_rule(user, r)?;
        let l = futures::future::join_all(self.db.mailboxes(user)?.into_iter().map(|a| async move {
            let perform = async {
                let mut i = self.mail.calm_arrival(user, &a.id).await?;
                let mut n = self.arrival_rules(user, &a.id, &mut i).await?;
                let exist = i.opened.as_ref().map_or(0, |a| a.exist);
                if also && exist > 0 {
                    let from = exist.saturating_sub(MAX_LOOK_BACK as u32 - 1).max(1);
                    let uids: Vec<u32> =
                        i.fetch(&format!("{from}:{exist}"), "UID", false).await?.into_iter().map(|m| m.uid).collect();
                    let l = look_at(&mut i, &uids, std::slice::from_ref(r)).await?;
                    self.mail.starred(&a.id, &l);
                    n += l.len();
                }
                Ok::<_, AppError>(n)
            };
            match tokio::time::timeout(Duration::from_secs(80), perform).await {
                Ok(Ok(n)) => Ok(n),
                e => {
                    if let Ok(Err(e)) = e {
                        tracing::info!(mailbox = a.id, error = %e, "regola non applicata")
                    }
                    Err(a.name)
                }
            }
        }))
        .await;
        let (mut n, mut mute) = (0, vec![]);
        for x in l {
            match x {
                Ok(k) => n += k,
                Err(a) => mute.push(a),
            }
        }
        Ok((n, mute))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::MailAddress;

    fn mail(subject: &str, from: &str) -> Summary {
        Summary {
            subject: subject.into(),
            from: vec![MailAddress { name: "Ditta Rossi".into(), address: from.into() }],
            ..msg::summary(b"", None, 0, None)
        }
    }
    fn rule(all: bool, c: &[(Where, &str)]) -> Rule {
        Rule {
            id: String::new(),
            all,
            conditions: c.iter().map(|(d, w)| Condition { target: *d, words: (*w).into() }).collect(),
        }
    }

    #[test]
    fn words() {
        for (t, p, starred) in [
            ("Le fatture di maggio", "fattur", true),
            ("La PARTENZA", "arte", false),
            ("Perché no", "perche", true),
            ("ordine  n. 12", "ordine n.", true),
            ("Rif:#123", "#123", true),
            ("ciao", "", false),
        ] {
            assert_eq!(contains_word(&fold(t), &fold(p)), starred, "{t} {p}");
        }
    }
    #[test]
    fn combinations() {
        let m = mail("Fattura di maggio", "conti@ditta.example");
        let e = |r: &Rule, t| r.is_valid(&m, t);
        assert_eq!(e(&rule(true, &[(Where::Subject, "fattura"), (Where::From, "@ditta.example")]), None), Some(true));
        assert_eq!(e(&rule(true, &[(Where::Subject, "fattura"), (Where::Subject, "giugno")]), None), Some(false));
        assert_eq!(e(&rule(false, &[(Where::Subject, "giugno"), (Where::Subject, "maggio")]), None), Some(true));
        // The text is asked for only when it decides.
        let text = rule(true, &[(Where::Subject, "fattura"), (Where::Text, "scadenza")]);
        assert_eq!(
            [e(&text, None), e(&text, Some("la scadenza e domani")), e(&text, Some("niente"))],
            [None, Some(true), Some(false)]
        );
        assert_eq!(e(&rule(true, &[(Where::Subject, "giugno"), (Where::Text, "scadenza")]), None), Some(false));
        assert_eq!(e(&rule(false, &[(Where::Any, "fattura"), (Where::Text, "scadenza")]), None), Some(true));
        assert_eq!(one_applies(&[text, rule(true, &[(Where::From, "rossi")])], &m, None), Some(true));
        assert_eq!(one_applies(&[], &m, None), Some(false));
    }
    #[test]
    fn they_get_cleaned() {
        assert_eq!(rule(true, &[(Where::Any, "  due   parole ")]).clean().unwrap().conditions[0].words, "due parole");
        assert!(rule(true, &[]).clean().is_none());
        assert!(rule(true, &[(Where::Any, " a ")]).clean().is_none());
        assert!(rule(true, &[(Where::Any, "bene"); 11]).clean().is_none());
    }
}
