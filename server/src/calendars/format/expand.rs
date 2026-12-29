//! From an iCalendar file to the events of a period, recurrences included.
use super::*;

/// When the series ends, in the event's time: the end is written in UTC or as a day only.
pub(super) fn ultimo(u: &PartialDateTime, tz: Tz) -> Option<NaiveDateTime> {
    if u.hour.is_none() { u.to_date_time().map(|d| d.date_time + TimeDelta::seconds(86_399)) } else { u.to_date_time_with_tz(tz).map(|d| d.with_timezone(&tz).naive_local()) }
}
/// How the series repeats (see `Evento::repeat`) and its last day.
pub(super) fn regola(c: &ICalendarComponent, tz: Tz) -> (&'static str, Option<NaiveDate>) {
    let l: Vec<&V> = c.properties(&P::Rrule).flat_map(|e| &e.values).collect();
    let [V::RecurrenceRule(r)] = l.as_slice() else { return ("custom", None) };
    // Many programs write "every week, on Monday" even when the event is already on Monday: it's the same thing.
    let suo_giorno = || quando(c, P::Dtstart).and_then(|q| q.0.to_date_time()).is_some_and(|d| matches!(r.byday.as_slice(), [g] if g.ordwk.is_none() && g.weekday as u32 == d.date_time.weekday().num_days_from_sunday()));
    let semplice = r.count.is_none() && r.interval.unwrap_or(1) == 1 && r.bysecond.is_empty() && r.byminute.is_empty() && r.byhour.is_empty() && r.bymonthday.is_empty() && r.byyearday.is_empty() && r.byweekno.is_empty() && r.bymonth.is_empty() && r.bysetpos.is_empty()
        && (r.byday.is_empty() || r.freq == ICalendarFrequency::Weekly && suo_giorno()) && !c.has_property(&P::Rdate);
    let nome = match r.freq { _ if !semplice => "custom", ICalendarFrequency::Daily => "daily", ICalendarFrequency::Weekly => "weekly", ICalendarFrequency::Monthly => "monthly", ICalendarFrequency::Yearly => "yearly", _ => "custom" };
    (nome, r.until.as_ref().and_then(|u| ultimo(u, tz)).map(|d| d.date()))
}
/// The events between `da` and `a` (seconds), recurrences included. `serie` is the viewer's time zone.
pub fn espandi(contenuto: &str, da: i64, a: i64, serie: chrono_tz::Tz) -> Esito<Vec<Evento>> {
    let inizio = Instant::now();
    let base: Tz = serie.into();
    let mut out = vec![];
    for cal in leggi(contenuto)? {
        let fusi: Vec<ICalendarComponent> = cal.timezones().cloned().collect();
        let mut gruppi: HashMap<&str, Vec<&ICalendarComponent>> = HashMap::new();
        for c in cal.components.iter().filter(|c| c.component_type == Tipo::VEvent) { gruppi.entry(c.uid().unwrap_or("")).or_default().push(c) }
        // One event at a time: the exceptions of one series must not end up in another at the same time.
        for (uid, parti) in gruppi {
            if inizio.elapsed() > TEMPO { return Err(Errore::Server(tr!("il calendario è troppo grande"))) }
            let mut uno = ICalendar { components: fusi.clone() };
            // A series in UTC is counted in UTC, not in the viewer's time zone.
            let (mut sua, mut ripete) = (base, None);
            let mut avvisi: HashMap<usize, Vec<i64>> = HashMap::new();
            for c in parti {
                avvisi.insert(uno.components.len(), promemoria(&cal, c));
                let mut c = c.clone();
                c.component_ids.clear();
                // Exceptions apply even with a version number different from the series'.
                c.entries.retain(|e| e.name != P::Sequence);
                let tz = fuso_di(&cal, quando(&c, P::Dtstart), base);
                if c.is_recurrent() && quando(&c, P::Dtstart).is_some_and(|q| q.1.is_none()) { sua = tz }
                if c.is_recurrent() { ripete = Some(regola(&c, tz)) }
                let fine = DateTime::from_timestamp(a, 0).unwrap_or_default().with_timezone(&tz).naive_local();
                for v in c.entries.iter_mut().filter(|e| e.name == P::Rrule).flat_map(|e| e.values.iter_mut()) {
                    let V::RecurrenceRule(r) = v else { continue };
                    // The end of the series, given in UTC, must be read in the event's time; past the window there's no need to count.
                    let ultimo = r.until.as_ref().and_then(|u| ultimo(u, tz));
                    r.until = Some(parziale(ultimo.map_or(fine, |u| u.min(fine))));
                }
                uno.components.push(c);
            }
            for e in uno.expand_dates(sua, MAX_RIPETIZIONI).events {
                let Some(c) = uno.components.get(e.comp_id as usize) else { continue };
                if c.status() == Some(&ICalendarStatus::Cancelled) { continue }
                let giorno = tutto_il_giorno(c);
                let da_qui = e.start.naive_local();
                let (i, f) = (e.start.timestamp(), match &e.end { TimeOrDelta::Time(t) => t.timestamp(), TimeOrDelta::Delta(d) => e.start.timestamp() + d.num_seconds() });
                // Without a written end an appointment ends when it starts.
                let f = if !giorno && !c.has_property(&P::Dtend) && !c.has_property(&P::Duration) { i } else { f.max(i) };
                if i >= a || (f <= da && !(i == f && i >= da)) { continue }
                if out.len() >= MAX_EVENTI { return Err(Errore::Server(tr!("più di {0} eventi in questo periodo", MAX_EVENTI))) }
                let (start, end) = if giorno {
                    // All-day events count days, not hours: when the clocks change they aren't 24.
                    let g = match &e.end { TimeOrDelta::Time(t) => (t.naive_local().date() - da_qui.date()).num_days(), TimeOrDelta::Delta(d) => d.num_days() }.max(1);
                    (da_qui.date().to_string(), (da_qui.date() + TimeDelta::days(g)).to_string())
                } else { (iso(i * 1000), iso(f * 1000)) };
                out.push(Evento {
                    uid: uid.into(), title: testo(c, P::Summary), start, end, all_day: giorno, location: testo(c, P::Location), description: testo(c, P::Description).chars().take(20_000).collect(),
                    tentative: c.status() == Some(&ICalendarStatus::Tentative), recurring: c.is_recurrent_or_override(),
                    repeat: ripete.map(|r| r.0), repeat_until: ripete.and_then(|r| r.1).map(|d| d.to_string()),
                    recurrence_id: quando(c, P::RecurrenceId).and_then(|q| { let t = fuso_di(&cal, Some(q), base); Some(scrivi_quando(q.0.to_date_time_with_tz(t)?.with_timezone(&t).naive_local(), q.0.hour.is_none(), t)) }),
                    organizer: c.property(&P::Organizer).and_then(persona), attendees: c.properties(&P::Attendee).filter_map(persona).take(100).collect(),
                    guests: c.properties(&P::Attendee).filter_map(invitata).take(100).collect(), reminders: avvisi.get(&(e.comp_id as usize)).cloned().unwrap_or_default(), join: riunione_di(c),
                });
            }
        }
    }
    out.sort_by(|x, y| (&x.start, &x.title).cmp(&(&y.start, &y.title)));
    Ok(out)
}
