//! The MBOX format: writing it, and reading what Posta and other programs wrote.
use super::{Job, MAX_MESSAGE, names::stated_use};
use crate::types::FolderUse;
use std::{
    collections::{HashMap, HashSet},
    io::{BufRead, Read},
    sync::{LazyLock, atomic::Ordering::Relaxed},
};
use tokio::sync::mpsc;

pub(super) const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
pub(super) const MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
/// A message in the "mboxrd" variant, which can be read back exactly as it was. Read, answered and starred are in the
/// headers Thunderbird, Apple Mail and mutt also know.
pub(super) fn into_mbox(raw: &[u8], flag: &HashSet<String>, arrival: Option<i64>) -> Vec<u8> {
    let t = time::OffsetDateTime::from_unix_timestamp(arrival.unwrap_or(0) / 1000)
        .unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    let has = |f: &str| flag.contains(f);
    let mut o = format!(
        "From - {} {} {:2} {:02}:{:02}:{:02} {:04}\r\nStatus: {}O\r\nX-Status: {}{}{}\r\n",
        DAYS[t.weekday().number_days_from_monday() as usize],
        MONTHS[t.month() as usize - 1],
        t.day(),
        t.hour(),
        t.minute(),
        t.second(),
        t.year(),
        if has("\\seen") { "R" } else { "" },
        if has("\\answered") { "A" } else { "" },
        if has("\\flagged") { "F" } else { "" },
        if has("\\draft") { "T" } else { "" }
    )
    .into_bytes();
    o.reserve(raw.len() + 64);
    for r in raw.split_inclusive(|c| *c == b'\n') {
        if r[r.iter().take_while(|c| **c == b'>').count()..].starts_with(b"From ") {
            o.push(b'>')
        }
        o.extend_from_slice(r);
    }
    if !o.ends_with(b"\n") {
        o.extend_from_slice(b"\r\n")
    }
    o.extend_from_slice(b"\r\n");
    o
}

// ---- reading -------------------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
pub(super) struct Match {
    pub folder: Vec<String>,
    pub flag: String,
    pub when: Option<i64>,
    pub raw: Vec<u8>,
}
pub(super) type Queue = mpsc::Sender<Option<Match>>;

