//! From an iCalendar file to the events of a period, recurrences included.
use super::*;

/// When the series ends, in the event's time: the end is written in UTC or as a day only.
pub(super) fn last(u: &PartialDateTime, tz: Tz) -> Option<NaiveDateTime> {
    if u.hour.is_none() {
        u.to_date_time().map(|d| d.date_time + TimeDelta::seconds(86_399))
    } else {
        u.to_date_time_with_tz(tz).map(|d| d.with_timezone(&tz).naive_local())
    }
}
/// How the series repeats (see `Event::repeat`) and its last day.
pub(super) fn rule(c: &ICalendarComponent, tz: Tz) -> (&'static str, Option<NaiveDate>) {
    let l: Vec<&V> = c.properties(&P::Rrule).flat_map(|e| &e.values).collect();
    let [V::RecurrenceRule(r)] = l.as_slice() else { return ("custom", None) };
    // Many programs write "every week, on Monday" even when the event is already on Monday: it's the same thing.
    let its_day = || {
        when(c, P::Dtstart).and_then(|q| q.0.to_date_time()).is_some_and(|d| matches!(r.byday.as_slice(), [g] if g.ordwk.is_none() && g.weekday as u32 == d.date_time.weekday().num_days_from_sunday()))
    };
    let simple = r.count.is_none()
        && r.interval.unwrap_or(1) == 1
        && r.bysecond.is_empty()
        && r.byminute.is_empty()
        && r.byhour.is_empty()
        && r.bymonthday.is_empty()
        && r.byyearday.is_empty()
        && r.byweekno.is_empty()
        && r.bymonth.is_empty()
        && r.bysetpos.is_empty()
        && (r.byday.is_empty() || r.freq == ICalendarFrequency::Weekly && its_day())
        && !c.has_property(&P::Rdate);
    let name = match r.freq {
        _ if !simple => "custom",
        ICalendarFrequency::Daily => "daily",
        ICalendarFrequency::Weekly => "weekly",
        ICalendarFrequency::Monthly => "monthly",
        ICalendarFrequency::Yearly => "yearly",
        _ => "custom",
    };
    (name, r.until.as_ref().and_then(|u| last(u, tz)).map(|d| d.date()))
}
/// The events between `from` and `to` (seconds), recurrences included. `viewer_tz` is the viewer's time zone.
pub fn expand(content: &str, from: i64, to: i64, viewer_tz: chrono_tz::Tz) -> Outcome<Vec<Event>> {
    let started = Instant::now();
    let base: Tz = viewer_tz.into();
    let mut out = vec![];
    for cal in read(content)? {
        let zones: Vec<ICalendarComponent> = cal.timezones().cloned().collect();
        let mut groups: HashMap<&str, Vec<&ICalendarComponent>> = HashMap::new();
        for c in cal.components.iter().filter(|c| c.component_type == Kind::VEvent) {
            groups.entry(c.uid().unwrap_or("")).or_default().push(c)
        }
        // One event at a time: the exceptions of one series must not end up in another at the same time.
        for (uid, parts) in groups {
            if started.elapsed() > TIME_LIMIT {
                return Err(AppError::Server(tr!("il calendario è troppo grande")));
            }
            let mut single = ICalendar { components: zones.clone() };
            // A series in UTC is counted in UTC, not in the viewer's time zone.
            let (mut own, mut repeats) = (base, None);
            let mut notices: HashMap<usize, Vec<i64>> = HashMap::new();
            for c in parts {
                notices.insert(single.components.len(), reminders(&cal, c));
                let mut c = c.clone();
                c.component_ids.clear();
                // Exceptions apply even with a version number different from the series'.
                c.entries.retain(|e| e.name != P::Sequence);
                let tz = zone_of(&cal, when(&c, P::Dtstart), base);
                if c.is_recurrent() && when(&c, P::Dtstart).is_some_and(|q| q.1.is_none()) {
                    own = tz
                }
                if c.is_recurrent() {
                    repeats = Some(rule(&c, tz))
                }
                let last_moment = DateTime::from_timestamp(to, 0).unwrap_or_default().with_timezone(&tz).naive_local();
                for v in c.entries.iter_mut().filter(|e| e.name == P::Rrule).flat_map(|e| e.values.iter_mut()) {
                    let V::RecurrenceRule(r) = v else { continue };
                    // The end of the series, given in UTC, must be read in the event's time; past the window there's no need to count.
                    let last = r.until.as_ref().and_then(|u| last(u, tz));
                    r.until = Some(partial(last.map_or(last_moment, |u| u.min(last_moment))));
                }
                single.components.push(c);
            }
            for e in single.expand_dates(own, MAX_REPETITIONS).events {
                let Some(c) = single.components.get(e.comp_id as usize) else { continue };
                if c.status() == Some(&ICalendarStatus::Cancelled) {
                    continue;
                }
                let day = all_day(c);
                let from_here = e.start.naive_local();
                let (i, f) = (
                    e.start.timestamp(),
                    match &e.end {
                        TimeOrDelta::Time(t) => t.timestamp(),
                        TimeOrDelta::Delta(d) => e.start.timestamp() + d.num_seconds(),
                    },
                );
                // Without a written end an appointment ends when it starts.
                let f = if !day && !c.has_property(&P::Dtend) && !c.has_property(&P::Duration) { i } else { f.max(i) };
                if i >= to || (f <= from && !(i == f && i >= from)) {
                    continue;
                }
                if out.len() >= MAX_EVENTS {
                    return Err(AppError::Server(tr!("più di {0} eventi in questo periodo", MAX_EVENTS)));
                }
                let (start, end) = if day {
                    // All-day events count days, not hours: when the clocks change they aren't 24.
                    let g = match &e.end {
                        TimeOrDelta::Time(t) => (t.naive_local().date() - from_here.date()).num_days(),
                        TimeOrDelta::Delta(d) => d.num_days(),
                    }
                    .max(1);
                    (from_here.date().to_string(), (from_here.date() + TimeDelta::days(g)).to_string())
                } else {
                    (iso(i * 1000), iso(f * 1000))
                };
                out.push(Event {
                    uid: uid.into(),
                    title: text(c, P::Summary),
                    start,
                    end,
                    all_day: day,
                    location: text(c, P::Location),
                    description: text(c, P::Description).chars().take(20_000).collect(),
                    tentative: c.status() == Some(&ICalendarStatus::Tentative),
                    recurring: c.is_recurrent_or_override(),
                    repeat: repeats.map(|r| r.0),
                    repeat_until: repeats.and_then(|r| r.1).map(|d| d.to_string()),
                    recurrence_id: when(c, P::RecurrenceId).and_then(|q| {
                        let t = zone_of(&cal, Some(q), base);
                        Some(write_when(
                            q.0.to_date_time_with_tz(t)?.with_timezone(&t).naive_local(),
                            q.0.hour.is_none(),
                            t,
                        ))
                    }),
                    organizer: c.property(&P::Organizer).and_then(person),
                    attendees: c.properties(&P::Attendee).filter_map(person).take(100).collect(),
                    guests: c.properties(&P::Attendee).filter_map(invited).take(100).collect(),
                    reminders: notices.get(&(e.comp_id as usize)).cloned().unwrap_or_default(),
                    join: meeting_of(c),
                });
            }
        }
    }
    out.sort_by(|x, y| (&x.start, &x.title).cmp(&(&y.start, &y.title)));
    Ok(out)
}
