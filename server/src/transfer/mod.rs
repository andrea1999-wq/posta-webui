//! Takes mail out of a mailbox and puts it back: a ZIP with one MBOX file per folder. Here the jobs, and the routes.
//! The export goes straight from the mail server to whoever downloads it, nothing is kept here. The import is uploaded in
//! pieces, then goes on by itself even with the page closed; its file is deleted as soon as it is over.
use crate::{api::App, auth::Io, error::{Errore, Esito}};
use axum::{Json, Router, extract::{DefaultBodyLimit, Path as Via, State}, routing::{delete, get, post, put}};
use serde_json::{Value, json};
use std::{collections::HashMap, path::Path, sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}}, time::{Duration, Instant}};

mod archive;
mod export;
mod import;
mod mbox;
mod names;
mod upload;

use upload::{Caricato, PEZZO};

const SCADE: Duration = Duration::from_secs(24 * 3600);
/// Between choosing the password and the start of the download.
const CHIAVE_VALE: Duration = Duration::from_secs(120);
/// How many times in a row a lost connection is tried again.
const TENTATIVI: u32 = 5;
const MAX_MESSAGGIO: usize = 100 * 1024 * 1024;

fn blocca<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
/// The client went away, or the user pressed Stop.
fn fermato() -> Errore { Errore::Interno("fermato".into()) }

struct Lavoro {
    id: String, utente: String, casella: String, esporta: bool, nome: String, inizio: Instant,
    /// Messages done, already there, not managed; and how far: messages when exporting, bytes when importing.
    fatti: AtomicU64, saltati: AtomicU64, falliti: AtomicU64, punto: AtomicU64, totale: AtomicU64,
    basta: AtomicBool, stato: Mutex<(&'static str, String)>, cartella: Mutex<String>,
}
impl Lavoro {
    fn nuovo(id: String, utente: &str, casella: &str, esporta: bool, nome: String, totale: u64) -> Arc<Self> {
        Arc::new(Lavoro { id, utente: utente.into(), casella: casella.into(), esporta, nome, inizio: Instant::now(), fatti: 0.into(), saltati: 0.into(), falliti: 0.into(), punto: 0.into(), totale: totale.into(),
            basta: false.into(), stato: Mutex::new(("running", String::new())), cartella: Default::default() })
    }
    fn in_corso(&self) -> bool { blocca(&self.stato).0 == "running" }
    fn finisci(&self, come: &'static str, errore: String) { let mut s = blocca(&self.stato); if s.0 == "running" { *s = (come, errore) } }
    fn json(&self) -> Value {
        let (stato, errore) = blocca(&self.stato).clone();
        let (p, t) = (self.punto.load(Relaxed), self.totale.load(Relaxed));
        json!({"id": self.id, "kind": if self.esporta { "export" } else { "import" }, "accountId": self.casella, "name": self.nome, "state": stato, "error": if errore.is_empty() { Value::Null } else { errore.into() },
            "done": self.fatti.load(Relaxed), "skipped": self.saltati.load(Relaxed), "failed": self.falliti.load(Relaxed), "folder": *blocca(&self.cartella),
            "percent": if stato == "done" { 100 } else if t == 0 { 0 } else { (p.min(t) as f64 / t as f64 * 100.0).min(99.0) as u64 }})
    }
}
#[derive(Default)]
pub struct Trasferimenti { lavori: Mutex<Vec<Arc<Lavoro>>>, caricati: Mutex<HashMap<String, Caricato>>, /** (user, export) -> its password, until the download starts. */ chiavi: Mutex<HashMap<(String, String), (Instant, String)>> }

impl Trasferimenti {
    /// At startup: uploads cut off by a stop can't go on.
    pub fn nuovi(dati: &Path) -> Self { let _ = std::fs::remove_dir_all(dati.join("importa")); Self::default() }
    fn pulisci(&self) {
        blocca(&self.lavori).retain(|l| l.in_corso() || l.inizio.elapsed() < SCADE);
        blocca(&self.caricati).retain(|_, c| { let vale = c.da.elapsed() < SCADE; if !vale { let _ = std::fs::remove_file(&c.file); } vale });
        blocca(&self.chiavi).retain(|_, c| c.0.elapsed() < CHIAVE_VALE);
    }
    /// The user is going away: what was running stops, what they uploaded is deleted.
    pub fn via(&self, utente: &str) {
        blocca(&self.lavori).retain(|l| if l.utente == utente { l.basta.store(true, Relaxed); l.finisci("cancelled", String::new()); false } else { true });
        blocca(&self.caricati).retain(|_, c| { let resta = c.utente != utente; if !resta { let _ = std::fs::remove_file(&c.file); } resta });
        blocca(&self.chiavi).retain(|k, _| k.0 != utente);
    }
    fn comincia(&self, l: &Arc<Lavoro>) -> Esito<()> {
        self.pulisci();
        let mut tutti = blocca(&self.lavori);
        if tutti.iter().any(|x| x.utente == l.utente && x.esporta == l.esporta && x.in_corso()) {
            return Err(Errore::Codice(409, if l.esporta { tr!("C'è già un'esportazione in corso: aspetta che finisca o fermala.") } else { tr!("C'è già un'importazione in corso: aspetta che finisca o fermala.") }));
        }
        // Only the last outcome of each kind.
        tutti.retain(|x| x.utente != l.utente || x.esporta != l.esporta);
        tutti.push(l.clone());
        Ok(())
    }
}

pub fn rotte() -> Router<App> {
    Router::new()
        .route("/api/transfers", get(elenco)).route("/api/transfers/{id}", delete(togli))
        .route("/api/export", get(export::esporta).post(export::chiudi))
        .route("/api/import", post(upload::annuncia)).route("/api/import/{id}", put(upload::pezzo).layer(DefaultBodyLimit::max(PEZZO + 1024)).post(import::importa).delete(upload::scarta))
}
async fn elenco(State(a): State<App>, io: Io) -> Json<Value> {
    a.trasferimenti.pulisci();
    Json(blocca(&a.trasferimenti.lavori).iter().filter(|l| l.utente == io.u.id).map(|l| l.json()).collect::<Vec<_>>().into())
}
/// Stops it if it's running, otherwise forgets its outcome.
async fn togli(State(a): State<App>, io: Io, Via(id): Via<String>) -> Json<Value> {
    blocca(&a.trasferimenti.lavori).retain(|l| if l.id == id && l.utente == io.u.id { let resta = l.in_corso(); l.basta.store(true, Relaxed); l.finisci("cancelled", String::new()); resta } else { true });
    Json(json!({"ok": true}))
}

#[cfg(test)]
mod tests;