/// `None` in the queue: a message that can't be imported.
pub(super) fn content(mut r: impl BufRead, folder: Vec<String>, eml: bool, l: &Job, tx: &Queue) -> std::io::Result<()> {
    let stop = || std::io::Error::from(std::io::ErrorKind::Interrupted);
    let deliver = |row: &[u8], raw: &mut Vec<u8>, too_much: bool| -> std::io::Result<()> {
        let c = std::mem::take(raw);
        if l.enough.load(Relaxed) {
            return Err(stop());
        }
        let m = if too_much { None } else { message(row, c, &folder) };
        tx.blocking_send(m).map_err(|_| stop())
    };
    // One line at a time, but a line can be longer than any limit: it is read in pieces.
    let (mut raw, mut split_off, mut row) = (vec![], vec![], vec![]);
    let (mut empty, mut too_much, mut line_start, mut inside) = (true, false, true, eml);
    loop {
        row.clear();
        if r.by_ref().take(64 * 1024).read_until(b'\n', &mut row)? == 0 {
            break;
        }
        if !eml && line_start && empty && separator(&row) {
            if inside {
                // The empty line before the separator isn't part of the message.
                if raw.ends_with(b"\r\n\r\n") {
                    raw.truncate(raw.len() - 2)
                }
                deliver(&split_off, &mut raw, too_much)?;
            }
            (split_off, too_much, empty, inside) = (row.clone(), false, false, true);
            continue;
        }
        let whole = row.ends_with(b"\n");
        empty = line_start && matches!(&row[..], b"\n" | b"\r\n");
        if !eml
            && line_start
            && row.starts_with(b">")
            && row[row.iter().take_while(|c| **c == b'>').count()..].starts_with(b"From ")
        {
            row.remove(0);
        }
        // Mail servers want every line to end in CRLF.
        if whole && !row.ends_with(b"\r\n") {
            row.pop();
            row.extend_from_slice(b"\r\n")
        }
        line_start = whole;
        if raw.len() + row.len() > MAX_MESSAGE {
            too_much = true
        }
        if !too_much {
            raw.extend_from_slice(&row)
        }
    }
    if !eml && raw.ends_with(b"\r\n\r\n") {
        raw.truncate(raw.len() - 2)
    }
    if inside && (too_much || !raw.is_empty()) {
        deliver(&split_off, &mut raw, too_much)?
    }
    Ok(())
}
/// "From " also begins ordinary sentences, and not every program marks them: the line must end with a date, or be bare as Thunderbird writes it.
pub(super) fn separator(r: &[u8]) -> bool {
    static DATA: LazyLock<regex::bytes::Regex> = LazyLock::new(|| {
        regex::bytes::Regex::new(r"^From (?:-?\s*$|.*\b(?:Mon|Tue|Wed|Thu|Fri|Sat|Sun),?\s.*\d\d?:\d\d.*\b\d{4}\b)")
            .expect("espressione")
    });
    r.starts_with(b"From ") && DATA.is_match(r)
}
pub(super) fn separator_date(r: &[u8]) -> Option<i64> {
    let s = std::str::from_utf8(r).ok()?;
    let p: Vec<&str> = s.split_whitespace().collect();
    let m = p.iter().position(|x| MONTHS.contains(x))?;
    let time_parts: Vec<u8> = p.get(m + 2)?.split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let year = p[m + 3..].iter().find_map(|x| (x.len() == 4).then(|| x.parse::<i32>().ok()).flatten())?;
    let month = time::Month::try_from(MONTHS.iter().position(|x| *x == p[m])? as u8 + 1).ok()?;
    let offset = p[m + 3..]
        .iter()
        .find_map(|x| {
            let n: i64 = x.strip_prefix(['+', '-']).filter(|n| n.len() == 4)?.parse().ok()?;
            let s = n / 100 * 3600 + n % 100 * 60;
            Some(if x.starts_with('-') { -s } else { s })
        })
        .unwrap_or(0);
    let d = time::Date::from_calendar_date(year, month, p.get(m + 1)?.parse().ok()?)
        .ok()?
        .with_hms(*time_parts.first()?, *time_parts.get(1)?, time_parts.get(2).copied().unwrap_or(0))
        .ok()?
        .assume_utc()
        .unix_timestamp()
        - offset;
    (d > 0).then_some(d * 1000)
}
pub(super) fn message(split_off: &[u8], raw: Vec<u8>, folder: &[String]) -> Option<Match> {
    // Headers other programs keep in the file only: they say if it was read, and aren't part of the message.
    let end = raw.windows(4).position(|x| x == b"\r\n\r\n").map_or(raw.len(), |i| i + 2);
    let (mut dropped, mut marks) = (vec![], HashMap::<String, String>::new());
    let mut i = 0;
    let mut dropping = false;
    let mut name = String::new();
    let mut headers = false;
    while i < end {
        let j = raw[i..end].iter().position(|c| *c == b'\n').map_or(end, |n| i + n + 1);
        let r = &raw[i..j];
        if r.starts_with(b" ") || r.starts_with(b"\t") {
            if let Some(v) = marks.get_mut(&name) {
                v.push_str(&String::from_utf8_lossy(r))
            }
        } else {
            let colon = r.iter().position(|c| *c == b':');
            name = colon.map(|d| String::from_utf8_lossy(&r[..d]).trim().to_lowercase()).unwrap_or_default();
            headers |= colon.is_some_and(|d| d > 0 && r[..d].iter().all(|c| c.is_ascii_graphic()));
            dropping = matches!(
                name.as_str(),
                "status" | "x-status" | "x-mozilla-status" | "x-mozilla-status2" | "x-mozilla-keys"
            );
            if dropping || name == "x-gmail-labels" {
                marks
                    .entry(name.clone())
                    .or_default()
                    .push_str(&String::from_utf8_lossy(&r[colon.map_or(0, |d| d + 1)..]))
            }
        }
        if dropping {
            dropped.push(i..j)
        }
        i = j;
    }
    if !headers {
        return None;
    }
    let mut cleaned = Vec::with_capacity(raw.len());
    let mut from = 0;
    for v in dropped {
        cleaned.extend_from_slice(&raw[from..v.start]);
        from = v.end
    }
    cleaned.extend_from_slice(&raw[from..]);

    let of = |k: &str| marks.get(k).map(|s| s.trim().to_string());
    let (state, x) = (of("status"), of("x-status").unwrap_or_default());
    let mozilla = of("x-mozilla-status").and_then(|s| u32::from_str_radix(&s, 16).ok());
    // Google writes the labels in the user's language, sometimes encoded.
    let labels: Vec<String> = of("x-gmail-labels")
        .map(|s| {
            mail_parser::MessageParser::default()
                .parse(format!("Subject: {s}\r\n\r\n").as_bytes())
                .and_then(|m| m.subject().map(String::from))
                .unwrap_or(s)
                .split(',')
                .map(|e| e.trim().trim_matches('"').to_lowercase())
                .collect()
        })
        .unwrap_or_default();
    let has = |l: &[&str]| labels.iter().any(|e| l.contains(&e.as_str()));
    // Without news of it, read: a thousand old messages to read would help nobody.
    let seen = if let Some(s) = &state {
        s.contains('R')
    } else if let Some(m) = mozilla {
        m & 1 != 0
    } else {
        !has(&["unread", "non letti", "da leggere", "ungelesen"])
    };
    let m = mozilla.unwrap_or(0);
    let mut flag = vec![];
    if seen {
        flag.push("\\Seen")
    }
    if x.contains('A') || m & 2 != 0 {
        flag.push("\\Answered")
    }
    if x.contains('F') || m & 4 != 0 || has(&["starred", "speciali", "markiert"]) {
        flag.push("\\Flagged")
    }
    if x.contains('T') {
        flag.push("\\Draft")
    }
    let when = separator_date(split_off).or_else(|| {
        mail_parser::MessageParser::default()
            .parse_headers(&cleaned[..])?
            .date()
            .map(|d| d.to_timestamp() * 1000)
            .filter(|t| *t > 0)
    });
    // Google's single file holds every folder: where each message was is in the labels.
    let folder = [FolderUse::Trash, FolderUse::Junk, FolderUse::Drafts, FolderUse::Sent, FolderUse::Inbox]
        .into_iter()
        .find(|u| labels.iter().any(|e| stated_use(e) == Some(*u)))
        .map(|u| {
            vec![
                match u {
                    FolderUse::Trash => "Trash",
                    FolderUse::Junk => "Junk",
                    FolderUse::Drafts => "Drafts",
                    FolderUse::Sent => "Sent",
                    _ => "Inbox",
                }
                .to_string(),
            ]
        })
        .unwrap_or_else(|| folder.to_vec());
    Some(Match { folder, flag: flag.join(" "), when, raw: cleaned })
}
/// Tells one message from another: the Message-ID, or who, when and what about.
pub(super) fn fingerprint(raw: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    match mail_parser::MessageParser::default().parse_headers(raw) {
        Some(m) => match m.message_id().filter(|i| !i.is_empty()) {
            Some(i) => i.trim().hash(&mut h),
            None => (
                m.date().map(|d| d.to_timestamp()),
                m.subject().map(str::trim),
                m.from().and_then(|f| f.first()).and_then(|f| f.address()).map(str::to_lowercase),
            )
                .hash(&mut h),
        },
        None => raw.hash(&mut h),
    }
    h.finish()
}
