//! The file to import arrives in pieces, and waits on the disk only until it is used.
use super::blocca;
use crate::{api::App, auth::Io, error::{Errore, Esito}};
use axum::{Json, body::Bytes, extract::{Path as Via, Query, State}};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{fs::File, path::PathBuf, sync::Arc, time::Instant};

/// One piece of the uploaded file: small enough for the proxies in front of Posta.
pub(super) const PEZZO: usize = 8 * 1024 * 1024;
const MAX_FILE: u64 = 100 << 30;
/// Left free on the server's disk, whatever is uploaded: this, or a tenth if the disk is small.
const LIBERI: u64 = 2 << 30;

pub(super) struct Caricato { pub utente: String, pub nome: String, pub misura: u64, pub file: PathBuf, pub da: Instant, /** One piece at a time. */ pub arrivati: Arc<tokio::sync::Mutex<u64>> }

#[derive(Deserialize)]
pub(super) struct Annuncio { name: String, size: u64 }
pub(super) async fn annuncia(State(a): State<App>, io: Io, Json(q): Json<Annuncio>) -> Esito<Json<Value>> {
    let t = &a.trasferimenti;
    t.pulisci();
    if q.size == 0 { return Err(Errore::Dati(tr!("Il file è vuoto"))) }
    // Only one per user: the one before was abandoned halfway.
    blocca(&t.caricati).retain(|_, c| { let mio = c.utente == io.u.id; if mio { let _ = std::fs::remove_file(&c.file); } !mio });
    let d = a.c.cfg.dati.join("importa");
    let guasto = |e: std::io::Error| Errore::Interno(format!("importa: {e}"));
    std::fs::create_dir_all(&d).map_err(guasto)?;
    let attesi: u64 = blocca(&t.caricati).values().map(|c| c.misura).sum();
    let spazio = rustix::fs::statvfs(&d).map_or(u64::MAX, |s| s.f_bavail.saturating_mul(s.f_frsize).saturating_sub(LIBERI.min(s.f_blocks.saturating_mul(s.f_frsize) / 10)));
    if q.size > MAX_FILE || q.size.saturating_add(attesi) > spazio { return Err(Errore::Codice(413, tr!("Sul server non c'è abbastanza spazio per questo file. Dividilo in parti più piccole, per esempio una cartella alla volta."))) }
    let id = crate::crypto::b64u(&crate::crypto::casuali::<16>());
    let file = d.join(&id);
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&file).map_err(guasto)?;
    let nome = q.name.chars().filter(|c| !c.is_control()).take(200).collect();
    blocca(&t.caricati).insert(id.clone(), Caricato { utente: io.u.id, nome, misura: q.size, file, da: Instant::now(), arrivati: Default::default() });
    Ok(Json(json!({"id": id, "chunk": PEZZO})))
}
#[derive(Deserialize)]
pub(super) struct Da { at: u64 }
/// The answer says how much has arrived: whoever uploads goes on from there, even after losing the connection.
pub(super) async fn pezzo(State(a): State<App>, io: Io, Via(id): Via<String>, q: Query<Da>, b: Bytes) -> Esito<Json<Value>> {
    let (file, misura, arrivati) = blocca(&a.trasferimenti.caricati).get(&id).filter(|c| c.utente == io.u.id).map(|c| (c.file.clone(), c.misura, c.arrivati.clone())).ok_or_else(perso)?;
    let mut n = arrivati.lock().await;
    if q.at == *n && !b.is_empty() {
        if *n + b.len() as u64 > misura { return Err(Errore::Dati(tr!("Richiesta non valida"))) }
        let (da, quanti) = (*n, b.len() as u64);
        tokio::task::spawn_blocking(move || { use std::os::unix::fs::FileExt; File::options().write(true).open(file)?.write_all_at(&b, da) }).await.map_err(|e| Errore::Interno(e.to_string()))?.map_err(|e| Errore::Interno(format!("importa: {e}")))?;
        *n += quanti;
    }
    Ok(Json(json!({"received": *n})))
}
pub(super) fn perso() -> Errore { Errore::Assente(tr!("Il caricamento si è interrotto: ricomincia. I messaggi già importati non si ripetono.")) }
pub(super) async fn scarta(State(a): State<App>, io: Io, Via(id): Via<String>) -> Json<Value> {
    blocca(&a.trasferimenti.caricati).retain(|k, c| { let lui = *k == id && c.utente == io.u.id; if lui { let _ = std::fs::remove_file(&c.file); } !lui });
    Json(json!({"ok": true}))
}
