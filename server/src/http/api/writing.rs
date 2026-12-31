//! Sending, drafts, big files, unfinished messages and the outbox.
use super::*;

pub(super) async fn read_draft(a: &App, u: &str, mut m: Multipart) -> Outcome<(Draft, Vec<File>)> {
    let broken = |e: axum::extract::multipart::MultipartError| {
        if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            AppError::Code(413, tr!("Gli allegati sono troppo grandi"))
        } else {
            AppError::Data(tr!("Richiesta non valida: {0}", e.body_text()))
        }
    };
    let (mut b, mut file, mut total): (Option<Draft>, Vec<File>, usize) = (None, vec![], 0);
    while let Some(p) = m.next_field().await.map_err(broken)? {
        if let Some(name) = p.file_name().map(String::from) {
            let kind = p.content_type().unwrap_or("application/octet-stream").to_string();
            let data = p.bytes().await.map_err(broken)?.to_vec();
            total += data.len();
            if total > a.c.cfg.max_attachments || file.len() >= 100 {
                return Err(AppError::Data(tr!(
                    "Gli allegati sono troppo grandi (al massimo {0} MB)",
                    a.c.cfg.max_attachments / 1048576
                )));
            }
            file.push(File { name: if name.is_empty() { "allegato".into() } else { name }, kind, data });
        } else if p.name() == Some("payload") {
            b = Some(
                serde_json::from_slice(&p.bytes().await.map_err(broken)?)
                    .map_err(|e| AppError::Data(tr!("Richiesta non valida: {0}", e)))?,
            );
        }
    }
    let b = b.ok_or_else(|| AppError::Data(tr!("Richiesta non valida: manca il messaggio")))?;
    if b.html.len() > 12_000_000
        || b.subject.chars().count() > 1000
        || [&b.to, &b.cc, &b.bcc].iter().any(|s| s.len() > 20_000)
    {
        return Err(AppError::Data(tr!("Il messaggio è troppo lungo")));
    }
    a.c.db.must_own(u, &b.account_id)?;
    for r in [b.forward_from.as_ref().map(|f| &f.reference), b.replace_draft.as_ref(), b.answering.as_ref()]
        .into_iter()
        .flatten()
    {
        valid_reference(r)?;
        a.c.db.must_own(u, &r.account_id)?
    }
    // Attachments of a message already in the mailbox (forward or resumed draft).
    if let Some(f) = &b.forward_from {
        for p in &f.parts {
            file.push(a.c.mail.part_attachment(u, &f.reference, p).await?)
        }
        if !f.indices.is_empty() {
            let l = msg::read(&a.c.mail.raw(u, &f.reference).await?).attachments;
            for &i in &f.indices {
                if let Some(x) = l.get(i) {
                    file.push(File {
                        name: msg::attachment_name(x.name.as_deref(), &x.kind, i),
                        kind: x.kind.clone(),
                        data: x.data.clone(),
                    })
                }
            }
        }
    }
    Ok((b, file))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OfMailbox {
    account_id: String,
}
/// How many bytes of attachments fit in a message sent from this mailbox.
pub(super) async fn send_limit(State(a): State<App>, me: Me, QueryParams(q): QueryParams<OfMailbox>) -> ApiResult {
    let c = a.c.db.mailbox(&me.u.id, &q.account_id)?;
    Ok(Json(json!({"files": compose::attachment_limit(&c.smtp, a.c.cfg.max_attachments, a.c.mail.internal).await})))
}
pub(super) async fn storages(State(a): State<App>, me: Me) -> ApiResult {
    let l: Vec<Value> =
        a.c.db
            .storages(&me.u.id)?
            .into_iter()
            .map(|(id, kind, email)| json!({"id": id, "kind": kind, "email": email}))
            .collect();
    let enabled: Vec<&str> = [Provider::Google, Provider::Microsoft]
        .into_iter()
        .filter(|c| a.c.db.client(*c).is_ok())
        .map(Provider::short_code)
        .collect();
    Ok(Json(json!({"drives": l, "available": enabled})))
}
/// For the notice in the sign-ins: "ok", "off" (Drive API not enabled), "missing" (nobody connected Drive) or "unknown".
pub(super) async fn check_storages(State(a): State<App>, me: Me) -> ApiResult {
    let mut state = "missing";
    for (id, kind, _) in a.c.db.storages(&me.u.id)? {
        if kind != Provider::Google.short_code() {
            continue;
        }
        match crate::drives::api_enabled(&a.c.db, &me.u.id, &id).await {
            Some(true) => {
                state = "ok";
                break;
            }
            Some(false) => state = "off",
            None if state != "off" => state = "unknown",
            None => {}
        }
    }
    Ok(Json(json!({"google": state})))
}
pub(super) async fn disconnect_storage(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    let v = a.c.db.storage(&me.u.id, &id);
    if !a.c.db.delete_storage(&me.u.id, &id)? {
        return Err(AppError::Missing(tr!("Spazio per i file non trovato")));
    }
    // As with mailboxes: the permission doesn't survive, unless something else still needs it.
    if let Ok((d, c)) = v {
        oauth::forget(&c, &d.email);
        if !a.c.db.same_sign_in(&id, c.who, &d.email)?
            && let Err(e) = oauth::revoke(&c, &d.renewal).await
        {
            tracing::warn!(error = %e, "accesso ai file non revocato")
        }
    }
    storages(State(a), me).await
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct NewUpload {
    drive_id: String,
    name: String,
    #[serde(default, rename = "type")]
    kind: String,
    size: u64,
}
pub(super) async fn begin_upload(State(a): State<App>, me: Me, JsonBody(d): JsonBody<NewUpload>) -> ApiResult {
    Ok(Json(a.uploads.begin(&a.c.db, &me.u.id, &d.drive_id, &d.name, &d.kind, d.size).await?))
}
#[derive(Deserialize)]
pub(super) struct StartAt {
    from: u64,
}
pub(super) async fn send_piece(
    State(a): State<App>,
    me: Me,
    Path(id): Path<String>,
    QueryParams(q): QueryParams<StartAt>,
    data: axum::body::Bytes,
) -> ApiResult {
    // Goes on even if whoever sent it drops: sent again, the piece isn't uploaded twice.
    let job =
        crate::language::spawn(async move { a.uploads.piece(&a.c.db, &me.u.id, &id, q.from, data.to_vec()).await });
    Ok(Json(job.await.map_err(|e| AppError::Internal(e.to_string()))??))
}
pub(super) async fn cancel_upload(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    a.uploads.cancel(&a.c.db, &me.u.id, &id).await?;
    Ok(Json(json!({"ok": true})))
}
/// Below this every mail server is fine with it: no need to ask.
pub(super) const LIGHT: usize = 5 * 1024 * 1024;
pub(super) async fn send(State(a): State<App>, me: Me, m: Multipart) -> ApiResult {
    let u = &me.u.id;
    let (b, file) = read_draft(&a, u, m).await?;
    let when = b.send_at.as_deref().map(future_time).transpose()?;
    let mailbox = a.c.db.mailbox(u, &b.account_id)?;
    let weight: usize = file.iter().map(|f| f.data.len()).sum();
    if weight > LIGHT {
        let max = compose::attachment_limit(&mailbox.smtp, a.c.cfg.max_attachments, a.c.mail.internal).await;
        let mb = |n: usize| format!("{:.1}", n as f64 / 1048576.0);
        if weight > max {
            return Err(AppError::Data(tr!(
                "Gli allegati pesano {0} MB: con questa casella possono pesare al massimo {1} MB in tutto",
                mb(weight),
                mb(max)
            )));
        }
    }
    let wait = b.undo_seconds.min(MAX_WAIT);
    let part = when.unwrap_or(right_now() + wait as i64 * 1000);
    let answer_by = b.await_until.as_deref().map(future_time).transpose()?;
    if answer_by.is_some_and(|t| t <= part) {
        return Err(AppError::Data(tr!("La risposta si può aspettare solo dopo che il messaggio è partito")));
    }
    let (mut html, text) = sign(&a, u, &mailbox, &b, outgoing_apart(&b.html).await?, part).await?;
    let marker = b.track.then(openings::new_marker);
    if marker.is_some() && b.track_notice {
        html += &openings::notice()
    }
    if let Some(s) = &marker {
        html += &openings::image(&openings::prefix(&a.c.cfg.base), s)
    }
    let (p, dest) = compose::compose(&mailbox, &b, (html, text), &file)?;
    if dest.is_empty() {
        return Err(AppError::Data(tr!("Aggiungi almeno un destinatario")));
    }
    if let Some(t) = answer_by {
        a.c.await_answer(
            &mailbox.id,
            &p.id,
            t,
            &json!({"subject": b.subject, "to": dest.iter().take(20).collect::<Vec<_>>(), "sentAt": iso(part)}),
        )?;
        a.c.event(u, json!({"type": "awaited"}))
    }
    if let Some(s) = &marker {
        a.c.db.track(u, &mailbox.id, s, &p.id, part)?;
        a.c.db.describe_trace(
            u,
            &mailbox.id,
            &p.id,
            &json!({"subject": b.subject, "to": dest.iter().take(20).collect::<Vec<_>>(), "sentAt": iso(part)}),
        )?;
    }
    let mut out = json!({"messageId": p.id, "savedToSent": false, "warning": null});
    if when.is_some() || wait > 0 {
        let t = part;
        let id = a.c.enqueue(
            u,
            &mailbox.id,
            t,
            when.is_some(),
            &Envelope { raw: crypto::b64(&p.raw), answering: b.answering.clone(), assistant: None },
        )?;
        out["queued"] = json!({"id": id, "sendAt": iso(t), "scheduled": when.is_some()});
    } else {
        let envelope = Envelope { raw: crypto::b64(&p.raw), answering: b.answering.clone(), assistant: None };
        let c = mailbox.id.clone();
        let (saved, notice) = match a.c.dispatch_now(u, mailbox, envelope, p.raw).await {
            Ok(x) => x,
            Err(e) => {
                if marker.is_some() {
                    a.c.db.withdraw_trace(u, &c, &p.id)?
                }
                a.c.db.never_left(&c, &p.id)?;
                return Err(e);
            }
        };
        out["savedToSent"] = saved.into();
        out["warning"] = notice.into();
    }
    if let Some(r) = &b.replace_draft {
        let _ = a.c.mail.remove_draft(u, r).await;
    }
    if let Some(x) = &b.autosave {
        a.c.db.remove_half_done(u, x)?
    }
    a.c.db.remember_recipients(u, &dest)?;
    Ok(Json(out))
}
pub async fn in_drafts(a: &App, u: &str, mailbox: &str, raw: &[u8]) -> Outcome<Value> {
    let c =
        a.c.mail
            .special(u, mailbox, FolderUse::Drafts)
            .await?
            .ok_or_else(|| AppError::Server(tr!("In questa casella non c'è una cartella Bozze")))?;
    let n = a.c.mail.add(u, mailbox, &c, raw, "\\Draft \\Seen").await?;
    Ok(json!({"draft": n.map(|(v, uid)| Ref { account_id: mailbox.into(), folder: c, uid, uid_validity: v })}))
}
pub(super) async fn draft(State(a): State<App>, me: Me, m: Multipart) -> ApiResult {
    let (b, file) = read_draft(&a, &me.u.id, m).await?;
    let mailbox = a.c.db.mailbox(&me.u.id, &b.account_id)?;
    let (p, _) = compose::compose(&mailbox, &b, outgoing_apart(&b.html).await?, &file)?;
    let r = in_drafts(&a, &me.u.id, &mailbox.id, &p.raw).await?;
    if let Some(v) = &b.replace_draft {
        let _ = a.c.mail.remove_draft(&me.u.id, v).await;
    }
    if let Some(x) = &b.autosave {
        a.c.db.remove_half_done(&me.u.id, x)?
    }
    Ok(Json(r))
}
/// Text and quoted part of an unfinished message, with the pictures of the original (images.rs keeps them within 15 MB); the attachments aren't there.
pub(super) const MAX_HALF_DONE: usize = 24 * 1024 * 1024;
pub(super) async fn half_done(State(a): State<App>, me: Me) -> ApiResult {
    let mut l = vec![];
    for (id, t, c) in a.c.db.half_done(&me.u.id)? {
        if let Ok(m) = serde_json::from_slice::<HalfDone>(&c) {
            l.push(json!({"id": id, "updatedAt": iso(t), "subject": m.subject, "to": m.to}))
        }
    }
    Ok(Json(l.into()))
}
pub(super) async fn one_half_done(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    let (_, _, c) =
        a.c.db
            .half_done(&me.u.id)?
            .into_iter()
            .find(|x| x.0 == id)
            .ok_or_else(|| AppError::Missing(tr!("Questo messaggio non c'è più")))?;
    let mut m: HalfDone = serde_json::from_slice(&c).map_err(|e| AppError::Internal(e.to_string()))?;
    // It goes back into a page: it passes through the same filters as what is sent.
    m.html = outgoing_apart(&m.html).await?.0;
    Ok(Json(json!(m)))
}
pub(super) async fn save_half_done(
    State(a): State<App>,
    me: Me,
    Path(id): Path<String>,
    JsonBody(m): JsonBody<HalfDone>,
) -> ApiResult {
    if !(8..=64).contains(&id.len()) || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
        return Err(AppError::Data(tr!("Identificativo non valido")));
    }
    a.c.db.save_half_done(&me.u.id, &id, &serde_json::to_vec(&m).map_err(|e| AppError::Internal(e.to_string()))?)?;
    Ok(Json(json!({"updatedAt": iso(right_now())})))
}
pub(super) async fn remove_half_done(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    a.c.db.remove_half_done(&me.u.id, &id)?;
    Ok(Json(json!({"ok": true})))
}
pub(super) async fn outgoing(State(a): State<App>, me: Me) -> ApiResult {
    let mut l = vec![];
    for x in a.c.db.outgoing(&me.u.id)? {
        let (raw, envelope) = a.c.envelope(&x)?;
        let r = msg::summary(
            &raw[..raw.windows(4).position(|w| w == b"\r\n\r\n").map_or(raw.len(), |p| p + 4)],
            None,
            0,
            None,
        );
        l.push(json!({
            "id": x.id,
            "accountId": x.account_id,
            "sendAt": iso(x.due),
            "scheduled": x.scheduled,
            "state": x.state,
            "attempts": x.attempts,
            "error": x.error,
            "subject": r.subject,
            "to": r.to,
            "assistant": envelope.assistant,
        }));
    }
    Ok(Json(l.into()))
}
pub(super) fn own_outgoing(a: &App, u: &str, id: &str) -> Outcome<crate::db::Outgoing> {
    a.c.db
        .one_outgoing(id)?
        .filter(|x| x.user_id == u)
        .ok_or_else(|| AppError::Code(410, tr!("Il messaggio è già partito")))
}
pub(super) fn remove_notice(a: &App, u: &str, id: &str) {
    let (c, u, id) = (a.c.clone(), u.to_string(), id.to_string());
    tokio::spawn(async move { c.remove_outgoing_notice(&u, &id).await });
}
/// Stops the send and puts the message back in Drafts.
/// Cancelled or thrown away: if it was to be followed, there will be no openings, and no answer to wait for.
pub(super) fn never_left(a: &App, u: &str, x: &crate::db::Outgoing) -> Outcome<()> {
    let Some(id) = a.c.envelope(x).ok().and_then(|(raw, _)| msg::summary(&raw, None, 0, None).thread.message_id) else {
        return Ok(());
    };
    a.c.db.never_left(&x.account_id, &id)?;
    a.c.event(u, json!({"type": "awaited"}));
    a.c.db.withdraw_trace(u, &x.account_id, &id)
}
pub(super) async fn cancel_outgoing(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    let x = own_outgoing(&a, &me.u.id, &id)?;
    if ["sent", "saving"].contains(&x.state.as_str()) {
        return Err(AppError::Code(410, tr!("Il messaggio è già partito: manca solo la copia in Inviati")));
    }
    if x.state == "sending" || !a.c.db.outgoing_state(&id, &x.state, "sending", None, None)? {
        return Err(AppError::Code(410, tr!("Il messaggio sta già partendo")));
    }
    let outcome = async {
        let (raw, _) = a.c.envelope(&x)?;
        in_drafts(&a, &me.u.id, &x.account_id, &raw).await
    }
    .await;
    match outcome {
        Ok(v) => {
            never_left(&a, &me.u.id, &x)?;
            a.c.db.withdraw_outgoing(&id)?;
            a.c.event(&me.u.id, json!({"type": "outbox"}));
            remove_notice(&a, &me.u.id, &id);
            Ok(Json(v))
        }
        // It neither leaves nor gets lost: it waits for a decision.
        Err(e) => {
            a.c.db.outgoing_state(
                &id,
                "sending",
                "failed",
                None,
                Some(&tr!("Invio annullato, ma non è stato possibile salvarlo in Bozze")),
            )?;
            Err(e)
        }
    }
}
pub(super) async fn outgoing_now(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    let x = own_outgoing(&a, &me.u.id, &id)?;
    // A message already sent never leaves again: only the copy in Sent is retried.
    let then = if x.state == "sent" { "sent" } else { "waiting" };
    if ["sending", "saving"].contains(&x.state.as_str())
        || !a.c.db.outgoing_state(&id, &x.state, then, Some(right_now()), None)?
    {
        return Err(AppError::Code(410, tr!("Il messaggio sta già partendo")));
    }
    a.c.wake();
    Ok(Json(json!({"ok": true})))
}
pub(super) async fn discard_outgoing(State(a): State<App>, me: Me, Path(id): Path<String>) -> ApiResult {
    let x = own_outgoing(&a, &me.u.id, &id)?;
    let meanwhile = if x.state == "sent" { "saving" } else { "sending" };
    if ["sending", "saving"].contains(&x.state.as_str())
        || !a.c.db.outgoing_state(&id, &x.state, meanwhile, None, None)?
    {
        return Err(AppError::Code(410, tr!("Il messaggio sta già partendo")));
    }
    if x.state != "sent" {
        never_left(&a, &me.u.id, &x)?;
        a.c.db.withdraw_outgoing(&id)?
    } else {
        a.c.db.remove_outgoing(&id)?
    }
    a.c.event(&me.u.id, json!({"type": "outbox"}));
    remove_notice(&a, &me.u.id, &id);
    Ok(Json(json!({"ok": true})))
}
