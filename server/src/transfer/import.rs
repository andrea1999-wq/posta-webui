//! From the uploaded file into the mailbox, without repeating what is already there.
use super::{Lavoro, TENTATIVI, archive::{Serratura, leggi_file, serratura}, blocca, fermato, mbox::{Trovato, impronta}, names::trova, upload::perso};
use crate::{api::App, auth::Io, error::{Errore, Esito}, imap::{Imap, VoceLista}, language, mailbox, types::Account};
use axum::{Json, extract::{Path as Via, State}};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, path::PathBuf, sync::atomic::Ordering::Relaxed, time::Duration};
use tokio::sync::mpsc;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Dove { account_id: String, /** Missing: the folders of the file. */ folder: Option<String>, password: Option<String> }
/// Deletes the file whatever happens.
struct Usa(PathBuf);
impl Drop for Usa { fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); } }

pub(super) async fn importa(State(a): State<App>, io: Io, Via(id): Via<String>, Json(q): Json<Dove>) -> Esito<Json<Value>> {
    let u = io.u.id.clone();
    let casella = a.c.db.casella(&u, &q.account_id)?;
    let (nome, misura, arrivati) = blocca(&a.trasferimenti.caricati).get(&id).filter(|c| c.utente == u).map(|c| (c.nome.clone(), c.misura, c.arrivati.clone())).ok_or_else(perso)?;
    if *arrivati.lock().await != misura { return Err(perso()) }
    // Checked before starting: the uploaded file stays, whoever imports only has to type the password again.
    let (f, chiave) = (blocca(&a.trasferimenti.caricati).get(&id).ok_or_else(perso)?.file.clone(), q.password.filter(|p| !p.is_empty()));
    let c = chiave.clone();
    match tokio::task::spawn_blocking(move || serratura(&f, c.as_deref())).await.map_err(|e| Errore::Interno(e.to_string()))? {
        Serratura::Aperta => {}
        Serratura::Chiusa => return Err(Errore::Codice(423, tr!("Questo file è protetto da una password"))),
        Serratura::Errata => return Err(Errore::Codice(423, tr!("La password del file non è giusta"))),
    }
    let l = Lavoro::nuovo(id.clone(), &u, &casella.id, false, nome.clone(), misura);
    a.trasferimenti.comincia(&l)?;
    let file = Usa(blocca(&a.trasferimenti.caricati).remove(&id).ok_or_else(perso)?.file);
    let j = l.json();
    language::avvia(async move {
        let (tx, rx) = mpsc::channel(2);
        let (l2, f) = (l.clone(), file.0.clone());
        let legge = language::fuori(move || leggi_file(&f, &nome, chiave.as_deref(), &l2, &tx));
        let r = metti_tutto(&a, &u, &casella, q.folder, &l, rx).await;
        let letto = legge.await.unwrap_or_else(|_| Err(tr!("Il file è rovinato")));
        drop(file);
        a.c.importazione_finita(&casella.id);
        a.c.posta.dimentica(&casella.id);
        a.c.evento(&u, json!({"type": "reset", "accountId": casella.id}));
        let fatti = l.fatti.load(Relaxed) + l.saltati.load(Relaxed);
        match (r, letto) {
            _ if l.basta.load(Relaxed) => l.finisci("cancelled", String::new()),
            (Err(e), _) => { tracing::info!(errore = %e, "importazione interrotta"); l.finisci("failed", e.to_string()) }
            (_, Err(e)) => l.finisci("failed", e),
            _ if fatti == 0 => l.finisci("failed", tr!("Nessun messaggio importato: in questo file non ci sono mail che so leggere, o la casella le ha rifiutate. Servono uno ZIP, un MBOX o un EML.")),
            _ => l.finisci("done", String::new()),
        }
    });
    Ok(Json(j))
}

async fn gia_dentro(i: &mut Imap, cartella: &str, l: &Lavoro) -> Esito<HashSet<u64>> {
    let n = i.riapri(cartella).await?.esistono;
    let mut s = HashSet::with_capacity(n as usize);
    let mut da = 1;
    while da <= n {
        if l.basta.load(Relaxed) { return Err(fermato()) }
        let a = (da + 999).min(n);
        s.extend(i.prendi(&format!("{da}:{a}"), "UID BODY.PEEK[HEADER.FIELDS (MESSAGE-ID DATE FROM SUBJECT)]", false).await?.iter().filter_map(|p| p.sezioni.first()).map(|x| impronta(x)));
        da = a + 1;
    }
    Ok(s)
}
struct Destinazione { path: String, dentro: HashSet<u64>, segnata: bool }

