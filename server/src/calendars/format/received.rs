//! The events of an .ics received by mail: what it says, and how it enters a calendar.
use super::*;

/// How many different events at most a file received by mail can bring.
pub const MAX_INVITES: usize = 50;
/// The largest .ics that is read; with only events and no attachments a few kilobytes are the norm.
pub(super) const MAX_INVITE: usize = 2 * 1024 * 1024;
/// An event of an .ics received by mail.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ReceivedInvite {
    #[serde(flatten)]
    pub event: Event,
    /** Whoever invited takes it back. */
    pub cancelled: bool,
    /// They expect an answer: it's an invitation, not an event sent just to know.
    pub asks: bool,
    /// It isn't an invitation but someone's answer to ours.
    pub reply: Option<Invited>,
}

/// An attachment with events in it.
pub fn e_ics(kind: &str, name: &str) -> bool {
    matches!(kind, "text/calendar" | "application/ics") || name.to_lowercase().ends_with(".ics")
}
pub(super) fn uid_of(c: &ICalendarComponent) -> String {
    let u = c.uid().unwrap_or("").trim();
    // Without one of its own it gets a name that is always the same, so it's recognised the second time.
    if !u.is_empty() && u.len() <= 500 && !u.contains(char::is_control) {
        u.into()
    } else {
        crypto::sha256_hex(
            c.entries
                .iter()
                .filter(|e| matches!(e.name, P::Summary | P::Dtstart | P::Uid))
                .map(|e| format!("{e:?}"))
                .collect::<String>()
                .as_bytes(),
        )[..32]
            .into()
    }
}
pub(super) fn cancelled(cal: &ICalendar, c: &ICalendarComponent) -> bool {
    c.status() == Some(&ICalendarStatus::Cancelled)
        || cal
            .components
            .iter()
            .filter(|c| c.component_type == Kind::VCalendar)
            .flat_map(|c| c.properties(&P::Method))
            .flat_map(|e| &e.values)
            .any(|v| match v {
                V::Method(m) => *m == calcard::icalendar::ICalendarMethod::Cancel,
                v => v.as_text().is_some_and(|t| t.eq_ignore_ascii_case("CANCEL")),
            })
}
pub(super) fn method(cal: &ICalendar) -> Option<ICalendarMethod> {
    cal.components
        .iter()
        .filter(|c| c.component_type == Kind::VCalendar)
        .flat_map(|c| c.properties(&P::Method))
        .flat_map(|e| &e.values)
        .find_map(|v| match v {
            V::Method(m) => Some(m.clone()),
            v => match v.as_text()?.to_uppercase().as_str() {
                "REQUEST" => Some(ICalendarMethod::Request),
                "REPLY" => Some(ICalendarMethod::Reply),
                "CANCEL" => Some(ICalendarMethod::Cancel),
                _ => None,
            },
        })
}
/// Copies a component with what it has inside (one level: time zone rules and alarms).
pub(super) fn copy(from: &ICalendar, c: &ICalendarComponent, a: &mut ICalendar) {
    let mut new = ICalendarComponent { component_ids: vec![], ..c.clone() };
    for f in c
        .component_ids
        .iter()
        .filter_map(|k| from.components.get(*k as usize))
        .filter(|f| matches!(f.component_type, Kind::Standard | Kind::Daylight | Kind::VAlarm))
        .take(500)
    {
        // Of the alarms only those that show a notice: another person's mustn't send mail.
        if f.component_type == Kind::VAlarm && !action_text(f) {
            continue;
        }
        a.components.push(ICalendarComponent { component_ids: vec![], ..f.clone() });
        new.component_ids.push(a.components.len() as u32 - 1);
    }
    a.components.push(new);
    let k = a.components.len() as u32 - 1;
    a.components[0].component_ids.push(k);
}
pub(super) fn action_text(c: &ICalendarComponent) -> bool {
    let mut o = String::new();
    let _ = std::fmt::Write::write_fmt(&mut o, format_args!("{:?}", c.property(&P::Action).map(|e| &e.values)));
    o.to_lowercase().contains("display")
}
pub(super) fn empty() -> Outcome<ICalendar> {
    open("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Posta//IT\r\nEND:VCALENDAR\r\n")
}
pub(super) fn zones(from: &ICalendar, a: &mut ICalendar) {
    let any_present: Vec<String> = a.timezones().map(|z| text(z, P::Tzid)).collect();
    for z in from.timezones().filter(|z| !any_present.contains(&text(z, P::Tzid))).take(50) {
        copy(from, z, a)
    }
}
/// The events of the .ics, each with its components: the main one first.
pub(super) fn groups(content: &str) -> Outcome<Vec<(String, ICalendar, Vec<ICalendarComponent>)>> {
    if content.len() > MAX_INVITE {
        return no(&tr!("Questo invito è troppo grande"));
    }
    let mut l: Vec<(String, ICalendar, Vec<ICalendarComponent>)> = vec![];
    for cal in read(content).map_err(|_| AppError::Data(tr!("In questo file non c'è un appuntamento")))? {
        for c in cal.components.iter().filter(|c| c.component_type == Kind::VEvent && when(c, P::Dtstart).is_some()) {
            let u = uid_of(c);
            let full = l.len() >= MAX_INVITES;
            match l.iter_mut().find(|x| x.0 == u) {
                Some(x) if c.has_property(&P::RecurrenceId) => x.2.push(c.clone()),
                Some(x) => x.2.insert(0, c.clone()),
                None if full => {
                    return no(&tr!(
                        "In questo file ci sono più di {0} appuntamenti: aprilo con un'altra app",
                        MAX_INVITES
                    ));
                }
                None => l.push((u, cal.clone(), vec![c.clone()])),
            }
        }
    }
    if l.is_empty() {
        return no(&tr!("In questo file non c'è un appuntamento"));
    }
    Ok(l)
}
/// What the .ics says, to show it before touching any calendar. Of a series, the first time.
pub fn invites(content: &str, tz: &str) -> Outcome<Vec<ReceivedInvite>> {
    let viewer_tz = zone(tz)?;
    let mut out = vec![];
    for (uid, cal, parts) in groups(content)? {
        let c = &parts[0];
        let mut only = empty()?;
        zones(&cal, &mut only);
        let mut single = c.clone();
        single
            .entries
            .retain(|e| !matches!(e.name, P::Rrule | P::Rdate | P::Exdate | P::RecurrenceId | P::Status | P::Sequence));
        copy(&cal, &single, &mut only);
        let Some(mut e) = expand(&only.to_string(), -62_000_000_000, 250_000_000_000, viewer_tz)?.into_iter().next()
        else {
            continue;
        };
        e.uid = uid;
        e.tentative = c.status() == Some(&ICalendarStatus::Tentative);
        e.recurring = c.is_recurrent();
        if c.is_recurrent() {
            let (r, u) = rule(c, zone_of(&cal, when(c, P::Dtstart), viewer_tz.into()));
            (e.repeat, e.repeat_until) = (Some(r), u.map(|d| d.to_string()))
        }
        let m = method(&cal);
        let reply = if m == Some(ICalendarMethod::Reply) { e.guests.first().cloned() } else { None };
        out.push(ReceivedInvite {
            cancelled: reply.is_none() && cancelled(&cal, c),
            asks: m == Some(ICalendarMethod::Request) && e.organizer.is_some() && !cancelled(&cal, c),
            reply,
            event: e,
        });
    }
    if out.is_empty() {
        return no(&tr!("In questo file non c'è un appuntamento"));
    }
    Ok(out)
}
/// Whether two versions of an event say the same things: only the number and the time of the change may differ.
pub fn same_content(a: &str, b: &str) -> bool {
    let rows = |t: &str| -> Option<Vec<String>> {
        let t = finish(open(t).ok()?).replace("\r\n ", "").replace("\r\n\t", "");
        let mut l: Vec<_> = t
            .lines()
            .filter(|r| !["SEQUENCE:", "DTSTAMP:", "LAST-MODIFIED:"].iter().any(|x| r.starts_with(x)))
            .map(String::from)
            .collect();
        l.sort_unstable();
        Some(l)
    };
    rows(a).is_some_and(|x| Some(x) == rows(b))
}
/// The content to save for the event `uid` of the .ics, starting from the one already in the calendar if there is one.
/// `None`: it was cancelled, there is nothing left to keep. Organizer and guests are not copied: with them the calendar
/// service could write to everyone.
/// `maybe`: they said "maybe".
pub fn accept(content: &str, uid: &str, existing: Option<&str>, tz: &str, maybe: bool) -> Outcome<Option<String>> {
    let viewer_tz: Tz = zone(tz)?.into();
    let (_, from, parts) = groups(content)?
        .into_iter()
        .find(|x| x.0 == uid)
        .ok_or_else(|| AppError::Missing(tr!("L'evento non c'è più")))?;
    let mut cal = match existing {
        Some(t) => open(t)?,
        None => empty()?,
    };
    zones(&from, &mut cal);
    let mut placed = 0;
    for c in &parts {
        let rid = when(c, P::RecurrenceId).and_then(|q| {
            let t = zone_of(&from, Some(q), viewer_tz);
            Some(write_when(q.0.to_date_time_with_tz(t)?.with_timezone(&t).naive_local(), q.0.hour.is_none(), t))
        });
        let already = if existing.is_some() { find(&cal, rid.as_deref(), viewer_tz).ok() } else { None };
        if cancelled(&from, c) {
            let Some(r) = rid else { return Ok(None) };
            if existing.is_none() {
                continue;
            }
            cal = open(&remove_single(&finish(cal), already.map(|_| r.as_str()), &r, tz)?)?;
            placed += 1;
            continue;
        }
        let mut new = c.clone();
        new.entries.retain(|e| !matches!(e.name, P::Organizer | P::Attendee | P::Attach | P::RequestStatus | P::Uid));
        if maybe {
            replace_properties(&mut new, &[P::Status], "STATUS:TENTATIVE\r\n")?
        }
        placed += 1;
        let Some(k) = already else {
            new.entries.extend(property(&format!("UID:{}\r\n", escape_text(uid)))?);
            if !new.has_property(&P::Dtstamp) {
                new.entries.extend(property(&format!("DTSTAMP:{}\r\n", utc_time()))?)
            }
            copy(&from, &new, &mut cal);
            continue;
        };
        // Alarms, guests and whatever else was added in the calendar stay.
        let number = |c: &ICalendarComponent| {
            c.property(&P::Sequence)
                .and_then(|e| e.values.first())
                .and_then(|v| v.as_integer())
                .unwrap_or(0)
                .clamp(0, 1_000_000)
        };
        let n = number(&new).max(number(&cal.components[k]) + 1);
        new.entries.retain(|e| !VERSION.contains(&e.name) && e.name != P::Created);
        let old = &mut cal.components[k];
        old.entries.retain(|e| {
            ![
                P::Summary,
                P::Location,
                P::Description,
                P::Dtstart,
                P::Dtend,
                P::Duration,
                P::Rrule,
                P::Rdate,
                P::Exdate,
                P::Status,
            ]
            .contains(&e.name)
                && !new.entries.iter().any(|x| x.name == e.name)
        });
        old.entries.extend(new.entries);
        replace_properties(
            old,
            &VERSION,
            &format!("SEQUENCE:{n}\r\nDTSTAMP:{0}\r\nLAST-MODIFIED:{0}\r\n", utc_time()),
        )?;
    }
    Ok((placed > 0).then(|| finish(cal)))
}
