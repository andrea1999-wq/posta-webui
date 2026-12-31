//! From a message to an appointment: title, day, time and place found in its text, in the three languages of Posta.
//! It only prepares the form: whoever reads checks it and saves it.
use crate::calendar;
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use regex::{Captures, Regex};
use serde::Serialize;
use std::sync::LazyLock;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub title: String,
    /** Empty: no day in the text. */
    pub start: String,
    pub end: String,
    pub all_day: bool,
    pub location: String,
    pub description: String,
}

/// Text read at most, and how much of it goes in the notes.
const MAX_READ: usize = 20_000;
const MAX_NOTE: usize = 1500;
/// How far after a day its time can be.
const NEAR: usize = 60;

const MONTHS: [&[&str]; 12] = [
    &["gennaio", "january", "januar", "gen", "jan"],
    &["febbraio", "february", "februar", "feb"],
    &["marzo", "march", "märz", "mar", "mär"],
    &["aprile", "april", "apr"],
    &["maggio", "may", "mai", "mag"],
    &["giugno", "june", "juni", "giu", "jun"],
    &["luglio", "july", "juli", "lug", "jul"],
    &["agosto", "august", "ago", "aug"],
    &["settembre", "september", "set", "sett", "sep", "sept"],
    &["ottobre", "october", "oktober", "ott", "oct", "okt"],
    &["novembre", "november", "nov"],
    &["dicembre", "december", "dezember", "dic", "dec", "dez"],
];
const DAYS: [&[&str]; 7] = [
    &["lunedì", "lunedi", "monday", "montag"],
    &["martedì", "martedi", "tuesday", "dienstag"],
    &["mercoledì", "mercoledi", "wednesday", "mittwoch"],
    &["giovedì", "giovedi", "thursday", "donnerstag"],
    &["venerdì", "venerdi", "friday", "freitag"],
    &["sabato", "saturday", "samstag", "sonnabend"],
    &["domenica", "sunday", "sonntag"],
];

fn regex(s: &str) -> Regex {
    Regex::new(s).expect("espressione valida")
}
fn position_of(l: &[&[&str]], s: &str) -> Option<usize> {
    let s = s.to_lowercase();
    l.iter().position(|x| x.contains(&s.as_str()))
}
fn alternation(l: &[&[&str]]) -> String {
    let mut v: Vec<&str> = l.iter().flat_map(|x| x.iter().copied()).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.len()));
    v.join("|")
}
fn number(c: &Captures, k: usize) -> Option<u32> {
    c.get(k)?.as_str().parse().ok()
}