async fn metti_tutto(a: &App, u: &str, casella: &Account, fissa: Option<String>, l: &Lavoro, mut rx: mpsc::Receiver<Option<Trovato>>) -> Esito<()> {
    let collega = || async { Imap::collega(&a.c.db.casella(u, &casella.id)?.imap, a.c.cfg.host_interni).await };
    let mut i = collega().await?;
    let mut voci = i.elenco().await?;
    if let Some(f) = &fissa && !voci.iter().any(|v| v.path == *f && mailbox::apribile(v)) { return Err(Errore::Assente(tr!("Cartella non trovata"))) }
    let mut dove: HashMap<Vec<String>, Destinazione> = HashMap::new();
    let mut di_fila = 0;
    while let Some(t) = rx.recv().await {
        if l.basta.load(Relaxed) { return Ok(()) }
        let Some(t) = t else { l.falliti.fetch_add(1, Relaxed); continue };
        let k = if fissa.is_some() { vec![] } else { t.cartella.clone() };
        let chi = impronta(&t.crudo);
        let mut prova = 0;
        loop {
            let r: Esito<bool> = async {
                if !dove.contains_key(&k) {
                    let path = match &fissa { Some(f) => f.clone(), None => trova_o_crea(&mut i, &mut voci, &k).await? };
                    let dentro = gia_dentro(&mut i, &path, l).await?;
                    dove.insert(k.clone(), Destinazione { path, dentro, segnata: false });
                }
                let d = dove.get_mut(&k).expect("appena messa");
                *blocca(&l.cartella) = d.path.clone();
                if d.dentro.contains(&chi) { return Ok(false) }
                // Old messages come in last: without this they would be listed above today's.
                if !d.segnata { a.c.db.segna_mescolata(&casella.id, &d.path)?; d.segnata = true }
                if d.path == "INBOX" { a.c.importato(&casella.id, &t.crudo) }
                let messo = i.aggiungi(&d.path, &t.flag, t.quando, &t.crudo).await?;
                if d.path == "INBOX" && let Some((_, uid)) = messo { a.c.importato_uid(&casella.id, uid) }
                d.dentro.insert(chi);
                Ok(true)
            }.await;
            match r {
                Ok(nuovo) => { if nuovo { &l.fatti } else { &l.saltati }.fetch_add(1, Relaxed); di_fila = 0; break }
                Err(e @ (Errore::Rete(_) | Errore::Tempo(_))) => {
                    prova += 1;
                    if prova > TENTATIVI { return Err(e) }
                    tracing::info!(errore = %e, "importazione: riprovo");
                    tokio::time::sleep(Duration::from_secs(1 << prova)).await;
                    if l.basta.load(Relaxed) { return Ok(()) }
                    // It may have arrived without us knowing: the folder is read again before trying once more.
                    dove.remove(&k);
                    match collega().await { Ok(n) => i = n, Err(Errore::Rete(_) | Errore::Tempo(_)) => {} Err(e) => return Err(e) }
                }
                Err(Errore::Server(m)) => {
                    // This one was refused. Many in a row: it isn't about the message (mailbox full, folder not writable).
                    l.falliti.fetch_add(1, Relaxed);
                    di_fila += 1;
                    if di_fila >= 20 { return Err(Errore::Server(m)) }
                    break
                }
                Err(e) => return Err(e),
            }
        }
    }
    i.esci().await;
    Ok(())
}
async fn trova_o_crea(i: &mut Imap, voci: &mut Vec<VoceLista>, parti: &[String]) -> Esito<String> {
    let importati = [tr!("Importati")];
    let parti = if parti.is_empty() { &importati[..] } else { parti };
    if let Some(p) = trova(voci, &i.prefisso().await, parti) { return Ok(p) }
    let delim = voci.iter().map(|v| v.delim.as_str()).find(|d| !d.is_empty()).unwrap_or("").to_string();
    let prefisso = i.prefisso().await;
    let mut l: Vec<String> = parti.iter().map(|x| if delim.is_empty() { x.clone() } else { x.replace(&delim, "_") }).collect();
    // "INBOX." is added by itself.
    if l.len() > 1 && !prefisso.is_empty() && l[0].eq_ignore_ascii_case(prefisso.trim_end_matches(&delim)) { l.remove(0); }
    let nome = if delim.is_empty() { l.join("_") } else { l.join(&delim) };
    let p = i.crea(&nome).await.map_err(|e| match e { Errore::Server(m) => Errore::Server(tr!("Non riesco a creare la cartella {0}: {1}", nome, m)), e => e })?;
    *voci = i.elenco().await?;
    Ok(p)
}
