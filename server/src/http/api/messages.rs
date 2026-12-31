//! Folders, lists, a message with its check and attachments.
use super::*;

pub(super) async fn folders(State(a): State<App>, me: Me) -> ApiResult {
    let l = a.c.db.mailboxes(&me.u.id)?;
    Ok(Json(futures::future::join_all(l.iter().map(|x| a.c.mail.folders(&me.u.id, &x.id))).await.into()))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ListQuery {
    account_id: Option<String>,
    folder: Option<String>,
    cursor: Option<String>,
    q: Option<String>,
    unread: Option<String>,
    limit: Option<usize>,
    quick: Option<String>,
    fast: Option<String>,
}
/// Unified views: the inbox of all mailboxes, their sent mail, drafts, spam, trash or starred messages.
pub(super) async fn all(a: &App, u: &str, folder: Option<&str>) -> Outcome<Vec<ListSource>> {
    let c: Vec<String> = a.c.db.mailboxes(u)?.into_iter().map(|c| c.id).collect();
    if folder == Some(SENT) {
        return Ok(a.c.mail.sent(u, &c).await);
    }
    if folder == Some(SPAM) {
        return Ok(a.c.mail.spam(u, &c).await);
    }
    if folder == Some(DRAFTS) {
        return Ok(a.c.mail.drafts(u, &c).await);
    }
    if folder == Some(TRASH) {
        return Ok(a.c.mail.trash(u, &c).await);
    }
    if folder == Some(STARS) {
        return Ok(a.c.mail.starred_folders(u, &c).await);
    }
    Ok(c.into_iter().map(|mailbox| ListSource::new(mailbox, "INBOX")).collect())
}
pub(super) async fn listing(State(a): State<App>, me: Me, QueryParams(q): QueryParams<ListQuery>) -> ApiResult {
    let u = &me.u.id;
    let text = q.q.unwrap_or_default().trim().to_string();
    if text.len() > 500
        || q.folder.as_ref().is_some_and(|f| f.len() > 1000)
        || q.limit.is_some_and(|l| !(1..=200).contains(&l))
    {
        return Err(AppError::Data(tr!("Richiesta non valida")));
    }
    // "casella:lavoro" chooses which mailboxes to ask: the mail servers never see it.
    let (names, text) = crate::query::mailboxes(&text);
    let only = if names.is_empty() { None } else { Some(a.c.db.mailboxes_only(u, &names)?) };
    if let Some(t) = q.folder.as_deref().and_then(|f| f.strip_prefix(crate::topics::FOLDER)) {
        let v =
            a.c.mail
                .of_topic(
                    u,
                    t,
                    q.cursor.as_deref().filter(|c| !c.is_empty()),
                    q.limit.unwrap_or(me.u.preferences.page_size as usize),
                    q.unread.as_deref() == Some("1"),
                    &text,
                    only.as_ref(),
                )
                .await?;
        return with_reads(&a, u, v);
    }
    let mut s = match q.account_id.filter(|x| !x.is_empty()) {
        Some(c) => {
            a.c.db.must_own(u, &c)?;
            vec![ListSource::new(c, q.folder.filter(|f| !f.is_empty()).unwrap_or("INBOX".into()))]
        }
        None => all(&a, u, q.folder.as_deref()).await?,
    };
    if let Some(l) = &only {
        s.retain(|s| l.contains(&s.mailbox))
    }
    let f = Filter { text, unread_count: q.unread.as_deref() == Some("1"), ..Default::default() };
    let (cursor, limit) =
        (q.cursor.as_deref().filter(|c| !c.is_empty()), q.limit.unwrap_or(me.u.preferences.page_size as usize));
    if q.quick.as_deref() == Some("1") && cursor.is_none() {
        // Searching: what the same search found last time, while the mail servers look everywhere.
        let v = if f.text.is_empty() {
            a.c.mail.ready(u, &s, limit, f.unread_count)?
        } else {
            a.c.mail.previous_search(u, &s, &f)?
        };
        if let Some(v) = v {
            return with_reads(&a, u, v);
        }
    }
    let v = a.c.mail.list_all(u, &s, cursor, limit, &f, true, q.fast.as_deref() == Some("1")).await?;
    if !f.text.is_empty() {
        a.c.mail.keep_search(u, &s, &f, cursor.is_none(), &v)
    }
    // Not when searching, which costs the mail server a lot, nor with late mailboxes: there the next page is asked for right away.
    if f.text.is_empty()
        && v["pending"].as_array().is_none_or(Vec::is_empty)
        && let Some(c) = v["cursor"].as_str()
    {
        a.c.mail.bring_forward(u, &s, c, limit, f.unread_count)
    }
    with_reads(&a, u, v)
}
/// Next to messages sent asking to know it, whether and when they were opened.
pub(super) fn with_reads(a: &App, u: &str, mut v: Value) -> ApiResult {
    for k in ["messages", "related"] {
        for m in v[k].as_array_mut().into_iter().flatten() {
            // The picture goes with the message: the page asks only for those that exist, and once.
            for who in ["from", "to"] {
                if let Some(x) = m[who].get_mut(0)
                    && let Some(f) = x["address"].as_str().and_then(|i| a.c.images.version(u, i))
                {
                    x["photo"] = f.into()
                }
            }
            if let (Some(c), Some(id)) = (m["accountId"].as_str(), m["messageId"].as_str())
                && let Some(l) = a.c.db.openings_of(u, c, id)?
            {
                m["reads"] = l
            }
        }
    }
    Ok(Json(v))
}
/// How long to look in Sent for messages followed before subject and recipients were kept: the rest next time.
/// Messages sent asking to know whether they get opened, newest first.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Tracked {
    account_id: String,
    message_id: String,
}
/// Where that very message is in Sent, as an address of the page: the apps open the same ones from notifications.
pub(super) async fn open_tracked(State(a): State<App>, me: Me, QueryParams(d): QueryParams<Tracked>) -> ApiResult {
    if a.c.db.openings_of(&me.u.id, &d.account_id, &d.message_id)?.is_none() {
        return Err(AppError::Missing(tr!("Questo messaggio non c'è più")));
    }
    let r =
        a.c.mail
            .find_sent(&me.u.id, &d.account_id, &d.message_id)
            .await?
            .ok_or_else(|| AppError::Missing(tr!("Questo messaggio non c'è più")))?;
    Ok(Json(json!({"url": page_of(&a.c.cfg.base, &r)})))
}
pub(super) fn page_of(base: &url::Url, r: &Ref) -> String {
    let mut u = base.clone();
    if let Ok(mut p) = u.path_segments_mut() {
        p.clear().extend(["mail", &r.account_id, &r.folder]);
    }
    format!("{}?open={}.{}.{}", u.path(), r.account_id, r.uid_validity, r.uid)
}
/// The user no longer cares whether this message gets opened.
pub(super) async fn forget_tracked(State(a): State<App>, me: Me, JsonBody(d): JsonBody<Tracked>) -> ApiResult {
    if !a.c.db.forget_tracked(&me.u.id, &d.account_id, &d.message_id)? {
        return Err(AppError::Missing(tr!("Questo messaggio non c'è più")));
    }
    Ok(Json(json!({"ok": true})))
}
pub(super) async fn tracked(State(a): State<App>, me: Me) -> ApiResult {
    let u = &me.u.id;
    a.c.mail.complete_tracked(u).await?;
    let l = a.c.db.tracked(u)?;
    let messages: Vec<Value> = l
        .into_iter()
        .map(|(c, m, written, d, reads)| {
            let d = d.unwrap_or_else(|| json!({"subject": "", "to": []}));
            json!({
                "accountId": c,
                "messageId": m,
                "subject": d["subject"],
                "to": d["to"],
                "sentAt": d["sentAt"].as_str().map_or_else(|| iso(written), String::from),
                "reads": reads,
            })
        })
        .collect();
    Ok(Json(json!({"messages": messages})))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MessageQuery {
    pub(super) account_id: String,
    folder: String,
    uid: u32,
    uid_validity: String,
    remote: Option<String>,
    pixel: Option<String>,
    index: Option<usize>,
    part: Option<String>,
    inside: Option<String>,
    /** Of an invitation: the reader's time zone, and whether to look for it in the calendars. */
    pub(super) tz: Option<String>,
    pub(super) saved: Option<String>,
    view: Option<String>,
    all: Option<String>,
    name: Option<String>,
}
impl MessageQuery {
    pub(super) fn reference(&self) -> Outcome<Ref> {
        let r = Ref {
            account_id: self.account_id.clone(),
            folder: self.folder.clone(),
            uid: self.uid,
            uid_validity: self.uid_validity.clone(),
        };
        valid_reference(&r).map(|_| r)
    }
}
pub(super) async fn message(State(a): State<App>, me: Me, QueryParams(q): QueryParams<MessageQuery>) -> ApiResult {
    let is_remote = match q.remote.as_deref() {
        None => None,
        Some("1") => Some(true),
        Some("0") => Some(false),
        _ => return Err(AppError::Data(tr!("Richiesta non valida"))),
    };
    let r = q.reference()?;
    let mut v = tokio::time::timeout(
        Duration::from_secs(60),
        a.c.mail.message(
            &me.u.id,
            &r,
            is_remote,
            me.u.preferences.images(),
            me.u.preferences.block_trackers,
            q.pixel.as_deref() == Some("1"),
            &a.c.images,
        ),
    )
    .await
    .map_err(|_| {
        AppError::Time(tr!("Il server di posta impiega troppo a mandare questo messaggio. Riprova fra poco."))
    })??;
    if let Some(id) = v["messageId"].as_str()
        && let Some(l) = a.c.db.openings_of(&me.u.id, &r.account_id, id)?
    {
        v["reads"] = l
    }
    if let Some(m) = a.c.mail.note_row(&me.u.id, &r)
        && let Err(e) = crate::habits::learn(&a.c.db, &me.u.id, &m, true)
    {
        tracing::warn!(error = %e, "abitudini: non imparato")
    }
    if let Some(l) = a.c.mail.looks_like_spam(&me.u.id, &r).await {
        v["spam"] = l.into()
    }
    Ok(Json(v))
}
/// A message kept on the device to be read without the server. Nobody opened it: nothing is learned from it,
/// and nothing is asked to whoever wrote it.
pub(super) async fn to_keep(State(a): State<App>, me: Me, QueryParams(q): QueryParams<MessageQuery>) -> ApiResult {
    let r = q.reference()?;
    let mut v = tokio::time::timeout(
        Duration::from_secs(60),
        a.c.mail.message_to_keep(&me.u.id, &r, me.u.preferences.block_trackers, &a.c.images),
    )
    .await
    .map_err(|_| {
        AppError::Time(tr!("Il server di posta impiega troppo a mandare questo messaggio. Riprova fra poco."))
    })??;
    if let Some(id) = v["messageId"].as_str()
        && let Some(l) = a.c.db.openings_of(&me.u.id, &r.account_id, id)?
    {
        v["reads"] = l
    }
    if let Some(l) = a.c.mail.looks_like_spam(&me.u.id, &r).await {
        v["spam"] = l.into()
    }
    Ok(Json(v))
}
#[derive(Deserialize)]
pub(super) struct Check {
    #[serde(flatten)]
    reference: Ref,
    /** Opening a message: the outcome of last time is enough. */
    #[serde(default)]
    once: bool,
}
pub(super) async fn check(
    State(a): State<App>,
    me: Me,
    JsonBody(x): JsonBody<Check>,
) -> Outcome<Json<crate::check::Report>> {
    valid_reference(&x.reference)?;
    a.c.db.must_own(&me.u.id, &x.reference.account_id)?;
    if x.once
        && let Some(s) = a.c.db.check_result(&x.reference.account_id, &check_fingerprint(&a, &x.reference))?
        && let Ok(r) = serde_json::from_str(&s)
    {
        return crate::corrections::settled(&a.c.db, &me.u.id, r).map(Json);
    }
    check_message(&a, &me.u.id, &x.reference).await.map(Json)
}
#[derive(Deserialize)]
pub(super) struct WrongCheck {
    #[serde(flatten)]
    reference: Ref,
    /** False takes back what was said. */
    wrong: bool,
}
/// "This warning is wrong": it holds for this message and its attachments, and the model learns it for those alike.
pub(super) async fn wrong_check(
    State(a): State<App>,
    me: Me,
    JsonBody(x): JsonBody<WrongCheck>,
) -> Outcome<Json<crate::check::Report>> {
    valid_reference(&x.reference)?;
    a.c.db.must_own(&me.u.id, &x.reference.account_id)?;
    a.limits
        .attempt(&[(&format!("avvisi:{}", me.u.id), 120)])
        .map_err(|_| AppError::Code(429, tr!("Troppe richieste. Riprova fra qualche minuto.")))?;
    let known = a.c.db.check_result(&x.reference.account_id, &check_fingerprint(&a, &x.reference))?;
    let r: crate::check::Report = match known.and_then(|s| serde_json::from_str(&s).ok()) {
        Some(r) => r,
        None => examine_message(&a, &me.u.id, &x.reference).await?,
    };
    crate::corrections::learn_check(&a.c.db, &me.u.id, &r, x.wrong)?;
    crate::corrections::settled(&a.c.db, &me.u.id, r).map(Json)
}
/// Which message, and what it was checked with. Not by sender or Message-ID: whoever writes chooses those, and a dangerous
/// message would pass for one already seen.
pub(super) fn check_fingerprint(a: &App, r: &Ref) -> String {
    let with = (
        crate::check::VERSION,
        a.c.cfg.antivirus.is_some(),
        a.c.cfg.virus && crate::virus::Lists::of_server(&a.c.cfg).prepared(),
        language::current().short_code(),
    );
    crypto::sha256_hex(json!([r.account_id, r.folder, r.uid_validity, r.uid, with]).to_string().as_bytes())
}
/// Antivirus and signs of fraud, less what the user said is wrong.
pub async fn check_message(a: &App, u: &str, r: &Ref) -> Outcome<crate::check::Report> {
    crate::corrections::settled(&a.c.db, u, examine_message(a, u, r).await?)
}
/// The outcome as it is found, and remembered. One at a time: it needs the whole message in memory.
async fn examine_message(a: &App, u: &str, r: &Ref) -> Outcome<crate::check::Report> {
    static SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    valid_reference(r)?;
    a.c.db.must_own(u, &r.account_id)?;
    tokio::time::timeout(Duration::from_secs(80), async {
        let _p = SLOT.acquire().await;
        let raw = a.c.mail.raw_calmly(u, r).await?;
        let e = crate::check::check(
            a.c.cfg.antivirus.as_deref(),
            Some(crate::virus::Lists::of_server(&a.c.cfg)).filter(|e| a.c.cfg.virus && e.prepared()).as_ref(),
            raw,
        )
        .await;
        if e.full {
            a.c.db.mark_check(
                &r.account_id,
                &check_fingerprint(a, r),
                &serde_json::to_string(&e).unwrap_or_default(),
            )?
        }
        Ok(e)
    })
    .await
    .map_err(|_| {
        AppError::Time(tr!(
            "Il controllo impiega troppo: il messaggio è molto grande o il server è occupato. Riprova fra poco."
        ))
    })?
}
#[derive(Deserialize)]
pub(super) struct UnsubscribeRequest {
    #[serde(flatten)]
    r: Ref,
    /** The reader was told that the sender may be forged, and goes on. */
    #[serde(default)]
    forged: bool,
}
/// One-click unsubscribe (RFC 8058). The address is read again from the message: the caller can't choose it.
pub(super) async fn unsubscribe(
    State(a): State<App>,
    me: Me,
    JsonBody(UnsubscribeRequest { r, forged }): JsonBody<UnsubscribeRequest>,
) -> ApiResult {
    valid_reference(&r)?;
    a.limits
        .attempt(&[(&format!("disdici:{}", me.u.id), 60)])
        .map_err(|_| AppError::Code(429, tr!("Troppe richieste. Riprova fra qualche minuto.")))?;
    let Some((msg::Unsubscribe::Click { url, host }, from)) = a.c.mail.unsubscription(&me.u.id, &r, forged).await?
    else {
        return Err(AppError::Data(tr!("Questo messaggio non permette la disiscrizione con un clic")));
    };
    crate::network::unsubscribe(&url, a.c.cfg.fake_unsubscriptions.as_ref()).await?;
    if !from.is_empty() {
        a.c.db.mark_unsubscription(&me.u.id, &r.account_id, &from)?
    }
    Ok(Json(json!({"ok": true, "host": host})))
}
/// Who sends newsletters and lists, across all mailboxes.
pub(super) async fn mailing_lists(State(a): State<App>, me: Me) -> ApiResult {
    let c: Vec<String> = a.c.db.mailboxes(&me.u.id)?.into_iter().map(|c| c.id).collect();
    Ok(Json(a.c.mail.list_senders(&me.u.id, &c).await?))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct MailingList {
    account_id: String,
    address: String,
}
/// Moves a sender's list mail to the trash, a bit at a time: with thousands of messages a single request would take
/// too long. The caller goes on until `remaining` is zero, and keeps what is needed to undo.
pub(super) async fn trash_list(State(a): State<App>, me: Me, JsonBody(x): JsonBody<MailingList>) -> ApiResult {
    let mut l = a.c.mail.list_messages(&me.u.id, &x.account_id, &x.address)?;
    let remain = l.len().saturating_sub(500);
    l.truncate(500);
    let n = l.len();
    let undo = if n == 0 { json!([]) } else { execute_actions(&a, &me.u.id, l, &Action::Delete).await?["undo"].take() };
    Ok(Json(json!({"undo": undo, "moved": n, "remaining": remain})))
}
/// The attachment asked for: also one inside an attached message (`inside`: the way down, "0" or "0.2").
pub(super) async fn find_attachment(a: &App, u: &str, q: &MessageQuery) -> Outcome<compose::File> {
    let r = q.reference()?;
    let mut f = match (q.index, &q.part) {
        (Some(i), None) => a.c.mail.attachment(u, &r, i).await?,
        (None, Some(p)) => a.c.mail.part_attachment(u, &r, p).await?,
        _ => return Err(AppError::Data(tr!("Indica l'allegato"))),
    };
    let steps = q
        .inside
        .as_deref()
        .unwrap_or("")
        .split('.')
        .filter(|s| !s.is_empty())
        .map(str::parse::<usize>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| AppError::Data(tr!("Allegato non valido")))?;
    if steps.len() > 8 {
        return Err(AppError::Data(tr!("Allegato non valido")));
    }
    for i in steps {
        if !msg::is_message(&f.name, &f.kind) {
            return Err(AppError::Data(tr!("Allegato non valido")));
        }
        let x = msg::read(&f.data)
            .attachments
            .into_iter()
            .nth(i)
            .ok_or_else(|| AppError::Missing(tr!("Allegato non trovato")))?;
        f = compose::File { name: msg::attachment_name(x.name.as_deref(), &x.kind, i), kind: x.kind, data: x.data };
    }
    Ok(f)
}
/// An electronic invoice, already divided into labelled rows.
pub(super) async fn invoice_attachment(
    State(a): State<App>,
    me: Me,
    QueryParams(q): QueryParams<MessageQuery>,
) -> ApiResult {
    let l = crate::sanitize::invoices_apart(&find_attachment(&a, &me.u.id, &q).await?.data).await;
    if l.is_empty() {
        return Err(AppError::Data(tr!("Questo allegato non è una fattura elettronica che so leggere: scaricalo.")));
    }
    Ok(Json(crate::invoices::view(&l)))
}
/// Several attachments in one .zip. `all`: indexes ("0,2") or parts ("p2,p3.1") as in the message; `name`: the folder inside.
pub(super) async fn attachments_together(
    State(a): State<App>,
    me: Me,
    QueryParams(q): QueryParams<MessageQuery>,
) -> Outcome<Response> {
    let wrong = || AppError::Data(tr!("Allegato non valido"));
    let chosen: Vec<&str> = q.all.as_deref().unwrap_or("").split(',').filter(|s| !s.is_empty()).collect();
    if chosen.is_empty() || chosen.len() > 200 {
        return Err(wrong());
    }
    let (mut file, mut weigh) = (vec![], 0);
    for s in chosen {
        let (index, part) = match s.strip_prefix('p') {
            Some(p) => (None, Some(p.to_string())),
            None => (Some(s.parse().map_err(|_| wrong())?), None),
        };
        let f = find_attachment(
            &a,
            &me.u.id,
            &MessageQuery {
                account_id: q.account_id.clone(),
                folder: q.folder.clone(),
                uid_validity: q.uid_validity.clone(),
                index,
                part,
                inside: None,
                tz: None,
                saved: None,
                remote: None,
                pixel: None,
                view: None,
                all: None,
                name: None,
                ..q
            },
        )
        .await?;
        weigh += f.data.len() as u64;
        a.c.mail.too_large(weigh)?;
        file.push(f);
    }
    let z = tokio::task::spawn_blocking(move || crate::zip::archive(q.name.as_deref().unwrap_or(""), &file))
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip"),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"allegati.zip\""),
            (header::CONTENT_SECURITY_POLICY, "default-src 'none'; sandbox"),
        ],
        z,
    )
        .into_response())
}
pub(super) async fn attachment(
    State(a): State<App>,
    me: Me,
    QueryParams(q): QueryParams<MessageQuery>,
) -> Outcome<Response> {
    if q.view.as_deref() == Some("pdf") {
        return Ok(show_pdf(find_attachment(&a, &me.u.id, &q).await));
    }
    let f = find_attachment(&a, &me.u.id, &q).await?;
    let simple: String =
        f.name.chars().map(|c| if c.is_ascii_graphic() && !"\"\\".contains(c) || c == ' ' { c } else { '_' }).collect();
    let name = percent_encoding::utf8_percent_encode(&f.name, percent_encoding::NON_ALPHANUMERIC);
    // Always as a download: apart from a PDF asked for as such, an attachment never opens as a page of this site.
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{simple}\"; filename*=UTF-8''{name}")),
            (header::CONTENT_SECURITY_POLICY, "default-src 'none'; sandbox".into()),
        ],
        f.data,
    )
        .into_response())
}
/// A PDF to show in the browser's own reader, inside our page. Only what really is a PDF, whatever its name says; anything
/// else, errors included, comes out as plain text: never as a page.
pub(super) fn show_pdf(f: Outcome<compose::File>) -> Response {
    let (state, kind, data) = match f {
        Ok(f) if f.data[..f.data.len().min(1024)].windows(5).any(|w| w == b"%PDF-") => {
            (StatusCode::OK, "application/pdf", f.data)
        }
        Ok(_) => (
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "text/plain; charset=utf-8",
            tr!("Questo file non è un PDF leggibile. Puoi comunque scaricarlo.").into_bytes(),
        ),
        Err(e) => {
            let t = e.to_string();
            (e.into_response().status(), "text/plain; charset=utf-8", t.into_bytes())
        }
    };
    // No `sandbox` here: the browsers' readers don't start with it.
    (
        state,
        [
            (header::CONTENT_TYPE, kind),
            (header::CONTENT_DISPOSITION, "inline"),
            (header::CONTENT_SECURITY_POLICY, "frame-ancestors 'self'"),
            (header::X_FRAME_OPTIONS, "SAMEORIGIN"),
        ],
        data,
    )
        .into_response()
}
/// An attached message, to read without downloading it. Its remote images load only when asked.
pub(super) async fn message_attachment(
    State(a): State<App>,
    me: Me,
    QueryParams(q): QueryParams<MessageQuery>,
) -> ApiResult {
    let f = find_attachment(&a, &me.u.id, &q).await?;
    if !msg::is_message(&f.name, &f.kind) {
        return Err(AppError::Data(tr!("Questo allegato non è un messaggio")));
    }
    let v = a.c.mail.attached_message(&me.u.id, &f.data, q.remote.as_deref() == Some("1"), &a.c.images);
    Ok(Json(tokio::time::timeout(Duration::from_secs(60), v).await.map_err(|_| {
        AppError::Time(tr!("Il server di posta impiega troppo a mandare questo messaggio. Riprova fra poco."))
    })?))
}
#[derive(Deserialize)]
pub(super) struct AddressOnly {
    email: String,
    /** The version written in the list: with it the picture can be kept for long. */
    v: Option<String>,
}
pub(super) async fn photo(State(a): State<App>, me: Me, QueryParams(q): QueryParams<AddressOnly>) -> Outcome<Response> {
    if !compose::valid_address(q.email.trim()) || q.email.len() > 320 {
        return Err(AppError::Data(tr!("Indirizzo non valido")));
    }
    if !me.u.preferences.contact_photos {
        return Err(AppError::Missing(tr!("Le foto dei contatti sono disattivate")));
    }
    let mut r = match a.c.images.photo(&me.u.id, &q.email).await {
        Some(i) => (
            [
                (header::CONTENT_TYPE, i.kind),
                (header::CONTENT_SECURITY_POLICY, "default-src 'none'; sandbox".into()),
                (
                    header::CACHE_CONTROL,
                    if q.v.is_some() { "private, max-age=2592000, immutable" } else { "private, max-age=86400" }.into(),
                ),
            ],
            i.data,
        )
            .into_response(),
        None => AppError::Missing(tr!("Nessuna foto")).into_response(),
    };
    // The browser remembers "there isn't one" too, so it doesn't ask for every row.
    r.headers_mut().entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("private, max-age=3600"));
    Ok(r)
}
