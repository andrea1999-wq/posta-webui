//! Invitations and answers by mail (iMIP): what is sent to the guests, and what they answer.
use super::*;

/// The answers one can give.
pub fn risposta_valida(s: &str) -> bool { matches!(s, "accepted" | "declined" | "tentative") }
/// The invitation's first event as an answer by `chi`: only what tells which event it is. (who invited, title, content)
pub fn risposta(contenuto: &str, chi: &Indirizzo, come: &str) -> Esito<(String, String, String)> {
    let (uid, da, parti) = gruppi(contenuto)?.into_iter().next().ok_or_else(|| Errore::Assente(tr!("L'evento non c'è più")))?;
    let c = &parti[0];
    let org = c.property(&P::Organizer).and_then(persona).map(|p| solo_indirizzo(&p)).filter(|a| crate::compose::indirizzo_valido(a)).ok_or_else(|| Errore::Dati(tr!("L'invito non dice a chi rispondere")))?;
    let mut cal = vuoto()?;
    fusi(&da, &mut cal);
    let mut nuovo = c.clone();
    nuovo.component_ids.clear();
    nuovo.entries.retain(|e| matches!(e.name, P::Dtstart | P::Dtend | P::Duration | P::Summary | P::Sequence | P::RecurrenceId | P::Organizer | P::Rrule));
    let n = if chi.name.trim().is_empty() { String::new() } else { format!(";CN={}", in_virgolette(&chi.name)) };
    nuovo.entries.extend(proprieta(&format!("UID:{}\r\nDTSTAMP:{}\r\nATTENDEE{n};PARTSTAT={}:mailto:{}\r\n", scappa(&uid), ora_utc(), come.to_uppercase(), chi.address))?);
    copia(&da, &nuovo, &mut cal);
    cal.components[0].entries.extend(metodo_di("REPLY")?);
    Ok((org, testo(c, P::Summary), finisci(cal)))
}
pub(super) fn metodo_di(m: &str) -> Esito<Vec<ICalendarEntry>> {
    Ok(leggi(&format!("BEGIN:VCALENDAR\r\nMETHOD:{m}\r\nEND:VCALENDAR\r\n"))?.remove(0).components.remove(0).entries.into_iter().filter(|e| e.name == P::Method).collect())
}
/// Our event as it's sent to the guests: without our own notices and without what is only for the calendar service.
pub fn per_invito(contenuto: &str, annulla: bool) -> Esito<String> {
    let mut cal = apri(contenuto)?;
    let k = cal.components.iter().position(|c| c.component_type == Tipo::VCalendar).ok_or_else(|| Errore::Interno("calendario senza inizio".into()))?;
    cal.components[k].entries.retain(|e| e.name != P::Method);
    cal.components[k].entries.extend(metodo_di(if annulla { "CANCEL" } else { "REQUEST" })?);
    for c in cal.components.iter_mut().filter(|c| c.component_type == Tipo::VEvent) {
        c.component_ids.clear();
        for e in &mut c.entries { e.params.retain(|p| p.name != N::ScheduleAgent) }
        if annulla { let v = versione(c); metti(c, &VERSIONE, &v)?; metti(c, &[P::Status], "STATUS:CANCELLED\r\n")? }
    }
    Ok(finisci(cal))
}
/// Whom Posta itself invited to an event: with another service's invitations it doesn't meddle.
pub fn invitati_nostri(contenuto: &str) -> Esito<Option<(String, Vec<String>)>> {
    let cal = apri(contenuto)?;
    let Some(c) = cal.components.iter().find(|c| c.component_type == Tipo::VEvent && !c.has_property(&P::RecurrenceId)) else { return Ok(None) };
    let nostra = |e: &ICalendarEntry| parametro(e, &N::ScheduleAgent).is_some_and(|v| format!("{v:?}").contains("Client"));
    let Some(org) = c.property(&P::Organizer).filter(|e| nostra(e)).and_then(persona) else { return Ok(None) };
    Ok(Some((solo_indirizzo(&org), c.properties(&P::Attendee).filter_map(invitata).map(|i| i.address).collect())))
}
/// Who organises it, if it says so.
pub fn organizza(contenuto: &str) -> Esito<Option<String>> {
    Ok(apri(contenuto)?.components.iter().filter(|c| c.component_type == Tipo::VEvent).find_map(|c| c.property(&P::Organizer).and_then(persona)).map(|p| solo_indirizzo(&p)))
}
/// An answer received by mail, written next to the name of whoever sent it. `None`: they weren't invited.
pub fn segna_risposta(esistente: &str, chi: &Invitata) -> Esito<Option<String>> {
    let mut cal = apri(esistente)?;
    let mut messa = false;
    for c in cal.components.iter_mut().filter(|c| c.component_type == Tipo::VEvent) {
        for e in c.entries.iter_mut().filter(|e| e.name == P::Attendee) {
            if persona(e).is_none_or(|p| solo_indirizzo(&p) != chi.address) { continue }
            let s = match chi.state { "accepted" => Stato::Accepted, "declined" => Stato::Declined, "tentative" => Stato::Tentative, _ => continue };
            match e.params.iter_mut().find(|p| p.name == N::Partstat) { Some(p) => p.value = PV::Partstat(s), None => e.params.push(calcard::icalendar::ICalendarParameter { name: N::Partstat, value: PV::Partstat(s) }) }
            messa = true;
        }
    }
    Ok(messa.then(|| finisci(cal)))
}

/// The name of the new event in the calendar: always the same for the same event.
pub fn nome_file(uid: &str) -> String {
    if (1..=200).contains(&uid.len()) && !uid.starts_with('.') && uid.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.@".contains(&b)) { format!("{uid}.ics") } else { format!("{}.ics", &crypto::sha256_hex(uid.as_bytes())[..40]) }
}
