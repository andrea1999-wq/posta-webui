//! A new event, and the pieces of one: texts, times, notices, guests, repetition.
use super::*;

pub(super) fn escape_text(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.replace("\r\n", "\n").chars() {
        match c {
            '\\' | ';' | ',' => {
                o.push('\\');
                o.push(c)
            }
            '\n' => o.push_str("\\n"),
            c if c.is_control() => {}
            c => o.push(c),
        }
    }
    o
}
pub(super) fn when_row(name: &str, d: NaiveDateTime, day: bool, tz: &str) -> String {
    if day {
        format!("{name};VALUE=DATE:{}\r\n", d.format("%Y%m%d"))
    } else if tz == "UTC" {
        format!("{name}:{}Z\r\n", d.format("%Y%m%dT%H%M%S"))
    } else {
        format!("{name};TZID={tz}:{}\r\n", d.format("%Y%m%dT%H%M%S"))
    }
}
pub(super) fn utc_time() -> String {
    DateTime::from_timestamp_millis(right_now()).unwrap_or_default().format("%Y%m%dT%H%M%SZ").to_string()
}
pub(super) fn check(n: &New) -> Outcome<(chrono_tz::Tz, NaiveDateTime, NaiveDateTime)> {
    if n.title.trim().is_empty() || n.title.chars().count() > 500 {
        return no(&tr!("Scrivi un titolo"));
    }
    if n.location.chars().count() > 1000 || n.description.chars().count() > 20_000 {
        return no(&tr!("Il testo è troppo lungo"));
    }
    let tz = zone(&n.tz)?;
    if n.all_day != (n.start.len() == 10) || n.all_day != (n.end.len() == 10) {
        return no(&tr!("Data non valida"));
    }
    let (i, f) = (moment(&n.start, tz.into())?, moment(&n.end, tz.into())?);
    if f < i || n.all_day && f == i {
        return no(&tr!("La fine viene prima dell'inizio"));
    }
    if f - i > TimeDelta::days(3660) {
        return no(&tr!("L'evento è troppo lungo"));
    }
    Ok((tz, i, f))
}
/// The properties as anyone would read them: written as text and read back, so there is a single format.
pub(super) fn property(rows: &str) -> Outcome<Vec<ICalendarEntry>> {
    let c = read(&format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\n{rows}END:VEVENT\r\nEND:VCALENDAR\r\n"))?;
    c.into_iter()
        .flat_map(|c| c.components)
        .find(|c| c.component_type == Kind::VEvent)
        .map(|c| c.entries)
        .ok_or_else(|| AppError::Internal("evento non leggibile".into()))
}
pub(super) fn replace_properties(c: &mut ICalendarComponent, remove: &[P], rows: &str) -> Outcome<()> {
    c.entries.retain(|e| !remove.contains(&e.name));
    c.entries.extend(property(rows)?);
    Ok(())
}
pub(super) fn texts(n: &New) -> String {
    let mut r = format!("SUMMARY:{}\r\n", escape_text(n.title.trim()));
    for (k, v) in [("LOCATION", &n.location), ("DESCRIPTION", &n.description)] {
        if !v.trim().is_empty() {
            r += &format!("{k}:{}\r\n", escape_text(v.trim()))
        }
    }
    r
}
/// The notices chosen here in place of those there were.
pub(super) fn put_reminder(cal: &mut ICalendar, k: usize, l: &[i64], title: &str) -> Outcome<()> {
    if l.len() > MAX_REMINDERS || l.iter().any(|m| !ADVANCE.contains(m)) {
        return no(&tr!("Promemoria non valido"));
    }
    let old: Vec<u32> = cal.components[k]
        .component_ids
        .iter()
        .copied()
        .filter(|x| cal.components.get(*x as usize).is_some_and(|a| a.component_type == Kind::VAlarm))
        .collect();
    cal.components[k].component_ids.retain(|x| !old.contains(x));
    for m in l {
        let t = format!(
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:{}\r\nTRIGGER:{}PT{}M\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
            escape_text(title.trim()),
            if *m > 0 { "-" } else { "" },
            m.abs()
        );
        let a = read(&t)?
            .into_iter()
            .flat_map(|c| c.components)
            .find(|c| c.component_type == Kind::VAlarm)
            .ok_or_else(|| AppError::Internal("promemoria non leggibile".into()))?;
        cal.components.push(a);
        let n = cal.components.len() as u32 - 1;
        cal.components[k].component_ids.push(n);
    }
    Ok(())
}
/// A name as a parameter wants it: in quotes, and without what would close them.
pub(super) fn quoted(s: &str) -> String {
    format!("\"{}\"", s.chars().filter(|c| !c.is_control() && *c != '"').take(200).collect::<String>())
}
/// Who invites and who is invited. Whoever was already there keeps their answer, unless the time changed.
pub(super) fn put_guests(c: &mut ICalendarComponent, x: &Invite, relocated: bool) -> Outcome<()> {
    if x.a.len() > MAX_GUESTS {
        return no(&tr!("Puoi invitare al massimo {0} persone", MAX_GUESTS));
    }
    let before: HashMap<String, Invited> = c
        .properties(&P::Attendee)
        .chain(c.properties(&P::Organizer))
        .filter_map(invited)
        .map(|i| (i.address.clone(), i))
        .collect();
    let agent = if x.our_own { ";SCHEDULE-AGENT=CLIENT" } else { "" };
    // Only the address was given: the name it had stays.
    let row = |i: &MailAddress| {
        let n = if i.name.trim().is_empty() {
            before.get(&i.address.to_lowercase()).map_or("", |p| &p.name)
        } else {
            &i.name
        };
        let n = if n.trim().is_empty() { String::new() } else { format!(";CN={}", quoted(n)) };
        (n, i.address.clone())
    };
    let mut r = String::new();
    if !x.a.is_empty() {
        let (n, a) = row(&x.from);
        r += &format!("ORGANIZER{n}{agent}:mailto:{a}\r\n");
        for i in &x.a {
            let s = match before.get(&i.address.to_lowercase()).map(|p| p.state) {
                Some("accepted") if !relocated => "ACCEPTED",
                Some("declined") if !relocated => "DECLINED",
                Some("tentative") if !relocated => "TENTATIVE",
                _ => "NEEDS-ACTION",
            };
            let (n, a) = row(i);
            r += &format!("ATTENDEE{n};ROLE=REQ-PARTICIPANT;PARTSTAT={s};RSVP=TRUE{agent}:mailto:{a}\r\n");
        }
    }
    replace_properties(c, &[P::Organizer, P::Attendee], &r)
}
pub(super) fn finish(mut c: ICalendar) -> String {
    c.add_missing_timezones();
    c.to_string()
}

pub(super) fn rule_row(x: Repeat, until: Option<&str>, start: NaiveDateTime, day: bool, tz: Tz) -> Outcome<String> {
    let mut r = format!("RRULE:FREQ={}", x.name().to_uppercase());
    if let Some(u) = until {
        let u = date(u)?;
        if u < start.date() {
            return no(&tr!("La ripetizione finisce prima di cominciare"));
        }
        r += &if day {
            format!(";UNTIL={}", u.format("%Y%m%d"))
        } else {
            let end = u.and_hms_opt(23, 59, 59).expect("ora");
            format!(
                ";UNTIL={}Z",
                tz.from_local_datetime(&end).latest().map_or(end, |x| x.naive_utc()).format("%Y%m%dT%H%M%S")
            )
        };
    }
    Ok(r + "\r\n")
}
/// (uid, content)
pub fn create(n: &New) -> Outcome<(String, String)> {
    let (tz, i, f) = check(n)?;
    let uid = crypto::new_id();
    let mut r = format!(
        "UID:{uid}\r\nDTSTAMP:{0}\r\nCREATED:{0}\r\nSEQUENCE:0\r\n{1}{2}{3}",
        utc_time(),
        texts(n),
        when_row("DTSTART", i, n.all_day, tz.name()),
        when_row("DTEND", f, n.all_day, tz.name())
    );
    if let Some(x) = n.repeat {
        r += &rule_row(x, n.repeat_until.as_deref(), i, n.all_day, tz.into())?
    }
    let mut c = read(&format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Posta//IT\r\nBEGIN:VEVENT\r\n{r}END:VEVENT\r\nEND:VCALENDAR\r\n"
    ))?
    .remove(0);
    let k = find(&c, None, tz.into())?;
    if let Some(l) = &n.reminders {
        put_reminder(&mut c, k, l, &n.title)?
    }
    if let Some(x) = &n.invite {
        put_guests(&mut c.components[k], x, false)?
    }
    Ok((uid, finish(c)))
}
