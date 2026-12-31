//! Changes to an event that already exists: only what changed is touched.
use super::*;

/// The main event, or the occurrence changed by hand given by `rid`.
pub(super) fn find(cal: &ICalendar, rid: Option<&str>, viewer_tz: Tz) -> Outcome<usize> {
    let search =
        rid.map(|r| {
            if r.len() == 10 { date(r).map(|_| r.to_string()) } else { instant(r).map(|x| iso(x.timestamp_millis())) }
        })
        .transpose()?;
    cal.components
        .iter()
        .position(|c| {
            c.component_type == Kind::VEvent
                && match (&search, when(c, P::RecurrenceId)) {
                    (None, None) => true,
                    (Some(r), Some(q)) => {
                        let (t, d) = (zone_of(cal, Some(q), viewer_tz), q.0);
                        d.to_date_time_with_tz(t)
                            .is_some_and(|x| write_when(x.with_timezone(&t).naive_local(), d.hour.is_none(), t) == *r)
                    }
                    _ => false,
                }
        })
        .ok_or_else(|| AppError::Missing(tr!("L'evento non c'è più")))
}
pub(super) fn open(content: &str) -> Outcome<ICalendar> {
    let mut l = read(content)?;
    if l.len() == 1 { Ok(l.remove(0)) } else { Err(AppError::Server(tr!("evento in un formato non previsto"))) }
}
pub(super) fn version(c: &ICalendarComponent) -> String {
    let s = c
        .property(&P::Sequence)
        .and_then(|e| e.values.first())
        .and_then(|v| v.as_integer())
        .unwrap_or(0)
        .clamp(0, 1_000_000);
    format!("SEQUENCE:{}\r\nDTSTAMP:{1}\r\nLAST-MODIFIED:{1}\r\n", s + 1, utc_time())
}
pub(super) const VERSION: [P; 3] = [P::Sequence, P::Dtstamp, P::LastModified];

