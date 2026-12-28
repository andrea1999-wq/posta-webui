//! Changes to an event that already exists: only what changed is touched.
use super::*;

/// The main event, or the occurrence changed by hand given by `rid`.
pub(super) fn trova(cal: &ICalendar, rid: Option<&str>, serie: Tz) -> Esito<usize> {
    let cerca = rid.map(|r| if r.len() == 10 { data(r).map(|_| r.to_string()) } else { istante(r).map(|x| iso(x.timestamp_millis())) }).transpose()?;
    cal.components.iter().position(|c| c.component_type == Tipo::VEvent && match (&cerca, quando(c, P::RecurrenceId)) {
        (None, None) => true,
        (Some(r), Some(q)) => { let (t, d) = (fuso_di(cal, Some(q), serie), q.0); d.to_date_time_with_tz(t).is_some_and(|x| scrivi_quando(x.with_timezone(&t).naive_local(), d.hour.is_none(), t) == *r) }
        _ => false,
    }).ok_or_else(|| Errore::Assente(tr!("L'evento non c'è più")))
}
pub(super) fn apri(contenuto: &str) -> Esito<ICalendar> { let mut l = leggi(contenuto)?; if l.len() == 1 { Ok(l.remove(0)) } else { Err(Errore::Server(tr!("evento in un formato non previsto"))) } }
pub(super) fn versione(c: &ICalendarComponent) -> String {
    let s = c.property(&P::Sequence).and_then(|e| e.values.first()).and_then(|v| v.as_integer()).unwrap_or(0).clamp(0, 1_000_000);
    format!("SEQUENCE:{}\r\nDTSTAMP:{1}\r\nLAST-MODIFIED:{1}\r\n", s + 1, ora_utc())
}
pub(super) const VERSIONE: [P; 3] = [P::Sequence, P::Dtstamp, P::LastModified];

