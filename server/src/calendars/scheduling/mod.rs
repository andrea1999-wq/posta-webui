//! Appointments that concern other people too, and the notices before an event starts. The calendar itself is in
//! `caldav/`, its format in `format/`.
use crate::{
    caldav,
    calendar::{self, Invite, New},
    compose, crypto,
    db::event_fingerprint,
    error::{AppError, Outcome},
    hub::{Envelope, Hub},
    language::{self, Language},
    sanitize::escape_text,
    types::*,
};
use chrono::{Datelike, TimeZone, Timelike};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

mod answers;
mod guests;
mod reminders;

// How a time is written.
const MONTHS: [[&str; 12]; 3] = [
    ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"],
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
    ["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.", "Dez."],
];
fn day(d: chrono::NaiveDate) -> String {
    let l = language::current();
    format!(
        "{}{} {} {}",
        d.day(),
        if l == Language::De { "." } else { "" },
        MONTHS[l as usize][d.month0() as usize],
        d.year()
    )
}
/// "28 dic 2026, 15:00 – 16:00"
fn describe_period(start: &str, end: &str, tz: chrono_tz::Tz) -> String {
    let local = |s: &str| from_iso(s).and_then(|t| tz.timestamp_millis_opt(t).single());
    match (local(start), local(end)) {
        (Some(i), Some(f)) if start.len() > 10 => {
            let o = |x: &chrono::DateTime<chrono_tz::Tz>| format!("{:02}:{:02}", x.hour(), x.minute());
            if i == f {
                format!("{}, {}", day(i.date_naive()), o(&i))
            } else if i.date_naive() == f.date_naive() {
                format!("{}, {} – {}", day(i.date_naive()), o(&i), o(&f))
            } else {
                format!("{}, {} – {}, {}", day(i.date_naive()), o(&i), day(f.date_naive()), o(&f))
            }
        }
        _ => {
            let g = |s: &str| s.get(..10).and_then(|s| s.parse::<chrono::NaiveDate>().ok());
            match (g(start), g(end).and_then(|d| d.pred_opt())) {
                (Some(a), Some(b)) if a < b => format!("{} – {}", day(a), day(b)),
                (Some(a), _) => day(a),
                _ => String::new(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn how_when_is_written() {
        let tz = chrono_tz::Europe::Berlin;
        for (l, a, b, c) in [
            (Language::It, "28 dic 2026, 15:00 – 16:00", "28 dic 2026", "28 dic 2026 – 30 dic 2026"),
            (Language::En, "28 Dec 2026, 15:00 – 16:00", "28 Dec 2026", "28 Dec 2026 – 30 Dec 2026"),
            (Language::De, "28. Dez. 2026, 15:00 – 16:00", "28. Dez. 2026", "28. Dez. 2026 – 30. Dez. 2026"),
        ] {
            language::sync_scope(l, || {
                assert_eq!(describe_period("2026-12-28T14:00:00.000Z", "2026-12-28T15:00:00.000Z", tz), a);
                assert_eq!(describe_period("2026-12-28", "2026-12-29", tz), b);
                assert_eq!(describe_period("2026-12-28", "2026-12-31", tz), c);
            });
        }
    }
}
