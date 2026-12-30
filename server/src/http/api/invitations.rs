//! Appointments inside a message: an attached .ics, the answer to whoever invites, an event proposed from the text.
use super::*;
use crate::calendar;

const SLOW: Duration = Duration::from_secs(60);
fn slow<E>(_: E) -> Errore { Errore::Tempo(tr!("Il server di posta impiega troppo a mandare questo messaggio. Riprova fra poco.")) }

/// The text of an .ics attached to a message.
async fn ics(a: &App, user: &str, q: &Quale) -> Esito<String> {
    let f = tokio::time::timeout(SLOW, trova_allegato(a, user, q)).await.map_err(slow)??;
    if !calendar::e_ics(&f.tipo, &f.nome) { return Err(Errore::Dati(tr!("In questo allegato non c'è un appuntamento"))) }
    // Old programs don't write UTF-8: then each byte is a character.
    Ok(String::from_utf8(f.dati).unwrap_or_else(|e| e.into_bytes().iter().map(|b| *b as char).collect()))
}
fn zone(q: &Quale) -> &str { q.tz.as_deref().unwrap_or("UTC") }

/// The appointments in an .ics received by mail; with `saved=1` also whether they are already in a calendar.
pub(super) async fn read_invite(State(a): State<App>, io: Io, Domanda(q): Domanda<Quale>) -> Risposta {
    let t = ics(&a, &io.u.id, &q).await?;
    Ok(Json(a.c.calendari.inviti(&io.u.id, t, zone(&q), q.saved.as_deref() == Some("1")).await?))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Keep { message: Quale, calendar_id: String }
/// Puts them in a calendar, without answering anyone.
pub(super) async fn keep_invite(State(a): State<App>, io: Io, Corpo(d): Corpo<Keep>) -> Risposta {
    let t = ics(&a, &io.u.id, &d.message).await?;
    Ok(Json(a.c.calendari.accetta(&io.u.id, t, &d.calendar_id, zone(&d.message), false).await?))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Answer { message: Quale, /** "accepted", "declined" or "tentative". */ answer: String, /** Where to keep it; without, only the answer leaves. */ calendar_id: Option<String> }
/// Yes, no or maybe to whoever sent an invitation.
pub(super) async fn answer_invite(State(a): State<App>, io: Io, Corpo(d): Corpo<Answer>) -> Risposta {
    let t = ics(&a, &io.u.id, &d.message).await?;
    let calendar = d.calendar_id.as_deref().filter(|c| !c.is_empty());
    Ok(Json(a.c.rispondi_invito(&io.u.id, &d.message.account_id, t, &d.answer, calendar, zone(&d.message)).await?))
}
/// The appointment a message talks about, to fill in the form.
pub(super) async fn propose_event(State(a): State<App>, io: Io, Domanda(q): Domanda<Quale>) -> Risposta {
    use chrono::TimeZone;
    let tz = calendar::fuso(zone(&q))?;
    let v = tokio::time::timeout(SLOW, a.c.posta.messaggio(&io.u.id, &q.rif()?, Some(false), crate::types::Images::Trusted, true, false, &a.c.immagini)).await.map_err(slow)??;
    let proposal = crate::language::fuori(move || {
        let text = v["text"].as_str().filter(|t| !t.trim().is_empty()).map(String::from).unwrap_or_else(|| crate::sanitize::testo_da_html(v["html"].as_str().unwrap_or("")));
        let written = v["date"].as_str().and_then(da_iso).unwrap_or_else(adesso);
        let written = tz.timestamp_millis_opt(written).single().map_or_else(Default::default, |x| x.naive_local());
        crate::suggest::proponi(v["subject"].as_str().unwrap_or(""), &text, written, tz)
    }).await.map_err(|_| Errore::Dati(tr!("Richiesta non valida")))?;
    Ok(Json(json!(proposal)))
}
