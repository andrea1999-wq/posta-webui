//! The iCalendar format: reads events, expands recurrences, creates and edits. No network here.
//! Edits only touch what changed: the rest of the event stays as the other program wrote it.
use crate::{
    crypto,
    error::{AppError, Outcome},
    types::*,
};
use calcard::{
    Entry, Parser,
    common::{PartialDateTime, timezone::Tz},
    icalendar::{
        ICalendar, ICalendarComponent, ICalendarComponentType as Kind, ICalendarEntry, ICalendarFrequency,
        ICalendarMethod, ICalendarParameterName as N, ICalendarParameterValue as PV,
        ICalendarParticipationStatus as Status, ICalendarProperty as P, ICalendarStatus, ICalendarValue as V,
        dates::TimeOrDelta,
    },
};
use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, TimeDelta, TimeZone, Timelike};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    sync::LazyLock,
    time::{Duration, Instant},
};

mod edit;
mod expand;
mod invitations;
mod received;
#[cfg(test)]
mod tests;
mod write;

pub use edit::*;
pub use expand::*;
pub use invitations::*;
pub use received::*;
pub use write::*;

/// How many times at most an event repeats before we stop counting (over fifty years, every day).
const MAX_REPETITIONS: usize = 20_000;
pub const MAX_EVENTS: usize = 5000;
const TIME_LIMIT: Duration = Duration::from_secs(8);

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub uid: String,
    pub title: String,
    /// ISO time in UTC, or just the date if it lasts all day (the end is the day after the last).
    pub start: String,
    pub end: String,
    pub all_day: bool,
    pub location: String,
    pub description: String,
    pub tentative: bool,
    /// Belongs to a repeating series.
    pub recurring: bool,
    /// How often, if it's one of the repetitions that can be chosen here; otherwise "custom".
    pub repeat: Option<&'static str>,
    pub repeat_until: Option<String>,
    /// It's an occurrence changed by hand: tells which one it was originally.
    pub recurrence_id: Option<String>,
    pub organizer: Option<String>,
    pub attendees: Vec<String>,
    /// The people invited, and what they answered.
    pub guests: Vec<Invited>,
    /// How many minutes before to warn; less than zero after the start (an all-day event starts at midnight: -540 is nine o'clock).
    pub reminders: Vec<i64>,
    /// Where to press to join the online meeting.
    pub join: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Invited {
    pub address: String,
    pub name: String,
    /** "accepted", "declined", "tentative" or "waiting". */
    pub state: &'static str,
}
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}
impl Repeat {
    fn name(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
            Self::Yearly => "yearly",
        }
    }
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct New {
    pub title: String,
    pub start: String,
    pub end: String,
    #[serde(default)]
    pub all_day: bool,
    /// Time zone of the person writing ("Europe/Berlin").
    pub tz: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub description: String,
    pub repeat: Option<Repeat>,
    /** Last day of the repetition. */
    pub repeat_until: Option<String>,
    /// Editing an existing event: the repetition written here applies, "never" included. Without it, it keeps the one it has.
    #[serde(default)]
    pub change_repeat: bool,
    /// Without it an existing event keeps its own.
    #[serde(default)]
    pub reminders: Option<Vec<i64>>,
    /// Whoever is invited ("Anna <anna@example.com>"). Without it an existing event keeps its own.
    #[serde(default)]
    pub guests: Option<Vec<String>>,
    /// The mailbox the invitations leave from.
    #[serde(default)]
    pub from: Option<String>,
    /// Who invites and who is invited, filled in by `scheduling/`.
    #[serde(skip)]
    pub invite: Option<Invite>,
}
/// `our_own`: the invitations are sent by Posta, not by the calendar service.
#[derive(Clone, Debug)]
pub struct Invite {
    pub from: MailAddress,
    pub a: Vec<MailAddress>,
    pub our_own: bool,
}
pub const MAX_GUESTS: usize = 50;
const MAX_REMINDERS: usize = 5;
/// Four weeks before, up to the end of the day it starts.
const ADVANCE: std::ops::RangeInclusive<i64> = -1440..=40_320;
pub fn valid_reminders(l: &[i64]) -> bool {
    l.len() <= MAX_REMINDERS && l.iter().all(|n| ADVANCE.contains(n))
}

fn no<T>(m: &str) -> Outcome<T> {
    Err(AppError::Data(m.into()))
}
pub fn zone(s: &str) -> Outcome<chrono_tz::Tz> {
    s.parse().map_err(|_| AppError::Data(tr!("Fuso orario non valido")))
}
fn date(s: &str) -> Outcome<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .ok()
        .filter(|d| (1900..2200).contains(&d.year()))
        .ok_or_else(|| AppError::Data(tr!("Data non valida")))
}
fn instant(s: &str) -> Outcome<DateTime<chrono::Utc>> {
    from_iso(s)
        .and_then(DateTime::from_timestamp_millis)
        .filter(|d| (1900..2200).contains(&d.year()))
        .ok_or_else(|| AppError::Data(tr!("Data e ora non valide")))
}
/// A moment given by the browser: "2026-12-22" or an ISO time.
fn moment(s: &str, tz: Tz) -> Outcome<NaiveDateTime> {
    if s.len() == 10 {
        Ok(date(s)?.and_hms_opt(0, 0, 0).expect("mezzanotte"))
    } else {
        Ok(instant(s)?.with_timezone(&tz).naive_local())
    }
}

