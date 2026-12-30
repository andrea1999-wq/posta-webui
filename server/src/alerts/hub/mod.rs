//! What works by itself: watches the inbox, alerts browsers and phones, sends waiting
//! mail and brings snoozed messages back.
use crate::{caldav::Calendari, crypto, config::Config, db::{Archivio, InUscita, Sospeso}, error::{Errore, Esito}, imap::Imap, images::Immagini, openings, language, places::Places, message as msg, mailbox::{Filtro, Posta, Sorgente}, push::{Consegna, MAX_CONTENUTO, Push}, compose, types::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet, VecDeque}, sync::{Arc, Mutex, MutexGuard, atomic::{AtomicU64, Ordering}}, time::{Duration, Instant}};
use tokio::{sync::{Notify, mpsc}, task::AbortHandle, time::sleep};

mod browsers;
mod watch;
mod notices;
mod outbox;
mod snoozed;
mod imported;
mod away;
mod awaited;
#[cfg(test)]
mod tests;

use notices::*;

pub enum Spinta { Evento(Value), Chiudi }
/// `dispositivo`: the PC or Android app, which gets alerts and not the other events. `reminders`: it said it can show
/// those of the appointments too.
struct Presente { invia: mpsc::Sender<Spinta>, sessione: String, attivo: bool, dispositivo: bool, reminders: bool }
/// `solo_app`: one message of a notification about several; browsers never saw it on its own.
struct Mostrata { casella: String, validita: String, uids: HashSet<u32>, scade: Instant, solo_app: bool }

pub struct Centro {
    pub cfg: Config, pub db: Arc<Archivio>, pub posta: Arc<Posta>, pub immagini: Immagini, pub push: Push, pub calendari: Calendari, pub places: Places,
    presenti: Mutex<HashMap<String, HashMap<u64, Presente>>>, n: AtomicU64,
    guardie: Mutex<HashMap<(String, String), AbortHandle>>,
    /// Notifications perhaps still visible on devices: user -> tag -> what they are about.
    mostrate: Mutex<HashMap<String, HashMap<String, Mostrata>>>,
    /// Latest alerts, for apps disconnected for a few minutes: user -> (number, content).
    recenti: Mutex<HashMap<String, VecDeque<(i64, Value)>>>,
    /// Who has an app that shows reminders, also while it's disconnected for a moment.
    reminder_apps: Mutex<HashSet<String>>,
    /// Messages we put back in the inbox: not new mail.
    riemersi: Mutex<HashMap<(String, String), Instant>>,
    importati: Mutex<HashMap<String, imported::Importata>>,
    riprova: Mutex<HashMap<String, (i64, i64)>>,
    da_preparare: Mutex<HashSet<String>>, da_scaldare: Mutex<HashSet<String>>, controlli: Mutex<HashSet<(String, String)>>, ricontrolli: Mutex<HashSet<(String, String)>>,
    sveglia_uscita: Notify, sveglia_posticipi: Notify, wake_awaited: Notify,
    invii: Arc<tokio::sync::Semaphore>,
    prova: std::sync::atomic::AtomicBool,
}

/// Message waiting to leave (encrypted in the store). `crudo` still contains the Bcc.
#[derive(Serialize, Deserialize)]
pub struct Busta {
    pub crudo: String, pub answering: Option<Rif>,
    /// Name of the assistant that wrote it, if it wasn't the user.
    #[serde(default)] pub assistente: Option<String>,
}

#[derive(Default)]
struct Novita { uid: Option<u32>, validita: String, da: Option<Indirizzo>, oggetto: String, anteprima: String, codice: Option<String> }

/// How often everything is prepared again.
const GIRO: Duration = Duration::from_secs(10 * 60);
const DURATA_NOTIFICA: u32 = 24 * 3600;
const MAX_TENTATIVI: u32 = 8;
/// Messages leaving at the same time: each sits in memory with its attachments.
const INVII_INSIEME: u32 = 4;
const SEGNO_VALE: Duration = Duration::from_secs(600);
const MAX_RECENTI: usize = 50;
/// Characters of the message in a notification: phones show them all when it's opened out.
const ANTEPRIMA: usize = 500;
/// More messages than these arriving together stay one notification in the apps too.
const MAX_SINGOLE: usize = 15;
const MAX_DISPOSITIVI: usize = 20;
pub const MAX_FUTURO: i64 = 5 * 366 * 86_400_000;