/// `occorrenza`: the start of the occurrence we began from; in a series all of them move the same way.
pub fn modifica(contenuto: &str, rid: Option<&str>, occorrenza: &str, n: &Nuovo) -> Esito<String> {
    let (tz, i, f) = controlla(n)?;
    let mut cal = apri(contenuto)?;
    let k = trova(&cal, rid, tz.into())?;
    let c = &cal.components[k];
    let cambia = n.change_repeat && rid.is_none();
    let eccezioni = c.has_property(&P::Exdate) || c.has_property(&P::Rdate) || cal.components.iter().any(|x| x.component_type == Tipo::VEvent && x.has_property(&P::RecurrenceId));
    // If only the end changes, days changed by hand stay in place; with another rule we wouldn't know where to put them.
    let solo_fine = cambia && c.is_recurrent() && n.repeat.is_some_and(|r| regola(c, tz.into()).0 == r.nome());
    if cambia && c.is_recurrent() && !solo_fine && eccezioni { return no(&tr!("Questa serie ha giorni cambiati a mano: per ripeterla in un altro modo creane una nuova")) }
    let mut via = vec![P::Summary, P::Location, P::Description, P::Dtstart, P::Dtend, P::Duration];
    let mut oltre = vec![];
    if cambia { via.push(P::Rrule) }
    // Whoever chooses "never" keeps the occurrence they were looking at.
    let righe = if c.is_recurrent() && !(cambia && n.repeat.is_none()) {
        let (d, z) = quando(c, P::Dtstart).ok_or_else(|| Errore::Server(tr!("evento senza inizio")))?;
        let suo = fuso_di(&cal, Some((d, z)), tz.into());
        let giorno = d.hour.is_none();
        if giorno != n.all_day { return no(&tr!("Per una serie non si può passare da giorno intero a orario: creane una nuova")) }
        let (prima, dopo) = (momento(occorrenza, suo)?, momento(&n.start, suo)?);
        let sposta = dopo - prima;
        let durata = if giorno { f - i } else { istante(&n.end)? - istante(&n.start)? };
        if sposta != TimeDelta::zero() {
            if eccezioni { return no(&tr!("Questa serie ha giorni cambiati a mano: per spostarla usa il calendario in cui è nata")) }
            let fissa = c.properties(&P::Rrule).flat_map(|e| &e.values).any(|v| matches!(v, V::RecurrenceRule(r) if !r.byday.is_empty() || !r.bymonthday.is_empty() || !r.bymonth.is_empty() || !r.byhour.is_empty() || !r.byminute.is_empty()));
            if fissa && !cambia && prima.date() != dopo.date() { return no(&tr!("Questa serie ha giorni fissi: puoi cambiarne l'ora, non il giorno")) }
        }
        let inizio = d.to_date_time_with_tz(suo).ok_or_else(|| Errore::Server(tr!("evento senza inizio")))?.with_timezone(&suo).naive_local() + sposta;
        // A time zone written its own way by the other program stays that: its definition is already in the file.
        let nome = if suo == Tz::UTC { "UTC".to_string() } else { z.map_or(tz.name().to_string(), |z| if z.contains([':', ';', ',', ' ']) { format!("\"{}\"", z.replace('"', "")) } else { z.into() }) };
        let mut r = riga_quando("DTSTART", inizio, giorno, &nome) + &riga_quando("DTEND", inizio + durata, giorno, &nome);
        if let Some(x) = n.repeat.filter(|_| cambia) { r += &riga_regola(x, n.repeat_until.as_deref(), inizio, giorno, suo)? }
        // Occurrences changed by hand after the new end are no longer part of the series.
        if let Some(u) = n.repeat_until.as_deref().filter(|_| solo_fine) {
            let u = data(u)?;
            oltre = cal.components.iter().enumerate().filter(|(_, x)| x.component_type == Tipo::VEvent && quando(x, P::RecurrenceId).and_then(|q| { let t = fuso_di(&cal, Some(q), suo); q.0.to_date_time_with_tz(t).map(|d| d.with_timezone(&suo).date_naive()) }).is_some_and(|d| d > u)).map(|(k, _)| k).collect();
        }
        r
    } else {
        let mut r = riga_quando("DTSTART", i, n.all_day, tz.name()) + &riga_quando("DTEND", f, n.all_day, tz.name());
        if let Some(x) = n.repeat.filter(|_| cambia) { r += &riga_regola(x, n.repeat_until.as_deref(), i, n.all_day, tz.into())? }
        r
    };
    let righe = format!("{}{}{righe}", testi(n), versione(c));
    via.extend(VERSIONE);
    let inizio = |c: &ICalendarComponent| format!("{:?}", quando(c, P::Dtstart));
    let prima = inizio(&cal.components[k]);
    metti(&mut cal.components[k], &via, &righe)?;
    if let Some(l) = &n.reminders { metti_promemoria(&mut cal, k, l, &n.title)? }
    if let Some(x) = &n.invito { let spostato = inizio(&cal.components[k]) != prima; metti_invitati(&mut cal.components[k], x, spostato)? }
    for k in oltre { leva(&mut cal, k) }
    Ok(finisci(cal))
}
/// The slot stays, so the other component numbers don't change; the writer no longer sees it.
pub(super) fn leva(cal: &mut ICalendar, k: usize) {
    for c in &mut cal.components { c.component_ids.retain(|x| *x as usize != k) }
    cal.components[k] = ICalendarComponent { component_type: Tipo::VJournal, entries: vec![], component_ids: vec![] };
}
/// Removes a single occurrence. To remove the whole event the file is deleted.
pub fn togli_una(contenuto: &str, rid: Option<&str>, occorrenza: &str, serie: &str) -> Esito<String> {
    let base: Tz = fuso(serie)?.into();
    let mut cal = apri(contenuto)?;
    if rid.is_some() {
        let k = trova(&cal, rid, base)?;
        leva(&mut cal, k);
    }
    let k = trova(&cal, None, base)?;
    let c = &cal.components[k];
    if !c.is_recurrent() { return no(&tr!("L'evento non si ripete")) }
    let (d, z) = quando(c, P::Dtstart).ok_or_else(|| Errore::Server(tr!("evento senza inizio")))?;
    let suo = fuso_di(&cal, Some((d, z)), base);
    let q = momento(rid.unwrap_or(occorrenza), suo)?;
    let riga = if d.hour.is_none() { riga_quando("EXDATE", q, true, "") } else { riga_quando("EXDATE", suo.from_local_datetime(&q).earliest().map_or(q, |x| x.naive_utc()), false, "UTC") };
    let righe = format!("{}{riga}", versione(c));
    metti(&mut cal.components[k], &VERSIONE, &righe)?;
    Ok(finisci(cal))
}
