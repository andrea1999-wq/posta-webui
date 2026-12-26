//! Ciò che lavora da solo: sorveglia la posta in arrivo, avvisa browser e telefoni, spedisce la posta
//! in attesa e riporta i messaggi posticipati.
use crate::{caldav::Calendari, cifra, config::Config, db::{Archivio, InUscita, Sospeso}, errore::{Errore, Esito}, imap::Imap, immagini::Immagini, letture, lingua, messaggio as msg, posta::{Filtro, Posta, Sorgente}, push::{Consegna, MAX_CONTENUTO, Push}, scrivi, tipi::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet, VecDeque}, sync::{Arc, Mutex, MutexGuard, atomic::{AtomicU64, Ordering}}, time::{Duration, Instant}};
use tokio::{sync::{Notify, mpsc}, task::AbortHandle, time::sleep};

pub enum Spinta { Evento(Value), Chiudi }
/// `dispositivo`: l'app per PC o Android, che riceve gli avvisi e non gli altri eventi.
struct Presente { invia: mpsc::Sender<Spinta>, sessione: String, attivo: bool, dispositivo: bool }
struct Mostrata { casella: String, validita: String, uids: HashSet<u32>, scade: Instant }

pub struct Centro {
    pub cfg: Config, pub db: Arc<Archivio>, pub posta: Arc<Posta>, pub immagini: Immagini, pub push: Push, pub calendari: Calendari,
    presenti: Mutex<HashMap<String, HashMap<u64, Presente>>>, n: AtomicU64,
    guardie: Mutex<HashMap<(String, String), AbortHandle>>,
    /// Notifiche forse ancora visibili sui dispositivi: utente -> etichetta -> di che cosa parlano.
    mostrate: Mutex<HashMap<String, HashMap<String, Mostrata>>>,
    /// Ultimi avvisi, per le app rimaste scollegate qualche minuto: utente -> (numero, contenuto).
    recenti: Mutex<HashMap<String, VecDeque<(i64, Value)>>>,
    /// Messaggi rimessi in arrivo da noi: non sono posta nuova.
    riemersi: Mutex<HashMap<(String, String), Instant>>,
    riprova: Mutex<HashMap<String, (i64, i64)>>,
    da_preparare: Mutex<HashSet<String>>, da_scaldare: Mutex<HashSet<String>>, controlli: Mutex<HashSet<(String, String)>>, ricontrolli: Mutex<HashSet<(String, String)>>,
    sveglia_uscita: Notify, sveglia_posticipi: Notify,
    invii: Arc<tokio::sync::Semaphore>,
    prova: std::sync::atomic::AtomicBool,
}

/// Messaggio in attesa di partire (cifrato nell'archivio). `crudo` contiene ancora il Bcc.
#[derive(Serialize, Deserialize)]
pub struct Busta {
    pub crudo: String, pub answering: Option<Rif>,
    /// Nome dell'assistente che l'ha scritto, se non è stato l'utente.
    #[serde(default)] pub assistente: Option<String>,
}

#[derive(Default)]
struct Novita { uid: Option<u32>, validita: String, da: Option<Indirizzo>, oggetto: String, anteprima: String }

const DURATA_NOTIFICA: u32 = 24 * 3600;
const MAX_TENTATIVI: u32 = 8;
/// Messaggi che partono insieme: ognuno sta in memoria con i suoi allegati.
const INVII_INSIEME: u32 = 4;
const SEGNO_VALE: Duration = Duration::from_secs(600);
const MAX_RECENTI: usize = 50;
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