fn b<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
/// Memory in use, as the system counts it.
fn memoria_mb() -> u64 {
    std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find_map(|l| l.strip_prefix("VmRSS:")?.split_whitespace().next()?.parse::<u64>().ok())).unwrap_or(0) / 1024
}
/// Future time in ISO format, no more than five years ahead.
pub fn ora_futura(s: &str) -> Esito<i64> {
    let t = da_iso(s).ok_or_else(|| Errore::Dati(tr!("Data e ora non valide")))?;
    if t <= adesso() { return Err(Errore::Dati(tr!("Scegli un momento futuro"))) }
    if t - adesso() > MAX_FUTURO { return Err(Errore::Dati(tr!("Al massimo cinque anni"))) }
    Ok(t)
}

impl Centro {
    pub fn nuovo(cfg: Config) -> Esito<Arc<Self>> {
        let chiavi = Arc::new(crypto::Chiavi::nuove(&cfg.chiave));
        let db = Archivio::apri(&cfg.dati.join("posta.db"), chiavi.clone())?;
        db.accendi(cfg.oauth.clone())?;
        let db = Arc::new(db);
        // Older versions kept a copy of the mail here.
        crate::cache::Cache::cancella(&cfg.dati.join("mail.db"));
        let file = cfg.dati.join("cache.db");
        let cache = if cfg.cache_mb == 0 { crate::cache::Cache::cancella(&file); None } else { crate::cache::Cache::apri(&file, &chiavi, cfg.cache_mb).map_err(|e| tracing::warn!(errore = %e, "cache delle mail spenta")).ok().map(Arc::new) };
        let mut posta = Posta::nuova(db.clone(), cfg.host_interni, cfg.max_messaggio, openings::prefisso(&cfg.base));
        posta.cache = cache.clone();
        let mut immagini = Immagini::nuove(cfg.immagini_finte.clone(), crate::icons::Icone::apri(&cfg.dati.join("icone.db"), &chiavi).map_err(|e| tracing::warn!(errore = %e, "icone non salvate su disco")).ok());
        immagini.cache = cache;
        let c = Arc::new(Centro {
            posta: Arc::new(posta), immagini, places: Places::new(&cfg), calendari: Calendari::nuovi(db.clone(), cfg.host_interni),
            push: Push::nuovo(&chiavi.vapid, cfg.vapid_contatto.clone(), cfg.push_finto.clone())?, db, cfg,
            presenti: Default::default(), n: AtomicU64::new(1), guardie: Default::default(), mostrate: Default::default(), recenti: Default::default(), reminder_apps: Default::default(), riemersi: Default::default(), importati: Default::default(), riprova: Default::default(), da_preparare: Default::default(), da_scaldare: Default::default(), controlli: Default::default(), ricontrolli: Default::default(),
            prova: Default::default(), sveglia_uscita: Notify::new(), invii: Arc::new(tokio::sync::Semaphore::new(INVII_INSIEME as usize)), sveglia_posticipi: Notify::new(), wake_awaited: Notify::new(),
        });
        let w = Arc::downgrade(&c);
        let _ = c.posta.avviso.set(Box::new(move |u| if let Some(c) = w.upgrade() { c.evento(u, json!({"type": "threads"})) }));
        Ok(c)
    }
    /// A mark left in the data folder by whoever updates. Valid for a few minutes: forgotten there it must not stop Posta.
    fn segno(&self, nome: &str) -> bool {
        let f = self.cfg.dati.join(nome);
        let Ok(m) = std::fs::metadata(&f) else { return false };
        let fresco = m.modified().ok().and_then(|t| t.elapsed().ok()).is_none_or(|e| e < SEGNO_VALE);
        if !fresco { let _ = std::fs::remove_file(&f); }
        fresco
    }
    /// Version just installed and not yet confirmed: if it fails the previous data comes back, so meanwhile it doesn't send
    /// or accept requests, which would otherwise be lost or leave twice.
    pub fn in_prova(&self) -> bool { self.prova.load(Ordering::Relaxed) }
    pub fn avvia(self: &Arc<Self>) -> Esito<()> {
        if !self.segno("in-prova") { return self.lavora() }
        self.prova.store(true, Ordering::Relaxed);
        tracing::info!("versione in prova: si comincia a lavorare quando è confermata");
        let c = self.clone();
        tokio::spawn(async move {
            while c.segno("in-prova") { sleep(Duration::from_millis(300)).await }
            if let Err(e) = c.lavora() { tracing::error!(errore = %e, "avvio non riuscito"); std::process::exit(1) }
            c.prova.store(false, Ordering::Relaxed);
            tracing::info!("versione confermata");
        });
        Ok(())
    }
    fn lavora(self: &Arc<Self>) -> Esito<()> {
        if self.segno("tornata-indietro") {
            let n = self.db.uscita_dopo_ritorno(|| tr!("Un aggiornamento di Posta è stato annullato mentre questo messaggio partiva."), false)?;
            if n > 0 { tracing::warn!(n, "invii da controllare dopo il ritorno alla versione di prima") }
            let _ = std::fs::remove_file(self.cfg.dati.join("tornata-indietro"));
        }
        let n = self.db.uscita_interrotta()?;
        if n > 0 { tracing::warn!(n, "invii interrotti dall'ultimo arresto: vanno controllati a mano") }
        for u in self.db.utenti_con_push()? { self.guardie(&u) }
        let c = self.clone();
        tokio::spawn(async move { loop { c.giro_uscita().await } });
        let c = self.clone();
        tokio::spawn(async move { loop { c.giro_posticipi().await } });
        let c = self.clone();
        tokio::spawn(async move { loop { c.awaited_round().await } });
        tokio::spawn(self.posta.clone().liste_pronte());
        tokio::spawn(self.clone().giro_versioni());
        tokio::spawn(self.clone().giro_promemoria());
        // Lists, folders, tracked messages and calendar are ready before the click, even when no mail comes in.
        let c = self.clone();
        tokio::spawn(async move {
            sleep(Duration::from_secs(60)).await;
            loop {
                let mut l: Vec<String> = c.db.tutte_le_caselle().unwrap_or_default().into_iter().map(|(u, _)| u).collect();
                l.dedup();
                for u in l {
                    c.prepara(&u);
                    if let Err(e) = c.away_round(&u).await { tracing::info!(errore = %e, "risposta automatica non preparata") }
                    if let Err(e) = c.posta.completa_tracciati(&u).await { tracing::info!(errore = %e, "pixel non preparati") }
                    c.calendari.ripassa(&u).await;
                    // One user alone must not push everybody else's mail out of the shared room.
                    if let Ok(crate::users::Tetti { cache: Some(mb @ 1..), .. }) = c.db.tetti(&u) { c.posta.sfoltisci(&u, mb) }
                }
                sleep(GIRO).await;
            }
        });
        // Categories: what arrived, what changed, and a bit more of the old mail at every round.
        let c = self.clone();
        tokio::spawn(async move {
            sleep(Duration::from_secs(c.cfg.categorie_dopo)).await;
            loop {
                let l = c.db.tutte_le_caselle().unwrap_or_default();
                c.posta.aggiorna_argomenti(&l, Duration::from_secs(if c.cfg.categorie_dopo < 90 { 0 } else { 60 })).await;
                sleep(GIRO).await;
            }
        });
        // The lists of the antivirus. Not right away: whoever restarts wants their mail first.
        if self.cfg.virus {
            let e = crate::virus::Elenchi::del_server(&self.cfg);
            let subito = self.cfg.regole_finte.is_some();
            tokio::spawn(async move {
                if !subito { sleep(Duration::from_secs(300)).await }
                loop { e.aggiorna().await; sleep(Duration::from_secs(6 * 3600)).await }
            });
        }
        // How it is doing, every five minutes: without this a slow hour leaves no trace of why.
        let c = self.clone();
        tokio::spawn(async move { loop {
            sleep(Duration::from_secs(300)).await;
            let ((aperti, in_uso), memoria_mb) = (c.posta.collegamenti(), memoria_mb());
            let (pagine, app) = b(&c.presenti).values().flat_map(|l| l.values()).fold((0, 0), |(p, a), x| if x.dispositivo { (p, a + 1) } else { (p + 1, a) });
            tracing::info!(memoria_mb, collegamenti = aperti, in_uso, pagine, app, "stato");
        } });
        let c = self.clone();
        tokio::spawn(async move { loop { sleep(Duration::from_secs(60)).await; c.posta.chiudi_ferme(Duration::from_secs(20 * 60)).await } });
        Ok(())
    }
}
