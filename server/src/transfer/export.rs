//! From the mailbox to a ZIP, straight to whoever downloads it.
use super::{CHIAVE_VALE, Lavoro, MAX_MESSAGGIO, TENTATIVI, blocca, fermato, mbox::{impronta, in_mbox}, names::{nome_file, parti}};
use crate::{api::App, auth::Io, error::{Errore, Esito}, imap::{Imap, P, VoceLista, values::compatta}, language, mailbox, types::{Account, Uso}};
use axum::{Json, body::{Body, Bytes}, extract::{Query, State}, http::header, response::{IntoResponse, Response}};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashSet, io::Write, sync::{Arc, atomic::Ordering::Relaxed}, time::{Duration, Instant}};
use tokio::sync::mpsc;

/// Beyond this an MBOX goes on in another file: many programs don't read larger ones.
const MAX_MBOX: u64 = 2_000_000_000;
const MIN_PASSWORD: usize = 8;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CosaEsportare { account_id: String, folder: Option<String>, id: String, /** Its password came just before (see `chiudi`). */ locked: Option<String> }
#[derive(Deserialize)]
pub(super) struct Chiave { id: String, password: String }

enum Verso { Apri(String), Scrivi(Vec<u8>), Fine }

/// The password of an export about to start: not in the address of the download, which ends up in logs and histories.
pub(super) async fn chiudi(State(a): State<App>, io: Io, Json(q): Json<Chiave>) -> Esito<Json<Value>> {
    if q.id.len() > 64 || q.id.is_empty() || q.password.len() > 1000 { return Err(Errore::Dati(tr!("Richiesta non valida"))) }
    if q.password.chars().count() < MIN_PASSWORD { return Err(Errore::Dati(tr!("Per il file serve una password di almeno {0} caratteri", MIN_PASSWORD))) }
    a.trasferimenti.pulisci();
    let mut c = blocca(&a.trasferimenti.chiavi);
    c.retain(|k, _| k.0 != io.u.id);
    c.insert((io.u.id, q.id), (Instant::now(), q.password));
    Ok(Json(json!({"ok": true})))
}
pub(super) async fn esporta(State(a): State<App>, io: Io, q: Query<CosaEsportare>) -> Esito<Response> {
    let u = io.u.id.clone();
    if q.id.len() > 64 || q.id.is_empty() { return Err(Errore::Dati(tr!("Richiesta non valida"))) }
    let casella = a.c.db.casella(&u, &q.account_id)?;
    let oggi = time::OffsetDateTime::now_utc().date();
    let nome = format!("Posta-{}-{oggi}.zip", nome_file(&casella.email).chars().map(|c| if c.is_ascii_alphanumeric() || "@.-_".contains(c) { c } else { '_' }).collect::<String>());
    // Before connecting: a download that doesn't start can't say why, the page reads it here.
    let l = Lavoro::nuovo(q.id.clone(), &u, &casella.id, true, nome.clone(), 0);
    a.trasferimenti.comincia(&l)?;
    let chiave = blocca(&a.trasferimenti.chiavi).remove(&(u.clone(), q.id.clone())).filter(|c| c.0.elapsed() < CHIAVE_VALE).map(|c| c.1);
    // Never in the clear if a password was asked for.
    if q.locked.is_some() && chiave.is_none() { let e = Errore::Dati(tr!("La password del file non è arrivata: riprova.")); l.finisci("failed", e.to_string()); return Err(e) }
    prepara(a, u, casella, q.folder.clone(), l.clone(), nome, chiave).await.inspect_err(|e| l.finisci("failed", e.to_string()))
}
async fn prepara(a: App, u: String, casella: Account, cartella: Option<String>, l: Arc<Lavoro>, nome: String, chiave: Option<String>) -> Esito<Response> {
    let mut i = Imap::collega(&casella.imap, a.c.cfg.host_interni).await?;
    let tutte = i.elenco().await?;
    let mut scelte: Vec<VoceLista> = tutte.iter().filter(|v| mailbox::apribile(v) && match &cartella { Some(f) => v.path == *f, None => mailbox::uso_di(&tutte, v) != Some(Uso::Flagged) }).cloned().collect();
    if scelte.is_empty() { return Err(Errore::Assente(tr!("Cartella non trovata"))) }
    // "All mail" last: of what is also in another folder, only the first copy.
    let di_tutto = |v: &VoceLista| mailbox::uso_di(&tutte, v) == Some(Uso::All);
    scelte.sort_by_key(|v| (di_tutto(v), v.path != "INBOX"));
    let doppioni = scelte.len() > 1 && scelte.iter().any(di_tutto);
    let mut presi = HashSet::new();
    let lista: Vec<(String, bool, String)> = scelte.iter().map(|v| {
        let base = parti(&tutte, v).iter().map(|x| nome_file(x)).collect::<Vec<_>>().join("/");
        let mut n = base.clone();
        let mut k = 2;
        while !presi.insert(n.to_lowercase()) { n = format!("{base} ({k})"); k += 1 }
        (v.path.clone(), di_tutto(v), n)
    }).collect();
    let (tx, mut rx) = mpsc::channel::<Verso>(4);
    let (fuori, corpo) = mpsc::channel::<Result<Bytes, std::io::Error>>(8);
    let errore = fuori.clone();
    let scrive = tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        let mut z = ::zip::ZipWriter::new_stream(std::io::BufWriter::with_capacity(64 * 1024, Uscita(fuori)));
        let come = ::zip::write::SimpleFileOptions::default().compression_method(::zip::CompressionMethod::Deflated).compression_level(Some(4));
        let come = match &chiave { Some(p) => come.with_aes_encryption(::zip::AesMode::Aes256, p), None => come };
        let mut finito = false;
        while let Some(v) = rx.blocking_recv() {
            match v { Verso::Apri(n) => z.start_file(n, come)?, Verso::Scrivi(b) => z.write_all(&b)?, Verso::Fine => { finito = true; break } }
        }
        // Without its end the file is recognised as broken: better than one that looks whole.
        if !finito { return Err(std::io::ErrorKind::Interrupted.into()) }
        z.finish()?.into_inner().flush()
    });
    let (c, l2) = (a.clone(), l.clone());
    language::avvia(async move {
        let r = leggi_tutto(&c, &u, i, &casella, &lista, doppioni, &l2, &tx).await;
        if r.is_ok() { let _ = tx.send(Verso::Fine).await; }
        drop(tx);
        let scritto = matches!(scrive.await, Ok(Ok(())));
        match r {
            Ok(()) if scritto => l2.finisci("done", String::new()),
            Err(Errore::Interno(_)) | Ok(()) => l2.finisci("cancelled", String::new()),
            Err(e) => { tracing::info!(errore = %e, "esportazione interrotta"); l2.finisci("failed", e.to_string()) }
        }
        if !scritto { let _ = errore.send(Err(std::io::ErrorKind::Interrupted.into())).await; }
    });
    let corpo = Body::from_stream(futures::stream::unfold(corpo, |mut r| async move { r.recv().await.map(|x| (x, r)) }));
    // "identity": already compressed, compressing it again would only slow it down.
    Ok(([(header::CONTENT_TYPE, "application/zip".to_string()), (header::CONTENT_ENCODING, "identity".into()), (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{nome}\"")), (header::CACHE_CONTROL, "no-store".into()), (header::CONTENT_SECURITY_POLICY, "default-src 'none'; sandbox".into())], corpo).into_response())
}
struct Uscita(mpsc::Sender<Result<Bytes, std::io::Error>>);
impl Write for Uscita {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> { self.0.blocking_send(Ok(Bytes::copy_from_slice(b))).map_err(|_| std::io::ErrorKind::BrokenPipe)?; Ok(b.len()) }
    fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
}
#[allow(clippy::too_many_arguments)]
async fn leggi_tutto(a: &App, u: &str, mut i: Imap, casella: &Account, lista: &[(String, bool, String)], doppioni: bool, l: &Lavoro, tx: &mpsc::Sender<Verso>) -> Esito<()> {
    let mut aperte = vec![];
    for (path, ..) in lista { aperte.push(match i.apri(path).await { Ok(x) => x.esistono as u64, Err(e @ (Errore::Rete(_) | Errore::Tempo(_))) => return Err(e), Err(_) => 0 }) }
    l.totale.store(aperte.iter().sum(), Relaxed);
    let (mut visti, mut persi) = (HashSet::new(), String::new());
    for (path, tutto, nome) in lista {
        *blocca(&l.cartella) = path.clone();
        let mut validita = match i.riapri(path).await { Ok(x) => x.validita, Err(e @ (Errore::Rete(_) | Errore::Tempo(_))) => return Err(e), Err(e) => { persi += &format!("{path}: {e}\r\n"); l.falliti.fetch_add(1, Relaxed); continue } };
        let mut da_fare = vec![];
        let mut uids = i.cerca(&[P::C("ALL")], true).await?;
        uids.sort_unstable();
        // An empty folder is still a folder.
        manda(tx, Verso::Apri(format!("{nome}.mbox"))).await?;
        let (mut scritti, mut parte, mut fallite) = (0u64, 1, 0);
        for gruppo in uids.chunks(500) {
            let mut misure: Option<Vec<(u32, u64)>> = None;
            loop {
                if l.basta.load(Relaxed) { return Err(fermato()) }
                let passo: Esito<bool> = async {
                    if misure.is_none() {
                        let mut m: Vec<_> = i.prendi(&compatta(gruppo), "UID RFC822.SIZE", true).await?.into_iter().map(|p| (p.uid, p.misura)).collect();
                        m.sort_unstable();
                        m.reverse();
                        misure = Some(m);
                    }
                    let m = misure.as_mut().expect("appena lette");
                    // Together until they are a few megabytes: one request each would take forever.
                    if da_fare.is_empty() {
                        let mut peso = 0;
                        while let Some((uid, n)) = m.last().copied() {
                            if n > MAX_MESSAGGIO as u64 { m.pop(); l.falliti.fetch_add(1, Relaxed); l.punto.fetch_add(1, Relaxed); persi += &format!("{path}, UID {uid}: {}\r\n", tr!("messaggio troppo grande")); continue }
                            if !da_fare.is_empty() && (peso + n > 4 << 20 || da_fare.len() >= 50) { break }
                            peso += n; da_fare.push(uid); m.pop();
                        }
                        if da_fare.is_empty() { return Ok(true) }
                    }
                    let mut presi = i.prendi(&compatta(&da_fare), "UID FLAGS INTERNALDATE BODY.PEEK[]", true).await?;
                    presi.sort_by_key(|p| p.uid);
                    let mut chiesti: HashSet<u32> = da_fare.drain(..).collect();
                    for p in presi {
                        let Some(crudo) = p.sezioni.first() else { continue };
                        if !chiesti.remove(&p.uid) { continue }
                        l.punto.fetch_add(1, Relaxed);
                        if doppioni { let nuovo = visti.insert(impronta(crudo)); if *tutto && !nuovo { l.saltati.fetch_add(1, Relaxed); continue } }
                        let b = in_mbox(crudo, &p.flag, p.arrivo);
                        if scritti > 0 && scritti + b.len() as u64 > MAX_MBOX { parte += 1; scritti = 0; manda(tx, Verso::Apri(format!("{nome}.part{parte}.mbox"))).await? }
                        scritti += b.len() as u64;
                        manda(tx, Verso::Scrivi(b)).await?;
                        l.fatti.fetch_add(1, Relaxed);
                    }
                    // Deleted in the meantime: nothing to keep.
                    l.punto.fetch_add(chiesti.len() as u64, Relaxed);
                    Ok(false)
                }.await;
                match passo {
                    Ok(true) => break,
                    Ok(false) => fallite = 0,
                    Err(e @ (Errore::Rete(_) | Errore::Tempo(_))) if fallite < TENTATIVI => {
                        fallite += 1;
                        tracing::info!(errore = %e, "esportazione: riprovo");
                        tokio::time::sleep(Duration::from_secs(2 << fallite)).await;
                        // With the password or the access of now, that may have changed.
                        let Ok(mut n) = Imap::collega(&a.c.db.casella(u, &casella.id)?.imap, a.c.cfg.host_interni).await else { continue };
                        let x = n.riapri(path).await?;
                        if x.validita != validita { return Err(Errore::Scaduto) }
                        validita = x.validita;
                        i = n;
                    }
                    Err(e) => return Err(e),
                }
            }
        }
    }
    if !persi.is_empty() { manda(tx, Verso::Apri(format!("{}.txt", tr!("Non esportati")))).await?; manda(tx, Verso::Scrivi(persi.into_bytes())).await? }
    i.esci().await;
    Ok(())
}
async fn manda(tx: &mpsc::Sender<Verso>, v: Verso) -> Esito<()> { tx.send(v).await.map_err(|_| fermato()) }
