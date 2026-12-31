//! Invitations and answers by mail (iMIP): what is sent to the guests, and what they answer.
use super::*;

/// The answers one can give.
pub fn valid_reply(s: &str) -> bool {
    matches!(s, "accepted" | "declined" | "tentative")
}
/// The invitation's first event as an answer by `who`: only what tells which event it is. (who invited, title, content)
pub fn response(content: &str, who: &MailAddress, how: &str) -> Outcome<(String, String, String)> {
    let (uid, from, parts) =
        groups(content)?.into_iter().next().ok_or_else(|| AppError::Missing(tr!("L'evento non c'è più")))?;
    let c = &parts[0];
    let org = c
        .property(&P::Organizer)
        .and_then(person)
        .map(|p| address_only(&p))
        .filter(|a| crate::compose::valid_address(a))
        .ok_or_else(|| AppError::Data(tr!("L'invito non dice a chi rispondere")))?;
    let mut cal = empty()?;
    zones(&from, &mut cal);
    let mut new = c.clone();
    new.component_ids.clear();
    new.entries.retain(|e| {
        matches!(
            e.name,
            P::Dtstart | P::Dtend | P::Duration | P::Summary | P::Sequence | P::RecurrenceId | P::Organizer | P::Rrule
        )
    });
    let n = if who.name.trim().is_empty() { String::new() } else { format!(";CN={}", quoted(&who.name)) };
    new.entries.extend(property(&format!(
        "UID:{}\r\nDTSTAMP:{}\r\nATTENDEE{n};PARTSTAT={}:mailto:{}\r\n",
        escape_text(&uid),
        utc_time(),
        how.to_uppercase(),
        who.address
    ))?);
    copy(&from, &new, &mut cal);
    cal.components[0].entries.extend(method_of("REPLY")?);
    Ok((org, text(c, P::Summary), finish(cal)))
}
pub(super) fn method_of(m: &str) -> Outcome<Vec<ICalendarEntry>> {
    Ok(read(&format!("BEGIN:VCALENDAR\r\nMETHOD:{m}\r\nEND:VCALENDAR\r\n"))?
        .remove(0)
        .components
        .remove(0)
        .entries
        .into_iter()
        .filter(|e| e.name == P::Method)
        .collect())
}
/// Our event as it's sent to the guests: without our own notices and without what is only for the calendar service.
pub fn by_invite(content: &str, cancel: bool) -> Outcome<String> {
    let mut cal = open(content)?;
    let k = cal
        .components
        .iter()
        .position(|c| c.component_type == Kind::VCalendar)
        .ok_or_else(|| AppError::Internal("calendario senza inizio".into()))?;
    cal.components[k].entries.retain(|e| e.name != P::Method);
    cal.components[k].entries.extend(method_of(if cancel { "CANCEL" } else { "REQUEST" })?);
    for c in cal.components.iter_mut().filter(|c| c.component_type == Kind::VEvent) {
        c.component_ids.clear();
        for e in &mut c.entries {
            e.params.retain(|p| p.name != N::ScheduleAgent)
        }
        if cancel {
            let v = version(c);
            replace_properties(c, &VERSION, &v)?;
            replace_properties(c, &[P::Status], "STATUS:CANCELLED\r\n")?
        }
    }
    Ok(finish(cal))
}
/// Whom Posta itself invited to an event: with another service's invitations it doesn't meddle.
pub fn our_guests(content: &str) -> Outcome<Option<(String, Vec<String>)>> {
    let cal = open(content)?;
    let Some(c) = cal.components.iter().find(|c| c.component_type == Kind::VEvent && !c.has_property(&P::RecurrenceId))
    else {
        return Ok(None);
    };
    let our = |e: &ICalendarEntry| parameter(e, &N::ScheduleAgent).is_some_and(|v| format!("{v:?}").contains("Client"));
    let Some(org) = c.property(&P::Organizer).filter(|e| our(e)).and_then(person) else { return Ok(None) };
    Ok(Some((address_only(&org), c.properties(&P::Attendee).filter_map(invited).map(|i| i.address).collect())))
}
/// Who organises it, if it says so.
pub fn organizer(content: &str) -> Outcome<Option<String>> {
    Ok(open(content)?
        .components
        .iter()
        .filter(|c| c.component_type == Kind::VEvent)
        .find_map(|c| c.property(&P::Organizer).and_then(person))
        .map(|p| address_only(&p)))
}
/// An answer received by mail, written next to the name of whoever sent it. `None`: they weren't invited.
pub fn mark_reply(existing: &str, who: &Invited) -> Outcome<Option<String>> {
    let mut cal = open(existing)?;
    let mut put = false;
    for c in cal.components.iter_mut().filter(|c| c.component_type == Kind::VEvent) {
        for e in c.entries.iter_mut().filter(|e| e.name == P::Attendee) {
            if person(e).is_none_or(|p| address_only(&p) != who.address) {
                continue;
            }
            let s = match who.state {
                "accepted" => Status::Accepted,
                "declined" => Status::Declined,
                "tentative" => Status::Tentative,
                _ => continue,
            };
            match e.params.iter_mut().find(|p| p.name == N::Partstat) {
                Some(p) => p.value = PV::Partstat(s),
                None => {
                    e.params.push(calcard::icalendar::ICalendarParameter { name: N::Partstat, value: PV::Partstat(s) })
                }
            }
            put = true;
        }
    }
    Ok(put.then(|| finish(cal)))
}

/// The name of the new event in the calendar: always the same for the same event.
pub fn file_name(uid: &str) -> String {
    if (1..=200).contains(&uid.len())
        && !uid.starts_with('.')
        && uid.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.@".contains(&b))
    {
        format!("{uid}.ics")
    } else {
        format!("{}.ics", &crypto::sha256_hex(uid.as_bytes())[..40])
    }
}
