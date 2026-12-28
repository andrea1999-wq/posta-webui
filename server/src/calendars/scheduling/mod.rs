//! Appointments that concern other people too, and the notices before an event starts. The calendar itself is in
//! `caldav/`, its format in `format/`.
use crate::{caldav, calendar::{self, Invito, Nuovo}, compose, crypto, db::impronta_evento, error::{Errore, Esito}, hub::{Busta, Centro}, language::{self, Lingua}, sanitize::scappa, types::*};
use chrono::{Datelike, TimeZone, Timelike};
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, sync::Arc, time::{Duration, Instant}};

mod guests;
mod answers;
mod reminders;

// How a time is written.
const MESI: [[&str; 12]; 3] = [["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"], ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"], ["Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.", "Dez."]];
fn giorno(d: chrono::NaiveDate) -> String { let l = language::adesso(); format!("{}{} {} {}", d.day(), if l == Lingua::De { "." } else { "" }, MESI[l as usize][d.month0() as usize], d.year()) }
/// "28 dic 2026, 15:00 – 16:00"
fn quando(start: &str, end: &str, tz: chrono_tz::Tz) -> String {
    let locale = |s: &str| da_iso(s).and_then(|t| tz.timestamp_millis_opt(t).single());
    match (locale(start), locale(end)) {
        (Some(i), Some(f)) if start.len() > 10 => {
            let o = |x: &chrono::DateTime<chrono_tz::Tz>| format!("{:02}:{:02}", x.hour(), x.minute());
            if i == f { format!("{}, {}", giorno(i.date_naive()), o(&i)) } else if i.date_naive() == f.date_naive() { format!("{}, {} – {}", giorno(i.date_naive()), o(&i), o(&f)) } else { format!("{}, {} – {}, {}", giorno(i.date_naive()), o(&i), giorno(f.date_naive()), o(&f)) }
        }
        _ => {
            let g = |s: &str| s.get(..10).and_then(|s| s.parse::<chrono::NaiveDate>().ok());
            match (g(start), g(end).and_then(|d| d.pred_opt())) { (Some(a), Some(b)) if a < b => format!("{} – {}", giorno(a), giorno(b)), (Some(a), _) => giorno(a), _ => String::new() }
        }
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn come_si_scrive_quando() {
        let tz = chrono_tz::Europe::Berlin;
        for (l, a, b, c) in [(Lingua::It, "28 dic 2026, 15:00 – 16:00", "28 dic 2026", "28 dic 2026 – 30 dic 2026"), (Lingua::En, "28 Dec 2026, 15:00 – 16:00", "28 Dec 2026", "28 Dec 2026 – 30 Dec 2026"), (Lingua::De, "28. Dez. 2026, 15:00 – 16:00", "28. Dez. 2026", "28. Dez. 2026 – 30. Dez. 2026")] {
            language::qui(l, || {
                assert_eq!(quando("2026-12-28T14:00:00.000Z", "2026-12-28T15:00:00.000Z", tz), a);
                assert_eq!(quando("2026-12-28", "2026-12-29", tz), b);
                assert_eq!(quando("2026-12-28", "2026-12-31", tz), c);
            });
        }
    }
}