fn read(text: &str) -> Outcome<Vec<ICalendar>> {
    let (mut p, mut l, mut crooked) = (Parser::new(text), vec![], 0);
    loop {
        match p.entry() {
            Entry::ICalendar(c) => l.push(c),
            Entry::Eof => break,
            _ => {
                crooked += 1;
                if crooked > 1000 {
                    break;
                }
            }
        }
    }
    if l.is_empty() {
        return Err(AppError::Server(tr!("non è un calendario")));
    }
    Ok(l)
}
fn text(c: &ICalendarComponent, p: P) -> String {
    c.property(&p)
        .and_then(|e| e.values.first())
        .and_then(|v| v.as_text())
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect()
}
fn when(c: &ICalendarComponent, p: P) -> Option<(&PartialDateTime, Option<&str>)> {
    let e = c.property(&p)?;
    Some((e.values.first()?.as_partial_date_time()?, e.tz_id()))
}
fn all_day(c: &ICalendarComponent) -> bool {
    when(c, P::Dtstart).is_some_and(|(d, _)| d.hour.is_none())
}
fn partial(d: NaiveDateTime) -> PartialDateTime {
    PartialDateTime {
        year: Some(d.year() as u16),
        month: Some(d.month() as u8),
        day: Some(d.day() as u8),
        hour: Some(d.hour() as u8),
        minute: Some(d.minute() as u8),
        second: Some(d.second() as u8),
        tz_hour: None,
        tz_minute: None,
        tz_minus: false,
    }
}
/// The time zone a time is written in: the given one, UTC if it ends with Z, otherwise the viewer's.
fn zone_of(cal: &ICalendar, q: Option<(&PartialDateTime, Option<&str>)>, viewer_tz: Tz) -> Tz {
    let Some((d, z)) = q else { return viewer_tz };
    if let Some(t) = d.to_date_time().and_then(|d| d.tz()) {
        return t;
    }
    cal.build_tz_resolver().with_default(viewer_tz).resolve_or_default(z)
}
fn write_when(d: NaiveDateTime, day: bool, tz: Tz) -> String {
    if day {
        return d.date().format("%Y-%m-%d").to_string();
    }
    let u =
        tz.from_local_datetime(&d).earliest().map_or_else(|| d.and_utc().timestamp_millis(), |x| x.timestamp_millis());
    iso(u)
}
fn person(e: &ICalendarEntry) -> Option<String> {
    let i = e.calendar_address()?.trim().to_string();
    Some(i.chars().filter(|c| !c.is_control()).take(320).collect::<String>()).filter(|s| !s.is_empty())
}

fn parameter<'a>(e: &'a ICalendarEntry, n: &N) -> Option<&'a PV> {
    e.params.iter().find(|p| p.name == *n).map(|p| &p.value)
}
fn address_only(s: &str) -> String {
    let s = s.trim();
    s.get(..7).filter(|p| p.eq_ignore_ascii_case("mailto:")).map_or(s, |_| &s[7..]).to_lowercase()
}
fn invited(e: &ICalendarEntry) -> Option<Invited> {
    let name = match parameter(e, &N::Cn) {
        Some(PV::Text(t)) => t.chars().filter(|c| !c.is_control()).take(200).collect(),
        _ => String::new(),
    };
    let state = match parameter(e, &N::Partstat) {
        Some(PV::Partstat(Status::Accepted)) => "accepted",
        Some(PV::Partstat(Status::Declined)) => "declined",
        Some(PV::Partstat(Status::Tentative)) => "tentative",
        _ => "waiting",
    };
    Some(Invited { address: address_only(&person(e)?), name, state })
}
/// Only the notices: what another program does by sound or mail isn't touched.
fn reminders(cal: &ICalendar, c: &ICalendarComponent) -> Vec<i64> {
    let mut l: Vec<i64> = c
        .component_ids
        .iter()
        .filter_map(|k| cal.components.get(*k as usize))
        .filter(|a| a.component_type == Kind::VAlarm && action_text(a))
        .filter_map(|a| {
            let e = a.property(&P::Trigger)?;
            // Counted from the end, or at a fixed time: nothing that can be chosen here.
            if parameter(e, &N::Related).is_some_and(|v| format!("{v:?}").contains("End")) {
                return None;
            }
            match e.values.first()? {
                V::Duration(d) => Some(-d.as_seconds() / 60),
                _ => None,
            }
        })
        .filter(|m| ADVANCE.contains(m))
        .take(MAX_REMINDERS)
        .collect();
    l.sort_unstable();
    l.dedup();
    l
}
/// The address of an online meeting, only of services known for it: elsewhere a link is just a link.
pub fn meeting(text: &str) -> Option<String> {
    static R: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"https://(?:teams\.microsoft\.com/(?:l/meetup-join|meet)/|teams\.live\.com/meet/|meet\.google\.com/[a-z]|(?:[a-z0-9-]+\.)*zoom\.us/(?:j|my|w|s)/|[a-z0-9-]+\.webex\.com/|meet\.jit\.si/|whereby\.com/|(?:app\.)?gotomeeting\.com/|global\.gotomeeting\.com/join/)[^\s<>"'\\\])]+"#).expect("espressione valida")
    });
    R.find(text).map(|m| m.as_str().trim_end_matches(['.', ',', ';']).chars().take(2000).collect())
}
fn meeting_of(c: &ICalendarComponent) -> Option<String> {
    let spoken = c.entries.iter().filter(|e| matches!(&e.name, P::Conference | P::Url) || matches!(&e.name, P::Other(n) if n.eq_ignore_ascii_case("X-GOOGLE-CONFERENCE") || n.eq_ignore_ascii_case("X-MICROSOFT-SKYPETEAMSMEETINGURL")));
    spoken
        .flat_map(|e| &e.values)
        .filter_map(|v| v.as_text())
        .find_map(meeting)
        .or_else(|| meeting(&text(c, P::Location)))
        .or_else(|| meeting(&text(c, P::Description)))
}