/// `occurrence`: the start of the occurrence we began from; in a series all of them move the same way.
pub fn modify(content: &str, rid: Option<&str>, occurrence: &str, n: &New) -> Outcome<String> {
    let (tz, i, f) = check(n)?;
    let mut cal = open(content)?;
    let k = find(&cal, rid, tz.into())?;
    let c = &cal.components[k];
    let change = n.change_repeat && rid.is_none();
    let exceptions = c.has_property(&P::Exdate)
        || c.has_property(&P::Rdate)
        || cal.components.iter().any(|x| x.component_type == Kind::VEvent && x.has_property(&P::RecurrenceId));
    // If only the end changes, days changed by hand stay in place; with another rule we wouldn't know where to put them.
    let end_only = change && c.is_recurrent() && n.repeat.is_some_and(|r| rule(c, tz.into()).0 == r.name());
    if change && c.is_recurrent() && !end_only && exceptions {
        return no(&tr!("Questa serie ha giorni cambiati a mano: per ripeterla in un altro modo creane una nuova"));
    }
    let mut replaced = vec![P::Summary, P::Location, P::Description, P::Dtstart, P::Dtend, P::Duration];
    let mut beyond = vec![];
    if change {
        replaced.push(P::Rrule)
    }
    // Whoever chooses "never" keeps the occurrence they were looking at.
    let rows = if c.is_recurrent() && !(change && n.repeat.is_none()) {
        let (d, z) = when(c, P::Dtstart).ok_or_else(|| AppError::Server(tr!("evento senza inizio")))?;
        let own_tz = zone_of(&cal, Some((d, z)), tz.into());
        let day = d.hour.is_none();
        if day != n.all_day {
            return no(&tr!("Per una serie non si può passare da giorno intero a orario: creane una nuova"));
        }
        let (before, after) = (moment(occurrence, own_tz)?, moment(&n.start, own_tz)?);
        let shift = after - before;
        let duration = if day { f - i } else { instant(&n.end)? - instant(&n.start)? };
        if shift != TimeDelta::zero() {
            if exceptions {
                return no(&tr!(
                    "Questa serie ha giorni cambiati a mano: per spostarla usa il calendario in cui è nata"
                ));
            }
            let fixed = c.properties(&P::Rrule).flat_map(|e| &e.values).any(|v| matches!(v, V::RecurrenceRule(r) if !r.byday.is_empty() || !r.bymonthday.is_empty() || !r.bymonth.is_empty() || !r.byhour.is_empty() || !r.byminute.is_empty()));
            if fixed && !change && before.date() != after.date() {
                return no(&tr!("Questa serie ha giorni fissi: puoi cambiarne l'ora, non il giorno"));
            }
        }
        let start = d
            .to_date_time_with_tz(own_tz)
            .ok_or_else(|| AppError::Server(tr!("evento senza inizio")))?
            .with_timezone(&own_tz)
            .naive_local()
            + shift;
        // A time zone written its own way by the other program stays that: its definition is already in the file.
        let name = if own_tz == Tz::UTC {
            "UTC".to_string()
        } else {
            z.map_or(tz.name().to_string(), |z| {
                if z.contains([':', ';', ',', ' ']) { format!("\"{}\"", z.replace('"', "")) } else { z.into() }
            })
        };
        let mut r = when_row("DTSTART", start, day, &name) + &when_row("DTEND", start + duration, day, &name);
        if let Some(x) = n.repeat.filter(|_| change) {
            r += &rule_row(x, n.repeat_until.as_deref(), start, day, own_tz)?
        }
        // Occurrences changed by hand after the new end are no longer part of the series.
        if let Some(u) = n.repeat_until.as_deref().filter(|_| end_only) {
            let u = date(u)?;
            beyond = cal
                .components
                .iter()
                .enumerate()
                .filter(|(_, x)| {
                    x.component_type == Kind::VEvent
                        && when(x, P::RecurrenceId)
                            .and_then(|q| {
                                let t = zone_of(&cal, Some(q), own_tz);
                                q.0.to_date_time_with_tz(t).map(|d| d.with_timezone(&own_tz).date_naive())
                            })
                            .is_some_and(|d| d > u)
                })
                .map(|(k, _)| k)
                .collect();
        }
        r
    } else {
        let mut r = when_row("DTSTART", i, n.all_day, tz.name()) + &when_row("DTEND", f, n.all_day, tz.name());
        if let Some(x) = n.repeat.filter(|_| change) {
            r += &rule_row(x, n.repeat_until.as_deref(), i, n.all_day, tz.into())?
        }
        r
    };
    let rows = format!("{}{}{rows}", texts(n), version(c));
    replaced.extend(VERSION);
    let start = |c: &ICalendarComponent| format!("{:?}", when(c, P::Dtstart));
    let before = start(&cal.components[k]);
    replace_properties(&mut cal.components[k], &replaced, &rows)?;
    if let Some(l) = &n.reminders {
        put_reminder(&mut cal, k, l, &n.title)?
    }
    if let Some(x) = &n.invite {
        let relocated = start(&cal.components[k]) != before;
        put_guests(&mut cal.components[k], x, relocated)?
    }
    for k in beyond {
        blank_out(&mut cal, k)
    }
    Ok(finish(cal))
}
/// The slot stays, so the other component numbers don't change; the writer no longer sees it.
pub(super) fn blank_out(cal: &mut ICalendar, k: usize) {
    for c in &mut cal.components {
        c.component_ids.retain(|x| *x as usize != k)
    }
    cal.components[k] = ICalendarComponent { component_type: Kind::VJournal, entries: vec![], component_ids: vec![] };
}
/// Removes a single occurrence. To remove the whole event the file is deleted.
pub fn remove_single(content: &str, rid: Option<&str>, occurrence: &str, viewer_tz: &str) -> Outcome<String> {
    let base: Tz = zone(viewer_tz)?.into();
    let mut cal = open(content)?;
    if rid.is_some() {
        let k = find(&cal, rid, base)?;
        blank_out(&mut cal, k);
    }
    let k = find(&cal, None, base)?;
    let c = &cal.components[k];
    if !c.is_recurrent() {
        return no(&tr!("L'evento non si ripete"));
    }
    let (d, z) = when(c, P::Dtstart).ok_or_else(|| AppError::Server(tr!("evento senza inizio")))?;
    let own_tz = zone_of(&cal, Some((d, z)), base);
    let q = moment(rid.unwrap_or(occurrence), own_tz)?;
    let row = if d.hour.is_none() {
        when_row("EXDATE", q, true, "")
    } else {
        when_row("EXDATE", own_tz.from_local_datetime(&q).earliest().map_or(q, |x| x.naive_utc()), false, "UTC")
    };
    let rows = format!("{}{row}", version(c));
    replace_properties(&mut cal.components[k], &VERSION, &rows)?;
    Ok(finish(cal))
}
