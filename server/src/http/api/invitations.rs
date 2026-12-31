//! Appointments inside a message: an attached .ics, the answer to whoever invites, an event proposed from the text. And
//! those of an .ics that comes from the computer or the phone.
use super::*;
use crate::calendar;

const SLOW: Duration = Duration::from_secs(60);
fn slow<E>(_: E) -> AppError {
    AppError::Time(tr!("Il server di posta impiega troppo a mandare questo messaggio. Riprova fra poco."))
}

/// The text of an .ics attached to a message.
async fn ics(a: &App, user: &str, q: &MessageQuery) -> Outcome<String> {
    let f = tokio::time::timeout(SLOW, find_attachment(a, user, q)).await.map_err(slow)??;
    if !calendar::e_ics(&f.kind, &f.name) {
        return Err(AppError::Data(tr!("In questo file non c'è un appuntamento")));
    }
    // Old programs don't write UTF-8: then each byte is a character.
    Ok(String::from_utf8(f.data).unwrap_or_else(|e| e.into_bytes().iter().map(|b| *b as char).collect()))
}
fn zone(q: &MessageQuery) -> &str {
    q.tz.as_deref().unwrap_or("UTC")
}

/// The appointments in an .ics received by mail; with `saved=1` also whether they are already in a calendar.
pub(super) async fn read_invite(State(a): State<App>, me: Me, QueryParams(q): QueryParams<MessageQuery>) -> ApiResult {
    let t = ics(&a, &me.u.id, &q).await?;
    Ok(Json(a.c.calendars.invites(&me.u.id, t, zone(&q), q.saved.as_deref() == Some("1")).await?))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Keep {
    message: MessageQuery,
    calendar_id: String,
}
/// Puts them in a calendar, without answering anyone.
pub(super) async fn keep_invite(State(a): State<App>, me: Me, JsonBody(d): JsonBody<Keep>) -> ApiResult {
    let t = ics(&a, &me.u.id, &d.message).await?;
    Ok(Json(a.c.calendars.accept(&me.u.id, t, &d.calendar_id, zone(&d.message), false).await?))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Answer {
    message: MessageQuery,
    /** "accepted", "declined" or "tentative". */
    answer: String,
    /** Where to keep it; without, only the answer leaves. */
    calendar_id: Option<String>,
}
/// Yes, no or maybe to whoever sent an invitation.
pub(super) async fn answer_invite(State(a): State<App>, me: Me, JsonBody(d): JsonBody<Answer>) -> ApiResult {
    let t = ics(&a, &me.u.id, &d.message).await?;
    let calendar = d.calendar_id.as_deref().filter(|c| !c.is_empty());
    Ok(Json(a.c.reply_invite(&me.u.id, &d.message.account_id, t, &d.answer, calendar, zone(&d.message)).await?))
}
/// An .ics opened from the device: its text comes from there, no message has it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OpenedFile {
    content: String,
    tz: Option<String>,
    /** Also whether they are already in a calendar. */
    saved: Option<bool>,
}
impl OpenedFile {
    /// Some programs put an invisible mark before the text, and the calendar wouldn't start where it should.
    fn split(self) -> (String, String) {
        let zone = self.tz.unwrap_or_else(|| "UTC".into());
        (self.content.trim_start_matches('\u{feff}').into(), zone)
    }
}
pub(super) async fn read_file(State(a): State<App>, me: Me, JsonBody(d): JsonBody<OpenedFile>) -> ApiResult {
    let search = d.saved == Some(true);
    let (content, tz) = d.split();
    let mut v = a.c.calendars.invites(&me.u.id, content, &tz, search).await?;
    // An answer leaves from the mailbox that was invited, and a file doesn't say which one: here nobody is answered.
    for e in v["events"].as_array_mut().into_iter().flatten() {
        e["asks"] = json!(false)
    }
    Ok(Json(v))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct KeepFile {
    #[serde(flatten)]
    file: OpenedFile,
    calendar_id: String,
}
pub(super) async fn keep_file(State(a): State<App>, me: Me, JsonBody(d): JsonBody<KeepFile>) -> ApiResult {
    let (content, tz) = d.file.split();
    Ok(Json(a.c.calendars.accept(&me.u.id, content, &d.calendar_id, &tz, false).await?))
}
/// The appointment a message talks about, to fill in the form.
pub(super) async fn propose_event(
    State(a): State<App>,
    me: Me,
    QueryParams(q): QueryParams<MessageQuery>,
) -> ApiResult {
    use chrono::TimeZone;
    let tz = calendar::zone(zone(&q))?;
    let v = tokio::time::timeout(
        SLOW,
        a.c.mail.message(
            &me.u.id,
            &q.reference()?,
            Some(false),
            crate::types::Images::Trusted,
            true,
            false,
            &a.c.images,
        ),
    )
    .await
    .map_err(slow)??;
    let proposal = crate::language::spawn_blocking(move || {
        let text = v["text"]
            .as_str()
            .filter(|t| !t.trim().is_empty())
            .map(String::from)
            .unwrap_or_else(|| crate::sanitize::text_from_html(v["html"].as_str().unwrap_or("")));
        let written = v["date"].as_str().and_then(from_iso).unwrap_or_else(right_now);
        let written = tz.timestamp_millis_opt(written).single().map_or_else(Default::default, |x| x.naive_local());
        crate::suggest::suggest(v["subject"].as_str().unwrap_or(""), &text, written, tz)
    })
    .await
    .map_err(|_| AppError::Data(tr!("Richiesta non valida")))?;
    Ok(Json(json!(proposal)))
}
