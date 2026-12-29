//! A new event, and the pieces of one: texts, times, notices, guests, repetition.
use super::*;

pub(super) fn scappa(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.replace("\r\n", "\n").chars() {
        match c { '\\' | ';' | ',' => { o.push('\\'); o.push(c) } '\n' => o.push_str("\\n"), c if c.is_control() => {} c => o.push(c) }
    }
    o
}
pub(super) fn riga_quando(nome: &str, d: NaiveDateTime, giorno: bool, tz: &str) -> String {
    if giorno { format!("{nome};VALUE=DATE:{}\r\n", d.format("%Y%m%d")) } else if tz == "UTC" { format!("{nome}:{}Z\r\n", d.format("%Y%m%dT%H%M%S")) } else { format!("{nome};TZID={tz}:{}\r\n", d.format("%Y%m%dT%H%M%S")) }
}
pub(super) fn ora_utc() -> String { DateTime::from_timestamp_millis(adesso()).unwrap_or_default().format("%Y%m%dT%H%M%SZ").to_string() }
pub(super) fn controlla(n: &Nuovo) -> Esito<(chrono_tz::Tz, NaiveDateTime, NaiveDateTime)> {
    if n.title.trim().is_empty() || n.title.chars().count() > 500 { return no(&tr!("Scrivi un titolo")) }
    if n.location.chars().count() > 1000 || n.description.chars().count() > 20_000 { return no(&tr!("Il testo è troppo lungo")) }
    let tz = fuso(&n.tz)?;
    if n.all_day != (n.start.len() == 10) || n.all_day != (n.end.len() == 10) { return no(&tr!("Data non valida")) }
    let (i, f) = (momento(&n.start, tz.into())?, momento(&n.end, tz.into())?);
    if f < i || n.all_day && f == i { return no(&tr!("La fine viene prima dell'inizio")) }
    if f - i > TimeDelta::days(3660) { return no(&tr!("L'evento è troppo lungo")) }
    Ok((tz, i, f))
}
/// The properties as anyone would read them: written as text and read back, so there is a single format.
pub(super) fn proprieta(righe: &str) -> Esito<Vec<ICalendarEntry>> {
    let c = leggi(&format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\n{righe}END:VEVENT\r\nEND:VCALENDAR\r\n"))?;
    c.into_iter().flat_map(|c| c.components).find(|c| c.component_type == Tipo::VEvent).map(|c| c.entries).ok_or_else(|| Errore::Interno("evento non leggibile".into()))
}
pub(super) fn metti(c: &mut ICalendarComponent, togli: &[P], righe: &str) -> Esito<()> {
    c.entries.retain(|e| !togli.contains(&e.name));
    c.entries.extend(proprieta(righe)?);
    Ok(())
}
pub(super) fn testi(n: &Nuovo) -> String {
    let mut r = format!("SUMMARY:{}\r\n", scappa(n.title.trim()));
    for (k, v) in [("LOCATION", &n.location), ("DESCRIPTION", &n.description)] { if !v.trim().is_empty() { r += &format!("{k}:{}\r\n", scappa(v.trim())) } }
    r
}
/// The notices chosen here in place of those there were.
pub(super) fn metti_promemoria(cal: &mut ICalendar, k: usize, l: &[i64], titolo: &str) -> Esito<()> {
    if l.len() > MAX_PROMEMORIA || l.iter().any(|m| !ANTICIPO.contains(m)) { return no(&tr!("Promemoria non valido")) }
    let vecchi: Vec<u32> = cal.components[k].component_ids.iter().copied().filter(|x| cal.components.get(*x as usize).is_some_and(|a| a.component_type == Tipo::VAlarm)).collect();
    cal.components[k].component_ids.retain(|x| !vecchi.contains(x));
    for m in l {
        let t = format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:{}\r\nTRIGGER:{}PT{}M\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n", scappa(titolo.trim()), if *m > 0 { "-" } else { "" }, m.abs());
        let a = leggi(&t)?.into_iter().flat_map(|c| c.components).find(|c| c.component_type == Tipo::VAlarm).ok_or_else(|| Errore::Interno("promemoria non leggibile".into()))?;
        cal.components.push(a);
        let n = cal.components.len() as u32 - 1;
        cal.components[k].component_ids.push(n);
    }
    Ok(())
}
/// A name as a parameter wants it: in quotes, and without what would close them.
pub(super) fn in_virgolette(s: &str) -> String { format!("\"{}\"", s.chars().filter(|c| !c.is_control() && *c != '"').take(200).collect::<String>()) }
/// Who invites and who is invited. Whoever was already there keeps their answer, unless the time changed.
pub(super) fn metti_invitati(c: &mut ICalendarComponent, x: &Invito, spostato: bool) -> Esito<()> {
    if x.a.len() > MAX_INVITATI { return no(&tr!("Puoi invitare al massimo {0} persone", MAX_INVITATI)) }
    let prima: HashMap<String, Invitata> = c.properties(&P::Attendee).chain(c.properties(&P::Organizer)).filter_map(invitata).map(|i| (i.address.clone(), i)).collect();
    let agente = if x.nostro { ";SCHEDULE-AGENT=CLIENT" } else { "" };
    // Only the address was given: the name it had stays.
    let riga = |i: &Indirizzo| { let n = if i.name.trim().is_empty() { prima.get(&i.address.to_lowercase()).map_or("", |p| &p.name) } else { &i.name }; let n = if n.trim().is_empty() { String::new() } else { format!(";CN={}", in_virgolette(n)) }; (n, i.address.clone()) };
    let mut r = String::new();
    if !x.a.is_empty() {
        let (n, a) = riga(&x.da);
        r += &format!("ORGANIZER{n}{agente}:mailto:{a}\r\n");
        for i in &x.a {
            let s = match prima.get(&i.address.to_lowercase()).map(|p| p.state) { Some("accepted") if !spostato => "ACCEPTED", Some("declined") if !spostato => "DECLINED", Some("tentative") if !spostato => "TENTATIVE", _ => "NEEDS-ACTION" };
            let (n, a) = riga(i);
            r += &format!("ATTENDEE{n};ROLE=REQ-PARTICIPANT;PARTSTAT={s};RSVP=TRUE{agente}:mailto:{a}\r\n");
        }
    }
    metti(c, &[P::Organizer, P::Attendee], &r)
}
pub(super) fn finisci(mut c: ICalendar) -> String { c.add_missing_timezones(); c.to_string() }

pub(super) fn riga_regola(x: Ripeti, fino: Option<&str>, inizio: NaiveDateTime, giorno: bool, tz: Tz) -> Esito<String> {
    let mut r = format!("RRULE:FREQ={}", x.nome().to_uppercase());
    if let Some(u) = fino {
        let u = data(u)?;
        if u < inizio.date() { return no(&tr!("La ripetizione finisce prima di cominciare")) }
        r += &if giorno { format!(";UNTIL={}", u.format("%Y%m%d")) } else {
            let fine = u.and_hms_opt(23, 59, 59).expect("ora");
            format!(";UNTIL={}Z", tz.from_local_datetime(&fine).latest().map_or(fine, |x| x.naive_utc()).format("%Y%m%dT%H%M%S"))
        };
    }
    Ok(r + "\r\n")
}
/// (uid, content)
pub fn crea(n: &Nuovo) -> Esito<(String, String)> {
    let (tz, i, f) = controlla(n)?;
    let uid = crypto::nuovo_id();
    let mut r = format!("UID:{uid}\r\nDTSTAMP:{0}\r\nCREATED:{0}\r\nSEQUENCE:0\r\n{1}{2}{3}", ora_utc(), testi(n), riga_quando("DTSTART", i, n.all_day, tz.name()), riga_quando("DTEND", f, n.all_day, tz.name()));
    if let Some(x) = n.repeat { r += &riga_regola(x, n.repeat_until.as_deref(), i, n.all_day, tz.into())? }
    let mut c = leggi(&format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Posta//IT\r\nBEGIN:VEVENT\r\n{r}END:VEVENT\r\nEND:VCALENDAR\r\n"))?.remove(0);
    let k = trova(&c, None, tz.into())?;
    if let Some(l) = &n.reminders { metti_promemoria(&mut c, k, l, &n.title)? }
    if let Some(x) = &n.invito { metti_invitati(&mut c.components[k], x, false)? }
    Ok((uid, finisci(c)))
}