/// Without the year it's the first one to come; a bit in the past is allowed, it may be about yesterday's mail.
fn date(year: Option<u32>, month: u32, day: u32, today: NaiveDate) -> Option<NaiveDate> {
    if let Some(a) = year {
        return NaiveDate::from_ymd_opt(if a < 100 { 2000 + a as i32 } else { a as i32 }, month, day)
            .filter(|d| (today.year() - 1..=today.year() + 5).contains(&d.year()));
    }
    let d = NaiveDate::from_ymd_opt(today.year(), month, day)?;
    if d < today - Duration::days(30) { NaiveDate::from_ymd_opt(today.year() + 1, month, day) } else { Some(d) }
}
/// Every day in the text, with where it begins and ends.
fn days(t: &str, today: NaiveDate) -> Vec<(usize, usize, NaiveDate)> {
    static ISO: LazyLock<Regex> = LazyLock::new(|| regex(r"\b(20\d\d)-(\d\d)-(\d\d)\b"));
    static NUM: LazyLock<Regex> = LazyLock::new(|| regex(r"\b(\d{1,2})([./])(\d{1,2})(?:([./])(20\d\d|\d\d)\b|\.)?"));
    static NAME: LazyLock<Regex> = LazyLock::new(|| {
        regex(&format!(
            r"(?i)\b(\d{{1,2}})(?:\.|°|º|st|nd|rd|th)?\s+(?:(?:di|of)\s+)?({})\b\.?(?:,?\s+(20\d\d)\b)?",
            alternation(&MONTHS)
        ))
    });
    static ENGLISH: LazyLock<Regex> = LazyLock::new(|| {
        regex(&format!(r"(?i)\b({})\.?\s+(\d{{1,2}})(?:st|nd|rd|th)?\b(?:,?\s+(20\d\d)\b)?", alternation(&MONTHS)))
    });
    static WEEK: LazyLock<Regex> = LazyLock::new(|| regex(&format!(r"(?i)\b({})\b", alternation(&DAYS))));
    static SOON: LazyLock<Regex> = LazyLock::new(|| {
        regex(
            r"(?i)\b(dopodomani|übermorgen|day after tomorrow|domani|tomorrow|morgen|stasera|oggi|tonight|today|heute)\b",
        )
    });
    let mut l = vec![];
    let mut put = |c: &Captures, d: Option<NaiveDate>| {
        if let Some(d) = d {
            let m = c.get(0).expect("tutto");
            if !l.iter().any(|(a, b, _): &(usize, usize, NaiveDate)| m.start() < *b && *a < m.end()) {
                l.push((m.start(), m.end(), d))
            }
        }
    };
    for c in ISO.captures_iter(t) {
        put(&c, number(&c, 1).zip(number(&c, 2)).zip(number(&c, 3)).and_then(|((a, m), g)| date(Some(a), m, g, today)))
    }
    for c in NAME.captures_iter(t) {
        put(
            &c,
            number(&c, 1)
                .zip(position_of(&MONTHS, &c[2]))
                .and_then(|(g, m)| date(number(&c, 3), m as u32 + 1, g, today)),
        )
    }
    for c in ENGLISH.captures_iter(t) {
        put(
            &c,
            number(&c, 2)
                .zip(position_of(&MONTHS, &c[1]))
                .and_then(|(g, m)| date(number(&c, 3), m as u32 + 1, g, today)),
        )
    }
    for c in NUM.captures_iter(t) {
        // "3.5" is a number and "10.30" a time: without the year it takes the slash or the German full stop at the end.
        let year = number(&c, 5);
        if year.is_none() && &c[2] == "." && !c[0].ends_with('.') {
            continue;
        }
        if c.get(4).is_some_and(|x| x.as_str() != &c[2]) {
            continue;
        }
        put(&c, number(&c, 1).zip(number(&c, 3)).and_then(|(g, m)| date(year, m, g, today)));
    }
    for c in SOON.captures_iter(t) {
        let q = c[1].to_lowercase();
        // "Guten Morgen" is a greeting, and so is "good morning" in the other languages.
        if q == "morgen" && t[..c.get(0).expect("tutto").start()].trim_end().to_lowercase().ends_with("guten") {
            continue;
        }
        put(
            &c,
            Some(
                today
                    + Duration::days(match q.as_str() {
                        "dopodomani" | "übermorgen" | "day after tomorrow" => 2,
                        "domani" | "tomorrow" | "morgen" => 1,
                        _ => 0,
                    }),
            ),
        );
    }
    // "giovedì 7 gennaio" is one day only, and the date says which one better than the name.
    let dates: Vec<(usize, usize)> = l.iter().map(|x| (x.0, x.1)).collect();
    let mut put = |c: &Captures, d: Option<NaiveDate>| {
        if let Some(d) = d {
            let m = c.get(0).expect("tutto");
            if !dates.iter().any(|(a, b)| m.start() < b + 5 && *a < m.end() + 8) {
                l.push((m.start(), m.end(), d))
            }
        }
    };
    for c in WEEK.captures_iter(t) {
        put(
            &c,
            position_of(&DAYS, &c[1]).map(|g| {
                today + Duration::days((g as i64 - today.weekday().num_days_from_monday() as i64 - 1).rem_euclid(7) + 1)
            }),
        )
    }
    l.sort_unstable();
    l
}
/// Times: beginning, and end if there is one.
fn hours(t: &str) -> Vec<(usize, NaiveTime, Option<NaiveTime>)> {
    // Either with the minutes, or with a word that says it's a time.
    static R: LazyLock<Regex> = LazyLock::new(|| {
        regex(
            r"(?i)(?P<prima>\b(?:alle|ore|dalle|h|at|from|um|von|ab)\s+(?:le\s+|ore\s+)?)?\b(?P<o>\d{1,2})(?:[:.](?P<m>[0-5]\d))?\s*(?P<ap>am|pm|a\.m\.|p\.m\.|uhr)?(?:\s*(?:-|–|—|alle|to|until|bis|e le|till)\s*(?:le\s+|ore\s+)?(?P<o2>\d{1,2})(?:[:.](?P<m2>[0-5]\d))?\s*(?P<ap2>am|pm|a\.m\.|p\.m\.|uhr)?)?(?:\b|$)",
        )
    });
    let clock_time = |o: u32, m: u32, ap: Option<&str>| {
        let ap = ap.unwrap_or("").to_lowercase();
        let o = if ap.starts_with('p') && o < 12 {
            o + 12
        } else if ap.starts_with('a') && o == 12 {
            0
        } else {
            o
        };
        NaiveTime::from_hms_opt(o, m, 0)
    };
    R.captures_iter(t)
        .filter_map(|c| {
            let g = |k: &str| c.name(k).map(|x| x.as_str());
            let n = |k: &str| g(k).and_then(|x| x.parse::<u32>().ok());
            // "3.50" alone may be a price: the full stop needs a word that says it's a time.
            let point = c[0].contains('.') && !c[0].contains(':');
            if g("prima").is_none() && g("ap").is_none() && g("ap2").is_none() && (g("m").is_none() || point) {
                return None;
            }
            let from = clock_time(
                n("o")?,
                n("m").unwrap_or(0),
                g("ap").filter(|x| !x.eq_ignore_ascii_case("uhr")).or(g("ap2")),
            )?;
            let a = n("o2").and_then(|o| clock_time(o, n("m2").unwrap_or(0), g("ap2"))).filter(|a| *a > from);
            Some((c.get(0)?.start(), from, a))
        })
        .collect()
}
fn place(t: &str) -> String {
    static R: LazyLock<Regex> = LazyLock::new(|| {
        regex(
            r"(?im)^[\s*•-]*(?:luogo|dove|indirizzo|presso|location|where|address|place|ort|wo|adresse|treffpunkt)\s*:[ \t]*(\S.{2,200})$",
        )
    });
    R.captures(t).map(|c| c[1].trim().trim_matches('*').trim().to_string()).unwrap_or_default()
}
fn title(subject: &str) -> String {
    static R: LazyLock<Regex> =
        LazyLock::new(|| regex(r"(?i)^(?:\s*(?:re|r|i|fwd?|wg|aw|inoltro)\s*(?:\[\d+\])?\s*:)+\s*"));
    R.replace(subject.trim(), "").trim().chars().take(300).collect()
}
/// `when`: when the message was written, in the reader's time zone.
pub fn suggest(subject: &str, text: &str, when: NaiveDateTime, tz: chrono_tz::Tz) -> Suggestion {
    let cut_at = |s: &str, n: usize| s.chars().take(n).collect::<String>();
    // What is quoted below belongs to older messages.
    let body: String = text.lines().take_while(|r| !r.trim_start().starts_with('>')).collect::<Vec<_>>().join("\n");
    let everything = cut_at(&format!("{subject}\n{body}"), MAX_READ);
    let (today, l, o) = (when.date(), days(&everything, when.date()), hours(&everything));
    // The time is after the day, or right before it: "alle 15 di giovedì".
    // With another day in between, it's the time of that one.
    let in_between = |a: usize, b: usize| l.iter().any(|x| x.0 >= a && x.1 <= b);
    let time_of = |a: usize, b: usize| {
        o.iter()
            .filter(|x| !(if x.0 >= b { in_between(b, x.0) } else { in_between(x.0, a) }))
            .filter(|x| !(x.0 >= a && x.0 < b))
            .filter(|x| x.0 >= b && x.0 - b <= NEAR || x.0 < a && a - x.0 <= 25)
            .min_by_key(|x| if x.0 >= b { x.0 - b } else { a - x.0 })
    };
    let future: Vec<_> = l.iter().filter(|x| x.2 >= today).collect();
    let chosen = future
        .iter()
        .find_map(|x| time_of(x.0, x.1).map(|h| (x.2, Some(h))))
        .or_else(|| future.first().map(|x| (x.2, None)));
    let iso = |d: NaiveDateTime| {
        tz.from_local_datetime(&d).earliest().map_or_else(String::new, |x| crate::types::iso(x.timestamp_millis()))
    };
    let (start, end, all_day) = match chosen {
        Some((d, Some((_, from, a)))) => {
            let i = d.and_time(*from);
            (iso(i), iso(a.map_or(i + Duration::hours(1), |a| d.and_time(a))), false)
        }
        Some((d, None)) => (d.to_string(), (d + Duration::days(1)).to_string(), true),
        None => Default::default(),
    };
    let mut description = cut_at(body.trim(), MAX_NOTE);
    // The meeting's address must be there even if it was further down.
    if let Some(r) = calendar::meeting(text).filter(|r| !description.contains(r)) {
        description = format!("{r}\n\n{description}")
    }
    Suggestion { title: title(subject), start, end, all_day, location: place(&body), description }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(subject: &str, text: &str) -> Suggestion {
        suggest(
            subject,
            text,
            NaiveDate::from_ymd_opt(2026, 12, 28).unwrap().and_hms_opt(9, 0, 0).unwrap(),
            chrono_tz::Europe::Berlin,
        )
    }
    #[test]
    fn in_the_three_languages() {
        for (t, start, end) in [
            (
                "Ci vediamo giovedì 7 gennaio alle 15:30 in studio.",
                "2027-01-07T14:30:00.000Z",
                "2027-01-07T15:30:00.000Z",
            ),
            ("La visita è il 12/01/2027 dalle 9 alle 10.30.", "2027-01-12T08:00:00.000Z", "2027-01-12T09:30:00.000Z"),
            ("Il 3 febbraio ore 18", "2027-02-03T17:00:00.000Z", "2027-02-03T18:00:00.000Z"),
            ("Alle 15 di domani, va bene?", "2026-12-29T14:00:00.000Z", "2026-12-29T15:00:00.000Z"),
            (
                "Let's meet on January 14th, 2027 from 3 pm to 4 pm",
                "2027-01-14T14:00:00.000Z",
                "2027-01-14T15:00:00.000Z",
            ),
            ("Tomorrow at 10:15 works", "2026-12-29T09:15:00.000Z", "2026-12-29T10:15:00.000Z"),
            ("Ihr Termin am 15.01.2027 um 8 Uhr", "2027-01-15T07:00:00.000Z", "2027-01-15T08:00:00.000Z"),
            ("Termin: 20. Januar 2027, 14:00 – 15:30 Uhr", "2027-01-20T13:00:00.000Z", "2027-01-20T14:30:00.000Z"),
            ("Guten Morgen, am Freitag um 11 Uhr?", "2027-01-01T10:00:00.000Z", "2027-01-01T11:00:00.000Z"),
        ] {
            let x = p("Prova", t);
            assert_eq!((&*x.start, &*x.end, x.all_day), (start, end, false), "{t}")
        }
        let x = p("Re: Fwd: Gita", "Partiamo il 5 maggio, porta l'acqua.");
        assert_eq!((&*x.title, &*x.start, &*x.end, x.all_day), ("Gita", "2027-05-05", "2027-05-06", true));
    }
    #[test]
    fn nothing_is_invented() {
        for t in ["Costa 3.50 euro, versione 10.4", "Telefono 089 123456", "Grazie mille!", "Era il 2 marzo 2019", ""] {
            let x = p("Ciao", t);
            assert_eq!((&*x.start, &*x.end), ("", ""), "{t}")
        }
        // What is quoted is about something else.
        assert_eq!(p("Ok", "Perfetto\n> ci vediamo il 9 gennaio alle 10").start, "");
        // The first future day with a time wins over one without.
        assert_eq!(
            p("x", "Entro il 30 dicembre rispondi. L'incontro è l'8 gennaio 2027 alle 10:00").start,
            "2027-01-08T09:00:00.000Z"
        );
    }
    #[test]
    fn place_and_meeting() {
        let x = p(
            "Colloquio",
            &format!(
                "Luogo: Via Roma 1, Milano\nQuando: 9 gennaio 2027, 10:00\n{}\nhttps://teams.microsoft.com/l/meetup-join/19%3ameeting_x",
                "riga\n".repeat(600)
            ),
        );
        assert_eq!(x.location, "Via Roma 1, Milano");
        assert!(x.description.starts_with("https://teams.microsoft.com/l/meetup-join/19%3ameeting_x"));
    }
}
