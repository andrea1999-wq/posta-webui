//! Sending, drafts, big files, unfinished messages and the outbox.
use super::*;

pub(super) async fn leggi_bozza(a: &App, u: &str, mut m: Multipart) -> Esito<(Bozza, Vec<File>)> {
    let guasto = |e: axum::extract::multipart::MultipartError| if e.status() == StatusCode::PAYLOAD_TOO_LARGE { Errore::Codice(413, tr!("Gli allegati sono troppo grandi")) } else { Errore::Dati(tr!("Richiesta non valida: {0}", e.body_text())) };
    let (mut b, mut file, mut totale): (Option<Bozza>, Vec<File>, usize) = (None, vec![], 0);
    while let Some(p) = m.next_field().await.map_err(guasto)? {
        if let Some(nome) = p.file_name().map(String::from) {
            let tipo = p.content_type().unwrap_or("application/octet-stream").to_string();
            let dati = p.bytes().await.map_err(guasto)?.to_vec();
            totale += dati.len();
            if totale > a.c.cfg.max_allegati || file.len() >= 100 { return Err(Errore::Dati(tr!("Gli allegati sono troppo grandi (al massimo {0} MB)", a.c.cfg.max_allegati / 1048576))) }
            file.push(File { nome: if nome.is_empty() { "allegato".into() } else { nome }, tipo, dati });
        } else if p.name() == Some("payload") {
            b = Some(serde_json::from_slice(&p.bytes().await.map_err(guasto)?).map_err(|e| Errore::Dati(tr!("Richiesta non valida: {0}", e)))?);
        }
    }
    let b = b.ok_or_else(|| Errore::Dati(tr!("Richiesta non valida: manca il messaggio")))?;
    if b.html.len() > 12_000_000 || b.subject.chars().count() > 1000 || [&b.to, &b.cc, &b.bcc].iter().any(|s| s.len() > 20_000) { return Err(Errore::Dati(tr!("Il messaggio è troppo lungo"))) }
    a.c.db.possiede(u, &b.account_id)?;
    for r in [b.forward_from.as_ref().map(|f| &f.rif), b.replace_draft.as_ref(), b.answering.as_ref()].into_iter().flatten() { rif_valido(r)?; a.c.db.possiede(u, &r.account_id)? }
    // Attachments of a message already in the mailbox (forward or resumed draft).
    if let Some(f) = &b.forward_from {
        for p in &f.parts { file.push(a.c.posta.allegato_parte(u, &f.rif, p).await?) }
        if !f.indices.is_empty() {
            let l = msg::leggi(&a.c.posta.crudo(u, &f.rif).await?).allegati;
            for &i in &f.indices { if let Some(x) = l.get(i) { file.push(File { nome: msg::nome_allegato(x.nome.as_deref(), &x.tipo, i), tipo: x.tipo.clone(), dati: x.dati.clone() }) } }
        }
    }
    Ok((b, file))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DiCasella { account_id: String }
/// How many bytes of attachments fit in a message sent from this mailbox.
pub(super) async fn limite_invio(State(a): State<App>, io: Io, Domanda(q): Domanda<DiCasella>) -> Risposta {
    let c = a.c.db.casella(&io.u.id, &q.account_id)?;
    Ok(Json(json!({"files": compose::limite_allegati(&c.smtp, a.c.cfg.max_allegati, a.c.posta.interni).await})))
}
pub(super) async fn depositi(State(a): State<App>, io: Io) -> Risposta {
    let l: Vec<Value> = a.c.db.depositi(&io.u.id)?.into_iter().map(|(id, kind, email)| json!({"id": id, "kind": kind, "email": email})).collect();
    let accesi: Vec<&str> = [Chi::Google, Chi::Microsoft].into_iter().filter(|c| a.c.db.cliente(*c).is_ok()).map(Chi::sigla).collect();
    Ok(Json(json!({"drives": l, "available": accesi})))
}
/// For the notice in the sign-ins: "ok", "off" (Drive API not enabled), "missing" (nobody connected Drive) or "unknown".
pub(super) async fn controlla_depositi(State(a): State<App>, io: Io) -> Risposta {
    let mut stato = "missing";
    for (id, kind, _) in a.c.db.depositi(&io.u.id)? {
        if kind != Chi::Google.sigla() { continue }
        match crate::drives::api_accesa(&a.c.db, &io.u.id, &id).await { Some(true) => { stato = "ok"; break } Some(false) => stato = "off", None if stato != "off" => stato = "unknown", None => {} }
    }
    Ok(Json(json!({"google": stato})))
}
pub(super) async fn scollega_deposito(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    let v = a.c.db.deposito(&io.u.id, &id);
    if !a.c.db.elimina_deposito(&io.u.id, &id)? { return Err(Errore::Assente(tr!("Spazio per i file non trovato"))) }
    // As with mailboxes: the permission doesn't survive, unless something else still needs it.
    if let Ok((d, c)) = v {
        oauth::dimentica(&c, &d.email);
        if !a.c.db.stesso_accesso(&id, c.chi, &d.email)? && let Err(e) = oauth::revoca(&c, &d.rinnovo).await { tracing::warn!(errore = %e, "accesso ai file non revocato") }
    }
    depositi(State(a), io).await
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct NuovoCarico { drive_id: String, name: String, #[serde(default, rename = "type")] tipo: String, size: u64 }
pub(super) async fn comincia_carico(State(a): State<App>, io: Io, Corpo(d): Corpo<NuovoCarico>) -> Risposta {
    Ok(Json(a.carichi.comincia(&a.c.db, &io.u.id, &d.drive_id, &d.name, &d.tipo, d.size).await?))
}
#[derive(Deserialize)]
pub(super) struct Da { from: u64 }
pub(super) async fn manda_pezzo(State(a): State<App>, io: Io, Path(id): Path<String>, Domanda(q): Domanda<Da>, dati: axum::body::Bytes) -> Risposta {
    // Goes on even if whoever sent it drops: sent again, the piece isn't uploaded twice.
    let lavoro = crate::language::avvia(async move { a.carichi.pezzo(&a.c.db, &io.u.id, &id, q.from, dati.to_vec()).await });
    Ok(Json(lavoro.await.map_err(|e| Errore::Interno(e.to_string()))??))
}
pub(super) async fn annulla_carico(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta { a.carichi.annulla(&a.c.db, &io.u.id, &id).await?; Ok(Json(json!({"ok": true}))) }
/// Below this every mail server is fine with it: no need to ask.
pub(super) const LEGGERI: usize = 5 * 1024 * 1024;
pub(super) async fn invia(State(a): State<App>, io: Io, m: Multipart) -> Risposta {
    let u = &io.u.id;
    let (b, file) = leggi_bozza(&a, u, m).await?;
    let quando = b.send_at.as_deref().map(ora_futura).transpose()?;
    let casella = a.c.db.casella(u, &b.account_id)?;
    let peso: usize = file.iter().map(|f| f.dati.len()).sum();
    if peso > LEGGERI {
        let max = compose::limite_allegati(&casella.smtp, a.c.cfg.max_allegati, a.c.posta.interni).await;
        let mb = |n: usize| format!("{:.1}", n as f64 / 1048576.0);
        if peso > max { return Err(Errore::Dati(tr!("Gli allegati pesano {0} MB: con questa casella possono pesare al massimo {1} MB in tutto", mb(peso), mb(max)))) }
    }
    let attesa = b.undo_seconds.min(MAX_ATTESA);
    let parte = quando.unwrap_or(adesso() + attesa as i64 * 1000);
    let answer_by = b.await_until.as_deref().map(ora_futura).transpose()?;
    if answer_by.is_some_and(|t| t <= parte) { return Err(Errore::Dati(tr!("La risposta si può aspettare solo dopo che il messaggio è partito"))) }
    let (mut html, testo) = sign(&a, u, &casella, &b, uscita_a_parte(&b.html).await?, parte).await?;
    let segno = b.track.then(openings::nuovo_segno);
    if segno.is_some() && b.track_notice { html += &openings::avviso() }
    if let Some(s) = &segno { html += &openings::immagine(&openings::prefisso(&a.c.cfg.base), s) }
    let (p, dest) = compose::componi(&casella, &b, (html, testo), &file)?;
    if dest.is_empty() { return Err(Errore::Dati(tr!("Aggiungi almeno un destinatario"))) }
    if let Some(t) = answer_by { a.c.await_answer(&casella.id, &p.id, t, &json!({"subject": b.subject, "to": dest.iter().take(20).collect::<Vec<_>>(), "sentAt": iso(parte)}))?; a.c.evento(u, json!({"type": "awaited"})) }
    if let Some(s) = &segno {
        a.c.db.traccia(u, &casella.id, s, &p.id, parte)?;
        a.c.db.descrivi_traccia(u, &casella.id, &p.id, &json!({"subject": b.subject, "to": dest.iter().take(20).collect::<Vec<_>>(), "sentAt": iso(parte)}))?;
    }
    let mut out = json!({"messageId": p.id, "savedToSent": false, "warning": null});
    if quando.is_some() || attesa > 0 {
        let t = parte;
        let id = a.c.accoda(u, &casella.id, t, quando.is_some(), &Busta { crudo: crypto::b64(&p.crudo), answering: b.answering.clone(), assistente: None })?;
        out["queued"] = json!({"id": id, "sendAt": iso(t), "scheduled": quando.is_some()});
    } else {
        let busta = Busta { crudo: crypto::b64(&p.crudo), answering: b.answering.clone(), assistente: None };
        let c = casella.id.clone();
        let (salvato, avviso) = match a.c.spedisci_ora(u, casella, busta, p.crudo).await {
            Ok(x) => x,
            Err(e) => { if segno.is_some() { a.c.db.ritira_traccia(u, &c, &p.id)? } a.c.db.never_left(&c, &p.id)?; return Err(e) }
        };
        out["savedToSent"] = salvato.into();
        out["warning"] = avviso.into();
    }
    if let Some(r) = &b.replace_draft { let _ = a.c.posta.togli_bozza(u, r).await; }
    if let Some(x) = &b.autosave { a.c.db.togli_a_meta(u, x)? }
    a.c.db.ricorda_destinatari(u, &dest)?;
    Ok(Json(out))
}
pub async fn in_bozze(a: &App, u: &str, casella: &str, crudo: &[u8]) -> Esito<Value> {
    let c = a.c.posta.speciale(u, casella, Uso::Drafts).await?.ok_or_else(|| Errore::Server(tr!("In questa casella non c'è una cartella Bozze")))?;
    let n = a.c.posta.aggiungi(u, casella, &c, crudo, "\\Draft \\Seen").await?;
    Ok(json!({"draft": n.map(|(v, uid)| Rif { account_id: casella.into(), folder: c, uid, uid_validity: v })}))
}
pub(super) async fn bozza(State(a): State<App>, io: Io, m: Multipart) -> Risposta {
    let (b, file) = leggi_bozza(&a, &io.u.id, m).await?;
    let casella = a.c.db.casella(&io.u.id, &b.account_id)?;
    let (p, _) = compose::componi(&casella, &b, uscita_a_parte(&b.html).await?, &file)?;
    let r = in_bozze(&a, &io.u.id, &casella.id, &p.crudo).await?;
    if let Some(v) = &b.replace_draft { let _ = a.c.posta.togli_bozza(&io.u.id, v).await; }
    if let Some(x) = &b.autosave { a.c.db.togli_a_meta(&io.u.id, x)? }
    Ok(Json(r))
}
/// Text and quoted part of an unfinished message, with the pictures of the original (images.rs keeps them within 15 MB); the attachments aren't there.
pub(super) const MAX_A_META: usize = 24 * 1024 * 1024;
pub(super) async fn a_meta(State(a): State<App>, io: Io) -> Risposta {
    let mut l = vec![];
    for (id, t, c) in a.c.db.a_meta(&io.u.id)? { if let Ok(m) = serde_json::from_slice::<AMeta>(&c) { l.push(json!({"id": id, "updatedAt": iso(t), "subject": m.subject, "to": m.to})) } }
    Ok(Json(l.into()))
}
pub(super) async fn uno_a_meta(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    let (_, _, c) = a.c.db.a_meta(&io.u.id)?.into_iter().find(|x| x.0 == id).ok_or_else(|| Errore::Assente(tr!("Questo messaggio non c'è più")))?;
    let mut m: AMeta = serde_json::from_slice(&c).map_err(|e| Errore::Interno(e.to_string()))?;
    // It goes back into a page: it passes through the same filters as what is sent.
    m.html = uscita_a_parte(&m.html).await?.0;
    Ok(Json(json!(m)))
}
pub(super) async fn salva_a_meta(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(m): Corpo<AMeta>) -> Risposta {
    if !(8..=64).contains(&id.len()) || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') { return Err(Errore::Dati(tr!("Identificativo non valido"))) }
    a.c.db.salva_a_meta(&io.u.id, &id, &serde_json::to_vec(&m).map_err(|e| Errore::Interno(e.to_string()))?)?;
    Ok(Json(json!({"updatedAt": iso(adesso())})))
}
pub(super) async fn togli_a_meta(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta { a.c.db.togli_a_meta(&io.u.id, &id)?; Ok(Json(json!({"ok": true}))) }
pub(super) async fn uscita(State(a): State<App>, io: Io) -> Risposta {
    let mut l = vec![];
    for x in a.c.db.uscita(&io.u.id)? {
        let (crudo, busta) = a.c.busta(&x)?;
        let r = msg::riepilogo(&crudo[..crudo.windows(4).position(|w| w == b"\r\n\r\n").map_or(crudo.len(), |p| p + 4)], None, 0, None);
        l.push(json!({"id": x.id, "accountId": x.account_id, "sendAt": iso(x.due), "scheduled": x.scheduled, "state": x.state, "attempts": x.attempts, "error": x.error, "subject": r.subject, "to": r.to, "assistant": busta.assistente}));
    }
    Ok(Json(l.into()))
}
pub(super) fn mio(a: &App, u: &str, id: &str) -> Esito<crate::db::InUscita> { a.c.db.una_uscita(id)?.filter(|x| x.user_id == u).ok_or_else(|| Errore::Codice(410, tr!("Il messaggio è già partito"))) }
pub(super) fn via_avviso(a: &App, u: &str, id: &str) { let (c, u, id) = (a.c.clone(), u.to_string(), id.to_string()); tokio::spawn(async move { c.togli_avviso_uscita(&u, &id).await }); }
/// Stops the send and puts the message back in Drafts.
/// Cancelled or thrown away: if it was to be followed, there will be no openings, and no answer to wait for.
pub(super) fn mai_partito(a: &App, u: &str, x: &crate::db::InUscita) -> Esito<()> {
    let Some(id) = a.c.busta(x).ok().and_then(|(crudo, _)| msg::riepilogo(&crudo, None, 0, None).filo.message_id) else { return Ok(()) };
    a.c.db.never_left(&x.account_id, &id)?;
    a.c.evento(u, json!({"type": "awaited"}));
    a.c.db.ritira_traccia(u, &x.account_id, &id)
}
pub(super) async fn annulla_uscita(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    let x = mio(&a, &io.u.id, &id)?;
    if ["sent", "saving"].contains(&x.state.as_str()) { return Err(Errore::Codice(410, tr!("Il messaggio è già partito: manca solo la copia in Inviati"))) }
    if x.state == "sending" || !a.c.db.stato_uscita(&id, &x.state, "sending", None, None)? { return Err(Errore::Codice(410, tr!("Il messaggio sta già partendo"))) }
    let esito = async { let (crudo, _) = a.c.busta(&x)?; in_bozze(&a, &io.u.id, &x.account_id, &crudo).await }.await;
    match esito {
        Ok(v) => { mai_partito(&a, &io.u.id, &x)?; a.c.db.ritira_uscita(&id)?; a.c.evento(&io.u.id, json!({"type": "outbox"})); via_avviso(&a, &io.u.id, &id); Ok(Json(v)) }
        // It neither leaves nor gets lost: it waits for a decision.
        Err(e) => { a.c.db.stato_uscita(&id, "sending", "failed", None, Some(&tr!("Invio annullato, ma non è stato possibile salvarlo in Bozze")))?; Err(e) }
    }
}
pub(super) async fn uscita_ora(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    let x = mio(&a, &io.u.id, &id)?;
    // A message already sent never leaves again: only the copy in Sent is retried.
    let poi = if x.state == "sent" { "sent" } else { "waiting" };
    if ["sending", "saving"].contains(&x.state.as_str()) || !a.c.db.stato_uscita(&id, &x.state, poi, Some(adesso()), None)? { return Err(Errore::Codice(410, tr!("Il messaggio sta già partendo"))) }
    a.c.sveglia();
    Ok(Json(json!({"ok": true})))
}
pub(super) async fn scarta_uscita(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    let x = mio(&a, &io.u.id, &id)?;
    let intanto = if x.state == "sent" { "saving" } else { "sending" };
    if ["sending", "saving"].contains(&x.state.as_str()) || !a.c.db.stato_uscita(&id, &x.state, intanto, None, None)? { return Err(Errore::Codice(410, tr!("Il messaggio sta già partendo"))) }
    if x.state != "sent" { mai_partito(&a, &io.u.id, &x)?; a.c.db.ritira_uscita(&id)? } else { a.c.db.togli_uscita(&id)? }
    a.c.evento(&io.u.id, json!({"type": "outbox"}));
    via_avviso(&a, &io.u.id, &id);
    Ok(Json(json!({"ok": true})))
}