/// Una notifica per casella. Con contenuto "minimal" non dice mai chi ha scritto né che cosa.
fn notifica(a: &Account, l: &[Novita], completa: bool, ritorno: bool) -> Value {
    let casella = taglia(&a.name, 80);
    if let [m] = l {
        let (tag, url) = m.uid.map_or((format!("{}:snooze", a.id), "/".into()), |u| (format!("{}:{u}", a.id), format!("/?open={}.{}.{u}", a.id, m.validita)));
        let (title, body) = match (ritorno, completa) {
            (true, c) => (tr!("Di nuovo in arrivo"), if c { format!("{}: {}", mittente(&m.da), oggetto(&m.oggetto, 150)) } else { casella }),
            // Su due righe: la prima è l'oggetto, la seconda l'inizio del messaggio.
            (false, true) if !m.anteprima.is_empty() => (mittente(&m.da), format!("{}\n{}", oggetto(&m.oggetto, 200), taglia(&m.anteprima, 180))),
            (false, true) => (mittente(&m.da), oggetto(&m.oggetto, 200)),
            (false, false) => (tr!("Nuovo messaggio"), casella),
        };
        let mut v = json!({"title": title, "body": body, "tag": tag, "url": url});
        if completa && !ritorno && !m.anteprima.is_empty() { v["preview"] = true.into() }
        return v;
    }
    let n = l.len();
    let mut righe: Vec<String> = l.iter().take(5).map(|m| format!("{}: {}", mittente(&m.da), oggetto(&m.oggetto, 100))).collect();
    if n > 5 { righe.push(tr!("e altri {0}", n - 5)) }
    let title = match (ritorno, completa) { (true, _) => tr!("{0} messaggi di nuovo in arrivo", n), (_, true) => tr!("{0} nuovi messaggi in {1}", n, casella), _ => tr!("{0} nuovi messaggi", n) };
    json!({"title": title, "body": if completa { righe.join("\n") } else { casella }, "tag": format!("{}:{}", a.id, if ritorno { "snooze" } else { "batch" }), "url": "/"})
}
/// Ora futura in formato ISO, non oltre cinque anni.
pub fn ora_futura(s: &str) -> Esito<i64> {
    let t = da_iso(s).ok_or_else(|| Errore::Dati(tr!("Data e ora non valide")))?;
    if t <= adesso() { return Err(Errore::Dati(tr!("Scegli un momento futuro"))) }
    if t - adesso() > MAX_FUTURO { return Err(Errore::Dati(tr!("Al massimo cinque anni"))) }
    Ok(t)
}

