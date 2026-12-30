//! Folders, lists, a message with its check and attachments.
use super::*;

pub(super) async fn cartelle(State(a): State<App>, io: Io) -> Risposta {
    let l = a.c.db.caselle(&io.u.id)?;
    Ok(Json(futures::future::join_all(l.iter().map(|x| a.c.posta.cartelle(&io.u.id, &x.id))).await.into()))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Elenco { account_id: Option<String>, folder: Option<String>, cursor: Option<String>, q: Option<String>, unread: Option<String>, limit: Option<usize>, quick: Option<String>, fast: Option<String> }
/// Unified views: the inbox of all mailboxes, their sent mail, drafts, spam, trash or starred messages.
pub(super) async fn tutte(a: &App, u: &str, cartella: Option<&str>) -> Esito<Vec<Sorgente>> {
    let c: Vec<String> = a.c.db.caselle(u)?.into_iter().map(|c| c.id).collect();
    if cartella == Some(INVIATI) { return Ok(a.c.posta.inviati(u, &c).await) }
    if cartella == Some(SPAM) { return Ok(a.c.posta.spam(u, &c).await) }
    if cartella == Some(BOZZE) { return Ok(a.c.posta.bozze(u, &c).await) }
    if cartella == Some(CESTINO) { return Ok(a.c.posta.cestino(u, &c).await) }
    if cartella == Some(STELLE) { return Ok(a.c.posta.stellate(u, &c).await) }
    Ok(c.into_iter().map(|casella| Sorgente::nuova(casella, "INBOX")).collect())
}
pub(super) async fn elenco(State(a): State<App>, io: Io, Domanda(q): Domanda<Elenco>) -> Risposta {
    let u = &io.u.id;
    let testo = q.q.unwrap_or_default().trim().to_string();
    if testo.len() > 500 || q.folder.as_ref().is_some_and(|f| f.len() > 1000) || q.limit.is_some_and(|l| !(1..=200).contains(&l)) { return Err(Errore::Dati(tr!("Richiesta non valida"))) }
    // "casella:lavoro" chooses which mailboxes to ask: the mail servers never see it.
    let (nomi, testo) = crate::query::caselle(&testo);
    let solo = if nomi.is_empty() { None } else { Some(a.c.db.solo_caselle(u, &nomi)?) };
    if let Some(t) = q.folder.as_deref().and_then(|f| f.strip_prefix(crate::topics::CARTELLA)) {
        let v = a.c.posta.di_argomento(u, t, q.cursor.as_deref().filter(|c| !c.is_empty()), q.limit.unwrap_or(io.u.preferenze.page_size as usize), q.unread.as_deref() == Some("1"), &testo, solo.as_ref()).await?;
        return con_letture(&a, u, v)
    }
    let mut s = match q.account_id.filter(|x| !x.is_empty()) {
        Some(c) => { a.c.db.possiede(u, &c)?; vec![Sorgente::nuova(c, q.folder.filter(|f| !f.is_empty()).unwrap_or("INBOX".into()))] }
        None => tutte(&a, u, q.folder.as_deref()).await?,
    };
    if let Some(l) = &solo { s.retain(|s| l.contains(&s.casella)) }
    let f = Filtro { testo, non_letti: q.unread.as_deref() == Some("1"), ..Default::default() };
    let (cursore, limite) = (q.cursor.as_deref().filter(|c| !c.is_empty()), q.limit.unwrap_or(io.u.preferenze.page_size as usize));
    if q.quick.as_deref() == Some("1") && cursore.is_none() {
        // Searching: what the same search found last time, while the mail servers look everywhere.
        let v = if f.testo.is_empty() { a.c.posta.pronto(u, &s, limite, f.non_letti)? } else { a.c.posta.ricerca_di_prima(u, &s, &f)? };
        if let Some(v) = v { return con_letture(&a, u, v) }
    }
    let v = a.c.posta.elenca(u, &s, cursore, limite, &f, true, q.fast.as_deref() == Some("1")).await?;
    if !f.testo.is_empty() { a.c.posta.tieni_ricerca(u, &s, &f, cursore.is_none(), &v) }
    // Not when searching, which costs the mail server a lot, nor with late mailboxes: there the next page is asked for right away.
    if f.testo.is_empty() && v["pending"].as_array().is_none_or(Vec::is_empty) && let Some(c) = v["cursor"].as_str() { a.c.posta.anticipa(u, &s, c, limite, f.non_letti) }
    con_letture(&a, u, v)
}
/// Next to messages sent asking to know it, whether and when they were opened.
pub(super) fn con_letture(a: &App, u: &str, mut v: Value) -> Risposta {
    for k in ["messages", "related"] {
        for m in v[k].as_array_mut().into_iter().flatten() {
            // The picture goes with the message: the page asks only for those that exist, and once.
            for chi in ["from", "to"] {
                if let Some(x) = m[chi].get_mut(0) && let Some(f) = x["address"].as_str().and_then(|i| a.c.immagini.versione(u, i)) { x["photo"] = f.into() }
            }
            if let (Some(c), Some(id)) = (m["accountId"].as_str(), m["messageId"].as_str()) && let Some(l) = a.c.db.lettura(u, c, id)? { m["reads"] = l }
        }
    }
    Ok(Json(v))
}
/// How long to look in Sent for messages followed before subject and recipients were kept: the rest next time.
/// Messages sent asking to know whether they get opened, newest first.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Tracciato { account_id: String, message_id: String }
/// Where that very message is in Sent, as an address of the page: the apps open the same ones from notifications.
pub(super) async fn apri_tracciato(State(a): State<App>, io: Io, Domanda(d): Domanda<Tracciato>) -> Risposta {
    if a.c.db.lettura(&io.u.id, &d.account_id, &d.message_id)?.is_none() { return Err(Errore::Assente(tr!("Questo messaggio non c'è più"))) }
    let r = a.c.posta.trova_inviato(&io.u.id, &d.account_id, &d.message_id).await?.ok_or_else(|| Errore::Assente(tr!("Questo messaggio non c'è più")))?;
    Ok(Json(json!({"url": pagina_di(&a.c.cfg.base, &r)})))
}
pub(super) fn pagina_di(base: &url::Url, r: &Rif) -> String {
    let mut u = base.clone();
    if let Ok(mut p) = u.path_segments_mut() { p.clear().extend(["mail", &r.account_id, &r.folder]); }
    format!("{}?open={}.{}.{}", u.path(), r.account_id, r.uid_validity, r.uid)
}
/// The user no longer cares whether this message gets opened.
pub(super) async fn dimentica_tracciato(State(a): State<App>, io: Io, Corpo(d): Corpo<Tracciato>) -> Risposta {
    if !a.c.db.dimentica_tracciato(&io.u.id, &d.account_id, &d.message_id)? { return Err(Errore::Assente(tr!("Questo messaggio non c'è più"))) }
    Ok(Json(json!({"ok": true})))
}
pub(super) async fn tracciati(State(a): State<App>, io: Io) -> Risposta {
    let u = &io.u.id;
    a.c.posta.completa_tracciati(u).await?;
    let l = a.c.db.tracciati(u)?;
    let messaggi: Vec<Value> = l.into_iter().map(|(c, m, scritto, d, letture)| {
        let d = d.unwrap_or_else(|| json!({"subject": "", "to": []}));
        json!({"accountId": c, "messageId": m, "subject": d["subject"], "to": d["to"], "sentAt": d["sentAt"].as_str().map_or_else(|| iso(scritto), String::from), "reads": letture})
    }).collect();
    Ok(Json(json!({"messages": messaggi})))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Quale { pub(super) account_id: String, folder: String, uid: u32, uid_validity: String, remote: Option<String>, pixel: Option<String>, index: Option<usize>, part: Option<String>, inside: Option<String>, /** Of an invitation: the reader's time zone, and whether to look for it in the calendars. */ pub(super) tz: Option<String>, pub(super) saved: Option<String>, view: Option<String>, all: Option<String>, name: Option<String> }
impl Quale { pub(super) fn rif(&self) -> Esito<Rif> { let r = Rif { account_id: self.account_id.clone(), folder: self.folder.clone(), uid: self.uid, uid_validity: self.uid_validity.clone() }; rif_valido(&r).map(|_| r) } }
pub(super) async fn messaggio(State(a): State<App>, io: Io, Domanda(q): Domanda<Quale>) -> Risposta {
    let remoto = match q.remote.as_deref() { None => None, Some("1") => Some(true), Some("0") => Some(false), _ => return Err(Errore::Dati(tr!("Richiesta non valida"))) };
    let r = q.rif()?;
    let mut v = tokio::time::timeout(Duration::from_secs(60), a.c.posta.messaggio(&io.u.id, &r, remoto, io.u.preferenze.images(), io.u.preferenze.block_trackers, q.pixel.as_deref() == Some("1"), &a.c.immagini)).await
        .map_err(|_| Errore::Tempo(tr!("Il server di posta impiega troppo a mandare questo messaggio. Riprova fra poco.")))??;
    if let Some(id) = v["messageId"].as_str() && let Some(l) = a.c.db.lettura(&io.u.id, &r.account_id, id)? { v["reads"] = l }
    if let Some(m) = a.c.posta.riga_nota(&io.u.id, &r) && let Err(e) = crate::habits::impara(&a.c.db, &io.u.id, &m, true) { tracing::warn!(errore = %e, "abitudini: non imparato") }
    if let Some(l) = a.c.posta.sembra_spam(&io.u.id, &r).await { v["spam"] = l.into() }
    Ok(Json(v))
}
/// A message kept on the device to be read without the server. Nobody opened it: nothing is learned from it,
/// and nothing is asked to whoever wrote it.
pub(super) async fn da_tenere(State(a): State<App>, io: Io, Domanda(q): Domanda<Quale>) -> Risposta {
    let r = q.rif()?;
    let mut v = tokio::time::timeout(Duration::from_secs(60), a.c.posta.messaggio(&io.u.id, &r, Some(false), crate::types::Images::Trusted, io.u.preferenze.block_trackers, false, &a.c.immagini)).await
        .map_err(|_| Errore::Tempo(tr!("Il server di posta impiega troppo a mandare questo messaggio. Riprova fra poco.")))??;
    if let Some(id) = v["messageId"].as_str() && let Some(l) = a.c.db.lettura(&io.u.id, &r.account_id, id)? { v["reads"] = l }
    if let Some(l) = a.c.posta.sembra_spam(&io.u.id, &r).await { v["spam"] = l.into() }
    Ok(Json(v))
}
#[derive(Deserialize)]
pub(super) struct Controllo { #[serde(flatten)] rif: Rif, /** Opening a message: the outcome of last time is enough. */ #[serde(default)] once: bool }
pub(super) async fn controlla(State(a): State<App>, io: Io, Corpo(x): Corpo<Controllo>) -> Esito<Json<crate::check::Referto>> {
    rif_valido(&x.rif)?;
    a.c.db.possiede(&io.u.id, &x.rif.account_id)?;
    if x.once && let Some(s) = a.c.db.controllo(&x.rif.account_id, &impronta_controllo(&a, &x.rif))? && let Ok(r) = serde_json::from_str(&s) { return Ok(Json(r)) }
    controlla_messaggio(&a, &io.u.id, &x.rif).await.map(Json)
}
/// Which message, and what it was checked with. Not by sender or Message-ID: whoever writes chooses those, and a dangerous
/// message would pass for one already seen.
pub(super) fn impronta_controllo(a: &App, r: &Rif) -> String {
    let con = (crate::check::VERSIONE, a.c.cfg.antivirus.is_some(), a.c.cfg.virus && crate::virus::Elenchi::del_server(&a.c.cfg).pronti(), language::adesso().sigla());
    crypto::sha256_hex(json!([r.account_id, r.folder, r.uid_validity, r.uid, con]).to_string().as_bytes())
}
/// Antivirus and signs of fraud. The outcome is remembered. One at a time: it needs the whole message in memory.
pub async fn controlla_messaggio(a: &App, u: &str, r: &Rif) -> Esito<crate::check::Referto> {
    static POSTO: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    rif_valido(r)?;
    a.c.db.possiede(u, &r.account_id)?;
    tokio::time::timeout(Duration::from_secs(80), async {
        let _p = POSTO.acquire().await;
        let crudo = a.c.posta.crudo_con_calma(u, r).await?;
        let e = crate::check::controlla(a.c.cfg.antivirus.as_deref(), Some(crate::virus::Elenchi::del_server(&a.c.cfg)).filter(|e| a.c.cfg.virus && e.pronti()).as_ref(), crudo).await;
        if e.completo { a.c.db.segna_controllo(&r.account_id, &impronta_controllo(a, r), &serde_json::to_string(&e).unwrap_or_default())? }
        Ok(e)
    }).await.map_err(|_| Errore::Tempo(tr!("Il controllo impiega troppo: il messaggio è molto grande o il server è occupato. Riprova fra poco.")))?
}
#[derive(Deserialize)]
pub(super) struct Disdici { #[serde(flatten)] r: Rif, /** The reader was told that the sender may be forged, and goes on. */ #[serde(default)] forged: bool }
/// One-click unsubscribe (RFC 8058). The address is read again from the message: the caller can't choose it.
pub(super) async fn disdici(State(a): State<App>, io: Io, Corpo(Disdici { r, forged }): Corpo<Disdici>) -> Risposta {
    rif_valido(&r)?;
    a.limiti.prova(&[(&format!("disdici:{}", io.u.id), 60)]).map_err(|_| Errore::Codice(429, tr!("Troppe richieste. Riprova fra qualche minuto.")))?;
    let Some((msg::Disdetta::Clic { url, host }, da)) = a.c.posta.disdetta(&io.u.id, &r, forged).await? else { return Err(Errore::Dati(tr!("Questo messaggio non permette la disiscrizione con un clic"))) };
    crate::network::disdici(&url, a.c.cfg.disdette_finte.as_ref()).await?;
    if !da.is_empty() { a.c.db.segna_disdetta(&io.u.id, &r.account_id, &da)? }
    Ok(Json(json!({"ok": true, "host": host})))
}
/// Who sends newsletters and lists, across all mailboxes.
pub(super) async fn liste(State(a): State<App>, io: Io) -> Risposta {
    let c: Vec<String> = a.c.db.caselle(&io.u.id)?.into_iter().map(|c| c.id).collect();
    Ok(Json(a.c.posta.mittenti_liste(&io.u.id, &c).await?))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Lista { account_id: String, address: String }
/// Moves a sender's list mail to the trash, a bit at a time: with thousands of messages a single request would take
/// too long. The caller goes on until `remaining` is zero, and keeps what is needed to undo.
pub(super) async fn cestina_lista(State(a): State<App>, io: Io, Corpo(x): Corpo<Lista>) -> Risposta {
    let mut l = a.c.posta.messaggi_lista(&io.u.id, &x.account_id, &x.address)?;
    let restano = l.len().saturating_sub(500);
    l.truncate(500);
    let n = l.len();
    let undo = if n == 0 { json!([]) } else { esegui_azioni(&a, &io.u.id, l, &Azione::Delete).await?["undo"].take() };
    Ok(Json(json!({"undo": undo, "moved": n, "remaining": restano})))
}
/// The attachment asked for: also one inside an attached message (`inside`: the way down, "0" or "0.2").
pub(super) async fn trova_allegato(a: &App, u: &str, q: &Quale) -> Esito<compose::File> {
    let r = q.rif()?;
    let mut f = match (q.index, &q.part) {
        (Some(i), None) => a.c.posta.allegato(u, &r, i).await?,
        (None, Some(p)) => a.c.posta.allegato_parte(u, &r, p).await?,
        _ => return Err(Errore::Dati(tr!("Indica l'allegato"))),
    };
    let passi = q.inside.as_deref().unwrap_or("").split('.').filter(|s| !s.is_empty()).map(str::parse::<usize>).collect::<Result<Vec<_>, _>>().map_err(|_| Errore::Dati(tr!("Allegato non valido")))?;
    if passi.len() > 8 { return Err(Errore::Dati(tr!("Allegato non valido"))) }
    for i in passi {
        if !msg::e_messaggio(&f.nome, &f.tipo) { return Err(Errore::Dati(tr!("Allegato non valido"))) }
        let x = msg::leggi(&f.dati).allegati.into_iter().nth(i).ok_or_else(|| Errore::Assente(tr!("Allegato non trovato")))?;
        f = compose::File { nome: msg::nome_allegato(x.nome.as_deref(), &x.tipo, i), tipo: x.tipo, dati: x.dati };
    }
    Ok(f)
}
/// An electronic invoice, already divided into labelled rows.
pub(super) async fn allegato_fattura(State(a): State<App>, io: Io, Domanda(q): Domanda<Quale>) -> Risposta {
    let l = crate::sanitize::fatture_a_parte(&trova_allegato(&a, &io.u.id, &q).await?.dati).await;
    if l.is_empty() { return Err(Errore::Dati(tr!("Questo allegato non è una fattura elettronica che so leggere: scaricalo."))) }
    Ok(Json(crate::invoices::vista(&l)))
}
/// Several attachments in one .zip. `all`: indexes ("0,2") or parts ("p2,p3.1") as in the message; `name`: the folder inside.
pub(super) async fn allegati_insieme(State(a): State<App>, io: Io, Domanda(q): Domanda<Quale>) -> Esito<Response> {
    let sbagliato = || Errore::Dati(tr!("Allegato non valido"));
    let scelti: Vec<&str> = q.all.as_deref().unwrap_or("").split(',').filter(|s| !s.is_empty()).collect();
    if scelti.is_empty() || scelti.len() > 200 { return Err(sbagliato()) }
    let (mut file, mut pesa) = (vec![], 0);
    for s in scelti {
        let (index, part) = match s.strip_prefix('p') { Some(p) => (None, Some(p.to_string())), None => (Some(s.parse().map_err(|_| sbagliato())?), None) };
        let f = trova_allegato(&a, &io.u.id, &Quale { account_id: q.account_id.clone(), folder: q.folder.clone(), uid_validity: q.uid_validity.clone(), index, part, inside: None, tz: None, saved: None, remote: None, pixel: None, view: None, all: None, name: None, ..q }).await?;
        pesa += f.dati.len() as u64;
        a.c.posta.troppo_grande(pesa)?;
        file.push(f);
    }
    let z = tokio::task::spawn_blocking(move || crate::zip::archivio(q.name.as_deref().unwrap_or(""), &file)).await.map_err(|e| Errore::Interno(e.to_string()))?;
    Ok(([(header::CONTENT_TYPE, "application/zip"), (header::CONTENT_DISPOSITION, "attachment; filename=\"allegati.zip\""), (header::CONTENT_SECURITY_POLICY, "default-src 'none'; sandbox")], z).into_response())
}
pub(super) async fn allegato(State(a): State<App>, io: Io, Domanda(q): Domanda<Quale>) -> Esito<Response> {
    if q.view.as_deref() == Some("pdf") { return Ok(mostra_pdf(trova_allegato(&a, &io.u.id, &q).await)) }
    let f = trova_allegato(&a, &io.u.id, &q).await?;
    let semplice: String = f.nome.chars().map(|c| if c.is_ascii_graphic() && !"\"\\".contains(c) || c == ' ' { c } else { '_' }).collect();
    let nome = percent_encoding::utf8_percent_encode(&f.nome, percent_encoding::NON_ALPHANUMERIC);
    // Always as a download: apart from a PDF asked for as such, an attachment never opens as a page of this site.
    Ok(([(header::CONTENT_TYPE, "application/octet-stream".to_string()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{semplice}\"; filename*=UTF-8''{nome}")), (header::CONTENT_SECURITY_POLICY, "default-src 'none'; sandbox".into())], f.dati).into_response())
}
/// A PDF to show in the browser's own reader, inside our page. Only what really is a PDF, whatever its name says; anything
/// else, errors included, comes out as plain text: never as a page.
pub(super) fn mostra_pdf(f: Esito<compose::File>) -> Response {
    let (stato, tipo, dati) = match f {
        Ok(f) if f.dati[..f.dati.len().min(1024)].windows(5).any(|w| w == b"%PDF-") => (StatusCode::OK, "application/pdf", f.dati),
        Ok(_) => (StatusCode::UNSUPPORTED_MEDIA_TYPE, "text/plain; charset=utf-8", tr!("Questo file non è un PDF leggibile. Puoi comunque scaricarlo.").into_bytes()),
        Err(e) => { let t = e.to_string(); (e.into_response().status(), "text/plain; charset=utf-8", t.into_bytes()) }
    };
    // No `sandbox` here: the browsers' readers don't start with it.
    (stato, [(header::CONTENT_TYPE, tipo), (header::CONTENT_DISPOSITION, "inline"), (header::CONTENT_SECURITY_POLICY, "frame-ancestors 'self'"), (header::X_FRAME_OPTIONS, "SAMEORIGIN")], dati).into_response()
}
/// An attached message, to read without downloading it. Its remote images load only when asked.
pub(super) async fn allegato_messaggio(State(a): State<App>, io: Io, Domanda(q): Domanda<Quale>) -> Risposta {
    let f = trova_allegato(&a, &io.u.id, &q).await?;
    if !msg::e_messaggio(&f.nome, &f.tipo) { return Err(Errore::Dati(tr!("Questo allegato non è un messaggio"))) }
    let v = a.c.posta.messaggio_allegato(&io.u.id, &f.dati, q.remote.as_deref() == Some("1"), &a.c.immagini);
    Ok(Json(tokio::time::timeout(Duration::from_secs(60), v).await.map_err(|_| Errore::Tempo(tr!("Il server di posta impiega troppo a mandare questo messaggio. Riprova fra poco.")))?))
}
#[derive(Deserialize)]
pub(super) struct Indirizzo1 { email: String, /** The version written in the list: with it the picture can be kept for long. */ v: Option<String> }
pub(super) async fn foto(State(a): State<App>, io: Io, Domanda(q): Domanda<Indirizzo1>) -> Esito<Response> {
    if !compose::indirizzo_valido(q.email.trim()) || q.email.len() > 320 { return Err(Errore::Dati(tr!("Indirizzo non valido"))) }
    if !io.u.preferenze.contact_photos { return Err(Errore::Assente(tr!("Le foto dei contatti sono disattivate"))) }
    let mut r = match a.c.immagini.foto(&io.u.id, &q.email).await {
        Some(i) => ([(header::CONTENT_TYPE, i.tipo), (header::CONTENT_SECURITY_POLICY, "default-src 'none'; sandbox".into()), (header::CACHE_CONTROL, if q.v.is_some() { "private, max-age=2592000, immutable" } else { "private, max-age=86400" }.into())], i.dati).into_response(),
        None => Errore::Assente(tr!("Nessuna foto")).into_response(),
    };
    // The browser remembers "there isn't one" too, so it doesn't ask for every row.
    r.headers_mut().entry(header::CACHE_CONTROL).or_insert(HeaderValue::from_static("private, max-age=3600"));
    Ok(r)
}
