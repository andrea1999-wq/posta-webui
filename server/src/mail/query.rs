//! What is written in the search field: free words and filters, "da:anna@example.com oggetto:ciao". The filters are
//! understood in Italian, English and German together, whatever the language of the interface: people type what they know.
//! The page and the app have the same words (webui/web/src/list/filters.ts, Filtri.kt) to show them as buttons.
use crate::imap::P;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    From,
    To,
    Cc,
    Subject,
    Body,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Term {
    In(Field, String),
    Attachments,
    Read(bool),
    Star,
    /** As IMAP writes it: 1-Dec-2026. */
    Before(String),
    After(String),
    /** Not for the mail server: it says which ones to ask (`mailboxes`). */
    Mailbox(String),
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedQuery {
    pub filters: Vec<Term>,
    /** The words outside the filters. */
    pub text: String,
}

fn field(k: &str) -> Option<Field> {
    Some(match k {
        "da" | "from" | "von" | "mittente" | "sender" | "absender" => Field::From,
        "a" | "to" | "an" | "destinatario" | "recipient" | "empfänger" => Field::To,
        "cc" => Field::Cc,
        "oggetto" | "subject" | "betreff" => Field::Subject,
        "testo" | "corpo" | "body" | "text" | "inhalt" => Field::Body,
        _ => return None,
    })
}
/// "2026-12-01", "1/12/2026", "1.12.2026": the day always comes before the month, as in Italy and Germany.
fn day(v: &str) -> Option<String> {
    let l: Vec<&str> = v.split(['-', '/', '.']).collect();
    let [a, m, z] = l[..] else { return None };
    if l.iter().any(|x| x.is_empty() || x.len() > 4 || !x.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let (g, year) = if a.len() == 4 { (z, a) } else { (a, z) };
    let (g, m, year): (u32, usize, u32) = (g.parse().ok()?, m.parse().ok()?, year.parse().ok()?);
    let year = if year < 100 { year + 2000 } else { year };
    let months = [
        ("Jan", 31),
        ("Feb", if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) { 29 } else { 28 }),
        ("Mar", 31),
        ("Apr", 30),
        ("May", 31),
        ("Jun", 30),
        ("Jul", 31),
        ("Aug", 31),
        ("Sep", 30),
        ("Oct", 31),
        ("Nov", 30),
        ("Dec", 31),
    ];
    let (name, days) = *months.get(m.checked_sub(1)?)?;
    ((1..=days).contains(&g) && (1970..=9999).contains(&year)).then(|| format!("{g}-{name}-{year}"))
}
fn term(k: &str, v: &str) -> Option<Term> {
    if v.is_empty() {
        return None;
    }
    if let Some(c) = field(k) {
        return Some(Term::In(c, v.to_string()));
    }
    if matches!(k, "casella" | "account" | "mailbox" | "postfach" | "konto") {
        return Some(Term::Mailbox(v.to_string()));
    }
    match k {
        "prima" | "before" | "vor" => return day(v).map(Term::Before),
        "dopo" | "after" | "since" | "nach" | "seit" => return day(v).map(Term::After),
        _ => {}
    }
    let v = v.to_lowercase().replace(['-', '_', ' '], "");
    match k {
        "ha" | "con" | "has" | "with" | "hat" | "mit" => {
            ["allegato", "allegati", "attachment", "attachments", "anhang", "anhänge"]
                .contains(&v.as_str())
                .then_some(Term::Attachments)
        }
        "è" | "e" | "is" | "ist" => Some(match v.as_str() {
            "nonletto" | "nonletta" | "nonletti" | "nonlette" | "daleggere" | "unread" | "ungelesen" => {
                Term::Read(false)
            }
            "letto" | "letta" | "letti" | "lette" | "read" | "gelesen" => Term::Read(true),
            "contrassegnato" | "contrassegnata" | "contrassegnati" | "contrassegnate" | "stella" | "importante"
            | "starred" | "flagged" | "important" | "markiert" | "wichtig" => Term::Star,
            _ => return None,
        }),
        _ => None,
    }
}
/// A value: up to the next space, or what is between quotes. Returns it with what comes after.
fn value(s: &str) -> (&str, &str) {
    if let Some(r) = s.strip_prefix('"') {
        return match r.find('"') {
            Some(i) => (r[..i].trim(), &r[i + 1..]),
            None => (r.trim(), ""),
        };
    }
    s.split_at(s.find(char::is_whitespace).unwrap_or(s.len()))
}
/// Filters and words in the order they are written, each with its own text.
fn pieces(q: &str) -> Vec<(Option<Term>, &str)> {
    let (mut o, mut how_many, mut rest) = (vec![], 0, q.trim_start());
    while !rest.is_empty() {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        // The colon may stand apart: "da : anna", "da: anna".
        if let Some((k, after)) = rest.split_once(':')
            && !k.trim_end().is_empty()
            && !k.trim_end().contains(char::is_whitespace)
            && how_many < 20
        {
            let (v, then) = value(after.trim_start());
            if let Some(x) = term(&k.trim_end().to_lowercase(), v) {
                if !matches!(x, Term::Mailbox(_)) {
                    how_many += 1
                }
                o.push((Some(x), rest[..rest.len() - then.len()].trim_end()));
                rest = then.trim_start();
                continue;
            }
        }
        o.push((None, &rest[..end]));
        rest = rest[end..].trim_start();
    }
    o
}
pub fn read(q: &str) -> ParsedQuery {
    let (mut d, mut words) = (ParsedQuery::default(), vec![]);
    for (x, written) in pieces(q) {
        match x {
            Some(x) => d.filters.push(x),
            None => words.push(written),
        }
    }
    d.text = words.join(" ");
    d
}
/// The mailboxes asked for with "casella:", in lower case, and the search without them.
pub fn mailboxes(q: &str) -> (Vec<String>, String) {
    let (mut names, mut rest) = (vec![], vec![]);
    for (x, written) in pieces(q) {
        match x {
            Some(Term::Mailbox(v)) => names.push(v.to_lowercase()),
            _ => rest.push(written),
        }
    }
    if names.is_empty() { (names, q.trim().to_string()) } else { (names, rest.join(" ")) }
}
/// Which of these mailboxes (id, address, name) are meant: the one called exactly that, otherwise all those that contain it.
pub fn matching_mailboxes(names: &[String], l: &[(&str, &str, &str)]) -> std::collections::HashSet<String> {
    let l: Vec<_> = l.iter().map(|(id, m, n)| (*id, m.to_lowercase(), n.trim().to_lowercase())).collect();
    names
        .iter()
        .flat_map(|q| {
            let exact: Vec<_> = l.iter().filter(|x| x.1 == *q || x.2 == *q).collect();
            if exact.is_empty() {
                l.iter().filter(|x| x.1.contains(q.as_str()) || x.2.contains(q.as_str())).collect()
            } else {
                exact
            }
        })
        .map(|x| x.0.to_string())
        .collect()
}
impl ParsedQuery {
    /// The filters as search criteria, each to be followed by a space. `gmail`: it knows about attachments, the others
    /// are asked for messages made of several parts, which is almost the same.
    pub fn criteria(&self, gmail: bool) -> Vec<P<'_>> {
        let mut o = vec![];
        for f in &self.filters {
            match f {
                Term::In(c, v) => o.extend([
                    P::C(match c {
                        Field::From => "FROM ",
                        Field::To => "TO ",
                        Field::Cc => "CC ",
                        Field::Subject => "SUBJECT ",
                        Field::Body => "BODY ",
                    }),
                    P::S(v),
                ]),
                Term::Attachments => o.push(P::C(if gmail {
                    "X-GM-RAW \"has:attachment\""
                } else {
                    "HEADER Content-Type \"multipart/mixed\""
                })),
                Term::Read(yes) => o.push(P::C(if *yes { "SEEN" } else { "UNSEEN" })),
                Term::Star => o.push(P::C("FLAGGED")),
                Term::Before(g) => o.extend([P::C("BEFORE "), P::C(g)]),
                Term::After(g) => o.extend([P::C("SINCE "), P::C(g)]),
                Term::Mailbox(_) => continue,
            }
            o.push(P::C(" "));
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Term::*;
    fn only(q: &str) -> Term {
        let d = read(q);
        assert!(d.text.is_empty() && d.filters.len() == 1, "{q}: {d:?}");
        d.filters[0].clone()
    }
    #[test]
    fn three_languages_together() {
        for q in ["da:anna@example.com", "da: anna@example.com", "FROM: anna@example.com", "von : anna@example.com"] {
            assert_eq!(only(q), In(Field::From, "anna@example.com".into()), "{q}")
        }
        for q in ["a:x", "to:x", "an:x"] {
            assert_eq!(only(q), In(Field::To, "x".into()))
        }
        for q in ["oggetto:\"due parole\"", "subject: \"due parole\"", "betreff:\"due parole"] {
            assert_eq!(only(q), In(Field::Subject, "due parole".into()))
        }
        for q in ["ha:allegato", "has:attachment", "hat:anhang"] {
            assert_eq!(only(q), Attachments)
        }
        for q in ["è:nonletto", "è:non-letto", "is:unread", "ist:ungelesen"] {
            assert_eq!(only(q), Read(false))
        }
        for q in ["è:contrassegnata", "is:starred", "ist:markiert"] {
            assert_eq!(only(q), Star)
        }
        for q in ["dopo:2026-12-01", "after:1/12/2026", "nach:1.12.26"] {
            assert_eq!(only(q), After("1-Dec-2026".into()), "{q}")
        }
        assert_eq!(only("prima:29/2/2024"), Before("29-Feb-2024".into()));
    }
    #[test]
    fn together_with_words() {
        let d = read("  fattura da: peppino@example.com luce oggetto:ciao  ");
        assert_eq!(d.text, "fattura luce");
        assert_eq!(d.filters, [In(Field::From, "peppino@example.com".into()), In(Field::Subject, "ciao".into())]);
        // What isn't a filter stays text, as it was written.
        for q in [
            "Re: ciao",
            "https://example.com/a",
            "da:",
            "prima:ieri",
            "prima:31/2/2026",
            "ha:fame",
            "ore 10:30",
            "a b: c",
            "",
            ":",
            "\"",
            "è:",
        ] {
            let d = read(q);
            assert!(d.filters.is_empty(), "{q}: {d:?}");
            assert_eq!(d.text, q)
        }
        read(&"da:x ".repeat(100_000));
    }
    #[test]
    fn a_single_mailbox() {
        for q in ["casella:lavoro", "Mailbox: Lavoro", "postfach:\"lavoro\"", "account:LAVORO", "konto : lavoro"] {
            assert_eq!(mailboxes(q), (vec!["lavoro".into()], String::new()), "{q}")
        }
        // The rest stays as it was written, quotes too.
        assert_eq!(
            mailboxes("fattura casella:x  oggetto: \"due  parole\" luce"),
            (vec!["x".into()], "fattura oggetto: \"due  parole\" luce".into())
        );
        for q in ["fattura da:anna", "casella:", "la mia casella"] {
            assert_eq!(mailboxes(q), (vec![], q.into()))
        }
        assert_eq!(mailboxes(&"casella:x ".repeat(50)).1, "");
        let l = [
            ("1", "anna@example.com", "Casa"),
            ("2", "joanna@example.com", "Casa al mare"),
            ("3", "x@example.org", ""),
        ];
        let who = |q: &str| {
            let mut v: Vec<_> = matching_mailboxes(&mailboxes(q).0, &l).into_iter().collect();
            v.sort();
            v.join("")
        };
        assert_eq!(
            [
                who("casella:anna@example.com"),
                who("casella:Casa"),
                who("casella:anna"),
                who("casella:example.org casella:mare"),
                who("casella:altro")
            ],
            ["1", "1", "12", "23", ""]
        );
    }
    #[test]
    fn criteria_for_the_mail_server() {
        let how = |q: &str, g| {
            read(q)
                .criteria(g)
                .iter()
                .map(|p| match p {
                    P::C(s) => s.to_string(),
                    P::S(s) => format!("<{s}>"),
                    P::B(_) => String::new(),
                })
                .collect::<String>()
        };
        assert_eq!(
            how("da:anna ha:allegato è:nonletto dopo:1/12/2026", false),
            "FROM <anna> HEADER Content-Type \"multipart/mixed\" UNSEEN SINCE 1-Dec-2026 "
        );
        assert_eq!(how("has:attachment", true), "X-GM-RAW \"has:attachment\" ");
    }
}