impl Centro {
    pub fn nuovo(cfg: Config) -> Esito<Arc<Self>> {
        let chiavi = Arc::new(cifra::Chiavi::nuove(&cfg.chiave));
        let mut db = Archivio::apri(&cfg.dati.join("posta.db"), chiavi.clone())?;
        db.accendi(cfg.oauth.clone())?;
        let db = Arc::new(db);
        let c = Arc::new(Centro {
            posta: Arc::new(Posta::nuova(db.clone(), cfg.host_interni, cfg.max_messaggio, letture::prefisso(&cfg.base))), immagini: Immagini::nuove(cfg.immagini_finte.clone()), calendari: Calendari::nuovi(db.clone(), cfg.host_interni),
            push: Push::nuovo(&chiavi.vapid, cfg.vapid_contatto.clone(), cfg.push_finto.clone())?, db, cfg,
            presenti: Default::default(), n: AtomicU64::new(1), guardie: Default::default(), mostrate: Default::default(), recenti: Default::default(), riemersi: Default::default(), riprova: Default::default(), da_preparare: Default::default(), da_scaldare: Default::default(), controlli: Default::default(), ricontrolli: Default::default(),
            prova: Default::default(), sveglia_uscita: Notify::new(), invii: Arc::new(tokio::sync::Semaphore::new(INVII_INSIEME as usize)), sveglia_posticipi: Notify::new(),
        });
        let w = Arc::downgrade(&c);
        let _ = c.posta.avviso.set(Box::new(move |u| if let Some(c) = w.upgrade() { c.evento(u, json!({"type": "threads"})) }));
        Ok(c)
    }
    /// Un segno lasciato nella cartella dei dati da chi aggiorna. Vale pochi minuti: dimenticato lì non deve fermare Posta.
    fn segno(&self, nome: &str) -> bool {
        let f = self.cfg.dati.join(nome);
        let Ok(m) = std::fs::metadata(&f) else { return false };
        let fresco = m.modified().ok().and_then(|t| t.elapsed().ok()).is_none_or(|e| e < SEGNO_VALE);
        if !fresco { let _ = std::fs::remove_file(&f); }
        fresco
    }
    /// Versione appena installata e non ancora confermata: se non va tornano i dati di prima, quindi intanto non spedisce e
    /// non accetta richieste, che altrimenti andrebbero perse o partirebbero due volte.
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
        tokio::spawn(async move { loop { sleep(Duration::from_secs(60)).await; c.posta.chiudi_ferme(Duration::from_secs(20 * 60)).await } });
        Ok(())
    }

    // ---- browser collegati -----------------------------------------------------------------------

    pub fn entra(self: &Arc<Self>, utente: &str, sessione: &str) -> (u64, mpsc::Receiver<Spinta>) {
        let (invia, ricevi) = mpsc::channel(256);
        let n = self.n.fetch_add(1, Ordering::Relaxed);
        b(&self.presenti).entry(utente.into()).or_default().insert(n, Presente { invia, sessione: sessione.into(), attivo: false, dispositivo: false });
        self.guardie(utente);
        (n, ricevi)
    }
    /// Collega un'app: riceve subito gli avvisi dopo il numero `da`, poi quelli nuovi.
    pub fn entra_dispositivo(self: &Arc<Self>, utente: &str, sessione: &str, da: Option<i64>) -> Esito<(u64, mpsc::Receiver<Spinta>)> {
        // Primo collegamento in assoluto: si parte da adesso, niente avvisi per la posta già arrivata.
        if da.is_none() && !self.con_push(utente) { self.db.dimentica_segni(utente)? }
        let (invia, ricevi) = mpsc::channel(256);
        let n = self.n.fetch_add(1, Ordering::Relaxed);
        {
            // Con entrambe le liste bloccate nessun avviso si perde né arriva due volte.
            let mut p = b(&self.presenti);
            let r = b(&self.recenti);
            let l = p.entry(utente.into()).or_default();
            if l.values().filter(|p| p.dispositivo).count() >= MAX_DISPOSITIVI { return Err(Errore::Codice(429, tr!("Troppi dispositivi collegati"))) }
            if let Some(da) = da { for (id, v) in r.get(utente).into_iter().flatten().filter(|x| x.0 > da) { let _ = invia.try_send(Spinta::Evento(json!({"id": id, "data": v}))); } }
            l.insert(n, Presente { invia, sessione: sessione.into(), attivo: false, dispositivo: true });
        }
        // Se la sorveglianza girava senza nessuno da avvisare, riparte: annuncia ciò che è arrivato intanto.
        let g: Vec<String> = b(&self.guardie).keys().filter(|k| k.0 == utente).map(|k| k.1.clone()).collect();
        for c in g { if self.da_annunciare(utente) == 1 { self.casella_cambiata(utente, &c) } }
        self.guardie(utente);
        Ok((n, ricevi))
    }
    /// Quanti ricevono gli avvisi: iscrizioni dei browser e app collegate.
    fn da_annunciare(&self, utente: &str) -> usize {
        self.db.iscrizioni(utente).map_or(0, |l| l.len()) + b(&self.presenti).get(utente).map_or(0, |l| l.values().filter(|p| p.dispositivo).count())
    }
    pub fn esce(self: &Arc<Self>, utente: &str, n: u64) {
        let mut p = b(&self.presenti);
        if let Some(l) = p.get_mut(utente) { l.remove(&n); if l.is_empty() { p.remove(utente); } }
        drop(p);
        // Un ricaricamento della pagina non deve far ripartire tutti i collegamenti.
        let (c, u) = (self.clone(), utente.to_string());
        tokio::spawn(async move { sleep(Duration::from_secs(20)).await; c.guardie(&u) });
    }
    pub fn presenza(&self, utente: &str, n: u64, attivo: bool) {
        if let Some(p) = b(&self.presenti).get_mut(utente).and_then(|l| l.get_mut(&n)) { p.attivo = attivo }
    }
    fn davanti(&self, utente: &str) -> bool { b(&self.presenti).get(utente).is_some_and(|l| l.values().any(|p| p.attivo)) }
    pub fn evento(&self, utente: &str, v: Value) {
        for p in b(&self.presenti).get(utente).into_iter().flat_map(|l| l.values()).filter(|p| !p.dispositivo) { let _ = p.invia.try_send(Spinta::Evento(v.clone())); }
    }
    /// Stacca subito i browser delle sessioni chiuse.
    pub fn stacca(self: &Arc<Self>, utente: &str, quali: impl Fn(&str) -> bool) {
        if let Some(l) = b(&self.presenti).get_mut(utente) { l.retain(|_, p| { let via = quali(&p.sessione); if via { let _ = p.invia.try_send(Spinta::Chiudi); } !via }) }
        self.guardie(utente);
    }

    // ---- sorveglianza ------------------------------------------------------------------------------

    fn con_push(&self, utente: &str) -> bool { self.da_annunciare(utente) > 0 }
    /// Avvia o ferma la sorveglianza: serve finché c'è un browser aperto o un telefono da avvisare.
    pub fn guardie(self: &Arc<Self>, utente: &str) {
        let serve = b(&self.presenti).get(utente).is_some_and(|l| !l.is_empty()) || self.con_push(utente);
        let caselle: Vec<String> = if serve { self.db.caselle(utente).unwrap_or_default().into_iter().map(|a| a.id).collect() } else { vec![] };
        let mut g = b(&self.guardie);
        g.retain(|(u, c), h| { let resta = u != utente || caselle.contains(c); if !resta { h.abort() } resta && !h.is_finished() });
        for c in caselle {
            g.entry((utente.into(), c.clone())).or_insert_with(|| { let (s, u) = (self.clone(), utente.to_string()); tokio::spawn(async move { s.guardia(u, c).await }).abort_handle() });
        }
    }
    /// La casella è cambiata (password, server) o è stata eliminata.
    pub fn casella_cambiata(self: &Arc<Self>, utente: &str, casella: &str) {
        self.posta.dimentica(casella);
        if let Some(h) = b(&self.guardie).remove(&(utente.to_string(), casella.to_string())) { h.abort() }
        self.guardie(utente);
    }
    /// Tiene pronto l'elenco per la prossima apertura. Con una pagina aperta ci pensa lei.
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
            let s: Vec<Sorgente> = ids.iter().map(|c| Sorgente { casella: c.clone(), cartella: "INBOX".into() }).collect();
            if !aperta && let Err(e) = c.posta.elenca(&u, &s, None, io.preferenze.page_size as usize, &Filtro::default(), true, false).await { tracing::info!(errore = %e, "elenco non preparato") }
            c.posta.scalda(&u, &ids, io.preferenze.page_size as usize, true).await;
            // Gli altri elenchi anche con la pagina aperta, che guarda solo il suo. Uno in corso e al massimo uno in attesa.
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
        if let Some(v) = validita.as_ref() {
            if *v != ap.validita { self.posta.scorda_pronti(casella) }
            ev(if *v == ap.validita { "mailbox" } else { "reset" });
            self.arrivo_cambiato(utente, casella);
        }
        *validita = Some(ap.validita);
        *attesa = 5;
        self.posta_nuova(utente, &a, &mut i).await?;
        let mut visti = ap.esistono;
        loop {
            // Ciò che è arrivato mentre si facevano altri comandi non passa più da IDLE.
            // Certi server dicono che un messaggio è stato letto altrove solo quando si smette di aspettare:
            // finché c'è una notifica visibile si chiede più spesso.
            let ora = i.aperta.as_ref().map_or(0, |a| a.esistono);
            let n = if ora != visti { Some((ora > visti, ora < visti)) } else { i.attendi(Duration::from_secs(if self.mostra(utente, casella) { 30 } else { 9 * 60 })).await?.map(|n| (n.arrivi, n.cambi)) };
            visti = i.aperta.as_ref().map_or(0, |a| a.esistono);
            let Some((arrivi, cambi)) = n else { continue };
            ev("mailbox");
            self.prepara(utente);
            if arrivi { self.posta_nuova(utente, &a, &mut i).await? }
            if cambi { self.arrivo_cambiato(utente, casella) }
        }
    }
    /// Avvisa dei messaggi oltre l'ultimo già annunciato. La prima volta si limita a mettere il segno.
    async fn posta_nuova(self: &Arc<Self>, utente: &str, a: &Account, i: &mut Imap) -> Esito<()> {
        if !self.con_push(utente) { return Ok(()) }
        let ap = i.aperta.clone().ok_or_else(|| Errore::Interno("nessuna cartella aperta".into()))?;
        let segno = self.db.segno_arrivi(&a.id)?.filter(|s| s.0 == ap.validita);
        let Some((_, ultimo)) = segno else {
            let u = if ap.esistono > 0 { i.prendi("*", "UID", false).await?.iter().map(|m| m.uid).max().unwrap_or(0) } else { ap.prossimo.saturating_sub(1) };
            return self.db.imposta_segno(&a.id, &ap.validita, u);
        };
        if ap.esistono == 0 { return Ok(()) }
        let Some(u) = self.db.utente(utente)? else { return Ok(()) };
        let con_testo = u.preferenze.notification_content == "preview";
        let m: Vec<_> = i.prendi(&format!("{}:*", ultimo + 1), &format!("UID FLAGS INTERNALDATE {}{}", if con_testo { "BODYSTRUCTURE " } else { "" }, msg::INTESTAZIONI), true).await?.into_iter().filter(|m| m.uid > ultimo).collect();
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
        // Più messaggi insieme stanno in una notifica sola, senza anteprime. Senza testo si avvisa lo stesso.
        if let [n] = &mut nuovi[..] && let Some((u, p)) = n.uid.and_then(|u| parti.remove_entry(&u))
            && let Ok(t) = i.prendi(&u.to_string(), &format!("UID BODY.PEEK[{}]<0.3072>", p.numero), true).await
            && let Some(b) = t.iter().find(|t| t.uid == u).and_then(|t| t.sezioni.first()) { n.anteprima = msg::anteprima(b, &p) }
        if !nuovi.is_empty() { let (s, u, a) = (self.clone(), u, a.clone()); tokio::spawn(async move { s.avvisa(&u.id, &a.id, nuovi, false).await }); }
        Ok(())
    }

    // ---- notifiche -----------------------------------------------------------------------------------

    async fn avvisa(self: &Arc<Self>, utente: &str, casella: &str, l: Vec<Novita>, ritorno: bool) {
        if l.is_empty() || self.davanti(utente) { return }
        let (Ok(Some(u)), Ok(caselle)) = (self.db.utente(utente), self.db.caselle(utente)) else { return };
        let Some(a) = caselle.iter().find(|a| a.id == casella) else { return };
        let mut v = lingua::qui(u.lingua, || notifica(a, &l, u.preferenze.notification_content != "minimal", ritorno));
        if let Some(n) = self.posta.da_leggere(utente).await { v["badge"] = n.into() }
        if self.spingi(utente, &v, DURATA_NOTIFICA, true).await == 0 { return }
        let tag = v["tag"].as_str().unwrap_or("").to_string();
        let mut m = b(&self.mostrate);
        let per = m.entry(utente.into()).or_default();
        // Una notifica che parla anche di messaggi senza UID noto non si può chiudere da sola.
        if l.iter().all(|n| n.uid.is_some()) {
            per.insert(tag, Mostrata { casella: casella.into(), validita: l[0].validita.clone(), uids: l.iter().filter_map(|n| n.uid).collect(), scade: Instant::now() + Duration::from_secs(DURATA_NOTIFICA as u64) });
        } else { per.remove(&tag); }
        drop(m);
        // Non tutti i server segnalano ciò che si legge altrove: ogni tanto si controlla.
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
    /// Qualcosa in arrivo è stato letto o tolto: fra poco si chiudono le notifiche ormai inutili.
    pub fn arrivo_cambiato(self: &Arc<Self>, utente: &str, casella: &str) {
        let k = (utente.to_string(), casella.to_string());
        if !self.mostra(utente, casella) || !b(&self.controlli).insert(k.clone()) { return }
        let s = self.clone();
        tokio::spawn(async move { sleep(Duration::from_secs(2)).await; b(&s.controlli).remove(&k); s.chiudi_lette(&k.0, &k.1).await });
    }
    async fn chiudi_lette(&self, utente: &str, casella: &str) {
        let l: Vec<(String, String, Vec<u32>)> = b(&self.mostrate).get(utente).into_iter().flatten().filter(|(_, s)| s.casella == casella).map(|(t, s)| (t.clone(), s.validita.clone(), s.uids.iter().copied().collect())).collect();
        let mut finite = vec![];
        for (tag, validita, uids) in l {
            let Ok(ancora) = self.posta.ancora_da_leggere(utente, casella, &validita, &uids).await else { return };
            let mut m = b(&self.mostrate);
            let Some(per) = m.get_mut(utente) else { return };
            let Some(s) = per.get_mut(&tag) else { continue };
            // Nel frattempo può essere stata sostituita da una notifica più nuova: si tolgono solo quelli controllati.
            s.uids.retain(|u| ancora.contains(u) || !uids.contains(u));
            if s.uids.is_empty() { per.remove(&tag); finite.push(tag) }
        }
        if finite.is_empty() { return }
        finite.truncate(50);
        let mut v = json!({"type": "clear", "tags": finite});
        if let Some(n) = self.posta.da_leggere(utente).await { v["badge"] = n.into() }
        self.spingi(utente, &v, DURATA_NOTIFICA, false).await;
    }
    pub async fn spingi(&self, utente: &str, v: &Value, durata: u32, urgente: bool) -> usize { self.manda(utente, self.imbusta(utente, v), durata, urgente).await }
    /// Prima metà di `spingi`: consegna alle app e sceglie i destinatari subito, prima che chi chiama li scolleghi.
    pub fn imbusta(&self, utente: &str, v: &Value) -> (Value, Vec<Iscrizione>, usize) {
        let mut v = v.clone();
        if v.to_string().len() > MAX_CONTENUTO && let Some(c) = v["body"].as_str() { v["body"] = c.chars().take(400).collect::<String>().into() }
        // Apple revoca chi manda notifiche che non mostrano nulla: a lei le chiusure non si mandano.
        let silenziosa = v["type"] == "clear";
        let l: Vec<Iscrizione> = self.db.iscrizioni(utente).unwrap_or_default().into_iter().filter(|i| !(silenziosa && i.endpoint.contains(".push.apple.com/"))).collect();
        let app = self.alle_app(utente, &v);
        (v, l, app)
    }
    pub async fn manda(&self, utente: &str, (v, l, app): (Value, Vec<Iscrizione>, usize), durata: u32, urgente: bool) -> usize {
        let esiti = futures::future::join_all(l.iter().map(|i| self.push.consegna(i, &v, durata, urgente))).await;
        for (i, e) in l.iter().zip(&esiti) { if *e == Consegna::Sparita { let _ = self.db.togli_iscrizione(utente, &i.endpoint); } }
        app + esiti.iter().filter(|e| **e == Consegna::Fatta).count()
    }
    /// Consegna alle app collegate e tiene da parte per quelle che torneranno fra poco.
    fn alle_app(&self, utente: &str, v: &Value) -> usize {
        let p = b(&self.presenti);
        let mut r = b(&self.recenti);
        let l = r.entry(utente.into()).or_default();
        // Il numero è l'ora: cresce anche dopo un riavvio del server.
        let id = adesso().max(l.back().map_or(0, |x| x.0 + 1));
        l.retain(|x| x.0 > id - DURATA_NOTIFICA as i64 * 1000);
        // Una notifica già chiusa non si annuncia più a chi si ricollega.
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
    /// Un assistente ha messo in coda un messaggio: il minuto per fermarlo serve solo se l'utente lo sa.
    pub async fn avvisa_assistente(&self, utente: &str, id: &str, nome: &str, a: &str, oggetto_: &str, durata: u32) {
        self.evento(utente, json!({"type": "outbox", "assistant": nome}));
        let minima = self.db.utente(utente).ok().flatten().is_none_or(|u| u.preferenze.notification_content == "minimal");
        let che = if minima { String::new() } else { format!("\n{}", tr!("A {0}: {1}", taglia(a, 100), oggetto(oggetto_, 100))) };
        self.spingi(utente, &json!({"title": tr!("“{0}” sta per spedire un messaggio", nome), "body": tr!("Parte fra un minuto: apri per fermarlo.") + &che, "tag": format!("uscita:{id}"), "url": "/?outbox=1"}), durata, true).await;
    }
    /// Il messaggio di un assistente non parte più: via l'avviso.
    pub async fn togli_avviso_uscita(&self, utente: &str, id: &str) { self.spingi(utente, &json!({"type": "clear", "tags": [format!("uscita:{id}")]}), DURATA_NOTIFICA, false).await; }
    pub fn sveglia(&self) { self.sveglia_uscita.notify_one() }
    async fn giro_uscita(self: &Arc<Self>) {
        let scaduti = self.db.uscita_scaduta(adesso()).unwrap_or_else(|e| { tracing::error!(errore = %e, "la posta in uscita non si legge"); vec![] });
        for id in scaduti {
            // Prima il posto, poi il messaggio: in memoria ce ne sono al massimo quanti ne stanno partendo.
            let posto = self.posto().await;
            let Ok(Some(u)) = self.db.una_uscita(&id) else { continue };
            // Chi riesce a cambiare lo stato è l'unico che spedisce, o che salva la copia.
            let copia = u.state == "sent";
            let (da, a) = if copia { ("sent", "saving") } else { ("waiting", "sending") };
            if !self.db.stato_uscita(&id, da, a, None, None).unwrap_or(false) { continue }
            let s = self.clone();
            tokio::spawn(lingua::con(self.db.lingua(&u.user_id), async move { let _posto = posto; if copia { s.riprova_copia(u).await } else { s.spedisci_attesa(u).await } }));
        }
        let fra = self.db.prossima_uscita().ok().flatten().map_or(60_000, |t| (t - adesso()).clamp(20, 60_000));
        tokio::select! { _ = sleep(Duration::from_millis(fra as u64)) => {}, _ = self.sveglia_uscita.notified() => {} }
    }
    /// Permesso di spedire: pochi alla volta, e nessuno dopo `ferma`.
    async fn posto(&self) -> tokio::sync::OwnedSemaphorePermit { self.invii.clone().acquire_owned().await.expect("mai chiuso") }
    /// Il server si spegne: non parte più niente e si aspetta chi sta già partendo, così non resta un invio dall'esito incerto.
    pub async fn ferma(&self) { if let Ok(p) = self.invii.acquire_many(INVII_INSIEME).await { p.forget() } }
    /// L'esito di un invio va scritto: un disco pieno o occupato di solito passa. Se non passa la riga resta com'è, e com'è non riparte.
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
    /// Spedisce subito e dice com'è andata: copia salvata e avviso. L'invio finisce anche se chi ha chiesto se ne va; se
    /// poi non riesce, e non c'è più nessuno a cui dirlo, il messaggio resta nella coda.
    pub async fn spedisci_ora(self: &Arc<Self>, utente: &str, a: Account, busta: Busta, crudo: Vec<u8>) -> Esito<(bool, Option<String>)> {
        let (dillo, esito) = tokio::sync::oneshot::channel();
        let (c, utente) = (self.clone(), utente.to_string());
        lingua::avvia(async move {
            let _posto = c.posto().await;
            let id = match serde_json::to_vec(&busta).map_err(|e| Errore::Interno(e.to_string())).and_then(|x| c.db.accoda_subito(&a.id, &x)).and_then(|x| x.ok_or_else(|| Errore::Assente(tr!("Casella non trovata")))) {
                Ok(id) => id,
                Err(e) => { let _ = dillo.send(Err(e)); return }
            };
            match scrivi::spedisci(&a, &crudo, adesso(), c.cfg.host_interni).await {
                Ok(via) => { let _ = dillo.send(Ok(c.dopo_invio(&utente, &a, &via, busta.answering.as_ref(), &id).await)); }
                Err(e) => {
                    let m = e.to_string();
                    if dillo.send(Err(e)).is_ok() { let _ = c.insisti(|db| db.togli_uscita(&id)).await; }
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
            let via = scrivi::spedisci(&a, &crudo, adesso(), self.cfg.host_interni).await?;
            Ok::<_, Errore>((a, via, busta))
        }.await;
        match esito {
            Ok((a, via, busta)) => {
                let (_, avviso) = self.dopo_invio(&u.user_id, &a, &via, busta.answering.as_ref(), &u.id).await;
                self.evento(&u.user_id, json!({"type": "outbox", "sent": u.id, "warning": avviso}));
                // Prende il posto dell'avviso di prima: chi non c'era deve sapere che cosa è partito a suo nome.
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
                if !self.davanti(&u.user_id) { self.spingi(&u.user_id, &json!({"title": tr!("Messaggio non inviato"), "body": tr!("Apri Posta per vedere il motivo e riprovare."), "tag": format!("uscita:{}", u.id), "url": "/"}), DURATA_NOTIFICA, true).await; }
            }
        }
    }
    /// Il messaggio è partito: da qui i problemi sono avvisi, non errori. La copia in Inviati resta nella coda finché non
    /// è salva; `id` è la sua riga.
    pub async fn dopo_invio(&self, utente: &str, a: &Account, via: &[u8], answering: Option<&Rif>, id: &str) -> (bool, Option<String>) {
        let (mut salvato, mut avviso) = (false, None);
        if a.append_sent {
            let busta = serde_json::to_vec(&Busta { crudo: cifra::b64(via), answering: None, assistente: None }).unwrap_or_default();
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
    /// Falso se la casella non ha una cartella Inviati. `forse`: un tentativo di prima può essere riuscito senza dirlo, quindi prima si guarda se la copia c'è già.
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

    // ---- messaggi posticipati ----------------------------------------------------------------------------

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
                    // Se non c'è più (spostato o eliminato altrove) basta dimenticarlo.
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
                // Cartella eliminata dall'utente altrove: non si riprova all'infinito.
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
    fn n(uid: u32) -> Novita { Novita { uid: Some(uid), validita: "7".into(), da: Some(Indirizzo { name: "Anna".into(), address: "anna@x.it".into() }), oggetto: "Segreto".into(), anteprima: String::new() } }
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
    }
    #[test]
    fn ore() {
        assert!(ora_futura("ieri").is_err() && ora_futura("2001-01-01T00:00:00Z").is_err() && ora_futura("2999-01-01T00:00:00Z").is_err());
        assert!(ora_futura(&iso(adesso() + 60_000)).is_ok());
    }
}
