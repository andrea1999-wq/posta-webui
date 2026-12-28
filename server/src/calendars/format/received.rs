//! The events of an .ics received by mail: what it says, and how it enters a calendar.
use super::*;

/// How many different events at most a file received by mail can bring.
pub const MAX_INVITI: usize = 50;
/// The largest .ics that is read; with only events and no attachments a few kilobytes are the norm.
pub(super) const MAX_INVITO: usize = 2 * 1024 * 1024;
/// An event of an .ics received by mail.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Invitato {
    #[serde(flatten)] pub evento: Evento, /** Whoever invited takes it back. */ pub cancelled: bool,
    /// They expect an answer: it's an invitation, not an event sent just to know.
    pub asks: bool,
    /// It isn't an invitation but someone's answer to ours.
    pub reply: Option<Invitata>,
}

/// An attachment with events in it.
pub fn e_ics(tipo: &str, nome: &str) -> bool { matches!(tipo, "text/calendar" | "application/ics") || nome.to_lowercase().ends_with(".ics") }
pub(super) fn uid_di(c: &ICalendarComponent) -> String {
    let u = c.uid().unwrap_or("").trim();
    // Without one of its own it gets a name that is always the same, so it's recognised the second time.
    if !u.is_empty() && u.len() <= 500 && !u.contains(char::is_control) { u.into() } else { crypto::sha256_hex(c.entries.iter().filter(|e| matches!(e.name, P::Summary | P::Dtstart | P::Uid)).map(|e| format!("{e:?}")).collect::<String>().as_bytes())[..32].into() }
}
pub(super) fn annullato(cal: &ICalendar, c: &ICalendarComponent) -> bool {
    c.status() == Some(&ICalendarStatus::Cancelled) || cal.components.iter().filter(|c| c.component_type == Tipo::VCalendar).flat_map(|c| c.properties(&P::Method)).flat_map(|e| &e.values).any(|v| match v { V::Method(m) => *m == calcard::icalendar::ICalendarMethod::Cancel, v => v.as_text().is_some_and(|t| t.eq_ignore_ascii_case("CANCEL")) })
}
pub(super) fn metodo(cal: &ICalendar) -> Option<ICalendarMethod> {
    cal.components.iter().filter(|c| c.component_type == Tipo::VCalendar).flat_map(|c| c.properties(&P::Method)).flat_map(|e| &e.values).find_map(|v| match v {
        V::Method(m) => Some(m.clone()),
        v => match v.as_text()?.to_uppercase().as_str() { "REQUEST" => Some(ICalendarMethod::Request), "REPLY" => Some(ICalendarMethod::Reply), "CANCEL" => Some(ICalendarMethod::Cancel), _ => None },
    })
}
/// Copies a component with what it has inside (one level: time zone rules and alarms).
pub(super) fn copia(da: &ICalendar, c: &ICalendarComponent, a: &mut ICalendar) {
    let mut nuovo = ICalendarComponent { component_ids: vec![], ..c.clone() };
    for f in c.component_ids.iter().filter_map(|k| da.components.get(*k as usize)).filter(|f| matches!(f.component_type, Tipo::Standard | Tipo::Daylight | Tipo::VAlarm)).take(500) {
        // Of the alarms only those that show a notice: another person's mustn't send mail.
        if f.component_type == Tipo::VAlarm && !testo_azione(f) { continue }
        a.components.push(ICalendarComponent { component_ids: vec![], ..f.clone() });
        nuovo.component_ids.push(a.components.len() as u32 - 1);
    }
    a.components.push(nuovo);
    let k = a.components.len() as u32 - 1;
    a.components[0].component_ids.push(k);
}
pub(super) fn testo_azione(c: &ICalendarComponent) -> bool { let mut o = String::new(); let _ = std::fmt::Write::write_fmt(&mut o, format_args!("{:?}", c.property(&P::Action).map(|e| &e.values))); o.to_lowercase().contains("display") }
pub(super) fn vuoto() -> Esito<ICalendar> { apri("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Posta//IT\r\nEND:VCALENDAR\r\n") }
pub(super) fn fusi(da: &ICalendar, a: &mut ICalendar) {
    let ci_sono: Vec<String> = a.timezones().map(|z| testo(z, P::Tzid)).collect();
    for z in da.timezones().filter(|z| !ci_sono.contains(&testo(z, P::Tzid))).take(50) { copia(da, z, a) }
}
/// The events of the .ics, each with its components: the main one first.
pub(super) fn gruppi(contenuto: &str) -> Esito<Vec<(String, ICalendar, Vec<ICalendarComponent>)>> {
    if contenuto.len() > MAX_INVITO { return no(&tr!("Questo invito è troppo grande")) }
    let mut l: Vec<(String, ICalendar, Vec<ICalendarComponent>)> = vec![];
    for cal in leggi(contenuto).map_err(|_| Errore::Dati(tr!("In questo allegato non c'è un appuntamento")))? {
        for c in cal.components.iter().filter(|c| c.component_type == Tipo::VEvent && quando(c, P::Dtstart).is_some()) {
            let u = uid_di(c);
            let pieno = l.len() >= MAX_INVITI;
            match l.iter_mut().find(|x| x.0 == u) {
                Some(x) if c.has_property(&P::RecurrenceId) => x.2.push(c.clone()),
                Some(x) => x.2.insert(0, c.clone()),
                None if pieno => return no(&tr!("In questo file ci sono più di {0} appuntamenti: aprilo con un'altra app", MAX_INVITI)),
                None => l.push((u, cal.clone(), vec![c.clone()])),
            }
        }
    }
    if l.is_empty() { return no(&tr!("In questo allegato non c'è un appuntamento")) }
    Ok(l)
}
/// What the .ics says, to show it before touching any calendar. Of a series, the first time.
pub fn inviti(contenuto: &str, tz: &str) -> Esito<Vec<Invitato>> {
    let serie = fuso(tz)?;
    let mut out = vec![];
    for (uid, cal, parti) in gruppi(contenuto)? {
        let c = &parti[0];
        let mut solo = vuoto()?;
        fusi(&cal, &mut solo);
        let mut uno = c.clone();
        uno.entries.retain(|e| !matches!(e.name, P::Rrule | P::Rdate | P::Exdate | P::RecurrenceId | P::Status | P::Sequence));
        copia(&cal, &uno, &mut solo);
        let Some(mut e) = espandi(&solo.to_string(), -62_000_000_000, 250_000_000_000, serie)?.into_iter().next() else { continue };
        e.uid = uid;
        e.tentative = c.status() == Some(&ICalendarStatus::Tentative);
        e.recurring = c.is_recurrent();
        if c.is_recurrent() { let (r, u) = regola(c, fuso_di(&cal, quando(c, P::Dtstart), serie.into())); (e.repeat, e.repeat_until) = (Some(r), u.map(|d| d.to_string())) }
        let m = metodo(&cal);
        let reply = if m == Some(ICalendarMethod::Reply) { e.guests.first().cloned() } else { None };
        out.push(Invitato { cancelled: reply.is_none() && annullato(&cal, c), asks: m == Some(ICalendarMethod::Request) && e.organizer.is_some() && !annullato(&cal, c), reply, evento: e });
    }
    if out.is_empty() { return no(&tr!("In questo allegato non c'è un appuntamento")) }
    Ok(out)
}
/// The content to save for the event `uid` of the .ics, starting from the one already in the calendar if there is one.
/// `None`: it was cancelled, there is nothing left to keep. Organizer and guests are not copied: with them the calendar
/// service could write to everyone.
/// `forse`: they said "maybe".
pub fn accetta(contenuto: &str, uid: &str, esistente: Option<&str>, tz: &str, forse: bool) -> Esito<Option<String>> {
    let serie: Tz = fuso(tz)?.into();
    let (_, da, parti) = gruppi(contenuto)?.into_iter().find(|x| x.0 == uid).ok_or_else(|| Errore::Assente(tr!("L'evento non c'è più")))?;
    let mut cal = match esistente { Some(t) => apri(t)?, None => vuoto()? };
    fusi(&da, &mut cal);
    let mut messi = 0;
    for c in &parti {
        let rid = quando(c, P::RecurrenceId).and_then(|q| { let t = fuso_di(&da, Some(q), serie); Some(scrivi_quando(q.0.to_date_time_with_tz(t)?.with_timezone(&t).naive_local(), q.0.hour.is_none(), t)) });
        let gia = if esistente.is_some() { trova(&cal, rid.as_deref(), serie).ok() } else { None };
        if annullato(&da, c) {
            let Some(r) = rid else { return Ok(None) };
            if esistente.is_none() { continue }
            cal = apri(&togli_una(&finisci(cal), gia.map(|_| r.as_str()), &r, tz)?)?;
            messi += 1;
            continue;
        }
        let mut nuovo = c.clone();
        nuovo.entries.retain(|e| !matches!(e.name, P::Organizer | P::Attendee | P::Attach | P::RequestStatus | P::Uid));
        if forse { metti(&mut nuovo, &[P::Status], "STATUS:TENTATIVE\r\n")? }
        messi += 1;
        let Some(k) = gia else {
            nuovo.entries.extend(proprieta(&format!("UID:{}\r\n", scappa(uid)))?);
            if !nuovo.has_property(&P::Dtstamp) { nuovo.entries.extend(proprieta(&format!("DTSTAMP:{}\r\n", ora_utc()))?) }
            copia(&da, &nuovo, &mut cal);
            continue;
        };
        // Alarms, guests and whatever else was added in the calendar stay.
        let numero = |c: &ICalendarComponent| c.property(&P::Sequence).and_then(|e| e.values.first()).and_then(|v| v.as_integer()).unwrap_or(0).clamp(0, 1_000_000);
        let n = numero(&nuovo).max(numero(&cal.components[k]) + 1);
        nuovo.entries.retain(|e| !VERSIONE.contains(&e.name) && e.name != P::Created);
        let vecchio = &mut cal.components[k];
        vecchio.entries.retain(|e| ![P::Summary, P::Location, P::Description, P::Dtstart, P::Dtend, P::Duration, P::Rrule, P::Rdate, P::Exdate, P::Status].contains(&e.name) && !nuovo.entries.iter().any(|x| x.name == e.name));
        vecchio.entries.extend(nuovo.entries);
        metti(vecchio, &VERSIONE, &format!("SEQUENCE:{n}\r\nDTSTAMP:{0}\r\nLAST-MODIFIED:{0}\r\n", ora_utc()))?;
    }
    Ok((messi > 0).then(|| finisci(cal)))
}
