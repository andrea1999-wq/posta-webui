//! Actions on messages, spam, "mark all as read", suggested recipients.
use super::*;

#[derive(Deserialize)]
pub(super) struct Azioni { messages: Vec<Rif>, action: Azione }
pub(super) async fn azioni(State(a): State<App>, io: Io, Corpo(x): Corpo<Azioni>) -> Risposta {
    let v = esegui_azioni(&a, &io.u.id, x.messages, &x.action).await?;
    if io.u.preferenze.spam_filter && matches!(x.action, Azione::Move { .. } | Azione::Archive) { impara_da(&a, io.u.id, &v["undo"], matches!(x.action, Azione::Archive)) }
    Ok(Json(v))
}
/// The filter learns from what the user moves: into Spam, out of Spam and, as an example of good mail, into Archive.
/// What assistants move doesn't count: a message written on purpose could convince them. Done after answering,
/// one at a time and in order: if the message was put back meanwhile, it is no longer there and nothing is learnt.
pub(super) fn impara_da(a: &App, u: String, undo: &Value, archivio: bool) {
    static FILA: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let spostati: Vec<(Rif, Vec<u32>, String)> = undo.as_array().into_iter().flatten().filter_map(|x| {
        let t = |k: &str| x[k].as_str().map(str::to_string);
        let uids: Vec<u32> = x["uids"].as_array()?.iter().filter_map(|n| n.as_u64().map(|n| n as u32)).take(200).collect();
        Some((Rif { account_id: t("accountId")?, folder: t("folder")?, uid: 0, uid_validity: t("uidValidity")? }, uids, t("restoreTo")?))
    }).collect();
    if spostati.is_empty() { return }
    let a = a.clone();
    tokio::spawn(async move {
        let _f = FILA.lock().await;
        for (r, uids, prima) in spostati {
            let p = &a.c.posta;
            let (da, dove) = (p.uso(&u, &r.account_id, &prima).await, p.uso(&u, &r.account_id, &r.folder).await);
            let (spam, di_mano) = match (da, dove) {
                (Some(Uso::Junk), Some(Uso::Junk | Uso::Trash)) => continue,
                (_, Some(Uso::Junk)) => (true, true),
                (Some(Uso::Junk), _) => (false, true),
                _ if archivio && prima == "INBOX" => (false, false),
                _ => continue,
            };
            match tokio::time::timeout(Duration::from_secs(60), p.riepiloghi(&u, &r, &uids)).await {
                Ok(Ok(l)) => { if let Err(e) = crate::spam::impara(&a.c.db, &u, &l, spam, di_mano) { tracing::warn!(errore = %e, "spam: non imparato") } else if di_mano && !l.is_empty() { a.c.evento(&u, json!({"type": "changed"})) } }
                Ok(Err(e)) => tracing::info!(errore = %e, "spam: messaggi non riletti"),
                Err(_) => tracing::info!("spam: casella troppo lenta"),
            }
        }
    });
}
#[derive(Deserialize)]
pub(super) struct Buoni { messages: Vec<Rif> }
/// "Not spam" on messages that are already in their place.
pub(super) async fn non_spam(State(a): State<App>, io: Io, Corpo(x): Corpo<Buoni>) -> Risposta {
    if x.messages.is_empty() || x.messages.len() > 200 { return Err(Errore::Dati(tr!("Richiesta non valida"))) }
    for r in &x.messages {
        rif_valido(r)?;
        a.c.db.possiede(&io.u.id, &r.account_id)?;
        crate::spam::impara(&a.c.db, &io.u.id, &a.c.posta.riepiloghi(&io.u.id, r, &[r.uid]).await?, false, true)?;
    }
    Ok(Json(json!({"ok": true})))
}
pub(super) async fn spam_quanti(State(a): State<App>, io: Io) -> Risposta { let (s, b) = a.c.db.spam_quanti(&io.u.id)?; Ok(Json(json!({"spam": s, "ham": b}))) }
pub(super) async fn spam_dimentica(State(a): State<App>, io: Io) -> Risposta { a.c.db.spam_dimentica(&io.u.id)?; Ok(Json(json!({"spam": 0, "ham": 0}))) }
/// Learns from the mail already there: what is in Spam and what is in the inbox, read and not looking like spam. Only if the user asks.
pub(super) async fn spam_dalla_posta(State(a): State<App>, io: Io) -> Risposta {
    const QUANTI: usize = 200;
    let u = &io.u.id;
    a.limiti.prova(&[(&format!("spam:{u}"), 10)]).map_err(|_| Errore::Codice(429, tr!("Troppe richieste. Riprova fra qualche minuto.")))?;
    let errori = futures::future::join_all(a.c.db.caselle(u)?.into_iter().map(|c| { let a = &a; async move {
        let lavoro = async {
            if let Some(s) = a.c.posta.speciale(u, &c.id, Uso::Junk).await? { crate::spam::impara(&a.c.db, u, &a.c.posta.esempi(u, &c.id, &s, QUANTI, true).await?, true, false)?; }
            let mut l = a.c.posta.esempi(u, &c.id, "INBOX", QUANTI, false).await?;
            crate::spam::segna(&a.c.db, u, &mut l)?;
            crate::spam::impara(&a.c.db, u, l.iter().filter(|r| r.spam.is_none()), false, false).map(drop)
        };
        match tokio::time::timeout(Duration::from_secs(90), lavoro).await { Ok(Ok(())) => None, Ok(Err(e)) => Some(json!({"accountId": c.id, "error": e.to_string()})), Err(_) => Some(json!({"accountId": c.id, "error": tr!("Il server di posta impiega troppo. Riprova fra poco.")})) }
    }})).await.into_iter().flatten().collect::<Vec<_>>();
    let (s, b) = a.c.db.spam_quanti(u)?;
    Ok(Json(json!({"spam": s, "ham": b, "errors": errori})))
}
/// An assistant did it: open windows don't know and get refreshed.
pub fn dopo_azioni(a: &App, u: &str) { a.c.evento(u, json!({"type": "changed"})) }
pub async fn esegui_azioni(a: &App, u: &str, messages: Vec<Rif>, action: &Azione) -> Esito<Value> {
    if messages.is_empty() || messages.len() > 1000 { return Err(Errore::Dati(tr!("Da 1 a 1000 messaggi per volta"))) }
    let mut gruppi: Vec<(Rif, Vec<u32>)> = vec![];
    for m in messages {
        rif_valido(&m)?;
        a.c.db.possiede(u, &m.account_id)?;
        match gruppi.iter_mut().find(|g| g.0.account_id == m.account_id && g.0.folder == m.folder && g.0.uid_validity == m.uid_validity) { Some(g) => g.1.push(m.uid), None => { let i = m.uid; gruppi.push((m, vec![i])) } }
    }
    let (mut undo, mut permanent, mut create) = (vec![], false, vec![]);
    for (r, mut uids) in gruppi {
        uids.sort_unstable();
        uids.dedup();
        let e = match action {
            Azione::Snooze { until } => a.c.posticipa(u, &r, &uids, until).await?,
            Azione::Unsnooze => a.c.ridesta(u, &r, &uids).await?,
            z => {
                if let Azione::Move { destination } = z && (destination.is_empty() || destination.len() > 1000) { return Err(Errore::Dati(tr!("Cartella non valida"))) }
                let e = a.c.posta.azione(u, &r, &uids, z).await?;
                // A snoozed message moved by hand no longer comes back by itself.
                if !matches!(z, Azione::Seen { .. } | Azione::Flagged { .. }) { a.c.db.togli_posticipati(&r.account_id, &r.folder, &r.uid_validity, &uids)? }
                e
            }
        };
        if r.folder == "INBOX" && !matches!(action, Azione::Flagged { .. }) { a.c.arrivo_cambiato(u, &r.account_id) }
        undo.extend(e.undo);
        permanent |= e.permanente;
        create.extend(e.creata);
    }
    Ok(json!({"undo": undo, "permanent": permanent, "createdFolders": create}))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TuttoLetto { account_id: Option<String>, folder: String }
/// A folder, or the inbox of all mailboxes. If one mailbox doesn't answer the others are done all the same.
pub(super) async fn tutto_letto(State(a): State<App>, io: Io, Corpo(x): Corpo<TuttoLetto>) -> Risposta {
    let u = &io.u.id;
    if x.folder.is_empty() || x.folder.len() > 1000 { return Err(Errore::Dati(tr!("Cartella non valida"))) }
    if let Some(t) = x.folder.strip_prefix(crate::topics::CARTELLA) {
        let l = a.c.posta.da_leggere_di(u, t)?;
        if l.is_empty() { return Ok(Json(json!({"marked": [], "errors": []}))) }
        let mut fatti: Vec<Value> = vec![];
        for r in &l {
            match fatti.iter_mut().find(|f| f["accountId"] == r.account_id && f["folder"] == r.folder && f["uidValidity"] == r.uid_validity) {
                Some(f) => if let Some(u) = f["uids"].as_array_mut() { u.push(json!(r.uid)) },
                None => fatti.push(json!({"accountId": r.account_id, "folder": r.folder, "uidValidity": r.uid_validity, "uids": [r.uid]})),
            }
        }
        esegui_azioni(&a, u, l, &Azione::Seen { value: true }).await?;
        return Ok(Json(json!({"marked": fatti, "errors": []})));
    }
    let dove: Vec<Sorgente> = match x.account_id {
        Some(c) => { a.c.db.possiede(u, &c)?; vec![Sorgente::nuova(c, x.folder)] }
        None => tutte(&a, u, Some(&x.folder)).await?,
    };
    // With tens of thousands of messages it takes minutes: more than browsers wait, and it must finish even if the page is closed.
    let (fatto, pronto) = tokio::sync::oneshot::channel();
    let (a, u) = (a.clone(), u.clone());
    crate::language::avvia(async move {
        let r = segna_tutto(&a, &u, dove).await;
        if let Err(r) = fatto.send(r) {
            let (quanti, errori) = match r {
                Ok(v) => (v["marked"].as_array().into_iter().flatten().map(|m| m["uids"].as_array().map_or(0, Vec::len)).sum::<usize>(), v["errors"].clone()),
                Err(e) => (0, json!([{"accountId": "", "error": e.to_string()}])),
            };
            a.c.evento(&u, json!({"type": "readAll", "marked": quanti, "errors": errori}));
        }
    });
    match tokio::time::timeout(ATTESA_LETTI, pronto).await {
        Ok(Ok(r)) => r.map(Json),
        Ok(Err(_)) => Err(Errore::Interno("segna tutto come letto interrotto".into())),
        Err(_) => Ok(Json(json!({"marked": [], "errors": [], "pending": true}))),
    }
}
/// After this the page stops waiting, and gets a notice at the end.
pub(super) const ATTESA_LETTI: Duration = Duration::from_secs(8);
pub(super) async fn segna_tutto(a: &App, u: &str, dove: Vec<Sorgente>) -> Esito<Value> {
    let sola = dove.len() == 1;
    let esiti = futures::future::join_all(dove.iter().map(|s| a.c.posta.tutto_letto(u, s))).await;
    let (mut fatti, mut errori) = (vec![], vec![]);
    for (Sorgente { casella: c, cartella: f, .. }, e) in dove.into_iter().zip(esiti) {
        match e {
            Err(e) if sola => return Err(e),
            Err(e) => errori.push(json!({"accountId": c, "error": e.to_string()})),
            Ok((_, uids)) if uids.is_empty() => {}
            Ok((v, uids)) => {
                if f == "INBOX" { a.c.arrivo_cambiato(u, &c) }
                fatti.push(json!({"accountId": c, "folder": f, "uidValidity": v, "uids": uids}));
            }
        }
    }
    for m in &fatti { a.c.evento(u, json!({"type": "mailbox", "accountId": m["accountId"], "folder": m["folder"]})) }
    Ok(json!({"marked": fatti, "errors": errori}))
}
#[derive(Deserialize)]
pub(super) struct Cerca { #[serde(default)] q: String }
pub(super) async fn destinatari(State(a): State<App>, io: Io, Domanda(q): Domanda<Cerca>) -> Esito<Json<Vec<Indirizzo>>> { Ok(Json(a.c.posta.suggerimenti(&io.u.id, q.q.chars().take(200).collect::<String>().trim())?)) }
