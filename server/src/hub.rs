//! What works by itself: watches the inbox, alerts browsers and phones, sends waiting
//! mail and brings snoozed messages back.
use crate::{caldav::Calendari, crypto, config::Config, db::{Archivio, InUscita, Sospeso}, error::{Errore, Esito}, imap::Imap, images::Immagini, openings, language, message as msg, mailbox::{Filtro, Posta, Sorgente}, push::{Consegna, MAX_CONTENUTO, Push}, compose, types::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet, VecDeque}, sync::{Arc, Mutex, MutexGuard, atomic::{AtomicU64, Ordering}}, time::{Duration, Instant}};
use tokio::{sync::{Notify, mpsc}, task::AbortHandle, time::sleep};

pub enum Spinta { Evento(Value), Chiudi }
/// `dispositivo`: the PC or Android app, which gets alerts and not the other events.
struct Presente { invia: mpsc::Sender<Spinta>, sessione: String, attivo: bool, dispositivo: bool }
/// `solo_app`: one message of a notification about several; browsers never saw it on its own.
struct Mostrata { casella: String, validita: String, uids: HashSet<u32>, scade: Instant, solo_app: bool }

pub struct Centro {
    pub cfg: Config, pub db: Arc<Archivio>, pub posta: Arc<Posta>, pub immagini: Immagini, pub push: Push, pub calendari: Calendari,
    presenti: Mutex<HashMap<String, HashMap<u64, Presente>>>, n: AtomicU64,
    guardie: Mutex<HashMap<(String, String), AbortHandle>>,
    /// Notifications perhaps still visible on devices: user -> tag -> what they are about.
    mostrate: Mutex<HashMap<String, HashMap<String, Mostrata>>>,
    /// Latest alerts, for apps disconnected for a few minutes: user -> (number, content).
    recenti: Mutex<HashMap<String, VecDeque<(i64, Value)>>>,
    /// Messages we put back in the inbox: not new mail.
    riemersi: Mutex<HashMap<(String, String), Instant>>,
    riprova: Mutex<HashMap<String, (i64, i64)>>,
    da_preparare: Mutex<HashSet<String>>, da_scaldare: Mutex<HashSet<String>>, controlli: Mutex<HashSet<(String, String)>>, ricontrolli: Mutex<HashSet<(String, String)>>,
    sveglia_uscita: Notify, sveglia_posticipi: Notify,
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
fn taglia(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > n { s.chars().take(n - 1).chain(['…']).collect() } else { s }
}
fn mittente(a: &Option<Indirizzo>) -> String {
    let n = a.as_ref().map_or("", |a| if a.name.is_empty() { &a.address } else { &a.name });
    if n.is_empty() { tr!("Mittente sconosciuto") } else { taglia(n, 80) }
}
fn oggetto(s: &str, n: usize) -> String { let t = taglia(s, n); if t.is_empty() { tr!("(senza oggetto)") } else { t } }

/// One notification per mailbox. With "minimal" content it never says who wrote or what.
fn notifica(a: &Account, l: &[Novita], completa: bool, ritorno: bool) -> Value {
    let casella = taglia(&a.name, 80);
    if let [m] = l {
        let (tag, url) = m.uid.map_or((format!("{}:snooze", a.id), "/".into()), |u| (format!("{}:{u}", a.id), format!("/?open={}.{}.{u}", a.id, m.validita)));
        let (title, body) = match (ritorno, completa) {
            (true, c) => (tr!("Di nuovo in arrivo"), if c { format!("{}: {}", mittente(&m.da), oggetto(&m.oggetto, 150)) } else { casella }),
            // On two lines: the first is the subject, the second the start of the message.
            (false, true) if !m.anteprima.is_empty() => (mittente(&m.da), format!("{}\n{}", oggetto(&m.oggetto, 200), taglia(&m.anteprima, ANTEPRIMA))),
            (false, true) => (mittente(&m.da), oggetto(&m.oggetto, 200)),
            (false, false) => (tr!("Nuovo messaggio"), casella),
        };
        let mut v = json!({"title": title, "body": body, "tag": tag, "url": url});
        if completa && !ritorno && !m.anteprima.is_empty() { v["preview"] = true.into() }
        if let Some(c) = m.codice.as_ref().filter(|_| completa && !ritorno) { v["code"] = c.clone().into() }
        return v;
    }
    let n = l.len();
    let mut righe: Vec<String> = l.iter().take(5).map(|m| {
        let r = format!("{}: {}", mittente(&m.da), oggetto(&m.oggetto, 100));
        if m.anteprima.is_empty() { r } else { format!("{r} – {}", taglia(&m.anteprima, 90)) }
    }).collect();
    if n > 5 { righe.push(tr!("e altri {0}", n - 5)) }
    let title = match (ritorno, completa) { (true, _) => tr!("{0} messaggi di nuovo in arrivo", n), (_, true) => tr!("{0} nuovi messaggi in {1}", n, casella), _ => tr!("{0} nuovi messaggi", n) };
    json!({"title": title, "body": if completa { righe.join("\n") } else { casella }, "tag": format!("{}:{}", a.id, if ritorno { "snooze" } else { "batch" }), "url": "/"})
}
/// The apps show several messages one by one, grouped by mailbox: each gets its own notification. Browsers keep the single one.
fn una_per_una(a: &Account, l: &[Novita], completa: bool, ritorno: bool) -> Vec<Value> {
    if !completa || ritorno || l.len() < 2 || l.len() > MAX_SINGOLE || l.iter().any(|n| n.uid.is_none()) { return vec![] }
    l.iter().map(|n| notifica(a, std::slice::from_ref(n), true, false)).collect()
}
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
            posta: Arc::new(posta), immagini, calendari: Calendari::nuovi(db.clone(), cfg.host_interni),
            push: Push::nuovo(&chiavi.vapid, cfg.vapid_contatto.clone(), cfg.push_finto.clone())?, db, cfg,
            presenti: Default::default(), n: AtomicU64::new(1), guardie: Default::default(), mostrate: Default::default(), recenti: Default::default(), riemersi: Default::default(), riprova: Default::default(), da_preparare: Default::default(), da_scaldare: Default::default(), controlli: Default::default(), ricontrolli: Default::default(),
            prova: Default::default(), sveglia_uscita: Notify::new(), invii: Arc::new(tokio::sync::Semaphore::new(INVII_INSIEME as usize)), sveglia_posticipi: Notify::new(),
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
        tokio::spawn(self.posta.clone().liste_pronte());
        tokio::spawn(self.clone().giro_versioni());
        // Lists, folders, tracked messages and calendar are ready before the click, even when no mail comes in.
        let c = self.clone();
        tokio::spawn(async move {
            sleep(Duration::from_secs(60)).await;
            loop {
                let mut l: Vec<String> = c.db.tutte_le_caselle().unwrap_or_default().into_iter().map(|(u, _)| u).collect();
                l.dedup();
                for u in l {
                    c.prepara(&u);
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

    // ---- connected browsers -----------------------------------------------------------------------

    pub fn entra(self: &Arc<Self>, utente: &str, sessione: &str) -> (u64, mpsc::Receiver<Spinta>) {
        let (invia, ricevi) = mpsc::channel(256);
        let n = self.n.fetch_add(1, Ordering::Relaxed);
        b(&self.presenti).entry(utente.into()).or_default().insert(n, Presente { invia, sessione: sessione.into(), attivo: false, dispositivo: false });
        self.guardie(utente);
        (n, ricevi)
    }
    /// Connects an app: it immediately gets the alerts after number `da`, then the new ones.
    pub fn entra_dispositivo(self: &Arc<Self>, utente: &str, sessione: &str, da: Option<i64>) -> Esito<(u64, mpsc::Receiver<Spinta>)> {
        // First connection ever: starts from now, no alerts for mail that already arrived.
        if da.is_none() && !self.con_push(utente) { self.db.dimentica_segni(utente)? }
        let (invia, ricevi) = mpsc::channel(256);
        let n = self.n.fetch_add(1, Ordering::Relaxed);
        {
            // With both lists locked no alert is lost or arrives twice.
            let mut p = b(&self.presenti);
            let r = b(&self.recenti);
            let l = p.entry(utente.into()).or_default();
            if l.values().filter(|p| p.dispositivo).count() >= MAX_DISPOSITIVI { return Err(Errore::Codice(429, tr!("Troppi dispositivi collegati"))) }
            if let Some(da) = da { for (id, v) in r.get(utente).into_iter().flatten().filter(|x| x.0 > da) { let _ = invia.try_send(Spinta::Evento(json!({"id": id, "data": v}))); } }
            l.insert(n, Presente { invia, sessione: sessione.into(), attivo: false, dispositivo: true });
        }
        // If the watcher was running with nobody to alert, it restarts: it announces what arrived meanwhile.
        let g: Vec<String> = b(&self.guardie).keys().filter(|k| k.0 == utente).map(|k| k.1.clone()).collect();
        for c in g { if self.da_annunciare(utente) == 1 { self.casella_cambiata(utente, &c) } }
        self.guardie(utente);
        Ok((n, ricevi))
    }
    /// How many receive alerts: browser subscriptions and connected apps.
    fn da_annunciare(&self, utente: &str) -> usize {
        self.db.iscrizioni(utente).map_or(0, |l| l.len()) + b(&self.presenti).get(utente).map_or(0, |l| l.values().filter(|p| p.dispositivo).count())
    }
    pub fn esce(self: &Arc<Self>, utente: &str, n: u64) {
        let mut p = b(&self.presenti);
        if let Some(l) = p.get_mut(utente) { l.remove(&n); if l.is_empty() { p.remove(utente); } }
        drop(p);
        // Reloading the page must not restart all the connections.
        let (c, u) = (self.clone(), utente.to_string());
        tokio::spawn(async move { sleep(Duration::from_secs(20)).await; c.guardie(&u) });
    }
    pub fn presenza(&self, utente: &str, n: u64, attivo: bool) {
        if let Some(p) = b(&self.presenti).get_mut(utente).and_then(|l| l.get_mut(&n)) { p.attivo = attivo }
    }
    /// The user no longer exists: nor do their latest alerts.
    pub fn scorda_utente(&self, utente: &str) { b(&self.presenti).remove(utente); b(&self.mostrate).remove(utente); b(&self.recenti).remove(utente); }
    fn davanti(&self, utente: &str) -> bool { b(&self.presenti).get(utente).is_some_and(|l| l.values().any(|p| p.attivo)) }
    pub fn evento(&self, utente: &str, v: Value) {
        for p in b(&self.presenti).get(utente).into_iter().flat_map(|l| l.values()).filter(|p| !p.dispositivo) { let _ = p.invia.try_send(Spinta::Evento(v.clone())); }
    }
    /// Immediately detaches the browsers of closed sessions.
    pub fn stacca(self: &Arc<Self>, utente: &str, quali: impl Fn(&str) -> bool) {
        if let Some(l) = b(&self.presenti).get_mut(utente) { l.retain(|_, p| { let via = quali(&p.sessione); if via { let _ = p.invia.try_send(Spinta::Chiudi); } !via }) }
        self.guardie(utente);
    }

    // ---- sorveglianza ------------------------------------------------------------------------------

    fn con_push(&self, utente: &str) -> bool { self.da_annunciare(utente) > 0 }
    /// Starts or stops watching: needed while there's an open browser or a phone to alert.
    pub fn guardie(self: &Arc<Self>, utente: &str) {
        let serve = b(&self.presenti).get(utente).is_some_and(|l| !l.is_empty()) || self.con_push(utente);
        let caselle: Vec<String> = if serve { self.db.caselle(utente).unwrap_or_default().into_iter().map(|a| a.id).collect() } else { vec![] };
        let mut g = b(&self.guardie);
        g.retain(|(u, c), h| { let resta = u != utente || caselle.contains(c); if !resta { h.abort() } resta && !h.is_finished() });
        for c in caselle {
            g.entry((utente.into(), c.clone())).or_insert_with(|| { let (s, u) = (self.clone(), utente.to_string()); tokio::spawn(async move { s.guardia(u, c).await }).abort_handle() });
        }
    }
    /// The mailbox changed (password, server) or was deleted.
    pub fn casella_cambiata(self: &Arc<Self>, utente: &str, casella: &str) {
        self.posta.dimentica(casella);
        if let Some(h) = b(&self.guardie).remove(&(utente.to_string(), casella.to_string())) { h.abort() }
        self.guardie(utente);
    }
    /// Keeps the list ready for the next opening. With an open page the page takes care of it.
    fn prepara(self: &Arc<Self>, utente: &str) {
        if !b(&self.da_preparare).insert(utente.into()) { return }
        let (c, u) = (self.clone(), utente.to_string());
        tokio::spawn(async move {
            sleep(Duration::from_secs(2)).await;
            b(&c.da_preparare).remove(&u);
            let aperta = b(&c.presenti).get(&u).is_some_and(|l| l.values().any(|p| !p.dispositivo));
            let (Ok(Some(io)), Ok(l)) = (c.db.utente(&u), c.db.caselle(&u)) else { return };
            let ids: Vec<String> = l.into_iter().map(|a| a.id).collect();
            if ids.is_empty() { return }
            let s: Vec<Sorgente> = ids.iter().map(|c| Sorgente::nuova(c, "INBOX")).collect();
            if !aperta && let Err(e) = c.posta.elenca(&u, &s, None, io.preferenze.page_size as usize, &Filtro::default(), true, false).await { tracing::info!(errore = %e, "elenco non preparato") }
            // Before the lists, for whoever is already looking, and after, for what has just arrived.
            let letture = || async { if let Err(e) = c.posta.prepara_letture(&u).await { tracing::info!(errore = %e, "messaggi non preparati") } };
            letture().await;
            c.posta.scalda(&u, &ids, io.preferenze.page_size as usize, true).await;
            letture().await;
            c.posta.prepara_immagini(&u, io.preferenze.always_show_images, io.preferenze.block_trackers, &c.immagini).await;
            if io.preferenze.contact_photos { c.immagini.prepara_foto(&u, c.posta.mittenti(&u)).await }
            // The other lists even with the page open, which only watches its own. One running and at most one waiting.
            static FILA: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
            if !b(&c.da_scaldare).insert(u.clone()) { return }
            let _f = FILA.lock().await;
            b(&c.da_scaldare).remove(&u);
            c.posta.scalda(&u, &ids, io.preferenze.page_size as usize, false).await;
        });
    }
    async fn guardia(self: Arc<Self>, utente: String, casella: String) {
        let (mut validita, mut attesa) = (None, 5);
        loop {
            match self.guarda(&utente, &casella, &mut validita, &mut attesa).await {
                Err(Errore::Assente(_)) => return,
                Err(e) => tracing::info!(casella, errore = %e, "sorveglianza interrotta, riprovo"),
                Ok(()) => {}
            }
            sleep(Duration::from_secs(attesa)).await;
            attesa = (attesa * 2).min(300);
        }
    }
    async fn guarda(self: &Arc<Self>, utente: &str, casella: &str, validita: &mut Option<String>, attesa: &mut u64) -> Esito<()> {
        let a = self.db.casella(utente, casella)?;
        let mut i = Imap::collega(&a.imap, self.cfg.host_interni).await?;
        let ap = i.apri("INBOX").await?;
        let ev = |tipo: &str| self.evento(utente, json!({"type": tipo, "accountId": casella, "folder": "INBOX"}));
        self.prepara(utente);
        // Nobody was watching until now.
        self.posta.iscrizioni.arrivata(casella);
        if let Some(v) = validita.as_ref() {
            if *v != ap.validita { self.posta.scorda_pronti(casella) }
            ev(if *v == ap.validita { "mailbox" } else { "reset" });
            self.arrivo_cambiato(utente, casella);
        }
        *validita = Some(ap.validita);
        self.posta_nuova(utente, &a, &mut i).await?;
        if self.regole_arrivi(utente, casella, &mut i).await? > 0 { ev("mailbox") }
        // Only now: a server refusing what we ask must be tried less and less often, since every attempt makes the open pages reload.
        *attesa = 5;
        let mut visti = ap.esistono;
        loop {
            // What arrived while running other commands no longer comes through IDLE.
            // Some servers only tell that a message was read elsewhere once we stop waiting:
            // while a notification is visible we ask more often.
            let ora = i.aperta.as_ref().map_or(0, |a| a.esistono);
            let n = if ora != visti { Some((ora > visti, ora < visti)) } else { i.attendi(Duration::from_secs(if self.mostra(utente, casella) { 30 } else { 9 * 60 })).await?.map(|n| (n.arrivi, n.cambi)) };
            visti = i.aperta.as_ref().map_or(0, |a| a.esistono);
            let Some((arrivi, cambi)) = n else { continue };
            // Our own changes, one notice per message: the page is told once, at the end.
            if !arrivi && self.posta.segna_in_corso(casella) { continue }
            ev("mailbox");
            self.prepara(utente);
            if arrivi {
                self.posta.iscrizioni.arrivata(casella);
                self.posta_nuova(utente, &a, &mut i).await?;
                if self.regole_arrivi(utente, casella, &mut i).await? > 0 { ev("mailbox"); self.prepara(utente) }
            }
            if cambi { self.arrivo_cambiato(utente, casella) }
        }
    }
    /// Alerts about messages past the last one announced. The first time it only sets the mark.
    async fn posta_nuova(self: &Arc<Self>, utente: &str, a: &Account, i: &mut Imap) -> Esito<()> {
        if !self.con_push(utente) { return Ok(()) }
        let ap = i.aperta.clone().ok_or_else(|| Errore::Interno("nessuna cartella aperta".into()))?;
        let segno = self.db.segno_arrivi(&a.id)?.filter(|s| s.0 == ap.validita);
        let Some((_, ultimo)) = segno else {
            let u = if ap.esistono > 0 { i.ultimo_uid().await? } else { ap.prossimo.saturating_sub(1) };
            return self.db.imposta_segno(&a.id, &ap.validita, u);
        };
        if ap.esistono == 0 { return Ok(()) }
        let Some(u) = self.db.utente(utente)? else { return Ok(()) };
        let (con_testo, minima) = (u.preferenze.notification_content == "preview", u.preferenze.notification_content == "minimal");
        let m: Vec<_> = i.prendi(&format!("{}:*", ultimo + 1), &format!("UID FLAGS INTERNALDATE {}{}", if minima { "" } else { "BODYSTRUCTURE " }, msg::INTESTAZIONI), true).await?.into_iter().filter(|m| m.uid > ultimo).collect();
        let Some(max) = m.iter().map(|m| m.uid).max() else { return Ok(()) };
        self.db.imposta_segno(&a.id, &ap.validita, max)?;
        let mut parti: HashMap<u32, msg::Parte> = m.iter().filter_map(|m| Some((m.uid, msg::parte_anteprima(m.struttura.as_ref()?)?))).collect();
        let corrette = self.db.categorie(utente)?;
        let mut nuovi: Vec<Novita> = m.into_iter().filter(|m| !m.flag.contains("\\seen")).filter_map(|m| {
            let r = msg::riepilogo(m.sezioni.first()?, m.arrivo, 0, None);
            if r.filo.message_id.as_ref().is_some_and(|id| self.riemerso(&a.id, id)) { return None }
            let c = r.from.first().and_then(|f| corrette.get(&f.address.to_lowercase())).copied().unwrap_or(r.category);
            if u.preferenze.notify_people_only && c != Categoria::Person { return None }
            Some(Novita { uid: Some(m.uid), validita: ap.validita.clone(), da: r.from.into_iter().next(), oggetto: r.subject, ..Default::default() })
        }).collect();
        nuovi.sort_by_key(|n| std::cmp::Reverse(n.uid));
        // The text gives the preview and the one-time code. Past a certain number there's a single notification, without
        // either. If it can't be read we alert all the same.
        if nuovi.len() <= MAX_SINGOLE { for n in &mut nuovi {
            // In an HTML message the styles come first, and a plain one may be mostly addresses: a few KB wouldn't reach the words.
            if let Some((u, p)) = n.uid.and_then(|u| parti.remove_entry(&u))
                && let Ok(t) = i.prendi(&u.to_string(), &format!("UID BODY.PEEK[{}]<0.{}>", p.numero, if p.tipo == "text/html" { 32_768 } else { 16_384 }), true).await
                && let Some(b) = t.iter().find(|t| t.uid == u).and_then(|t| t.sezioni.first()) {
                let testo = msg::testo_di(b, &p);
                n.codice = crate::codes::trova(&n.oggetto, &testo);
                if con_testo { n.anteprima = msg::solo_parole(&testo).chars().take(ANTEPRIMA + 1).collect() }
            }
        } }
        if !nuovi.is_empty() { let (s, u, a) = (self.clone(), u, a.clone()); tokio::spawn(async move { s.avvisa(&u.id, &a.id, nuovi, false).await }); }
        Ok(())
    }

    // ---- notifiche -----------------------------------------------------------------------------------

    async fn avvisa(self: &Arc<Self>, utente: &str, casella: &str, l: Vec<Novita>, ritorno: bool) {
        if l.is_empty() { return }
        let (Ok(Some(u)), Ok(caselle)) = (self.db.utente(utente), self.db.caselle(utente)) else { return };
        let Some(a) = caselle.iter().find(|a| a.id == casella) else { return };
        let mut v = language::qui(u.lingua, || notifica(a, &l, u.preferenze.notification_content != "minimal", ritorno));
        v["account"] = a.email.clone().into();
        let singole = una_per_una(a, &l, u.preferenze.notification_content != "minimal", ritorno);
        if !singole.is_empty() { v["items"] = singole.clone().into() }
        if let Some(n) = self.posta.da_leggere(utente).await { v["badge"] = n.into() }
        if self.spingi_altrove(utente, &v).await == 0 { return }
        let tag = v["tag"].as_str().unwrap_or("").to_string();
        let mut m = b(&self.mostrate);
        let per = m.entry(utente.into()).or_default();
        // A notification that also covers messages without a known UID can't close by itself.
        let scade = Instant::now() + Duration::from_secs(DURATA_NOTIFICA as u64);
        for (n, x) in l.iter().zip(&singole) {
            if let (Some(uid), Some(tag)) = (n.uid, x["tag"].as_str()) { per.insert(tag.into(), Mostrata { casella: casella.into(), validita: n.validita.clone(), uids: [uid].into(), scade, solo_app: true }); }
        }
        if l.iter().all(|n| n.uid.is_some()) {
            per.insert(tag, Mostrata { casella: casella.into(), validita: l[0].validita.clone(), uids: l.iter().filter_map(|n| n.uid).collect(), scade, solo_app: false });
        } else { per.remove(&tag); }
        drop(m);
        // Not all servers report what is read elsewhere: we check now and then.
        let k = (utente.to_string(), casella.to_string());
        if !b(&self.ricontrolli).insert(k.clone()) { return }
        let s = self.clone();
        tokio::spawn(async move {
            while s.mostra(&k.0, &k.1) { sleep(Duration::from_secs(120)).await; s.chiudi_lette(&k.0, &k.1).await }
            b(&s.ricontrolli).remove(&k);
        });
    }
    fn mostra(&self, utente: &str, casella: &str) -> bool {
        let mut m = b(&self.mostrate);
        let Some(l) = m.get_mut(utente) else { return false };
        l.retain(|_, s| s.scade > Instant::now());
        l.values().any(|s| s.casella == casella)
    }
    /// Something in the inbox was read or removed: notifications no longer needed close shortly.
    pub fn arrivo_cambiato(self: &Arc<Self>, utente: &str, casella: &str) {
        let k = (utente.to_string(), casella.to_string());
        if !self.mostra(utente, casella) || !b(&self.controlli).insert(k.clone()) { return }
        let s = self.clone();
        tokio::spawn(async move { sleep(Duration::from_secs(2)).await; b(&s.controlli).remove(&k); s.chiudi_lette(&k.0, &k.1).await });
    }
    async fn chiudi_lette(&self, utente: &str, casella: &str) {
        let l: Vec<(String, String, Vec<u32>)> = b(&self.mostrate).get(utente).into_iter().flatten().filter(|(_, s)| s.casella == casella).map(|(t, s)| (t.clone(), s.validita.clone(), s.uids.iter().copied().collect())).collect();
        let (mut finite, mut singole) = (vec![], vec![]);
        for (tag, validita, uids) in l {
            let Ok(ancora) = self.posta.ancora_da_leggere(utente, casella, &validita, &uids).await else { return };
            let mut m = b(&self.mostrate);
            let Some(per) = m.get_mut(utente) else { return };
            let Some(s) = per.get_mut(&tag) else { continue };
            // Meanwhile it may have been replaced by a newer notification: only the checked ones are removed.
            s.uids.retain(|u| ancora.contains(u) || !uids.contains(u));
            if s.uids.is_empty() { if per.remove(&tag).is_some_and(|s| s.solo_app) { singole.push(tag) } else { finite.push(tag) } }
        }
        // A push that shows nothing costs a browser's trust: what only the apps showed is closed only there.
        if !singole.is_empty() { self.alle_app(utente, &json!({"type": "clear", "tags": singole})); }
        if finite.is_empty() { return }
        finite.truncate(50);
        let mut v = json!({"type": "clear", "tags": finite});
        if let Some(n) = self.posta.da_leggere(utente).await { v["badge"] = n.into() }
        self.spingi(utente, &v, DURATA_NOTIFICA, false).await;
    }
    pub async fn spingi(&self, utente: &str, v: &Value, durata: u32, urgente: bool) -> usize { self.manda(utente, self.imbusta(utente, v), durata, urgente).await }
    /// With the page open in front of the user, browsers stay quiet: it's already there. The phone in a pocket doesn't
    /// know that, so the apps are always told; what gets read meanwhile closes by itself.
    async fn spingi_altrove(&self, utente: &str, v: &Value) -> usize {
        let mut busta = self.imbusta(utente, v);
        if self.davanti(utente) { busta.1.clear() }
        self.manda(utente, busta, DURATA_NOTIFICA, true).await
    }
    /// First half of `spingi`: delivers to the apps and picks recipients right away, before the caller disconnects them.
    pub fn imbusta(&self, utente: &str, v: &Value) -> (Value, Vec<Iscrizione>, usize) {
        let mut v = v.clone();
        // Only the apps use them, and a push has little room.
        let singole = v.as_object_mut().and_then(|o| o.remove("items"));
        if v.to_string().len() > MAX_CONTENUTO && let Some(c) = v["body"].as_str() { v["body"] = c.chars().take(400).collect::<String>().into() }
        // Apple revokes senders of notifications that show nothing: closings aren't sent to it.
        let silenziosa = v["type"] == "clear";
        let l: Vec<Iscrizione> = self.db.iscrizioni(utente).unwrap_or_default().into_iter().filter(|i| !(silenziosa && i.endpoint.contains(".push.apple.com/"))).collect();
        let app = match singole { Some(s) => { let mut x = v.clone(); x["items"] = s; self.alle_app(utente, &x) } None => self.alle_app(utente, &v) };
        (v, l, app)
    }
    pub async fn manda(&self, utente: &str, (v, l, app): (Value, Vec<Iscrizione>, usize), durata: u32, urgente: bool) -> usize {
        let esiti = futures::future::join_all(l.iter().map(|i| self.push.consegna(i, &v, durata, urgente))).await;
        for (i, e) in l.iter().zip(&esiti) { if *e == Consegna::Sparita { let _ = self.db.togli_iscrizione(utente, &i.endpoint); } }
        app + esiti.iter().filter(|e| **e == Consegna::Fatta).count()
    }
    /// Delivers to connected apps and keeps a copy for those coming back shortly.
    fn alle_app(&self, utente: &str, v: &Value) -> usize {
        let p = b(&self.presenti);
        let mut r = b(&self.recenti);
        let l = r.entry(utente.into()).or_default();
        // The number is the time: it grows even after a server restart.
        let id = adesso().max(l.back().map_or(0, |x| x.0 + 1));
        l.retain(|x| x.0 > id - DURATA_NOTIFICA as i64 * 1000);
        // A notification already closed is no longer announced to whoever reconnects.
        if let Some(t) = v["tags"].as_array() { l.retain(|x| !t.contains(&x.1["tag"])) }
        l.push_back((id, v.clone()));
        while l.len() > MAX_RECENTI { l.pop_front(); }
        p.get(utente).into_iter().flat_map(|l| l.values()).filter(|p| p.dispositivo && p.invia.try_send(Spinta::Evento(json!({"id": id, "data": v}))).is_ok()).count()
    }

    // ---- posta in uscita -------------------------------------------------------------------------------

    pub fn accoda(&self, utente: &str, casella: &str, quando: i64, programmato: bool, busta: &Busta) -> Esito<String> {
        let id = self.db.accoda(casella, quando, programmato, &serde_json::to_vec(busta).map_err(|e| Errore::Interno(e.to_string()))?)?.ok_or_else(|| Errore::Dati(tr!("Ci sono già troppi messaggi in attesa di partire")))?;
        self.sveglia_uscita.notify_one();
        self.evento(utente, json!({"type": "outbox"}));
        Ok(id)
    }
    pub fn busta(&self, u: &InUscita) -> Esito<(Vec<u8>, Busta)> {
        use base64::Engine;
        let x: Busta = serde_json::from_slice(&self.db.apri_uscita(u)?).map_err(|e| Errore::Interno(e.to_string()))?;
        Ok((base64::engine::general_purpose::STANDARD.decode(&x.crudo).map_err(|e| Errore::Interno(e.to_string()))?, x))
    }
    /// An assistant queued a message: the minute to stop it is only useful if the user knows.
    pub async fn avvisa_assistente(&self, utente: &str, id: &str, nome: &str, a: &str, oggetto_: &str, durata: u32) {
        self.evento(utente, json!({"type": "outbox", "assistant": nome}));
        let minima = self.db.utente(utente).ok().flatten().is_none_or(|u| u.preferenze.notification_content == "minimal");
        let che = if minima { String::new() } else { format!("\n{}", tr!("A {0}: {1}", taglia(a, 100), oggetto(oggetto_, 100))) };
        self.spingi(utente, &json!({"title": tr!("“{0}” sta per spedire un messaggio", nome), "body": tr!("Parte fra un minuto: apri per fermarlo.") + &che, "tag": format!("uscita:{id}"), "url": "/?outbox=1"}), durata, true).await;
    }
    /// The assistant's message no longer leaves: remove the alert.
    pub async fn togli_avviso_uscita(&self, utente: &str, id: &str) { self.spingi(utente, &json!({"type": "clear", "tags": [format!("uscita:{id}")]}), DURATA_NOTIFICA, false).await; }
    pub fn sveglia(&self) { self.sveglia_uscita.notify_one() }
    async fn giro_uscita(self: &Arc<Self>) {
        let scaduti = self.db.uscita_scaduta(adesso()).unwrap_or_else(|e| { tracing::error!(errore = %e, "la posta in uscita non si legge"); vec![] });
        for id in scaduti {
            // First the slot, then the message: at most as many are in memory as are leaving.
            let posto = self.posto().await;
            let Ok(Some(u)) = self.db.una_uscita(&id) else { continue };
            // Whoever manages to change the state is the only one that sends, or saves the copy.
            let copia = u.state == "sent";
            let (da, a) = if copia { ("sent", "saving") } else { ("waiting", "sending") };
            if !self.db.stato_uscita(&id, da, a, None, None).unwrap_or(false) { continue }
            let s = self.clone();
            tokio::spawn(language::con(self.db.lingua(&u.user_id), async move { let _posto = posto; if copia { s.riprova_copia(u).await } else { s.spedisci_attesa(u).await } }));
        }
        let fra = self.db.prossima_uscita().ok().flatten().map_or(60_000, |t| (t - adesso()).clamp(20, 60_000));
        tokio::select! { _ = sleep(Duration::from_millis(fra as u64)) => {}, _ = self.sveglia_uscita.notified() => {} }
    }
    /// Permission to send: a few at a time, and none after `ferma`.
    async fn posto(&self) -> tokio::sync::OwnedSemaphorePermit { self.invii.clone().acquire_owned().await.expect("mai chiuso") }
    /// The server is shutting down: nothing leaves any more and we wait for what is already leaving, so no send is left uncertain.
    pub async fn ferma(&self) { if let Ok(p) = self.invii.acquire_many(INVII_INSIEME).await { p.forget() } }
    /// The result of a send must be written: a full or busy disk usually passes. If it doesn't the row stays as is, and as is it doesn't leave again.
    async fn insisti<T>(&self, f: impl Fn(&Archivio) -> Esito<T>) -> Esito<T> {
        let mut attese = [1, 5, 15].into_iter();
        loop {
            match (f(&self.db), attese.next()) {
                (Err(e), Some(s)) => { tracing::warn!(errore = %e, "esito di un invio non scritto, riprovo"); sleep(Duration::from_secs(s)).await }
                (Err(e), None) => { tracing::error!(errore = %e, "esito di un invio non scritto"); return Err(e) }
                (ok, _) => return ok,
            }
        }
    }
    /// Sends right away and tells how it went: copy saved and warning. The send completes even if the requester goes away; if
    /// it then fails, and there's nobody left to tell, the message stays in the queue.
    pub async fn spedisci_ora(self: &Arc<Self>, utente: &str, a: Account, busta: Busta, crudo: Vec<u8>) -> Esito<(bool, Option<String>)> {
        let (dillo, esito) = tokio::sync::oneshot::channel();
        let (c, utente) = (self.clone(), utente.to_string());
        language::avvia(async move {
            let _posto = c.posto().await;
            let id = match serde_json::to_vec(&busta).map_err(|e| Errore::Interno(e.to_string())).and_then(|x| c.db.accoda_subito(&a.id, &x)).and_then(|x| x.ok_or_else(|| Errore::Assente(tr!("Casella non trovata")))) {
                Ok(id) => id,
                Err(e) => { let _ = dillo.send(Err(e)); return }
            };
            match compose::spedisci(&a, &crudo, adesso(), c.cfg.host_interni).await {
                Ok(via) => { let _ = dillo.send(Ok(c.dopo_invio(&utente, &a, &via, busta.answering.as_ref(), &id).await)); }
                Err(e) => {
                    let m = e.to_string();
                    if dillo.send(Err(e)).is_ok() { let _ = c.insisti(|db| db.ritira_uscita(&id)).await; }
                    else { let _ = c.insisti(|db| db.stato_uscita(&id, "sending", "failed", None, Some(&m))).await; }
                }
            }
            c.evento(&utente, json!({"type": "outbox"}));
        });
        esito.await.unwrap_or_else(|_| Err(Errore::Interno("invio interrotto".into())))
    }
    async fn spedisci_attesa(self: Arc<Self>, u: InUscita) {
        let esito = async {
            let (crudo, busta) = self.busta(&u)?;
            let a = self.db.casella(&u.user_id, &u.account_id)?;
            let via = compose::spedisci(&a, &crudo, adesso(), self.cfg.host_interni).await?;
            Ok::<_, Errore>((a, via, busta))
        }.await;
        match esito {
            Ok((a, via, busta)) => {
                let (_, avviso) = self.dopo_invio(&u.user_id, &a, &via, busta.answering.as_ref(), &u.id).await;
                self.evento(&u.user_id, json!({"type": "outbox", "sent": u.id, "warning": avviso}));
                // Replaces the earlier alert: whoever wasn't there must know what left in their name.
                if let Some(n) = busta.assistente { self.spingi(&u.user_id, &json!({"title": tr!("“{0}” ha spedito un messaggio", n), "body": tr!("Lo trovi in Inviati."), "tag": format!("uscita:{}", u.id), "url": "/"}), DURATA_NOTIFICA, false).await; }
            }
            Err(Errore::Rete(m)) if u.attempts + 1 < MAX_TENTATIVI => {
                let fra = (30_000i64 << u.attempts).min(3_600_000);
                tracing::info!(casella = u.account_id, errore = m, fra, "invio rimandato");
                let _ = self.insisti(|db| db.stato_uscita(&u.id, "sending", "waiting", Some(adesso() + fra), Some(&m))).await;
                self.evento(&u.user_id, json!({"type": "outbox"}));
                self.sveglia_uscita.notify_one();
            }
            Err(e) => {
                let _ = self.insisti(|db| db.stato_uscita(&u.id, "sending", "failed", None, Some(&e.to_string()))).await;
                self.evento(&u.user_id, json!({"type": "outbox", "failed": u.id, "error": e.to_string()}));
                self.spingi_altrove(&u.user_id, &json!({"title": tr!("Messaggio non inviato"), "body": tr!("Apri Posta per vedere il motivo e riprovare."), "tag": format!("uscita:{}", u.id), "url": "/"})).await;
            }
        }
    }
    /// The message has left: from here on problems are warnings, not errors. The copy for Sent stays in the queue until
    /// it's saved; `id` is its row.
    pub async fn dopo_invio(&self, utente: &str, a: &Account, via: &[u8], answering: Option<&Rif>, id: &str) -> (bool, Option<String>) {
        let (mut salvato, mut avviso) = (false, None);
        // Whether it is followed or not: from now on somebody may open it.
        if let Some(m) = msg::leggi(via).filo.message_id && let Err(e) = self.db.partito(utente, &a.id, &m) { tracing::warn!(errore = %e, "partenza non segnata") }
        if a.append_sent {
            let busta = serde_json::to_vec(&Busta { crudo: crypto::b64(via), answering: None, assistente: None }).unwrap_or_default();
            let scritto = self.insisti(|db| db.spedito(id, &busta)).await;
            match self.salva_copia(utente, &a.id, via, false).await {
                Ok(c) => {
                    salvato = c;
                    if !c { avviso = Some(tr!("Questa casella non ha una cartella Inviati: la copia non c'è.")) }
                    let _ = self.insisti(|db| db.togli_uscita(id)).await;
                }
                Err(e) => avviso = Some(match scritto {
                    Ok(()) => { self.rimanda_copia(id, 1, &e).await; tr!("La copia in Inviati non è riuscita, ci riprovo da solo: {0}", e) }
                    Err(_) => tr!("La copia in Inviati non è riuscita: {0}", e),
                }),
            }
        } else { let _ = self.insisti(|db| db.togli_uscita(id)).await; }
        if let Some(r) = answering { self.posta.risposto(utente, r).await }
        (salvato, avviso)
    }
    /// False if the mailbox has no Sent folder. `forse`: an earlier attempt may have succeeded silently, so first we check whether the copy is already there.
    async fn salva_copia(&self, utente: &str, casella: &str, via: &[u8], forse: bool) -> Esito<bool> {
        let Some(c) = self.posta.speciale(utente, casella, Uso::Sent).await? else { return Ok(false) };
        if forse && let Some(id) = msg::leggi(via).filo.message_id && self.posta.contiene(utente, casella, &c, &id).await? { return Ok(true) }
        self.posta.aggiungi(utente, casella, &c, via, "\\Seen").await?;
        self.evento(utente, json!({"type": "mailbox", "accountId": casella, "folder": c}));
        Ok(true)
    }
    async fn rimanda_copia(&self, id: &str, tentativi: u32, e: &Errore) {
        let fra = (60_000i64 << tentativi.min(6)).min(3_600_000);
        let _ = self.insisti(|db| db.stato_uscita(id, "saving", "sent", Some(adesso() + fra), Some(&e.to_string()))).await;
        self.sveglia_uscita.notify_one();
    }
    async fn riprova_copia(self: Arc<Self>, u: InUscita) {
        let esito = async { let (via, _) = self.busta(&u)?; self.salva_copia(&u.user_id, &u.account_id, &via, true).await }.await;
        match esito { Ok(_) => { let _ = self.insisti(|db| db.togli_uscita(&u.id)).await; } Err(e) => self.rimanda_copia(&u.id, u.attempts + 1, &e).await }
        self.evento(&u.user_id, json!({"type": "outbox"}));
    }

    // ---- snoozed messages ----------------------------------------------------------------------------

    fn aspetta_riemerso(&self, casella: &str, id: &str) {
        let mut r = b(&self.riemersi);
        r.retain(|_, t| *t > Instant::now());
        r.insert((casella.into(), id.into()), Instant::now() + Duration::from_secs(600));
    }
    fn riemerso(&self, casella: &str, id: &str) -> bool { b(&self.riemersi).get(&(casella.to_string(), id.to_string())).is_some_and(|t| *t > Instant::now()) }

    pub async fn posticipa(&self, utente: &str, r: &Rif, uids: &[u32], fino: &str) -> Esito<EsitoAzione> {
        let fino = ora_futura(fino)?;
        let (dove, nuova) = self.posta.assicura(utente, &r.account_id, Uso::Snoozed).await?;
        let creata = nuova.then(|| dove.clone());
        let mut e = if r.folder == dove {
            self.posta.verifica_validita(utente, r).await?;
            self.db.posticipa(&r.account_id, &r.folder, &r.uid_validity, uids, fino)?;
            EsitoAzione::default()
        } else {
            let e = self.posta.azione(utente, r, uids, &Azione::Move { destination: dove.clone() }).await?;
            let u = e.undo.as_ref().ok_or_else(|| Errore::Server(tr!("Il server non ha detto dove sono finiti i messaggi in \"{0}\": non potranno tornare da soli, vanno rimessi a mano.", dove)))?;
            self.db.posticipa(&r.account_id, &u.folder, &u.uid_validity, &u.uids, fino)?;
            e
        };
        e.creata = creata;
        self.sveglia_posticipi.notify_one();
        Ok(e)
    }
    pub async fn ridesta(&self, utente: &str, r: &Rif, uids: &[u32]) -> Esito<EsitoAzione> {
        self.posta.verifica_validita(utente, r).await?;
        for &uid in uids {
            self.posta.riemergi(utente, &Rif { uid, ..r.clone() }, false, |id| self.aspetta_riemerso(&r.account_id, id)).await?;
            self.db.togli_posticipati(&r.account_id, &r.folder, &r.uid_validity, &[uid])?;
        }
        Ok(EsitoAzione::default())
    }
    async fn giro_posticipi(self: &Arc<Self>) {
        let ora = adesso();
        let mut per: HashMap<String, Vec<Sospeso>> = HashMap::new();
        for s in self.db.posticipati_scaduti(ora).unwrap_or_default() { if b(&self.riprova).get(&s.account_id).is_none_or(|r| r.0 <= ora) { per.entry(s.account_id.clone()).or_default().push(s) } }
        futures::future::join_all(per.into_values().map(|l| self.sveglia_casella(l))).await;
        let ora = adesso();
        let mut fra = self.db.prossimo_posticipato().ok().flatten().map_or(60_000, |t| t - ora);
        if fra <= 0 { fra = b(&self.riprova).values().map(|r| r.0 - ora).filter(|t| *t > 0).min().unwrap_or(1000) }
        tokio::select! { _ = sleep(Duration::from_millis(fra.clamp(50, 60_000) as u64)) => {}, _ = self.sveglia_posticipi.notified() => {} }
    }
    async fn sveglia_casella(self: &Arc<Self>, l: Vec<Sospeso>) {
        let (utente, casella) = (l[0].user_id.clone(), l[0].account_id.clone());
        let (mut tornati, mut cartelle) = (vec![], HashSet::from(["INBOX".to_string()]));
        let mut errore = None;
        for s in &l {
            let r = Rif { account_id: casella.clone(), folder: s.folder.clone(), uid: s.uid, uid_validity: s.uid_validity.clone() };
            match self.posta.riemergi(&utente, &r, true, |id| self.aspetta_riemerso(&casella, id)).await {
                Ok(m) => {
                    // If it's gone (moved or deleted elsewhere) just forget it.
                    let _ = self.db.togli_posticipati(&casella, &s.folder, &s.uid_validity, &[s.uid]);
                    cartelle.insert(s.folder.clone());
                    if let Some(m) = m { tornati.push(Novita { uid: m.uid, validita: m.validita.unwrap_or_default(), da: m.da, oggetto: m.oggetto, ..Default::default() }) }
                }
                Err(e) => { errore = Some(e); break }
            }
        }
        match errore {
            None => { b(&self.riprova).remove(&casella); }
            Some(e) => {
                // Folder deleted by the user elsewhere: don't retry forever.
                let c = self.posta.cartelle(&utente, &casella).await;
                if c.get("error").is_none() && let Some(f) = c["folders"].as_array() {
                    for s in l.iter().filter(|s| !f.iter().any(|f| f["path"] == s.folder.as_str())) { let _ = self.db.togli_posticipati(&casella, &s.folder, &s.uid_validity, &[s.uid]); }
                }
                let mut r = b(&self.riprova);
                let d = r.get(&casella).map_or(30_000, |r| (r.1 * 2).min(3_600_000));
                r.insert(casella.clone(), (adesso() + d, d));
                tracing::warn!(casella, errore = %e, "messaggi posticipati non ancora riportati, riprovo");
            }
        }
        if tornati.is_empty() { return }
        for c in cartelle { self.evento(&utente, json!({"type": "mailbox", "accountId": casella, "folder": c})) }
        for m in &tornati { self.evento(&utente, json!({"type": "snoozeEnded", "accountId": casella, "uid": m.uid, "uidValidity": m.validita, "from": m.da.as_ref().map_or("", |a| if a.name.is_empty() { &a.address } else { &a.name }), "subject": m.oggetto})) }
        self.avvisa(&utente, &casella, tornati, true).await;
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    fn casella() -> Account { let s = Server { host: "x".into(), port: 1, tls: Tls::None, user: String::new(), password: String::new(), oauth: None }; Account { id: "c".into(), name: "Lavoro".into(), display_name: String::new(), email: "a@b.it".into(), color: String::new(), imap: s.clone(), smtp: s, append_sent: true, oauth: None } }
    fn n(uid: u32) -> Novita { Novita { uid: Some(uid), validita: "7".into(), da: Some(Indirizzo { name: "Anna".into(), address: "anna@x.it".into() }), oggetto: "Segreto".into(), anteprima: String::new(), codice: None } }
    #[test]
    fn la_notifica_minima_non_rivela_nulla() {
        let v = notifica(&casella(), &[n(3)], false, false).to_string();
        assert!(!v.contains("Anna") && !v.contains("Segreto") && v.contains("/?open=c.7.3"), "{v}");
        assert!(!notifica(&casella(), &[n(3), n(2)], false, false).to_string().contains("Anna"));
        assert!(!notifica(&casella(), &[n(3)], false, true).to_string().contains("Segreto"));
        assert_eq!(notifica(&casella(), &[n(3)], true, false)["title"], "Anna");
        let con = || Novita { anteprima: "Ci vediamo alle otto".into(), ..n(3) };
        assert!(!notifica(&casella(), &[con()], false, false).to_string().contains("otto"));
        assert_eq!(notifica(&casella(), &[con()], true, false)["body"], "Segreto\nCi vediamo alle otto");
        // Several together, as computers show them: the beginning of each, but never with minimal content.
        assert_eq!(notifica(&casella(), &[con(), n(2)], true, false)["body"], "Anna: Segreto – Ci vediamo alle otto\nAnna: Segreto");
        assert!(!notifica(&casella(), &[con(), con()], false, false).to_string().contains("otto"));
        // The code to copy follows the same choice.
        let con = || Novita { codice: Some("482913".into()), ..n(3) };
        assert!(!notifica(&casella(), &[con()], false, false).to_string().contains("482913"));
        assert_eq!(notifica(&casella(), &[con()], true, false)["code"], "482913");
    }
    #[test]
    fn alle_app_una_per_messaggio() {
        let l = [n(4), n(3)];
        let v = una_per_una(&casella(), &l, true, false);
        assert_eq!(v.iter().map(|x| x["tag"].as_str().unwrap()).collect::<Vec<_>>(), ["c:4", "c:3"]);
        assert_eq!((&v[0]["title"], &v[0]["body"], &v[0]["url"]), (&json!("Anna"), &json!("Segreto"), &json!("/?open=c.7.4")));
        // Never with minimal content, nor for one alone, messages coming back or too many.
        assert!(una_per_una(&casella(), &l, false, false).is_empty() && una_per_una(&casella(), &l, true, true).is_empty() && una_per_una(&casella(), &l[..1], true, false).is_empty());
        assert!(una_per_una(&casella(), &(1..40).map(n).collect::<Vec<_>>(), true, false).is_empty());
    }
    #[test]
    fn ore() {
        assert!(ora_futura("ieri").is_err() && ora_futura("2001-01-01T00:00:00Z").is_err() && ora_futura("2999-01-01T00:00:00Z").is_err());
        assert!(ora_futura(&iso(adesso() + 60_000)).is_ok());
    }
}
