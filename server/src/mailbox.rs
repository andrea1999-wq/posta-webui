//! Everything done on a mailbox: folders, unified lists, conversations, reading, actions.
//! Each mailbox has a single connection, reused and closed when nobody uses it.
//! List rows stay in memory, with the few messages most likely to be opened (see habits.rs); on disk, encrypted, what was just opened or arrived (see cache.rs).
use crate::{db::Archivio, error::{Errore, Esito}, imap::{Aperta, Imap, P, Preso, VoceLista, values::compatta}, images::Immagini, links::Legame, message::{self as msg, Letto, Parte}, sanitize::{Fonti, pulisci_a_parte}, types::*};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use futures::{StreamExt, stream::FuturesUnordered};
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, ops::{Deref, DerefMut}, panic::Location, sync::{Arc, Mutex, OnceLock}, time::{Duration, Instant}};
use tokio::{sync::{Mutex as MutexA, broadcast, OnceCell, OwnedMutexGuard, oneshot}, time::timeout};

type Filo2 = MutexA<Option<(Imap, Instant)>>;
#[derive(Default)]
struct Linea { imap: Arc<Filo2>, cartelle: Mutex<Option<(Instant, Arc<Vec<VoceLista>>)>>, /** Which line of code is using it, and since when: the log names it to whoever had to wait. */ tiene: Mutex<Option<(&'static Location<'static>, Instant)>> }

/// Connection in use. If a command was left halfway, it's thrown away on release.
pub struct Presa { g: OwnedMutexGuard<Option<(Imap, Instant)>>, linea: Arc<Linea>, casella: String }
impl Deref for Presa { type Target = Imap; fn deref(&self) -> &Imap { &self.g.as_ref().expect("collegata").0 } }
impl DerefMut for Presa { fn deref_mut(&mut self) -> &mut Imap { &mut self.g.as_mut().expect("collegata").0 } }
impl Drop for Presa {
    fn drop(&mut self) {
        if let Some((chi, da)) = blocca(&self.linea.tiene).take() && da.elapsed() > TENUTA { tracing::info!(casella = self.casella, chi = %dove(chi), ms = da.elapsed().as_millis() as u64, "collegamento tenuto a lungo") }
        match self.g.as_mut() { Some((i, t)) if i.buona() => *t = Instant::now(), _ => *self.g = None }
    }
}

struct Segnando<'a>(&'a Mutex<HashMap<String, usize>>, String);
impl<'a> Segnando<'a> {
    fn nuovo(m: &'a Mutex<HashMap<String, usize>>, casella: &str) -> Self { *blocca(m).entry(casella.into()).or_default() += 1; Segnando(m, casella.into()) }
}
impl Drop for Segnando<'_> {
    fn drop(&mut self) { let mut m = blocca(self.0); if let Some(n) = m.get_mut(&self.1) { *n -= 1; if *n == 0 { m.remove(&self.1); } } }
}

/// Where a list comes from. `stella`: only the starred messages of that folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Sorgente { pub casella: String, pub cartella: String, pub stella: bool }
impl Sorgente {
    pub fn nuova(casella: impl Into<String>, cartella: impl Into<String>) -> Self { Sorgente { casella: casella.into(), cartella: cartella.into(), stella: false } }
    fn chiave(&self) -> String { format!("{}\0{}{}", self.casella, self.cartella, if self.stella { "\0*" } else { "" }) }
}
#[derive(Clone, Default)]
pub struct Filtro { pub testo: String, pub non_letti: bool, /** First page to keep ready even when requested without conversations (see `scalda`). */ pub tieni: bool, /** Read ahead (see `anticipa`): nobody is looking at it yet. */ pub anticipo: bool }
impl Filtro {
    /// Nobody is waiting for it.
    fn in_fondo(&self) -> bool { self.tieni || self.anticipo }
}

#[derive(Clone)]
struct Voce { s: usize, uid: u32, arrivo: i64, flag: HashSet<String> }
#[derive(Clone)]
struct Pagina { s: usize, validita: String, voci: Vec<Voce>, esaurita: bool, azzerata: bool }

const MAX_COLLEGATI: usize = 200;
/// How long the list waits for the rest of the conversations. If it takes longer it comes later, with a notice to the page.
const ATTESA_COLLEGATI: Duration = Duration::from_millis(700);
/// How long that search may last overall; it has its own connection and blocks nobody.
const TEMPO_COLLEGATI: Duration = Duration::from_secs(90);
/// After a failed search the server is left alone for a while.
const RIPOSO: Duration = Duration::from_secs(10 * 60);
const MAX_CODA: usize = 3;
/// How long ready mailboxes wait for the others, for each of the two steps (index and rows).
const PAZIENZA: Duration = Duration::from_millis(1500);
/// Past this time the log says which mailbox, and what, slowed things down.
const LENTA: Duration = Duration::from_millis(1500);
/// Whoever keeps a connection longer than this is named in the log.
const TENUTA: Duration = Duration::from_secs(4);
/// Searching: how long the first results wait for the other mailboxes, and how long what a mailbox found stays good.
const PAZIENZA_CERCA: Duration = Duration::from_millis(400);
/// How long a message seen on a list counts as still there, and how many are remembered.
/// Mail kept as soon as it arrives: how old at most, and how much of it at a time.
const RECENTE: i64 = 86_400_000;
const MAX_RECENTI: usize = 40;
/// How many messages are remembered as already having their pictures here.
const MAX_PRONTE: usize = 2000;
const VISTA: Duration = Duration::from_secs(15 * 60);
const MAX_VISTE: usize = 4000;
/// Rows kept of a search, and how long one waits for its slower mailboxes.
const RICERCA_TENUTA: usize = 60;
const RICERCA_A_META: Duration = Duration::from_secs(180);
const MAX_ANDATI: usize = 5000;
const RIGHE_CERCA: usize = 40;
const CERCATA: Duration = Duration::from_secs(30);
const MAX_NOTI: usize = 4000;
const MAX_PRONTI: usize = 400;
/// The name used to request the sent mail of all mailboxes together.
pub const INVIATI: &str = "\\Sent";
pub const SPAM: &str = "\\Junk";
pub const CESTINO: &str = "\\Trash";
pub const BOZZE: &str = "\\Drafts";
/// Starred messages, whatever folder they are in.
pub const STELLE: &str = "\\Flagged";
/// How many rows of the unified inbox survive a restart.
const RIGHE_SALVATE: usize = 30;
/// How many folders per mailbox are prepared, and after how long they're redone.
/// Prepared lists older than this are read again at the next round, which comes every ten minutes.
const DA_RIFARE: Duration = Duration::from_secs(8 * 60);
const CERCA_INVIATI: Duration = Duration::from_secs(8);
const MAX_SCALDATE: usize = 25;
const ANCORA_CALDO: Duration = Duration::from_secs(10 * 60);
const MAX_RIEPILOGHI: usize = 8000;
/// Sorting the mail into categories: how many messages of a folder at most, how many are looked at when little time has
/// passed since they all were, and how long that is good for.
const LEGAMI_MASSIMO: u32 = 20_000;
const LEGAMI_RECENTI: u32 = 300;
const LEGAMI_BUONI: Duration = Duration::from_secs(3 * 3600);
/// How long a mailbox may take at each round: with a lot of old mail the rest comes at the next ones.
const LEGAMI_TURNO: Duration = Duration::from_secs(4 * 60);
/// Messages read together: a few hundred KB.
const LEGAMI_INSIEME: usize = 50;

#[derive(Default)]
struct Ricordi { voci: HashMap<(String, String, String, u32), (u64, Riepilogo)>, giro: u64 }
type Indice = HashMap<(String, String), (String, HashMap<Termine, (u32, Vec<u32>)>)>;

/// First page of a list as it was last time, to show right away while the real one is requested.
struct Pronto { quando: Instant, non_letti: bool, sorgenti: Vec<Sorgente>, messaggi: Vec<Riepilogo>, cursore: Option<String> }
/// (mailbox, listed folder) -> messages of the same conversations, with last time's flags.
type Noti = HashMap<(String, String), HashMap<(String, u32), Riepilogo>>;
type Avviso = Box<dyn Fn(&str) + Send + Sync>;
/// What happened to some messages, to correct what is kept in memory.
#[derive(Clone, Copy)]
enum Cambio { Letto(bool), Stella(bool), Via }

pub struct Posta {
    pub db: Arc<Archivio>, pub interni: bool, max_messaggio: usize, /** See `Fonti::nostre`. */ nostre: String, linee: Mutex<HashMap<String, Arc<Linea>>>, ricordi: Mutex<Ricordi>, indice: Mutex<Indice>,
    noti: Mutex<Noti>, in_coda: Mutex<HashMap<String, usize>>, riposo: Mutex<HashMap<String, Instant>>, pronti: Mutex<HashMap<String, Pronto>>,
    /// Next pages already read ahead, and when.
    anticipate: Mutex<HashMap<String, Instant>>,
    /// Pages requested but still queued for the connection: whoever asks for the same thing waits for that one.
    in_fila: Mutex<HashMap<String, broadcast::Sender<Pagina>>>,
    /// What each mailbox found for a search, or is still looking for: the next request joins it instead of starting over.
    cercate: Mutex<HashMap<String, (Instant, String, Arc<OnceCell<Pagina>>)>>,
    /// Called when the rest of the conversations arrives after the list.
    pub avviso: OnceLock<Avviso>,
    pub iscrizioni: crate::subscriptions::Iscrizioni,
    /// Messages downloaded before anyone opens them.
    scorta: Mutex<crate::habits::Scorta>,
    /// Mailboxes being marked as read right now, and how many times.
    segnando: Mutex<HashMap<String, usize>>,
    /// The unified inbox as last written to the store, per user: written again only when different.
    salvati: Mutex<HashMap<String, String>>,
    /// Opened or just arrived, on disk.
    pub(crate) cache: Option<Arc<crate::cache::Cache>>,
    /// Seen on a list a moment ago: when, read, starred and arrival. Enough to open it without asking whether it still exists.
    /// Their pictures were already downloaded ahead.
    pronte: Mutex<HashSet<crate::habits::Quale>>,
    /// Searches still going, with what they found so far.
    a_meta: Mutex<HashMap<String, (Instant, Vec<Value>)>>,
    /// Mailbox, folder and UID of what was deleted or moved from here: searches kept on disk don't know.
    andati: Mutex<HashSet<(String, String, u32)>>,
    viste: Mutex<HashMap<crate::habits::Quale, (Instant, bool, bool, i64)>>,
    /// The last time someone asked for something.
    usata: Mutex<Option<Instant>>,
    pub argomenti: Arc<crate::topics::Argomenti>,
    /// When each folder was last gone through from top to bottom, to sort its mail.
    ripassate: Mutex<HashMap<(String, String), Instant>>,
}

/// Servers close idle connections whenever they like: readers retry once with a new one.
/// Only if it dropped right away: a server that doesn't answer shouldn't be waited for twice.
macro_rules! riprova {
    ($e:expr) => {{
        let ora = Instant::now();
        match $e { Err(Errore::Rete(_)) if ora.elapsed() < Duration::from_secs(5) => $e, r => r }
    }};
}

fn rinumera(mut p: Pagina, s: usize) -> Pagina { p.s = s; for v in &mut p.voci { v.s = s } p }
fn segna_lenta(s: &Sorgente, fase: &str, ora: Instant) {
    let t = ora.elapsed();
    if t > LENTA { tracing::info!(casella = s.casella, fase, ms = t.as_millis() as u64, "casella lenta") }
}
/// Results of the jobs, one per source, and the late sources. With a patience, when it runs out we go on if there's already
/// something good to show and none of those to wait for is missing. Late ones finish on their own:
/// what they read stays in memory for next time.
async fn raccogli<T: Send + 'static>(lavori: Vec<(usize, bool, tokio::task::JoinHandle<Esito<T>>)>, pazienza: Option<Duration>, buono: impl Fn(&T) -> bool) -> (Vec<(usize, Esito<T>)>, Vec<usize>) {
    let fine = pazienza.map(|p| tokio::time::Instant::now() + p);
    let mut mancano: HashMap<usize, bool> = lavori.iter().map(|l| (l.0, l.1)).collect();
    let mut l: FuturesUnordered<_> = lavori.into_iter().map(|(n, _, h)| async move { (n, h.await.unwrap_or_else(|e| Err(Errore::Interno(e.to_string())))) }).collect();
    let (mut esiti, mut qualcosa) = (vec![], false);
    while !mancano.is_empty() {
        let libera = qualcosa && !mancano.values().any(|da_aspettare| *da_aspettare);
        let r = match fine {
            Some(f) if libera => match tokio::time::timeout_at(f, l.next()).await { Ok(r) => r, Err(_) => break },
            _ => l.next().await,
        };
        let Some((n, e)) = r else { break };
        mancano.remove(&n);
        qualcosa |= e.as_ref().is_ok_and(&buono);
        esiti.push((n, e));
    }
    (esiti, mancano.into_keys().collect())
}

fn blocca<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

// ---- cursori ---------------------------------------------------------------------------------------

pub fn leggi_cursore(s: Option<&str>) -> Cursore {
    s.and_then(|s| URL_SAFE_NO_PAD.decode(s).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn scrivi_cursore(c: &Cursore) -> String { URL_SAFE_NO_PAD.encode(serde_json::to_vec(c).unwrap_or_default()) }

/// Merges the pages by date. Each source is always consumed from the highest to the lowest UID, so the
/// lowest consumed UID is an exact bookmark even if dates and UIDs disagree.
fn fondi(pagine: Vec<Pagina>, sorgenti: &[Sorgente], limite: usize, prima: &Cursore) -> (Vec<Voce>, Cursore, bool) {
    let mut code: Vec<_> = pagine.into_iter().map(|p| {
        let primo = p.voci.first().map(|v| v.uid);
        (p.s, p.validita, p.esaurita, p.azzerata, primo, p.voci.into_iter().peekable(), None::<u32>)
    }).collect();
    let mut scelte = vec![];
    while scelte.len() < limite {
        let mut meglio: Option<(usize, i64)> = None;
        for (i, c) in code.iter_mut().enumerate() {
            if let Some(v) = c.5.peek() && meglio.is_none_or(|m| v.arrivo > m.1) { meglio = Some((i, v.arrivo)) }
        }
        let Some((i, _)) = meglio else { break };
        let v = code[i].5.next().expect("appena vista");
        code[i].6 = Some(v.uid);
        scelte.push(v);
    }
    let (mut cursore, mut altro) = (Cursore::new(), false);
    for (s, uid_validity, esaurita, azzerata, primo, mut resto, ultimo) in code {
        let k = sorgenti[s].chiave();
        let vecchio = prima.get(&k).filter(|_| !azzerata).map(|p| p.before_uid);
        let tardi = prima.get(&k).is_some_and(|p| p.tardi);
        let done = resto.peek().is_none() && esaurita;
        altro |= !done;
        cursore.insert(k, Posizione { uid_validity, before_uid: ultimo.or(vecchio).or(primo.map(|u| u.saturating_add(1))).unwrap_or(u32::MAX), done, tardi });
    }
    (scelte, cursore, altro)
}

// ---- conversazioni ---------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Campo { Riferimenti, Risposta, Id }
type Termine = (Campo, String);
fn termini(f: &Filo) -> Vec<Termine> {
    let radice = f.references.first().or(f.in_reply_to.as_ref()).or(f.message_id.as_ref());
    let mut t = vec![];
    if let Some(r) = radice { t.push((Campo::Riferimenti, r.clone())); t.push((Campo::Id, r.clone())) }
    if let Some(m) = &f.message_id { t.push((Campo::Risposta, m.clone())) }
    if let Some(p) = &f.in_reply_to && Some(p) != radice { t.push((Campo::Id, p.clone())) }
    t.retain(|(_, i)| i.len() <= 250 && i.starts_with('<') && i.ends_with('>') && i.bytes().all(|c| c.is_ascii_graphic()));
    t
}
/// Does this message belong to one of the conversations sought?
fn tocca(t: &HashSet<Termine>, f: &Filo) -> bool {
    f.message_id.as_ref().is_some_and(|x| t.contains(&(Campo::Id, x.clone()))) || f.in_reply_to.as_ref().is_some_and(|x| t.contains(&(Campo::Risposta, x.clone()))) || f.references.iter().any(|x| t.contains(&(Campo::Riferimenti, x.clone())))
}
/// IMAP search only looks at whether the text is contained: here it's really checked.
fn corrisponde((c, id): &Termine, f: &Filo) -> bool {
    match c { Campo::Id => f.message_id.as_ref() == Some(id), Campo::Risposta => f.in_reply_to.as_ref() == Some(id), Campo::Riferimenti => f.references.contains(id) }
}

// ---- cartelle --------------------------------------------------------------------------------------

fn nome_corto(v: &VoceLista) -> &str {
    if v.delim.is_empty() { &v.path } else { v.path.rsplit(v.delim.as_str()).next().unwrap_or(&v.path) }
}
fn dichiarato(v: &VoceLista) -> Option<Uso> {
    if v.path == "INBOX" { return Some(Uso::Inbox) }
    [("\\sent", Uso::Sent), ("\\drafts", Uso::Drafts), ("\\trash", Uso::Trash), ("\\archive", Uso::Archive), ("\\junk", Uso::Junk), ("\\all", Uso::All), ("\\flagged", Uso::Flagged), ("\\snoozed", Uso::Snoozed)]
        .into_iter().find(|(a, _)| v.attr.contains(*a)).map(|x| x.1)
}
fn per_nome(v: &VoceLista) -> Option<Uso> {
    Some(match nome_corto(v).to_lowercase().as_str() {
        "sent" | "sent items" | "sent mail" | "sent messages" | "inviati" | "inviata" | "posta inviata" | "gesendet" | "gesendete objekte" | "gesendete elemente" | "envoyés" => Uso::Sent,
        "draft" | "drafts" | "bozze" | "entwürfe" | "brouillons" => Uso::Drafts,
        "trash" | "deleted" | "deleted items" | "deleted messages" | "bin" | "cestino" | "posta eliminata" | "papierkorb" | "gelöschte objekte" | "gelöschte elemente" | "corbeille" => Uso::Trash,
        "archive" | "archives" | "archivio" | "archiv" => Uso::Archive,
        "junk" | "spam" | "junk e-mail" | "junk email" | "bulk mail" | "posta indesiderata" | "indesiderata" => Uso::Junk,
        "snoozed" | "posticipati" | "zurückgestellt" => Uso::Snoozed,
        _ => return None,
    })
}
/// One use, one folder: the name counts only if the server doesn't already declare another (Archive and Archivio together).
fn uso_di(l: &[VoceLista], v: &VoceLista) -> Option<Uso> {
    dichiarato(v).or_else(|| per_nome(v).filter(|u| cartella_per(l, *u).is_some_and(|x| x.path == v.path)))
}
fn cartella_per(l: &[VoceLista], uso: Uso) -> Option<&VoceLista> {
    l.iter().find(|v| dichiarato(v) == Some(uso)).or_else(|| l.iter().find(|v| apribile(v) && dichiarato(v).is_none() && per_nome(v) == Some(uso)))
}
/// Spam and trash, including their subfolders and duplicates recognised only by name. `None`: unknown folder.
fn sospetta(l: &[VoceLista], cartella: &str) -> Option<bool> {
    l.iter().any(|v| v.path == cartella).then(|| l.iter().any(|v| {
        matches!(dichiarato(v).or_else(|| per_nome(v)), Some(Uso::Junk | Uso::Trash))
            && cartella.strip_prefix(v.path.as_str()).is_some_and(|r| r.is_empty() || !v.delim.is_empty() && r.starts_with(v.delim.as_str()))
    }))
}
fn apribile(v: &VoceLista) -> bool { !v.attr.contains("\\noselect") && !v.attr.contains("\\nonexistent") }

pub struct Riemerso { pub uid: Option<u32>, pub validita: Option<String>, pub da: Option<Indirizzo>, pub oggetto: String }

async fn apri_valida(i: &mut Imap, cartella: &str, validita: &str) -> Esito<Aperta> {
    let a = i.apri(cartella).await?;
    if a.validita == validita { Ok(a) } else { Err(Errore::Scaduto) }
}
async fn uno(i: &mut Imap, uid: u32, cosa: &str) -> Esito<Preso> {
    i.prendi(&uid.to_string(), cosa, true).await?.into_iter().find(|p| p.uid == uid).ok_or_else(|| Errore::Assente(tr!("Il messaggio non c'è più")))
}
async fn sezione(i: &mut Imap, uid: u32, quale: &str) -> Esito<Vec<u8>> {
    uno(i, uid, &format!("UID BODY.PEEK{quale}")).await?.sezioni.into_iter().next().ok_or_else(|| Errore::Assente(tr!("Il messaggio non c'è più")))
}
async fn per_id(i: &mut Imap, id: &str) -> Esito<Option<u32>> {
    Ok(i.cerca(&[P::C("HEADER MESSAGE-ID "), P::S(id)], true).await?.into_iter().max())
}

impl Posta {
    pub fn nuova(db: Arc<Archivio>, interni: bool, max_messaggio: usize, nostre: String) -> Self {
        Posta { usata: Default::default(), argomenti: Default::default(), cache: None, viste: Default::default(), pronte: Default::default(), a_meta: Default::default(), andati: Default::default(), ripassate: Default::default(), db, interni, max_messaggio, nostre, linee: Default::default(), ricordi: Default::default(), indice: Default::default(), noti: Default::default(), in_coda: Default::default(), riposo: Default::default(), pronti: Default::default(), anticipate: Default::default(), in_fila: Default::default(), cercate: Default::default(), avviso: OnceLock::new(), iscrizioni: Default::default(), scorta: Default::default(), segnando: Default::default(), salvati: Default::default() }
    }
    fn linea(&self, casella: &str) -> Arc<Linea> { blocca(&self.linee).entry(casella.into()).or_default().clone() }

    /// The mailbox connection, after verifying it belongs to the user.
    #[track_caller]
    pub fn presa<'a>(&'a self, utente: &'a str, casella: &'a str) -> impl Future<Output = Esito<Presa>> + Send + 'a { self.presa_su(utente, casella, casella) }
    /// `linea` tells apart connections of the same mailbox: the reader's and the conversations'.
    #[track_caller]
    pub fn presa_su<'a>(&'a self, utente: &'a str, casella: &'a str, linea: &'a str) -> impl Future<Output = Esito<Presa>> + Send + 'a { self.presa_per(utente, casella, linea, Location::caller()) }
    async fn presa_per(&self, utente: &str, casella: &str, linea: &str, chi: &'static Location<'static>) -> Esito<Presa> {
        self.db.possiede(utente, casella)?;
        let (l, ora) = (self.linea(linea), Instant::now());
        let davanti = blocca(&l.tiene).map(|x| dove(x.0)).unwrap_or_default();
        let mut g = timeout(Duration::from_secs(60), l.imap.clone().lock_owned()).await.map_err(|_| {
            tracing::warn!(casella, chi = %dove(chi), davanti, adesso = blocca(&l.tiene).map(|x| dove(x.0)).unwrap_or_default(), "casella occupata: rinuncio dopo 60 secondi");
            Errore::Tempo(tr!("La casella è occupata, riprova tra poco."))
        })?;
        let coda = ora.elapsed();
        // Idle for a while: it may have dropped silently.
        if let Some((i, t)) = g.as_mut() && t.elapsed() > Duration::from_secs(20) && !matches!(timeout(Duration::from_secs(4), i.noop()).await, Ok(Ok(()))) { *g = None }
        if g.is_none() {
            let a = self.db.casella(utente, casella)?;
            *g = Some((Imap::collega(&a.imap, self.interni).await?, Instant::now()));
        }
        if ora.elapsed() > LENTA { tracing::info!(casella, chi = %dove(chi), davanti, ms_coda = coda.as_millis() as u64, ms_collegamento = (ora.elapsed() - coda).as_millis() as u64, "collegamento lento") }
        *blocca(&l.tiene) = Some((chi, Instant::now()));
        Ok(Presa { g, linea: l, casella: casella.into() })
    }
    /// Mailbox changed or deleted: away with the connection and everything remembered about it.
    pub fn dimentica(&self, casella: &str) {
        { let mut l = blocca(&self.linee); l.remove(casella); l.remove(&linea_fili(casella)); l.remove(&linea_elenco(casella)); l.remove(&linea_fondo(casella)); l.remove(&linea_letti(casella)); l.remove(&crate::subscriptions::linea(casella)); }
        self.iscrizioni.dimentica(casella);
        self.scorda_salvati(casella);
        blocca(&self.noti).retain(|k, _| k.0 != casella);
        blocca(&self.riposo).remove(casella);
        self.scorda_pronti(casella);
        blocca(&self.scorta).togli(|k| k.0 == casella);
        blocca(&self.ricordi).voci.retain(|k, _| k.0 != casella);
        blocca(&self.viste).retain(|k, _| k.0 != casella);
        blocca(&self.indice).retain(|k, _| k.0 != casella);
    }
    /// Deleted, or it became another one: its mail doesn't stay here.
    pub fn svuota_casella(&self, casella: &str) {
        blocca(&self.ripassate).retain(|k, _| k.0 != casella);
        if let Some(d) = &self.cache && let Err(e) = d.togli_casella(casella) { tracing::warn!(errore = %e, "mail della casella non tolte dalla cache") }
        if let Err(e) = self.db.solo_luoghi(casella, &HashSet::new()) { tracing::warn!(errore = %e, "categorie della casella non tolte") }
    }
    /// How many bytes each mailbox, and each user for their searches and pictures, keeps on disk.
    pub fn pesi_in_cache(&self) -> HashMap<String, i64> {
        self.cache.as_ref().map(|c| c.pesi().unwrap_or_else(|e| { tracing::warn!(errore = %e, "spazio della cache non letto"); HashMap::new() })).unwrap_or_default()
    }
    /// Within `mb` for this user: what they haven't opened for longest goes.
    pub fn sfoltisci(&self, utente: &str, mb: u32) {
        let Some(c) = &self.cache else { return };
        let suoi: Vec<String> = self.db.caselle(utente).unwrap_or_default().into_iter().map(|c| c.id).chain([utente.to_string()]).collect();
        if let Err(e) = c.sfoltisci(&suoi, mb as i64 * 1024 * 1024) { tracing::warn!(errore = %e, "cache di un utente non sfoltita") }
    }
    /// Rows wanted and not in memory: back from the disk, if they are there.
    fn righe_dal_disco(&self, s: &Sorgente, validita: &str, uids: &[u32]) {
        let Some(c) = &self.cache else { return };
        let k = |u: u32| (s.casella.clone(), s.cartella.clone(), validita.to_string(), u);
        let mut mancano: Vec<u32> = { let r = blocca(&self.ricordi); uids.iter().copied().filter(|&u| !r.voci.contains_key(&k(u))).collect() };
        if mancano.is_empty() { return }
        mancano.sort_unstable();
        let l = c.righe(&s.casella, &s.cartella, validita, &mancano, adesso());
        let mut r = blocca(&self.ricordi);
        let g = r.giro;
        for (u, x) in l { r.voci.entry(k(u)).or_insert((g, x)); }
    }
    fn corpo_dal_disco(&self, r: &Rif) -> Option<(Vec<u8>, Option<i64>)> {
        let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid);
        let x = self.cache.as_ref().and_then(|c| c.mail(&k, adesso()))?;
        // The check for fraud asks for it right after.
        blocca(&self.scorta).metti(k, x.0.clone(), x.1);
        Some(x)
    }
    /// To the small cache, without anybody waiting for the disk.
    fn in_cache(&self, l: Vec<(crate::habits::Quale, Option<i64>, Vec<u8>)>) {
        let Some(c) = self.cache.clone().filter(|_| !l.is_empty()) else { return };
        tokio::task::spawn_blocking(move || for (k, arrivo, b) in l { if let Err(e) = c.metti_mail(&k, arrivo, &b, adesso()) { tracing::warn!(errore = %e, "messaggio non tenuto in cache") } });
    }
    /// The whole message, if it was already downloaded: it never changes. Whoever asks has just seen that it still exists.
    fn gia_letto(&self, r: &Rif) -> Option<Vec<u8>> {
        let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid);
        let pronto = blocca(&self.scorta).prendi(&k);
        pronto.or_else(|| self.corpo_dal_disco(r)).map(|x| x.0)
    }
    /// Just downloaded whole: next time it comes from memory (the check for fraud asks for it right after), or from the disk.
    fn tieni_corpo(&self, r: &Rif, arrivo: Option<i64>, b: &[u8]) {
        if b.len() as u64 > msg::LEGGERO { return }
        blocca(&self.scorta).metti((r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid), b.to_vec(), arrivo);
        self.in_cache(vec![((r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid), arrivo, b.to_vec())]);
    }
    /// What the same search found last time, at once: whoever shows it asks the mail servers right after (`stale`).
    pub fn ricerca_di_prima(&self, utente: &str, sorgenti: &[Sorgente], f: &Filtro) -> Esito<Option<Value>> {
        Ok(self.ricerca_tenuta(utente, sorgenti, f)?.map(|m| json!({"messages": m, "related": [], "cursor": null, "errors": [], "reset": false, "stale": true})))
    }
    /// The same search as last time, if any: without what has left since, and with today's marks.
    fn ricerca_tenuta(&self, utente: &str, sorgenti: &[Sorgente], f: &Filtro) -> Esito<Option<Vec<Value>>> {
        let Some(c) = &self.cache else { return Ok(None) };
        for s in sorgenti { self.db.possiede(utente, &s.casella)? }
        let Some(mut m) = c.ricerca(&chiave_ricerca(utente, sorgenti, f), adesso()).and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok()) else { return Ok(None) };
        let (andati, viste) = (blocca(&self.andati), blocca(&self.viste));
        m.retain_mut(|r| {
            let t = |k: &str| r[k].as_str().unwrap_or("").to_string();
            let (casella, cartella, validita, uid) = (t("accountId"), t("folder"), t("uidValidity"), r["uid"].as_u64().unwrap_or(0) as u32);
            if andati.contains(&(casella.clone(), cartella.clone(), uid)) { return false }
            if let Some(v) = viste.get(&(casella, cartella, validita, uid)) { (r["seen"], r["flagged"]) = (v.1.into(), v.2.into()) }
            !(f.non_letti && r["seen"] == true)
        });
        Ok((!m.is_empty()).then_some(m))
    }
    /// The answer to a search (`prima`: its first page), to show it at once the next time. Pages come in as the slower
    /// mailboxes answer: it's written once, when they all have.
    pub fn tieni_ricerca(&self, utente: &str, sorgenti: &[Sorgente], f: &Filtro, prima: bool, v: &Value) {
        let Some(c) = self.cache.clone() else { return };
        let k = chiave_ricerca(utente, sorgenti, f);
        let mut l = {
            let mut a = blocca(&self.a_meta);
            a.retain(|_, x| x.0.elapsed() < RICERCA_A_META);
            let nuove = v["messages"].as_array().cloned().unwrap_or_default();
            if prima { a.insert(k.clone(), (Instant::now(), nuove)); } else if let Some(x) = a.get_mut(&k) { x.1.extend(nuove) } else { return }
            // A mailbox didn't answer: better what was known before.
            if v["errors"].as_array().is_some_and(|e| !e.is_empty()) { a.remove(&k); return }
            if v["pending"].as_array().is_some_and(|p| !p.is_empty()) { return }
            let Some(x) = a.remove(&k) else { return };
            x.1
        };
        l.sort_by(|a, b| b["date"].as_str().cmp(&a["date"].as_str()));
        l.truncate(RICERCA_TENUTA);
        let u = utente.to_string();
        tokio::task::spawn_blocking(move || if let Err(e) = c.metti_ricerca(&u, &k, Value::Array(l).to_string().as_bytes(), adesso()) { tracing::warn!(errore = %e, "ricerca non tenuta") });
    }
    pub fn usata(&self) { *blocca(&self.usata) = Some(Instant::now()) }
    /// Work that can wait stands aside while someone is using the mail.
    async fn con_calma(&self, calma: Duration) { while blocca(&self.usata).is_some_and(|t| t.elapsed() < calma) { tokio::time::sleep(Duration::from_secs(3)).await } }
    /// The same, and not while the machine is busy with something else either: at most half an hour, or it would never be done.
    async fn con_poco_carico(&self, calma: Duration) {
        let da = Instant::now();
        loop {
            self.con_calma(calma).await;
            if calma.is_zero() || !carico_alto() || da.elapsed() > Duration::from_secs(30 * 60) { return }
            tokio::time::sleep(Duration::from_secs(20)).await;
        }
    }
    /// Puts in its category the mail that has none yet, newest first, one mailbox at a time and only when nobody has asked for
    /// anything for `calma`; and follows what was read, moved or deleted elsewhere.
    pub async fn aggiorna_argomenti(&self, caselle: &[(String, String)], calma: Duration) {
        let utenti: std::collections::BTreeSet<&str> = caselle.iter().map(|c| c.0.as_str()).collect();
        for u in utenti {
            if !self.argomenti.accese(&self.db, u).unwrap_or(false) { continue }
            // Twice only when enough was just learned to look again at the first ones.
            for _ in 0..2 {
                let (ora, mut finita, mut lette) = (Instant::now(), true, 0);
                for (_, c) in caselle.iter().filter(|c| c.0 == u) {
                    match self.aggiorna_casella(u, c, calma, &mut lette).await {
                        Ok(f) => finita &= f,
                        // One that doesn't answer must not keep the others waiting forever.
                        Err(e) => tracing::info!(casella = c, errore = %e, "mail non divise in categorie"),
                    }
                }
                let ancora = self.argomenti.matura(&self.db, u, finita).unwrap_or(false);
                if let Err(e) = self.argomenti.tieni(&self.db, u, finita) { tracing::warn!(errore = %e, "categorie: quello che hanno imparato non è salvato") }
                if lette > 0 { tracing::info!(lette, finita, secondi = ora.elapsed().as_secs(), "mail divise in categorie") }
                if !ancora { break }
            }
        }
    }
    /// True if nothing is left to do.
    async fn aggiorna_casella(&self, utente: &str, casella: &str, calma: Duration, lette: &mut usize) -> Esito<bool> {
        self.con_poco_carico(calma).await;
        let fine = Instant::now() + LEGAMI_TURNO;
        let v = self.voci(utente, casella, false).await?;
        // Inbox and sent mail first. Not what is about to be thrown away, drafts, or Gmail's "All mail", which repeats the others.
        let mut cartelle: Vec<(u8, &str)> = v.iter().filter(|x| apribile(x) && sospetta(&v, &x.path) != Some(true)).filter_map(|x| Some((match uso_di(&v, x) {
            Some(Uso::Inbox) => 0, Some(Uso::Sent) => 1, None | Some(Uso::Archive) => 2, _ => return None,
        }, x.path.as_str()))).collect();
        cartelle.sort_unstable();
        self.db.solo_luoghi(casella, &cartelle.iter().map(|x| x.1.to_string()).collect())?;
        for (_, cartella) in cartelle {
            let (s, chi) = (Sorgente::nuova(casella, cartella), (casella.to_string(), cartella.to_string()));
            let tutta = blocca(&self.ripassate).get(&chi).is_none_or(|t| t.elapsed() > LEGAMI_BUONI);
            let mut i = self.presa_su(utente, casella, &linea_fondo(casella)).await?;
            let a = i.apri(cartella).await?;
            let luogo = self.db.apri_luogo(casella, cartella, &a.validita)?;
            let prima = a.esistono.saturating_sub(if tutta { LEGAMI_MASSIMO } else { LEGAMI_RECENTI } - 1).max(1);
            let l = if a.esistono == 0 { vec![] } else { i.prendi(&format!("{prima}:*"), "UID FLAGS", false).await? };
            drop(i);
            let ha = self.db.legami_in(luogo)?;
            let ci: HashSet<u32> = l.iter().map(|m| m.uid).collect();
            let minimo = if prima == 1 { 0 } else { ci.iter().copied().min().unwrap_or(0) };
            // Deleted or moved elsewhere. Below the first one looked at nothing is known.
            self.db.togli_legami(luogo, &ha.keys().copied().filter(|u| *u >= minimo && !ci.contains(u)).collect::<Vec<_>>())?;
            self.db.legami_letti(luogo, &l.iter().map(|m| (m.uid, m.flag.contains("\\seen"))).filter(|(u, letto)| ha.get(u).is_some_and(|x| x.letto != *letto)).collect::<Vec<_>>())?;
            // Those to be looked at again may be further down than where it looked this time.
            let mut mancano: Vec<u32> = ci.iter().copied().filter(|u| !ha.contains_key(u)).chain(ha.iter().filter(|(u, x)| x.ancora && (**u < minimo || ci.contains(u))).map(|x| *x.0)).collect();
            mancano.sort_unstable_by(|a, b| b.cmp(a));
            for (n, uids) in mancano.chunks(LEGAMI_INSIEME).enumerate() {
                self.con_poco_carico(calma).await;
                if Instant::now() > fine { return Ok(false) }
                let ora = Instant::now();
                let mut i = self.presa_su(utente, casella, &linea_fondo(casella)).await?;
                apri_valida(&mut i, cartella, &a.validita).await?;
                let righe: Vec<Riepilogo> = self.righe_e(&mut i, &s, &a.validita, uids, false).await?.into_values().collect();
                drop(i);
                // Gone in the meantime: it isn't waited for.
                self.db.togli_legami(luogo, &uids.iter().copied().filter(|u| !righe.iter().any(|r| r.uid == *u)).collect::<Vec<_>>())?;
                self.argomenti.arrivate(&self.db, utente, &righe)?;
                *lette += righe.len();
                if n % 20 == 19 { self.argomenti.tieni(&self.db, utente, false)? }
                // It rests as long as it worked: never more than half of a processor.
                if !calma.is_zero() { tokio::time::sleep(ora.elapsed().clamp(Duration::from_millis(300), Duration::from_secs(5))).await }
            }
            if tutta { blocca(&self.ripassate).insert(chi, Instant::now()); }
        }
        Ok(true)
    }
    /// Rows for these links, only if they are at hand: nothing is asked of the mail servers.
    pub(crate) fn righe_note(&self, l: &[Legame]) -> Vec<Riepilogo> {
        let mut o = vec![];
        for ((c, f, v), uids) in raggruppa(l) {
            self.righe_dal_disco(&Sorgente::nuova(&c, &f), &v, &uids);
            let r = blocca(&self.ricordi);
            o.extend(uids.iter().filter_map(|u| r.voci.get(&(c.clone(), f.clone(), v.clone(), *u))).map(|x| x.1.clone()));
        }
        o
    }
    /// The rows of these links as they are now, newest first, and which mailboxes didn't answer. Links to messages that are gone go too.
    pub(crate) async fn righe_dei_legami(&self, utente: &str, l: Vec<Legame>) -> (Vec<Riepilogo>, Vec<Value>) {
        let lavori = raggruppa(&l).into_iter().map(|((c, f, v), uids)| async move {
            let s = Sorgente::nuova(&c, &f);
            let e = riprova!(self.righe_vere(utente, &s, &v, &uids).await);
            (c, f, uids, e)
        });
        let (mut righe, mut errori) = (vec![], vec![]);
        for (c, f, uids, e) in futures::future::join_all(lavori).await {
            match e {
                Ok(l) => {
                    let via: Vec<u32> = uids.into_iter().filter(|u| !l.iter().any(|r| r.uid == *u)).collect();
                    if let Err(e) = self.db.correggi_legami(&c, &f, &via, None) { tracing::warn!(errore = %e, "categorie non aggiornate") }
                    righe.extend(l);
                }
                // The folder was made again: the next round starts over with it.
                Err(Errore::Scaduto) => {}
                Err(e) => { let e = json!({"accountId": c, "error": e.to_string()}); if !errori.contains(&e) { errori.push(e) } }
            }
        }
        righe.sort_by_key(|r| std::cmp::Reverse((r.arrivo, r.uid)));
        let mut n = blocca(&self.viste);
        let ora = Instant::now();
        if n.len() + righe.len() > MAX_VISTE { n.clear() }
        for r in &righe { n.insert((r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid), (ora, r.seen, r.flagged, r.arrivo)); }
        (righe, errori)
    }
    async fn righe_vere(&self, utente: &str, s: &Sorgente, validita: &str, uids: &[u32]) -> Esito<Vec<Riepilogo>> {
        let mut i = self.presa_su(utente, &s.casella, &linea_elenco(&s.casella)).await?;
        apri_valida(&mut i, &s.cartella, validita).await?;
        self.con_i_flag(&mut i, s, validita, &mut uids.to_vec()).await
    }
    /// Which messages of these folders match, by place, and which mailboxes didn't answer.
    pub(crate) async fn cerca_nei_luoghi(&self, utente: &str, l: Vec<Legame>, testo: &str, non_letti: bool) -> (HashMap<i64, HashSet<u32>>, Vec<Value>) {
        let f = &Filtro { testo: testo.trim().into(), non_letti, ..Default::default() };
        let lavori = l.into_iter().map(|x| async move {
            let e = riprova!(async {
                let mut i = self.presa_su(utente, &x.casella, &linea_elenco(&x.casella)).await?;
                apri_valida(&mut i, &x.cartella, &x.validita).await?;
                cerca_con_ripieghi(&mut i, f, "", None).await
            }.await);
            (x, e)
        });
        let (mut o, mut errori) = (HashMap::new(), vec![]);
        for (x, e) in futures::future::join_all(lavori).await {
            match e {
                Ok(u) => { o.insert(x.luogo, u.into_iter().collect()); }
                Err(Errore::Scaduto) => {}
                Err(e) => { let e = json!({"accountId": x.casella, "error": e.to_string()}); if !errori.contains(&e) { errori.push(e) } }
            }
        }
        (o, errori)
    }
    /// Ready lists containing this mailbox are no longer valid.
    pub fn scorda_pronti(&self, casella: &str) { blocca(&self.pronti).retain(|_, p| p.sorgenti.iter().all(|s| s.casella != casella)); self.scorda_salvati(casella) }
    fn scorda_salvati(&self, casella: &str) {
        blocca(&self.salvati).retain(|_, s| !s.contains(casella));
        if let Err(e) = self.db.scorda_elenco(casella) { tracing::warn!(errore = %e, "elenco salvato non cancellato") }
    }
    /// The first rows of the unified inbox go to the store, encrypted: after a restart they are on screen before the mail servers answer.
    fn salva_elenco(&self, utente: &str, chiave: &str, l: &[Riepilogo]) -> Esito<()> {
        // What isn't sent to the page (reply address, failed check) is kept next to each row.
        let righe: Vec<_> = l.iter().take(RIGHE_SALVATE).map(|r| (r, &r.rispondi_a, r.falso)).collect();
        let s = json!({"key": chiave, "rows": righe}).to_string();
        if blocca(&self.salvati).get(utente) == Some(&s) { return Ok(()) }
        self.db.salva_elenco(utente, &s)?;
        blocca(&self.salvati).insert(utente.into(), s);
        Ok(())
    }
    /// After a restart: back in memory, as if just read. Only the very same list.
    fn riprendi_elenco(&self, utente: &str, sorgenti: &[Sorgente], chiave: &str) -> Option<()> {
        #[derive(serde::Deserialize)]
        struct Salvato { key: String, rows: Vec<(Riepilogo, Option<Indirizzo>, bool)> }
        let s: Salvato = serde_json::from_str(&self.db.elenco_salvato(utente).ok()??).ok()?;
        if s.key != chiave { return None }
        let messaggi = s.rows.into_iter().map(|(mut r, a, f)| { (r.rispondi_a, r.falso) = (a, f); r }).collect();
        // Already old: whoever prepares lists must not take it for good.
        let quando = Instant::now().checked_sub(ANCORA_CALDO).unwrap_or_else(Instant::now);
        blocca(&self.pronti).entry(chiave.into()).or_insert(Pronto { quando, non_letti: false, sorgenti: sorgenti.to_vec(), messaggi, cursore: None });
        Some(())
    }
    /// Starred by a rule.
    pub fn stellati(&self, casella: &str, uids: &[u32]) { if !uids.is_empty() { self.corregge(casella, "INBOX", uids, Cambio::Stella(true)) } }
    /// The inbox, open on the connection of jobs that can wait.
    pub async fn arrivo_con_calma(&self, utente: &str, casella: &str) -> Esito<Presa> {
        let mut i = self.presa_su(utente, casella, &linea_fili(casella)).await?;
        i.riapri("INBOX").await?;
        Ok(i)
    }
    /// One of our actions applies right away to what is remembered too.
    fn corregge(&self, casella: &str, cartella: &str, uids: &[u32], c: Cambio) {
        if let Err(e) = match c { Cambio::Letto(v) => self.db.correggi_legami(casella, cartella, uids, Some(v)), Cambio::Via => self.db.correggi_legami(casella, cartella, uids, None), Cambio::Stella(_) => Ok(()) } { tracing::warn!(errore = %e, "categorie non aggiornate") }
        if matches!(c, Cambio::Via) && let Some(d) = &self.cache && let Err(e) = d.togli(casella, cartella, uids) { tracing::warn!(errore = %e, "mail in cache non tolte") }
        blocca(&self.cercate).retain(|_, x| x.1 != casella);
        let u: HashSet<u32> = uids.iter().copied().collect();
        // False if the message must be removed.
        let resta = |m: &mut Riepilogo| {
            if m.account_id != casella || m.folder != cartella || !u.contains(&m.uid) { return true }
            match c { Cambio::Letto(v) => m.seen = v, Cambio::Stella(v) => m.flagged = v, Cambio::Via => return false }
            true
        };
        blocca(&self.viste).retain(|k, v| {
            if k.0 != casella || k.1 != cartella || !u.contains(&k.3) { return true }
            match c { Cambio::Letto(x) => v.1 = x, Cambio::Stella(x) => v.2 = x, Cambio::Via => return false }
            true
        });
        if matches!(c, Cambio::Via) {
            let mut a = blocca(&self.andati);
            if a.len() > MAX_ANDATI { a.clear() }
            a.extend(uids.iter().map(|&x| (casella.to_string(), cartella.to_string(), x)));
        }
        // Just starred: straight into the starred list, without waiting for the mail server.
        let mut stellati: Vec<Riepilogo> = if !matches!(c, Cambio::Stella(true)) { vec![] } else {
            blocca(&self.ricordi).voci.iter().filter(|(k, _)| k.0 == casella && k.1 == cartella && u.contains(&k.3)).map(|(_, v)| v.1.clone()).collect()
        };
        for r in &mut stellati { r.flagged = true }
        for p in blocca(&self.pronti).values_mut() {
            let (nuovi, qui) = (p.non_letti, p.sorgenti.iter().any(|s| s.stella && s.casella == casella && s.cartella == cartella));
            let stelle = p.sorgenti.iter().any(|s| s.stella);
            p.messaggi.retain_mut(|m| resta(m) && !(nuovi && m.seen) && !(stelle && !m.flagged));
            if qui && !nuovi {
                for r in &stellati { if !p.messaggi.iter().any(|m| m.account_id == r.account_id && m.folder == r.folder && m.uid == r.uid) { p.messaggi.push(r.clone()) } }
                p.messaggi.sort_by_key(|m| std::cmp::Reverse(m.arrivo));
            }
        }
        if matches!(c, Cambio::Via) { blocca(&self.scorta).togli(|k| k.0 == casella && k.1 == cartella && u.contains(&k.3)) }
        for n in blocca(&self.noti).values_mut() { n.retain(|_, m| resta(m)) }
        if cartella == "INBOX" && matches!(c, Cambio::Via) { self.iscrizioni.togli(casella, uids) }
    }
    /// For the log: connections open and in use.
    pub fn collegamenti(&self) -> (usize, usize) {
        let l = blocca(&self.linee);
        l.values().fold((0, 0), |(a, u), l| match l.imap.try_lock() { Ok(g) => (a + g.is_some() as usize, u), Err(_) => (a + 1, u + 1) })
    }
    /// Who wrote what is on the lists kept ready, newest list first: their pictures are looked up before anyone sees them.
    pub fn mittenti(&self, utente: &str) -> Vec<String> {
        let mut visti = HashSet::new();
        self.in_arrivo(utente).into_iter().filter_map(|m| m.from.into_iter().next()).map(|a| a.address.trim().to_lowercase()).filter(|a| visti.insert(a.clone())).collect()
    }
    pub async fn chiudi_ferme(&self, ferma: Duration) {
        let l: Vec<_> = blocca(&self.linee).values().cloned().collect();
        for l in l {
            if let Ok(mut g) = l.imap.try_lock() && g.as_ref().is_some_and(|x| x.1.elapsed() >= ferma) && let Some((i, _)) = g.take() { i.esci().await }
        }
    }

    // ---- cartelle ----------------------------------------------------------------------------------

    async fn voci(&self, utente: &str, casella: &str, fresche: bool) -> Esito<Arc<Vec<VoceLista>>> {
        self.db.possiede(utente, casella)?;
        let l = self.linea(casella);
        if !fresche && let Some((t, v)) = &*blocca(&l.cartelle) && t.elapsed() < Duration::from_secs(600) { return Ok(v.clone()) }
        let v = Arc::new(self.presa_su(utente, casella, &linea_elenco(casella)).await?.elenco().await?);
        *blocca(&l.cartelle) = Some((Instant::now(), v.clone()));
        Ok(v)
    }
    pub async fn cartelle(&self, utente: &str, casella: &str) -> Value {
        match self.voci(utente, casella, true).await {
            Err(e) => json!({"accountId": casella, "folders": [], "error": e.to_string()}),
            Ok(l) => {
                let f: Vec<Cartella> = l.iter().map(|v| {
                    let n = nome_corto(v);
                    let su = v.path.strip_suffix(n).and_then(|p| p.strip_suffix(v.delim.as_str())).unwrap_or("");
                    Cartella { path: v.path.clone(), name: n.into(), delimiter: v.delim.clone(), parent_path: su.into(), special_use: uso_di(&l, v), selectable: apribile(v), unread: v.non_letti, total: v.totale }
                }).collect();
                json!({"accountId": casella, "folders": f})
            }
        }
    }
    /// A special folder: first the one declared by the server, then the one with the right name.
    pub async fn speciale(&self, utente: &str, casella: &str, uso: Uso) -> Esito<Option<String>> {
        let l = self.voci(utente, casella, false).await?;
        Ok(cartella_per(&l, uso).map(|v| v.path.clone()))
    }
    /// As above, but creates it if missing. True if it's new.
    pub async fn assicura(&self, utente: &str, casella: &str, uso: Uso) -> Esito<(String, bool)> {
        if let Some(p) = self.speciale(utente, casella, uso).await? { return Ok((p, false)) }
        // Gmail has no archive: archiving means leaving the message in "All mail".
        if uso == Uso::Archive && let Some(p) = self.speciale(utente, casella, Uso::All).await? { return Ok((p, false)) }
        let nome = if uso == Uso::Archive { "Archive" } else { "Snoozed" };
        let p = self.presa(utente, casella).await?.crea(nome).await.map_err(|e| Errore::Server(tr!("In questa casella manca la cartella {0} e non si è potuta creare: {1}", nome, e)))?;
        let _ = self.voci(utente, casella, true).await;
        Ok((p, true))
    }

    // ---- elenco ------------------------------------------------------------------------------------

    async fn pagina(&self, utente: &str, s: usize, sorgente: &Sorgente, cursore: Option<&Posizione>, limite: usize, filtro: &Filtro) -> Esito<Pagina> {
        let linea = linea_per(&sorgente.casella, filtro.in_fondo());
        let k = format!("{utente}\0{linea}\0{}\0{}\0{limite}\0{}\0{}", sorgente.chiave(), cursore.map(|c| serde_json::to_string(c).unwrap_or_default()).unwrap_or_default(), filtro.non_letti, filtro.testo);
        if !filtro.testo.is_empty() {
            let cella = {
                let mut m = blocca(&self.cercate);
                // Those still looking are kept longer.
                m.retain(|_, x| x.0.elapsed() < if x.2.initialized() { CERCATA } else { CERCATA * 4 });
                m.entry(k).or_insert_with(|| (Instant::now(), sorgente.casella.clone(), Default::default())).2.clone()
            };
            let p = cella.get_or_try_init(|| async {
                let ora = Instant::now();
                let i = self.presa_su(utente, &sorgente.casella, &linea).await?;
                let p = self.leggi_pagina(i, s, sorgente, cursore, limite, filtro).await?;
                tracing::info!(casella = sorgente.casella, ms = ora.elapsed().as_millis() as u64, trovati = p.voci.len(), "cercato in una casella");
                Ok::<_, Errore>(p)
            }).await?;
            return Ok(rinumera(p.clone(), s));
        }
        let gia = {
            let mut f = blocca(&self.in_fila);
            match f.get(&k) { Some(t) => Some(t.subscribe()), None => { f.insert(k.clone(), broadcast::channel(1).0); None } }
        };
        // If that one fails, each tries on its own.
        let (presa, annuncia) = match gia {
            Some(mut r) => { if let Ok(p) = r.recv().await { return Ok(rinumera(p, s)) } (self.presa_su(utente, &sorgente.casella, &linea).await, None) }
            // Once reading starts, latecomers trigger another one: there may already be something new.
            None => { let p = self.presa_su(utente, &sorgente.casella, &linea).await; let t = blocca(&self.in_fila).remove(&k); (p, t) }
        };
        let p = self.leggi_pagina(presa?, s, sorgente, cursore, limite, filtro).await?;
        if let Some(t) = annuncia { let _ = t.send(p.clone()); }
        Ok(p)
    }
    async fn leggi_pagina(&self, mut i: Presa, s: usize, sorgente: &Sorgente, cursore: Option<&Posizione>, limite: usize, filtro: &Filtro) -> Esito<Pagina> {
        // Reopened every time: only then do we notice it was deleted and recreated elsewhere. Gmail's inbox can't be, and
        // with tens of thousands of messages opening it takes a second: asking what's new is enough.
        let a = if sorgente.cartella == "INBOX" && i.sa("X-GM-EXT-1") { i.apri("INBOX").await? } else { i.riapri(&sorgente.cartella).await? };
        let azzerata = cursore.is_some_and(|c| !c.uid_validity.is_empty() && c.uid_validity != a.validita);
        let cursore = cursore.filter(|_| !azzerata);
        let mut p = Pagina { s, validita: a.validita.clone(), voci: vec![], esaurita: true, azzerata };
        if a.esistono == 0 || cursore.is_some_and(|c| c.done || c.before_uid <= 1) { return Ok(p) }
        let sotto = cursore.filter(|c| c.before_uid != u32::MAX).map(|c| c.before_uid);

        let (quali, per_uid) = if !filtro.testo.is_empty() || filtro.non_letti || sorgente.stella {
            // Gmail's "All mail" repeats the inbox, which is listed on its own.
            let stella = sorgente.stella.then(|| criterio_stella(&i, &sorgente.cartella));
            let mut uid = cerca_con_ripieghi(&mut i, filtro, stella.unwrap_or_default(), sotto).await?;
            uid.sort_unstable();
            uid.dedup();
            p.esaurita = uid.len() <= limite;
            let u = &uid[uid.len().saturating_sub(limite)..];
            if u.is_empty() { return Ok(p) }
            (compatta(u), true)
        } else {
            let cima = match sotto {
                None => a.esistono,
                // Sequence number of the newest message below the bookmark.
                Some(b) => match i.cerca(&[P::C(&format!("UID {b}"))], false).await?.first() {
                    Some(n) => n - 1,
                    None => i.cerca(&[P::C(&format!("UID 1:{}", b - 1))], false).await?.into_iter().max().unwrap_or(0),
                },
            };
            if cima < 1 { return Ok(p) }
            let da = cima.saturating_sub(limite as u32 - 1).max(1);
            p.esaurita = da == 1;
            (format!("{da}:{cima}"), false)
        };
        p.voci = i.prendi(&quali, "UID FLAGS INTERNALDATE", per_uid).await?.into_iter().filter(|m| sotto.is_none_or(|b| m.uid < b))
            .map(|m| Voce { s, uid: m.uid, arrivo: m.arrivo.unwrap_or(0), flag: m.flag }).collect();
        p.voci.sort_by_key(|v| std::cmp::Reverse(v.uid));
        p.voci.dedup_by_key(|v| v.uid);
        Ok(p)
    }

    /// List rows for these UIDs: those already seen from memory, the others from the server.
    async fn righe(&self, i: &mut Imap, s: &Sorgente, validita: &str, uids: &[u32]) -> Esito<HashMap<u32, Riepilogo>> { self.righe_e(i, s, validita, uids, true).await }
    /// Without `tieni` nothing stays in memory or on disk: going through years of mail must not push out what is really used.
    async fn righe_e(&self, i: &mut Imap, s: &Sorgente, validita: &str, uids: &[u32], tieni: bool) -> Esito<HashMap<u32, Riepilogo>> {
        let k = |u: u32| (s.casella.clone(), s.cartella.clone(), validita.to_string(), u);
        let mut out = HashMap::new();
        if tieni { self.righe_dal_disco(s, validita, uids) }
        {
            let mut r = blocca(&self.ricordi);
            r.giro += 1;
            let g = r.giro;
            for &u in uids { if let Some(v) = r.voci.get_mut(&k(u)) { v.0 = g; out.insert(u, v.1.clone()); } }
        }
        let mancano: Vec<u32> = uids.iter().copied().filter(|u| !out.contains_key(u)).collect();
        for pezzo in mancano.chunks(100) {
            let presi = i.prendi(&compatta(pezzo), &format!("UID FLAGS INTERNALDATE RFC822.SIZE BODYSTRUCTURE {}", msg::INTESTAZIONI), true).await?;
            // One command per part number: usually there are one or two.
            let mut per_parte: HashMap<String, Vec<(u32, Parte)>> = HashMap::new();
            for p in &presi { if let Some(x) = p.struttura.as_ref().and_then(msg::parte_anteprima) { per_parte.entry(x.numero.clone()).or_default().push((p.uid, x)) } }
            let mut anteprime = HashMap::new();
            for (n, l) in per_parte {
                let uid: Vec<u32> = l.iter().map(|x| x.0).collect();
                match i.prendi(&compatta(&uid), &format!("UID BODY.PEEK[{n}]<0.3072>"), true).await {
                    Ok(t) => for t in t { if let (Some((_, x)), Some(b)) = (l.iter().find(|x| x.0 == t.uid), t.sezioni.first()) { anteprime.insert(t.uid, msg::anteprima(b, x)); } },
                    Err(Errore::Server(_)) => {}
                    Err(e) => return Err(e),
                }
                // Some start with pages of styles: only for those it's worth reading further.
                let vuote: Vec<u32> = l.iter().filter(|(u, x)| x.misura > 3072 && anteprime.get(u).is_some_and(String::is_empty)).map(|x| x.0).collect();
                for u in vuote.chunks(20) {
                    match i.prendi(&compatta(u), &format!("UID BODY.PEEK[{n}]<0.65536>"), true).await {
                        Ok(t) => for t in t { if let (Some((_, x)), Some(b)) = (l.iter().find(|x| x.0 == t.uid), t.sezioni.first()) { anteprime.insert(t.uid, msg::anteprima(b, x)); } },
                        Err(Errore::Server(_)) => {}
                        Err(e) => return Err(e),
                    }
                }
            }
            let mut nuove = vec![];
            let mut r = blocca(&self.ricordi);
            let g = r.giro;
            for p in presi {
                let mut x = msg::riepilogo(p.sezioni.first().map_or(&[][..], |b| b), p.arrivo, p.misura, p.struttura.as_ref());
                (x.account_id, x.folder, x.uid, x.uid_validity) = (s.casella.clone(), s.cartella.clone(), p.uid, validita.into());
                x.snippet = anteprime.remove(&p.uid).unwrap_or_default();
                con_flag(&mut x, &p.flag);
                if tieni { nuove.push(x.clone()); r.voci.insert(k(p.uid), (g, x.clone())); }
                out.insert(p.uid, x);
            }
            if r.voci.len() > MAX_RIEPILOGHI {
                let mut eta: Vec<u64> = r.voci.values().map(|v| v.0).collect();
                eta.sort_unstable();
                let soglia = eta[eta.len() / 2];
                r.voci.retain(|_, v| v.0 > soglia || v.0 == g);
            }
            drop(r);
            if let Some(c) = self.cache.clone().filter(|_| tieni) { let l = nuove.clone(); tokio::task::spawn_blocking(move || if let Err(e) = c.metti_righe(&l, adesso()) { tracing::warn!(errore = %e, "righe non tenute in cache") }); }
            if tieni {
                // New mail gets its category right away. Whoever asked for the list doesn't wait for it.
                let (a, db, c) = (self.argomenti.clone(), self.db.clone(), s.casella.clone());
                tokio::task::spawn_blocking(move || if let Err(e) = db.padrone(&c).and_then(|u| u.map_or(Ok(()), |u| a.arrivate(&db, &u, &nuove))) { tracing::warn!(errore = %e, "categorie non scritte") });
            }
        }
        Ok(out)
    }

    /// Messages of a folder belonging to these conversations. The index remembers what was already searched:
    /// from the second time only mail that arrived meanwhile is looked at. Saved at every step, so an interrupted
    /// search doesn't start over. The second value tells whether the server refused something.
    async fn per_termini(&self, i: &mut Imap, s: &Sorgente, t: &[Termine]) -> Esito<(Vec<Riepilogo>, bool)> {
        let a = i.riapri(&s.cartella).await?;
        if a.esistono == 0 { return Ok((vec![], false)) }
        let prossimo = i.ultimo_uid().await? + 1;
        let k = (s.casella.clone(), s.cartella.clone());
        let mut per_inizio = HashMap::<u32, Vec<&Termine>>::new();
        {
            let mut x = blocca(&self.indice);
            let f = x.entry(k.clone()).or_default();
            if f.0 != a.validita { *f = (a.validita.clone(), HashMap::new()) }
            if f.1.len() > 5000 { f.1.clear() }
            for t in t { let da = f.1.get(t).map_or(1, |v| v.0); if da < prossimo { per_inizio.entry(da).or_default().push(t) } }
        }
        let mut rifiutato = false;
        for (da, l) in per_inizio {
            for l in l.chunks(20) {
                let ambito = format!("UID {da}:* ");
                let mut c = vec![P::C(&ambito)];
                for _ in 1..l.len() { c.push(P::C("OR ")) }
                for (n, (campo, id)) in l.iter().enumerate() {
                    if n > 0 { c.push(P::C(" ")) }
                    c.push(P::C(match campo { Campo::Riferimenti => "HEADER REFERENCES ", Campo::Risposta => "HEADER IN-REPLY-TO ", Campo::Id => "HEADER MESSAGE-ID " }));
                    c.push(P::S(id));
                }
                // "n:*" always includes the last message, even if it's older than n.
                let mut u: Vec<u32> = match i.cerca(&c, true).await { Ok(r) => r.into_iter().filter(|u| *u >= da).collect(), Err(Errore::Server(_)) => { rifiutato = true; continue } Err(e) => return Err(e) };
                u.sort_unstable_by(|a, b| b.cmp(a));
                u.truncate(MAX_COLLEGATI);
                let righe = if u.is_empty() { HashMap::new() } else { self.righe(i, s, &a.validita, &u).await? };
                let mut x = blocca(&self.indice);
                let Some(f) = x.get_mut(&k).filter(|f| f.0 == a.validita) else { continue };
                for t in l {
                    let v = f.1.entry((*t).clone()).or_insert((da, vec![]));
                    v.0 = prossimo;
                    v.1.extend(righe.values().filter(|r| corrisponde(t, &r.filo)).map(|r| r.uid));
                    v.1.sort_unstable();
                    v.1.dedup();
                }
            }
        }
        let mut u: Vec<u32> = blocca(&self.indice).get(&k).filter(|f| f.0 == a.validita).map(|f| t.iter().filter_map(|t| f.1.get(t)).flat_map(|v| v.1.iter().copied()).collect::<HashSet<_>>().into_iter().collect()).unwrap_or_default();
        Ok((self.con_i_flag(i, s, &a.validita, &mut u).await?, rifiutato))
    }
    /// Current rows and flags for these UIDs; those gone meanwhile are skipped.
    async fn con_i_flag(&self, i: &mut Imap, s: &Sorgente, validita: &str, u: &mut Vec<u32>) -> Esito<Vec<Riepilogo>> {
        u.sort_unstable_by(|a, b| b.cmp(a));
        u.truncate(MAX_COLLEGATI);
        if u.is_empty() { return Ok(vec![]) }
        let flag: HashMap<u32, HashSet<String>> = i.prendi(&compatta(u), "UID FLAGS", true).await?.into_iter().map(|m| (m.uid, m.flag)).collect();
        u.retain(|u| flag.contains_key(u));
        if u.is_empty() { return Ok(vec![]) }
        Ok(self.righe(i, s, validita, u).await?.into_iter().map(|(uid, mut r)| { con_flag(&mut r, &flag[&uid]); r }).collect())
    }
    /// Searches for the rest of these messages' conversations, in their folder and in Sent, and keeps it in memory.
    async fn cerca_collegati(&self, utente: &str, s: &Sorgente, uids: &[u32], t: &HashSet<Termine>) -> Esito<bool> {
        let inviati = self.speciale(utente, &s.casella, Uso::Sent).await.ok().flatten();
        let cartelle: Vec<String> = [Some(s.cartella.clone()), inviati.filter(|c| *c != s.cartella)].into_iter().flatten().collect();
        let mut i = self.presa_su(utente, &s.casella, &linea_fili(&s.casella)).await?;
        let (mut trovati, mut rifiutato) = (vec![], false);
        if i.sa("X-GM-EXT-1") {
            // Gmail numbers conversations and finds them right away; searching headers there is extremely slow instead.
            i.riapri(&s.cartella).await?;
            let mut fili: Vec<u64> = i.prendi(&compatta(uids), "UID X-GM-THRID", true).await?.into_iter().map(|m| m.gm_filo).filter(|f| *f > 0).collect();
            fili.sort_unstable();
            fili.dedup();
            for c in &cartelle {
                let x = Sorgente::nuova(&s.casella, c);
                let a = i.apri(c).await?;
                if a.esistono == 0 { continue }
                let mut u = vec![];
                for l in fili.chunks(20) { u.extend(i.cerca(&[P::C(&format!("{}{}", "OR ".repeat(l.len() - 1), l.iter().map(|f| format!("X-GM-THRID {f}")).collect::<Vec<_>>().join(" ")))], true).await?) }
                trovati.extend(self.con_i_flag(&mut i, &x, &a.validita, &mut u).await?);
            }
        } else {
            let l: Vec<Termine> = t.iter().cloned().collect();
            for c in &cartelle {
                let (r, no) = self.per_termini(&mut i, &Sorgente::nuova(&s.casella, c), &l).await?;
                trovati.extend(r);
                rifiutato |= no;
            }
        }
        drop(i);
        let mut n = blocca(&self.noti);
        let n = n.entry((s.casella.clone(), s.cartella.clone())).or_default();
        if n.len() > MAX_NOTI { n.clear() }
        n.retain(|_, r| !tocca(t, &r.filo));
        n.extend(trovati.into_iter().filter(|r| tocca(t, &r.filo)).map(|r| ((r.folder.clone(), r.uid), r)));
        Ok(rifiutato)
    }
    /// What is already known of these messages' conversations, except themselves.
    fn collegati_noti(&self, s: &Sorgente, elencati: &HashSet<u32>, t: &HashSet<Termine>) -> Vec<Riepilogo> {
        let n = blocca(&self.noti);
        let mut l: Vec<Riepilogo> = n.get(&(s.casella.clone(), s.cartella.clone())).into_iter().flat_map(|n| n.values()).filter(|r| !(r.folder == s.cartella && elencati.contains(&r.uid)) && tocca(t, &r.filo)).cloned().collect();
        l.sort_by(|a, b| (&a.folder, a.uid).cmp(&(&b.folder, b.uid)));
        l
    }
    /// The rest of the conversations: if the server is quick it comes with the list, otherwise later.
    /// `anticipo`: a page nobody is looking at yet. It gives way to the others, and when it's late there's no one to tell.
    async fn collegati(self: &Arc<Self>, utente: &str, s: &Sorgente, elencati: HashSet<u32>, t: HashSet<Termine>, anticipo: bool) -> Vec<Riepilogo> {
        let prima = self.collegati_noti(s, &elencati, &t);
        if t.is_empty() || blocca(&self.riposo).get(&s.casella).is_some_and(|q| q.elapsed() < RIPOSO) { return prima }
        { let mut c = blocca(&self.in_coda); let n = c.entry(s.casella.clone()).or_default(); if *n >= if anticipo { 1 } else { MAX_CODA } { return prima } *n += 1; }
        let (fatto, pronto) = oneshot::channel();
        let (io, utente, s2, noi) = (self.clone(), utente.to_string(), s.clone(), (elencati.clone(), t.clone()));
        tokio::spawn(async move {
            let ora = Instant::now();
            let u: Vec<u32> = { let mut u: Vec<u32> = noi.0.iter().copied().collect(); u.sort_unstable(); u };
            let r = timeout(TEMPO_COLLEGATI, async { riprova!(io.cerca_collegati(&utente, &s2, &u, &noi.1).await) }).await.unwrap_or_else(|_| Err(Errore::Tempo("conversazioni".into())));
            if let Some(n) = blocca(&io.in_coda).get_mut(&s2.casella) { *n = n.saturating_sub(1) }
            let ms = ora.elapsed().as_millis() as u64;
            match &r {
                Err(e) => tracing::warn!(casella = s2.casella, ms, errore = %e, "conversazioni non completate"),
                Ok(true) => tracing::warn!(casella = s2.casella, ms, "il server rifiuta la ricerca delle conversazioni"),
                Ok(false) if ms > 3000 => tracing::info!(casella = s2.casella, ms, "conversazioni lente"),
                Ok(false) => {}
            }
            if !matches!(r, Ok(false)) { blocca(&io.riposo).insert(s2.casella.clone(), Instant::now()); }
            // Nobody is waiting any more: the page must be told, but only if something is really different.
            if fatto.send(()).is_err() && !anticipo && !uguali(&prima, &io.collegati_noti(&s2, &noi.0, &noi.1)) && let Some(f) = io.avviso.get() { f(&utente) }
        });
        let _ = timeout(ATTESA_COLLEGATI, pronto).await;
        self.collegati_noti(s, &elencati, &t)
    }

    async fn righe_di(&self, utente: &str, s: &Sorgente, validita: &str, uid: &[u32], fondo: bool) -> Esito<HashMap<u32, Riepilogo>> {
        // All in memory, or on disk, already: no queue.
        self.righe_dal_disco(s, validita, uid);
        {
            let mut r = blocca(&self.ricordi);
            r.giro += 1;
            let g = r.giro;
            let note: HashMap<u32, Riepilogo> = uid.iter().filter_map(|&u| r.voci.get_mut(&(s.casella.clone(), s.cartella.clone(), validita.to_string(), u)).map(|v| { v.0 = g; (u, v.1.clone()) })).collect();
            if note.len() == uid.len() { self.db.possiede(utente, &s.casella)?; return Ok(note) }
        }
        let mut i = self.presa_su(utente, &s.casella, &linea_per(&s.casella, fondo)).await?;
        apri_valida(&mut i, &s.cartella, validita).await?;
        self.righe(&mut i, s, validita, uid).await
    }
    /// Full rows of a source and the rest of their conversations (replies in Sent, older messages).
    async fn completa(self: &Arc<Self>, utente: &str, s: &Sorgente, validita: &str, voci: &[Voce], fili: bool, anticipo: bool) -> Esito<(HashMap<u32, Riepilogo>, Vec<Riepilogo>)> {
        let uid: Vec<u32> = voci.iter().map(|v| v.uid).collect();
        let mut righe = riprova!(self.righe_di(utente, s, validita, &uid, anticipo).await)?;
        for v in voci { if let Some(r) = righe.get_mut(&v.uid) { con_flag(r, &v.flag) } }
        {
            let (mut n, ora) = (blocca(&self.viste), Instant::now());
            if n.len() + righe.len() > MAX_VISTE { n.retain(|_, v| ora.duration_since(v.0) < VISTA) }
            if n.len() + righe.len() > MAX_VISTE { n.clear() }
            for r in righe.values() { n.insert((s.casella.clone(), s.cartella.clone(), validita.to_string(), r.uid), (ora, r.seen, r.flagged, r.arrivo)); }
        }
        if !fili || s.stella || s.cartella != "INBOX" && self.speciale(utente, &s.casella, Uso::Drafts).await.ok().flatten().as_deref() == Some(&s.cartella) { return Ok((righe, vec![])) }
        let t = righe.values().flat_map(|r| termini(&r.filo)).collect();
        let altri = self.collegati(utente, s, righe.keys().copied().collect(), t, anticipo).await;
        Ok((righe, altri))
    }

    /// Categories corrected by the user and snoozes: they live in the store, not in the mailbox.
    pub(crate) fn rifinisci(&self, utente: &str, l: &mut [Riepilogo]) -> Esito<()> {
        let corrette = self.db.categorie(utente)?;
        let mut sospesi: HashMap<(String, String, String), HashMap<u32, i64>> = HashMap::new();
        for r in l.iter_mut() {
            if let Some(c) = r.from.first().and_then(|f| corrette.get(&f.address.to_lowercase())) { r.category = *c }
            let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone());
            if !sospesi.contains_key(&k) { sospesi.insert(k.clone(), self.db.posticipati(&k.0, &k.1, &k.2)?); }
            r.snoozed_until = sospesi[&k].get(&r.uid).map(|t| iso(*t));
        }
        self.argomenti.segna(&self.db, utente, l)?;
        crate::spam::segna(&self.db, utente, l)
    }
    /// Why an incoming message looks like spam. Its row is usually in memory already; if we can't know, we keep quiet.
    pub async fn sembra_spam(&self, utente: &str, r: &Rif) -> Option<Vec<String>> {
        if r.folder != "INBOX" { return None }
        let mut l = timeout(Duration::from_secs(5), self.riepiloghi(utente, r, &[r.uid])).await.ok()?.ok()?;
        crate::spam::segna(&self.db, utente, &mut l).ok()?;
        l.pop()?.spam
    }
    /// The rows of these messages, if still there. Flags don't matter.
    pub async fn riepiloghi(&self, utente: &str, r: &Rif, uids: &[u32]) -> Esito<Vec<Riepilogo>> {
        let s = Sorgente::nuova(&r.account_id, &r.folder);
        let mut o = self.righe_di(utente, &s, &r.uid_validity, uids, false).await?;
        if let Some(c) = self.db.categorie(utente).ok() { for x in o.values_mut() { if let Some(c) = x.from.first().and_then(|f| c.get(&f.address.to_lowercase())) { x.category = *c } } }
        Ok(o.into_values().collect())
    }
    pub async fn uso(&self, utente: &str, casella: &str, cartella: &str) -> Option<Uso> {
        let l = self.voci(utente, casella, false).await.ok()?;
        l.iter().find(|v| v.path == cartella).and_then(|v| uso_di(&l, v))
    }
    /// The latest read messages of a folder (all of them, if `anche_nuovi`), to learn from.
    pub async fn esempi(&self, utente: &str, casella: &str, cartella: &str, quanti: usize, anche_nuovi: bool) -> Esito<Vec<Riepilogo>> {
        let s = Sorgente::nuova(casella, cartella);
        let p = self.pagina(utente, 0, &s, None, quanti, &Filtro::default()).await?;
        let uid: Vec<u32> = p.voci.iter().filter(|v| anche_nuovi || v.flag.contains("\\seen")).map(|v| v.uid).collect();
        if uid.is_empty() { return Ok(vec![]) }
        self.riepiloghi(utente, &Rif { account_id: casella.into(), folder: cartella.into(), uid: 0, uid_validity: p.validita }, &uid).await
    }
    /// The first page as it was last time, if any: whoever shows it requests the real one right after (`stale`).
    pub fn pronto(&self, utente: &str, sorgenti: &[Sorgente], limite: usize, non_letti: bool) -> Esito<Option<Value>> {
        let k = chiave_pronto(utente, sorgenti, limite, non_letti);
        let gia = blocca(&self.pronti).contains_key(&k);
        if !gia && !non_letti && sorgenti.iter().all(|s| s.cartella == "INBOX" && !s.stella) { self.riprendi_elenco(utente, sorgenti, &k); }
        let Some((mut m, c)) = blocca(&self.pronti).get(&k).map(|p| (p.messaggi.clone(), p.cursore.clone())) else { return Ok(None) };
        let mut altri = vec![];
        for s in sorgenti {
            let suoi: Vec<&Riepilogo> = m.iter().filter(|r| r.account_id == s.casella && r.folder == s.cartella).collect();
            if s.stella { continue }
            altri.extend(self.collegati_noti(s, &suoi.iter().map(|r| r.uid).collect(), &suoi.iter().flat_map(|r| termini(&r.filo)).collect()));
        }
        self.rifinisci(utente, &mut m)?;
        self.rifinisci(utente, &mut altri)?;
        Ok(Some(json!({"messages": m, "related": altri, "cursor": c, "errors": [], "reset": false, "stale": true})))
    }
    /// Looks up the tracked messages nothing is known about yet.
    pub async fn completa_tracciati(&self, utente: &str) -> Esito<()> {
        let mut mancano: HashMap<String, Vec<String>> = Default::default();
        for (c, m, _, d, _) in self.db.tracciati(utente)? { if d.is_none() { mancano.entry(c).or_default().push(m) } }
        futures::future::join_all(mancano.iter().map(|(c, ids)| async move {
            match timeout(CERCA_INVIATI, self.ritrova_inviati(utente, c, ids)).await { Ok(Err(e)) => tracing::info!(casella = c, errore = %e, "inviati seguiti non ritrovati"), _ => {} }
        })).await;
        Ok(())
    }
    /// The sent message with this Message-ID.
    pub async fn trova_inviato(&self, utente: &str, casella: &str, id: &str) -> Esito<Option<Rif>> {
        let Some(c) = self.speciale(utente, casella, Uso::Sent).await? else { return Ok(None) };
        let mut i = self.presa_su(utente, casella, &crate::subscriptions::linea(casella)).await?;
        let a = i.riapri(&c).await?;
        if a.esistono == 0 { return Ok(None) }
        let (uid_validity, uid) = (a.validita.clone(), per_id(&mut i, id).await?);
        Ok(uid.map(|uid| Rif { account_id: casella.into(), folder: c, uid, uid_validity }))
    }
    /// Subject and recipients of messages already sent, looked up in Sent and remembered. One no longer there has no subject.
    pub async fn ritrova_inviati(&self, utente: &str, casella: &str, ids: &[String]) -> Esito<()> {
        let c = self.speciale(utente, casella, Uso::Sent).await?;
        let mut i = self.presa_su(utente, casella, &crate::subscriptions::linea(casella)).await?;
        let vuota = match &c { Some(c) => i.riapri(c).await?.esistono == 0, None => true };
        for id in ids {
            let uid = if vuota { None } else { per_id(&mut i, id).await? };
            let r = match uid { Some(u) => i.prendi(&u.to_string(), &format!("UID {}", msg::INTESTAZIONI), true).await?.iter().find(|p| p.uid == u).and_then(|p| Some(msg::riepilogo(p.sezioni.first()?, None, 0, None))), None => None };
            self.db.descrivi_traccia(utente, casella, id, &r.map_or(json!({"subject": null, "to": []}), |r| json!({"subject": r.subject, "to": r.to})))?;
        }
        Ok(())
    }
    /// The sent folder of each mailbox. A mailbox that doesn't answer stays in the list, so the error is visible.
    pub async fn inviati(&self, utente: &str, caselle: &[String]) -> Vec<Sorgente> { self.di_tutte(utente, caselle, Uso::Sent, "Sent").await }
    /// As above, for spam.
    pub async fn spam(&self, utente: &str, caselle: &[String]) -> Vec<Sorgente> { self.di_tutte(utente, caselle, Uso::Junk, "Junk").await }
    pub async fn cestino(&self, utente: &str, caselle: &[String]) -> Vec<Sorgente> { self.di_tutte(utente, caselle, Uso::Trash, "Trash").await }
    pub async fn bozze(&self, utente: &str, caselle: &[String]) -> Vec<Sorgente> { self.di_tutte(utente, caselle, Uso::Drafts, "Drafts").await }
    /// Every folder where a starred message may be, except spam, trash and drafts.
    pub async fn stellate(&self, utente: &str, caselle: &[String]) -> Vec<Sorgente> {
        futures::future::join_all(caselle.iter().map(|c| async move {
            let l = self.voci_note(utente, c).await;
            // A mailbox that doesn't answer stays in the list, so the error is visible.
            let cartelle = l.map_or_else(|_| vec!["INBOX".into()], |l| con_stelle(&l));
            cartelle.into_iter().map(|p| Sorgente { casella: c.clone(), cartella: p, stella: true }).collect::<Vec<_>>()
        })).await.into_iter().flatten().collect()
    }
    /// How many starred messages are still unread. A mailbox that doesn't answer isn't counted.
    pub async fn stelle_da_leggere(&self, utente: &str, caselle: &[String]) -> usize {
        futures::future::join_all(caselle.iter().map(|c| async move {
            let conta = async {
                let l = self.voci(utente, c, false).await?;
                let mut i = self.presa_su(utente, c, &linea_fili(c)).await?;
                let mut n = 0;
                // Where nothing is unread there's nothing to look for.
                for p in con_stelle(&l).into_iter().filter(|p| p == "INBOX" || l.iter().any(|v| v.path == *p && v.non_letti != Some(0))) {
                    if i.riapri(&p).await?.esistono == 0 { continue }
                    let s = criterio_stella(&i, &p);
                    n += cerca_con_ripieghi(&mut i, &Filtro { non_letti: true, ..Default::default() }, s, None).await?.len();
                }
                Ok::<_, Errore>(n)
            };
            timeout(Duration::from_secs(30), conta).await.ok().and_then(Result::ok).unwrap_or(0)
        })).await.into_iter().sum()
    }
    /// Folder names, even if not so recent: a click must not wait for the mail server to list them again.
    async fn voci_note(&self, utente: &str, casella: &str) -> Esito<Arc<Vec<VoceLista>>> {
        self.db.possiede(utente, casella)?;
        let note = blocca(&self.linea(casella).cartelle).as_ref().map(|(_, v)| v.clone());
        match note { Some(v) => Ok(v), None => self.voci(utente, casella, false).await }
    }
    async fn di_tutte(&self, utente: &str, caselle: &[String], uso: Uso, di_solito: &str) -> Vec<Sorgente> {
        futures::future::join_all(caselle.iter().map(|c| async move {
            let cartella = match self.voci_note(utente, c).await { Ok(l) => cartella_per(&l, uso)?.path.clone(), Err(_) => di_solito.into() };
            Some(Sorgente::nuova(c, cartella))
        })).await.into_iter().flatten().collect()
    }
    /// Also keeps ready the lists nobody is looking at: "Unread", sent mail and the other folders. So a
    /// click doesn't wait for the mail server. One at a time: readers pass in between.
    /// `arrivi`: only the inbox, which changes continuously; otherwise everything else.
    pub async fn scalda(self: &Arc<Self>, utente: &str, caselle: &[String], limite: usize, arrivi: bool) {
        let arrivo = |l: &[String]| -> Vec<Sorgente> { l.iter().map(|c| Sorgente::nuova(c, "INBOX")).collect() };
        // (sources, unread only, redone even if recent)
        let mut l: Vec<(Vec<Sorgente>, bool, bool)> = vec![];
        if arrivi {
            if caselle.len() > 1 { l.push((arrivo(caselle), true, true)) }
            for c in caselle { for non_letti in [true, false] { l.push((arrivo(std::slice::from_ref(c)), non_letti, true)) } }
        } else {
            l.push((self.stellate(utente, caselle).await, false, false));
            if caselle.len() > 1 { for s in [self.inviati(utente, caselle).await, self.spam(utente, caselle).await, self.cestino(utente, caselle).await, self.bozze(utente, caselle).await] { l.push((s, false, false)) } }
        }
        for c in caselle.iter().filter(|_| !arrivi) {
            let Ok(v) = self.voci(utente, c, false).await else { continue };
            let mut v: Vec<(bool, &str)> = v.iter().filter(|x| apribile(x) && x.path != "INBOX").filter_map(|x| { let u = uso_di(&v, x); (!matches!(u, Some(Uso::All | Uso::Flagged))).then_some((u.is_none(), x.path.as_str())) }).collect();
            v.sort();
            l.extend(v.into_iter().take(MAX_SCALDATE).map(|(_, p)| (vec![Sorgente::nuova(c, p)], false, false)));
        }
        for (s, non_letti, sempre) in l {
            if s.is_empty() || !sempre && blocca(&self.pronti).get(&chiave_pronto(utente, &s, limite, non_letti)).is_some_and(|p| p.quando.elapsed() < DA_RIFARE) { continue }
            let f = Filtro { non_letti, tieni: true, ..Default::default() };
            match timeout(Duration::from_secs(60), self.elenca(utente, &s, None, limite, &f, false, false)).await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => tracing::info!(errore = %e, "elenco non preparato"),
                Err(_) => tracing::info!(casella = s[0].casella, "elenco non preparato: casella lenta"),
            }
        }
    }
    /// Reads the page after the one just shown, conversations included, so everything is already in memory when whoever scrolls gets there.
    pub fn anticipa(self: &Arc<Self>, utente: &str, sorgenti: &[Sorgente], cursore: &str, limite: usize, non_letti: bool) {
        let k = format!("{}\0{cursore}", chiave_pronto(utente, sorgenti, limite, non_letti));
        {
            let mut a = blocca(&self.anticipate);
            a.retain(|_, t| t.elapsed() < ANCORA_CALDO);
            if a.insert(k, Instant::now()).is_some() { return }
        }
        let (io, u, s, c) = (self.clone(), utente.to_string(), sorgenti.to_vec(), cursore.to_string());
        crate::language::avvia(async move {
            let f = Filtro { non_letti, anticipo: true, ..Default::default() };
            match timeout(Duration::from_secs(60), io.elenca(&u, &s, Some(&c), limite, &f, true, false)).await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => tracing::info!(errore = %e, "pagina dopo non preparata"),
                Err(_) => tracing::info!("pagina dopo non preparata: casella lenta"),
            }
        });
    }
    /// `fili`: the rest of the conversations too. Assistants don't need it.
    /// `svelta`: slow mailboxes don't hold the others back. They stay at their bookmark, listed in `pending`:
    /// their messages come with the next page, which waits for them.
    #[allow(clippy::too_many_arguments)]
    pub async fn elenca(self: &Arc<Self>, utente: &str, sorgenti: &[Sorgente], cursore: Option<&str>, limite: usize, filtro: &Filtro, fili: bool, svelta: bool) -> Esito<Value> {
        let (ora, prima) = (Instant::now(), leggi_cursore(cursore));
        // Searching, what is found is shown bit by bit: the late ones go on, and the next request joins them (see `cercate`).
        let cerca = !filtro.testo.is_empty();
        // Few rows at a time, so they show sooner, and without looking up the rest of the conversations: here one looks for a message.
        let (limite, fili) = if cerca { (if svelta { limite.min(RIGHE_CERCA) } else { limite }, false) } else { (limite, fili) };
        let pazienza = (svelta && sorgenti.len() > 1 && (cerca || !filtro.non_letti)).then_some(if cerca { PAZIENZA_CERCA } else { PAZIENZA });
        let tardi = |n: usize| prima.get(&sorgenti[n].chiave()).is_some_and(|p| p.tardi);
        let attesa = |n: usize| !cerca && tardi(n);
        // While some mailboxes are still searching only those are asked: the older results of the others can wait.
        let solo_tardi = cerca && svelta && (0..sorgenti.len()).any(tardi);
        let mut errori = vec![];
        let lavori = sorgenti.iter().enumerate().filter(|(n, _)| !solo_tardi || tardi(*n)).map(|(n, s)| {
            let (io, u, s, c, f) = (self.clone(), utente.to_string(), s.clone(), prima.get(&s.chiave()).cloned(), filtro.clone());
            (n, attesa(n), crate::language::avvia(async move {
                let ora = Instant::now();
                let e = riprova!(io.pagina(&u, n, &s, c.as_ref(), limite, &f).await);
                segna_lenta(&s, "indice", ora);
                e
            }))
        }).collect();
        let (esiti, mut tarde) = raccogli(lavori, pazienza, |p| !p.voci.is_empty()).await;
        let mut pagine = vec![];
        for (n, e) in esiti {
            match e { Ok(p) => pagine.push(p), Err(e) => errori.push(json!({"accountId": sorgenti[n].casella, "error": e.to_string()})) }
        }
        pagine.sort_by_key(|p| p.s);
        let ms_indice = ora.elapsed().as_millis() as u64;
        let azzerata = cursore.is_some() && pagine.iter().any(|p| p.azzerata);
        let validita: HashMap<usize, String> = pagine.iter().map(|p| (p.s, p.validita.clone())).collect();
        let (scelte, mut nuovo, mut altro) = fondi(pagine, sorgenti, limite, &prima);
        // A mailbox that doesn't answer keeps its bookmark, so it can be retried.
        for s in sorgenti { let k = s.chiave(); if !nuovo.contains_key(&k) && let Some(p) = prima.get(&k) { altro |= solo_tardi && !p.done; nuovo.insert(k, p.clone()); } }
        if cerca { for p in nuovo.values_mut() { p.tardi = false } }

        let ordine: Vec<(usize, u32)> = scelte.iter().map(|v| (v.s, v.uid)).collect();
        let mut per_casella: HashMap<usize, Vec<Voce>> = HashMap::new();
        for v in scelte { per_casella.entry(v.s).or_default().push(v) }
        let lavori = per_casella.into_iter().map(|(n, voci)| {
            let (io, u, s, val, anticipo) = (self.clone(), utente.to_string(), sorgenti[n].clone(), validita[&n].clone(), filtro.in_fondo());
            (n, attesa(n), crate::language::avvia(async move {
                let ora = Instant::now();
                let e = io.completa(&u, &s, &val, &voci, fili, anticipo).await;
                segna_lenta(&s, "messaggi", ora);
                e
            }))
        }).collect();
        let (complete, tarde2) = raccogli(lavori, pazienza, |(r, _)| !r.is_empty()).await;
        tarde.extend(tarde2);
        let (mut righe, mut collegati) = (HashMap::new(), vec![]);
        for (n, e) in complete {
            match e {
                Ok((r, c)) => { righe.extend(r.into_iter().map(|(u, r)| ((n, u), r))); collegati.extend(c) }
                Err(e) => errori.push(json!({"accountId": sorgenti[n].casella, "error": e.to_string()})),
            }
        }
        // Nothing came out of the late ones: the bookmark goes back where it was.
        let mut in_arrivo = vec![];
        for n in tarde {
            let k = sorgenti[n].chiave();
            let mut p = prima.get(&k).cloned().unwrap_or(Posizione { uid_validity: validita.get(&n).cloned().unwrap_or_default(), before_uid: u32::MAX, done: false, tardi: false });
            if !p.done { p.tardi = true; altro = true; in_arrivo.push(sorgenti[n].casella.clone()) }
            nuovo.insert(k, p);
        }
        let mut messaggi: Vec<Riepilogo> = ordine.iter().filter_map(|k| righe.remove(k)).collect();
        if sorgenti.iter().any(|s| s.stella) {
            // The same message under several labels is one.
            let mut visti = HashSet::new();
            messaggi.retain(|m| m.filo.message_id.as_ref().is_none_or(|id| visti.insert((m.account_id.clone(), id.clone()))));
        }
        let cursore_dopo = altro.then(|| scrivi_cursore(&nuovo));
        // If a mailbox didn't answer the list is incomplete: it isn't the one to find again next time.
        if (fili || filtro.tieni) && cursore.is_none() && filtro.testo.is_empty() && errori.is_empty() && in_arrivo.is_empty() {
            let tutta = !filtro.non_letti && sorgenti.iter().all(|s| s.cartella == "INBOX" && !s.stella) && (sorgenti.len() > 1 || self.db.caselle(utente)?.len() == 1);
            if tutta && let Err(e) = self.salva_elenco(utente, &chiave_pronto(utente, sorgenti, limite, false), &messaggi) { tracing::warn!(errore = %e, "elenco non salvato") }
            let mut p = blocca(&self.pronti);
            if p.len() >= MAX_PRONTI && let Some(k) = p.iter().min_by_key(|(_, p)| p.quando).map(|(k, _)| k.clone()) { p.remove(&k); }
            p.insert(chiave_pronto(utente, sorgenti, limite, filtro.non_letti), Pronto { quando: Instant::now(), non_letti: filtro.non_letti, sorgenti: sorgenti.to_vec(), messaggi: messaggi.clone(), cursore: cursore_dopo.clone() });
        }
        self.rifinisci(utente, &mut messaggi)?;
        self.rifinisci(utente, &mut collegati)?;
        let ms = ora.elapsed().as_millis() as u64;
        if cerca { tracing::info!(ms, ms_indice, caselle = sorgenti.len(), trovati = messaggi.len(), in_arrivo = in_arrivo.len(), errori = errori.len(), "ricerca") }
        else if ms > 1000 { tracing::info!(ms, ms_indice, caselle = sorgenti.len(), fondo = filtro.in_fondo(), in_arrivo = in_arrivo.len(), "elenco lento") }
        Ok(json!({"messages": messaggi, "related": collegati, "cursor": cursore_dopo, "errors": errori, "reset": azzerata, "pending": in_arrivo}))
    }

    // ---- one message ------------------------------------------------------------------------------

    pub fn troppo_grande(&self, m: u64) -> Esito<()> {
        if m as usize > self.max_messaggio { return Err(Errore::Server(tr!("Il messaggio è troppo grande per essere mostrato ({0} MB)", m / 1048576))) }
        Ok(())
    }
    /// How to unsubscribe and from whom, read from the headers alone. Nothing if the sender turns out to be forged.
    pub async fn disdetta(&self, utente: &str, r: &Rif) -> Esito<Option<(msg::Disdetta, String)>> {
        let mut i = self.presa(utente, &r.account_id).await?;
        apri_valida(&mut i, &r.folder, &r.uid_validity).await?;
        let m = msg::leggi(&sezione(&mut i, r.uid, "[HEADER]").await?);
        if msg::dominio_mittente(&m).is_some_and(|d| msg::dmarc_fallito(&m, &d)) { return Ok(None) }
        let da = m.da.first().map(|a| a.address.to_lowercase()).unwrap_or_default();
        Ok(m.disdetta.map(|d| (d, da)))
    }
    pub async fn crudo(&self, utente: &str, r: &Rif) -> Esito<Vec<u8>> { self.crudo_su(utente, r, &r.account_id).await }
    /// On the connection of jobs that can wait: whoever opens the next message doesn't queue behind a large download.
    pub async fn crudo_con_calma(&self, utente: &str, r: &Rif) -> Esito<Vec<u8>> { self.crudo_su(utente, r, &linea_fili(&r.account_id)).await }
    async fn crudo_su(&self, utente: &str, r: &Rif, linea: &str) -> Esito<Vec<u8>> {
        let mut i = self.presa_su(utente, &r.account_id, linea).await?;
        apri_valida(&mut i, &r.folder, &r.uid_validity).await?;
        self.troppo_grande(uno(&mut i, r.uid, "UID RFC822.SIZE").await?.misura)?;
        if let Some(b) = self.gia_letto(r) { return Ok(b) }
        let b = sezione(&mut i, r.uid, "[]").await?;
        drop(i);
        self.tieni_corpo(r, None, &b);
        Ok(b)
    }
    /// The inbox rows on the lists kept ready, once each, as they were last time.
    fn in_arrivo(&self, utente: &str) -> Vec<Riepilogo> {
        let (inizio, p) = (format!("{utente}\0"), blocca(&self.pronti));
        let mut l: Vec<&Pronto> = p.iter().filter(|(k, _)| k.starts_with(&inizio)).map(|x| x.1).collect();
        l.sort_by_key(|p| std::cmp::Reverse(p.quando));
        let mut visti = HashSet::new();
        l.iter().flat_map(|p| &p.messaggi).filter(|m| m.folder == "INBOX" && visti.insert((&m.account_id, m.uid))).cloned().collect()
    }
    /// The row of a message in the inbox, if it is on a list: asking the server just for this isn't worth it.
    /// Nor is it trusted if the latest complete list, which should have it, doesn't: it was moved or deleted elsewhere.
    pub fn riga_nota(&self, utente: &str, r: &Rif) -> Option<Riepilogo> {
        let m = self.in_arrivo(utente).into_iter().find(|m| m.account_id == r.account_id && m.folder == r.folder && m.uid == r.uid && m.uid_validity == r.uid_validity)?;
        (self.nell_ultimo(utente, r, m.arrivo) == Some(true)).then_some(m)
    }
    /// Whether the latest complete list of its folder has it, or is too short to tell. Nothing if there is no such list.
    fn nell_ultimo(&self, utente: &str, r: &Rif, arrivo: i64) -> Option<bool> {
        let (inizio, p) = (format!("{utente}\0"), blocca(&self.pronti));
        let ultimo = p.iter().filter(|(k, p)| k.starts_with(&inizio) && !p.non_letti && p.sorgenti.iter().any(|s| !s.stella && s.casella == r.account_id && s.cartella == r.folder)).map(|x| x.1).max_by_key(|p| p.quando)?;
        let suo = |x: &&Riepilogo| x.account_id == r.account_id && x.folder == r.folder;
        let manca = !ultimo.messaggi.iter().any(|x| suo(&x) && x.uid == r.uid) && (ultimo.cursore.is_none() || ultimo.messaggi.iter().any(|x| x.arrivo <= arrivo));
        Some(!manca)
    }
    /// Read and starred, if it was on a list a moment ago and the latest one doesn't say it left.
    fn stato_noto(&self, utente: &str, r: &Rif) -> Option<(bool, bool)> {
        if let Some(m) = self.riga_nota(utente, r) { return Some((m.seen, m.flagged)) }
        let v = blocca(&self.viste).get(&(r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid)).copied().filter(|v| v.0.elapsed() < VISTA)?;
        (self.nell_ultimo(utente, r, v.3) != Some(false)).then_some((v.1, v.2))
    }
    /// Downloads the messages the user is most likely to open. Nothing is marked as read and no image is requested.
    pub async fn prepara_letture(&self, utente: &str) -> Esito<()> {
        let (mut righe, ora) = (self.in_arrivo(utente), adesso());
        crate::habits::impara_ignorati(&self.db, utente, &righe, ora)?;
        if let Err(e) = self.rifinisci(utente, &mut righe) { tracing::info!(errore = %e, "righe non rifinite") }
        let mut per_casella: HashMap<(String, String), Vec<u32>> = HashMap::new();
        // Whatever arrived in the last day goes to the disk, likely to be opened or not.
        if let Some(c) = &self.cache {
            for r in righe.iter().filter(|r| !r.draft && r.size <= crate::habits::MASSIMO && ora - r.arrivo < RECENTE).take(MAX_RECENTI) {
                if !c.ha(&(r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid)) { per_casella.entry((r.account_id.clone(), r.uid_validity.clone())).or_default().push(r.uid) }
            }
        }
        {
            let s = blocca(&self.scorta);
            for r in crate::habits::scegli(&self.db, utente, &righe, ora)? {
                if !s.ha(&(r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid)) { { let l = per_casella.entry((r.account_id.clone(), r.uid_validity.clone())).or_default(); if !l.contains(&r.uid) { l.push(r.uid) } } }
            }
        }
        // Already on disk: no need for the network.
        for ((casella, validita), uids) in &mut per_casella {
            uids.retain(|&uid| match self.corpo_dal_disco(&Rif { account_id: casella.clone(), folder: "INBOX".into(), uid, uid_validity: validita.clone() }) {
                Some(_) => false,
                None => true,
            });
        }
        per_casella.retain(|_, u| !u.is_empty());
        futures::future::join_all(per_casella.into_iter().map(|((casella, validita), uids)| async move {
            let scarica = async {
                // A few at a time, letting others pass in between.
                for uids in uids.chunks(5) {
                    let mut i = self.presa_su(utente, &casella, &linea_fondo(&casella)).await?;
                    apri_valida(&mut i, "INBOX", &validita).await?;
                    let presi = i.prendi(&compatta(uids), "UID INTERNALDATE BODY.PEEK[]", true).await?;
                    drop(i);
                    let mut su_disco = vec![];
                    {
                        let mut s = blocca(&self.scorta);
                        for m in presi { if let Some(b) = m.sezioni.into_iter().next().filter(|b| b.len() as u64 <= msg::LEGGERO) {
                            let k = (casella.clone(), "INBOX".to_string(), validita.clone(), m.uid);
                            if self.cache.is_some() { su_disco.push((k.clone(), m.arrivo, b.clone())) }
                            s.metti(k, b, m.arrivo)
                        } }
                    }
                    self.in_cache(su_disco);
                }
                Ok::<_, Errore>(())
            };
            match timeout(Duration::from_secs(60), scarica).await {
                Ok(Ok(())) => {}
                Ok(Err(e)) => tracing::info!(casella, errore = %e, "messaggi non preparati"),
                Err(_) => tracing::info!(casella, "messaggi non preparati: casella lenta"),
            }
        })).await;
        Ok(())
    }
    /// Already downloaded, if it's still on a list: the flags are those of the list, which is always up to date.
    fn dalla_scorta(&self, utente: &str, r: &Rif) -> Esito<Option<(Letto, HashSet<String>, Option<i64>)>> {
        self.db.possiede(utente, &r.account_id)?;
        let Some((letta, stella)) = self.stato_noto(utente, r) else { return Ok(None) };
        let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid);
        let pronto = blocca(&self.scorta).prendi(&k);
        Ok(pronto.or_else(|| self.corpo_dal_disco(r)).map(|(b, arrivo)| {
            let flag = [(letta, "\\seen"), (stella, "\\flagged")].into_iter().filter(|x| x.0).map(|x| x.1.to_string()).collect();
            (msg::leggi(&b), flag, arrivo)
        }))
    }
    /// Message, flags, arrival date and, if large, the parts to download only when needed.
    async fn carica(&self, utente: &str, r: &Rif) -> Esito<(Letto, HashSet<String>, Option<i64>, Option<Vec<Parte>>)> {
        if let Some((l, f, a)) = self.dalla_scorta(utente, r)? { return Ok((l, f, a, None)) }
        let mut i = self.presa(utente, &r.account_id).await?;
        apri_valida(&mut i, &r.folder, &r.uid_validity).await?;
        // Known from the list to be small: everything in one command, without asking first what is inside.
        let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid);
        let piccolo = blocca(&self.ricordi).voci.get(&k).is_some_and(|x| x.1.size > 0 && x.1.size <= msg::LEGGERO);
        if piccolo && self.gia_letto(r).is_none() {
            let m = uno(&mut i, r.uid, "UID FLAGS INTERNALDATE BODY.PEEK[]").await?;
            if let Some(b) = m.sezioni.into_iter().next().filter(|b| !b.is_empty() && b.len() as u64 <= msg::LEGGERO) {
                drop(i);
                self.tieni_corpo(r, m.arrivo, &b);
                return Ok((msg::leggi(&b), m.flag, m.arrivo, None));
            }
        }
        let m = uno(&mut i, r.uid, "UID FLAGS INTERNALDATE RFC822.SIZE BODYSTRUCTURE").await?;
        let Some(s) = m.struttura.as_ref().filter(|_| m.misura > msg::LEGGERO) else {
            self.troppo_grande(m.misura)?;
            let b = match self.gia_letto(r) { Some(b) => b, None => { let b = sezione(&mut i, r.uid, "[]").await?; self.tieni_corpo(r, m.arrivo, &b); b } };
            drop(i);
            return Ok((msg::leggi(&b), m.flag, m.arrivo, None));
        };
        let piano = msg::piano(s);
        let mut l = msg::leggi(&sezione(&mut i, r.uid, "[HEADER]").await?);
        let mut corpi = [None, None];
        for (c, parti) in corpi.iter_mut().zip([&piano.html, &piano.testo]) {
            let mut pezzi = vec![];
            for p in parti { pezzi.push(msg::testo(&msg::decodifica(&sezione(&mut i, r.uid, &format!("[{}]<0.{}>", p.numero, msg::MAX_CORPO)).await?, &p.codifica), &p.charset)) }
            if !pezzi.is_empty() { *c = Some(pezzi.join("\n")) }
        }
        [l.html, l.testo] = corpi;
        l.allegati.clear();
        Ok((l, m.flag, m.arrivo, Some(piano.allegati)))
    }
    /// When in doubt (list not readable, folder missing) the folder counts as spam.
    async fn da_spam(&self, utente: &str, r: &Rif) -> bool {
        for fresche in [false, true] {
            match self.voci(utente, &r.account_id, fresche).await { Err(_) => return true, Ok(l) => if let Some(s) = sospetta(&l, &r.folder) { return s } }
        }
        true
    }
    /// The pictures of what arrived in the last day, before anyone opens it: the same rules as opening it (trusted senders,
    /// tracking pixels kept out), and nothing for what looks like spam, which would learn that the address is alive.
    pub async fn prepara_immagini(&self, utente: &str, sempre: bool, ferma_pixel: bool, immagini: &Immagini) {
        if self.cache.is_none() { return }
        // One at a time, for everybody: the server may be a small one.
        static UNO: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _uno = UNO.lock().await;
        let (mut righe, ora) = (self.in_arrivo(utente), adesso());
        // Without knowing what is spam, better not.
        if self.rifinisci(utente, &mut righe).is_err() { return }
        for r in righe.into_iter().filter(|r| !r.draft && r.spam.is_none() && r.size <= crate::habits::MASSIMO && ora - r.arrivo < RECENTE).take(MAX_RECENTI) {
            let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid);
            { let mut p = blocca(&self.pronte); if p.len() > MAX_PRONTE { p.clear() } if !p.insert(k) { continue } }
            let q = Rif { account_id: r.account_id, folder: r.folder, uid: r.uid, uid_validity: r.uid_validity };
            if let Ok(Err(e)) = timeout(Duration::from_secs(60), self.componi(utente, &q, None, sempre, ferma_pixel, false, immagini, true)).await { tracing::info!(errore = %e, "immagini non preparate") }
        }
    }
    /// `remoto`: true = load images, false = keep them blocked, absent = `sempre` and the list of trusted domains decide.
    /// `sempre`: from everyone, except in spam and trash, without a valid sender or if the sender is forged.
    /// `ferma_pixel`: tracking ones stay out even with images on.
    /// `pixel_ora`: but this time the user wants to let them through.
    #[allow(clippy::too_many_arguments)]
    pub async fn messaggio(&self, utente: &str, r: &Rif, remoto: Option<bool>, sempre: bool, ferma_pixel: bool, pixel_ora: bool, immagini: &Immagini) -> Esito<Value> { self.componi(utente, r, remoto, sempre, ferma_pixel, pixel_ora, immagini, false).await }
    /// `anticipo`: nobody has opened it yet.
    #[allow(clippy::too_many_arguments)]
    async fn componi(&self, utente: &str, r: &Rif, remoto: Option<bool>, sempre: bool, ferma_pixel: bool, pixel_ora: bool, immagini: &Immagini, anticipo: bool) -> Esito<Value> {
        let ora = Instant::now();
        let (m, flag, arrivo, parti) = self.carica(utente, r).await?;
        let ms_carica = ora.elapsed().as_millis() as u64;
        let dominio = msg::dominio_mittente(&m);
        let permesso = match (&dominio, remoto) { (Some(d), None) => msg::dominio_permesso(d, &self.db.domini(utente)?), _ => None };
        let tutti = sempre && remoto.is_none() && permesso.is_none() && dominio.is_some() && !self.da_spam(utente, r).await;
        let falso = (permesso.is_some() || tutti) && msg::dmarc_fallito(&m, dominio.as_deref().unwrap_or(""));
        let carica = remoto.unwrap_or((permesso.is_some() || tutti) && !falso);
        // Who is allowed to know when it's opened. A forged sender doesn't inherit it.
        let pixel_da = match (&dominio, m.da.first()) { (Some(d), Some(a)) if ferma_pixel && !msg::dmarc_fallito(&m, d) => msg::mittente_permesso(&a.address, &self.db.pixel_permessi(utente)?), _ => None };
        let ferma_pixel = ferma_pixel && !pixel_ora && pixel_da.is_none();
        // If the sender is forged, asking to leave the list only confirms the address is alive.
        let disdetta = m.disdetta.clone().filter(|_| !dominio.as_deref().is_some_and(|d| msg::dmarc_fallito(&m, d)));
        // It's offered only for newsletters: whoever writes about orders or accounts isn't a list, and the user has the last word.
        let categoria = match m.da.first() { Some(a) => self.db.categorie(utente)?.get(&a.address.to_lowercase()).copied(), None => None }.unwrap_or(m.categoria);
        let disdetta = disdetta.filter(|_| categoria == Categoria::Newsletter);
        let codice = msg::codice(&m.oggetto, m.testo.as_deref(), m.html.as_deref());
        let mut scaricate = HashMap::new();
        // A message that can't be read the first time isn't tried again: each attempt may take up all the time allowed.
        let mut leggibile = true;
        // Expressly without pictures: that's how a message is asked for to be quoted. Nothing is downloaded, but those already seen stay.
        if (carica || remoto == Some(false)) && m.html.is_some() {
            let p = pulisci_a_parte(m.html.as_deref().unwrap_or(""), &Fonti { nostre: self.nostre.clone(), lascia_pixel: !ferma_pixel, ..msg::fonti(&m, parti.as_deref(), false, HashMap::new()) }).await;
            leggibile = p.is_some();
            let quali = p.map(|p| p.remote).unwrap_or_default();
            scaricate = if carica { immagini.scarica_tutte(utente, quali).await } else { immagini.gia_scaricate(utente, quali) };
        }
        let con_immagini = carica || !scaricate.is_empty();
        let p = match &m.html { Some(h) if leggibile => pulisci_a_parte(h, &Fonti { nostre: self.nostre.clone(), lascia_pixel: !ferma_pixel, ..msg::fonti(&m, parti.as_deref(), con_immagini, scaricate) }).await, _ => None };
        let allegati = msg::allegati(&m, parti.as_deref(), p.as_ref());
        // Without a readable version we say why, instead of showing an empty page.
        let testo = m.testo.or_else(|| (m.html.is_some() && p.is_none()).then(|| tr!("Questo messaggio non si può mostrare: è costruito in modo anomalo, forse apposta per bloccare i programmi di posta.")));
        let mut v = json!({
            "accountId": r.account_id, "folder": r.folder, "uid": r.uid, "uidValidity": r.uid_validity,
            "messageId": m.filo.message_id, "inReplyTo": m.filo.in_reply_to, "references": m.filo.references, "subject": m.oggetto,
            "from": m.da, "to": m.a, "cc": m.cc, "bcc": m.bcc, "replyTo": m.rispondi_a, "date": iso(m.data.or(arrivo).unwrap_or(0)),
            "seen": flag.contains("\\seen"), "flagged": flag.contains("\\flagged"), "text": testo,
            "html": p.as_ref().map(|p| &p.html), "css": p.as_ref().map_or("", |p| &p.css), "htmlStyle": p.as_ref().map(|p| if p.elaborato { "designed" } else { "simple" }),
            "remoteContentBlocked": p.as_ref().map_or(0, |p| p.bloccate), "remoteContentLoaded": carica,
            "senderDomain": dominio.as_deref().map(msg::vista_dominio), "imagesAllowedBy": permesso.as_deref().filter(|_| !falso).map(msg::vista_dominio),
            "allowlistSkipped": falso.then_some("dmarc-fail"), "attachments": allegati,
        });
        v["category"] = serde_json::to_value(categoria).unwrap_or_default();
        if let Some(c) = codice { v["code"] = c.into() }
        if parti.is_some() { v["partial"] = true.into() }
        if let Some(p) = p.as_ref().filter(|p| p.pixel + p.passati.len() > 0) { v["trackers"] = json!({ "count": p.pixel, "names": p.traccia, "blocked": ferma_pixel, "passed": p.passati, "allowedBy": pixel_da }) }
        if let Some(d) = &disdetta { v["unsubscribe"] = serde_json::to_value(d).unwrap_or_default() }
        if let Some(t) = self.db.posticipati(&r.account_id, &r.folder, &r.uid_validity)?.get(&r.uid) { v["snoozedUntil"] = iso(*t).into() }
        // `ms_carica`: from the mail server or from memory. The rest is cleaning it and downloading its pictures.
        tracing::info!(casella = r.account_id, uid = r.uid, ms = ora.elapsed().as_millis() as u64, ms_carica, immagini = carica, grande = parti.is_some(), anticipo, "messaggio aperto");
        Ok(v)
    }
    pub async fn allegato(&self, utente: &str, r: &Rif, indice: usize) -> Esito<crate::compose::File> {
        let a = msg::leggi(&self.crudo(utente, r).await?).allegati.into_iter().nth(indice).ok_or_else(|| Errore::Assente(tr!("Allegato non trovato")))?;
        Ok(crate::compose::File { nome: msg::nome_allegato(a.nome.as_deref(), &a.tipo, indice), tipo: a.tipo, dati: a.dati })
    }
    pub async fn allegato_parte(&self, utente: &str, r: &Rif, parte: &str) -> Esito<crate::compose::File> {
        let assente = || Errore::Assente(tr!("Allegato non trovato"));
        if !crate::sanitize::parte_valida(parte) { return Err(Errore::Dati(tr!("Allegato non valido"))) }
        let mut i = self.presa(utente, &r.account_id).await?;
        apri_valida(&mut i, &r.folder, &r.uid_validity).await?;
        let s = uno(&mut i, r.uid, "UID BODYSTRUCTURE").await?.struttura.ok_or_else(assente)?;
        let (n, p) = msg::parti(&s).into_iter().enumerate().find(|(_, p)| p.numero == parte).ok_or_else(assente)?;
        self.troppo_grande(p.misura)?;
        let b = sezione(&mut i, r.uid, &format!("[{parte}]<0.{}>", self.max_messaggio * 14 / 10 + 4096)).await?;
        Ok(crate::compose::File { nome: msg::nome_allegato(p.nome.as_deref(), &p.tipo, n), dati: msg::decodifica(&b, &p.codifica), tipo: p.tipo })
    }
    /// What there is to read in an attached message. No tracking pixels, ever, and nobody to trust: whoever attached it could have written anything.
    pub async fn messaggio_allegato(&self, utente: &str, crudo: &[u8], remoto: bool, immagini: &Immagini) -> Value {
        let m = msg::leggi(crudo);
        let fonti = |remoto, scaricate| Fonti { nostre: self.nostre.clone(), ..msg::fonti(&m, None, remoto, scaricate) };
        let mut p = match &m.html { Some(h) => pulisci_a_parte(h, &fonti(false, HashMap::new())).await, None => None };
        if remoto && let (Some(h), Some(prima)) = (&m.html, &p) {
            let scaricate = immagini.scarica_tutte(utente, prima.remote.clone()).await;
            p = pulisci_a_parte(h, &fonti(true, scaricate)).await;
        }
        let testo = m.testo.clone().or_else(|| (m.html.is_some() && p.is_none()).then(|| tr!("Questo messaggio non si può mostrare: è costruito in modo anomalo, forse apposta per bloccare i programmi di posta.")));
        json!({
            "subject": m.oggetto, "from": m.da, "to": m.a, "cc": m.cc, "date": m.data.map(iso), "text": testo,
            "html": p.as_ref().map(|p| &p.html), "css": p.as_ref().map_or("", |p| &p.css), "htmlStyle": p.as_ref().map(|p| if p.elaborato { "designed" } else { "simple" }),
            "remoteContentBlocked": p.as_ref().map_or(0, |p| p.bloccate), "remoteContentLoaded": remoto, "attachments": msg::allegati(&m, None, p.as_ref()),
        })
    }

    // ---- azioni --------------------------------------------------------------------------------------

    /// Action on messages of the same folder. For moves it tells where they ended up, so it can be undone.
    pub async fn azione(&self, utente: &str, r: &Rif, uids: &[u32], azione: &Azione) -> Esito<EsitoAzione> {
        let mut e = EsitoAzione::default();
        let casella = &r.account_id;
        let dove = match azione {
            Azione::Seen { value } | Azione::Flagged { value } => {
                let mut i = self.presa(utente, casella).await?;
                apri_valida(&mut i, &r.folder, &r.uid_validity).await?;
                i.segna(uids, *value, if matches!(azione, Azione::Seen { .. }) { "\\Seen" } else { "\\Flagged" }).await?;
                self.corregge(casella, &r.folder, uids, if matches!(azione, Azione::Seen { .. }) { Cambio::Letto(*value) } else { Cambio::Stella(*value) });
                return Ok(e);
            }
            Azione::Move { destination } => destination.clone(),
            Azione::Archive => {
                let (p, nuova) = self.assicura(utente, casella, Uso::Archive).await?;
                e.creata = nuova.then(|| p.clone());
                p
            }
            Azione::Delete => {
                let c = self.speciale(utente, casella, Uso::Trash).await?.ok_or_else(|| Errore::Server(tr!("In questa casella non c'è un cestino")))?;
                // Only what is already in the trash is really deleted.
                if c == r.folder {
                    let mut i = self.presa(utente, casella).await?;
                    apri_valida(&mut i, &r.folder, &r.uid_validity).await?;
                    i.elimina(uids).await?;
                    self.corregge(casella, &r.folder, uids, Cambio::Via);
                    e.permanente = true;
                    return Ok(e);
                }
                c
            }
            Azione::Snooze { .. } | Azione::Unsnooze => return Err(Errore::Interno("il posticipo passa dal suo servizio".into())),
        };
        if dove == r.folder { return Ok(e) }
        let mut i = self.presa(utente, casella).await?;
        apri_valida(&mut i, &r.folder, &r.uid_validity).await?;
        // Without UIDPLUS the server doesn't tell the new UIDs: messages are found again by Message-ID.
        let ids: Vec<String> = if i.sa("UIDPLUS") { vec![] } else {
            i.prendi(&compatta(uids), "UID BODY.PEEK[HEADER.FIELDS (MESSAGE-ID)]", true).await?.iter().filter_map(|m| msg::riepilogo(m.sezioni.first()?, None, 0, None).filo.message_id).collect()
        };
        let nuovi = match i.sposta(uids, &dove).await? {
            Some(n) => n,
            None => {
                let a = i.apri(&dove).await?;
                let mut l = vec![];
                for id in &ids { l.extend(per_id(&mut i, id).await?) }
                (a.validita, l)
            }
        };
        self.corregge(casella, &r.folder, uids, Cambio::Via);
        if dove == "INBOX" { self.iscrizioni.invecchia(casella) }
        if !nuovi.1.is_empty() { e.undo = Some(Annulla { account_id: casella.clone(), folder: dove, uid_validity: nuovi.0, uids: nuovi.1, restore_to: r.folder.clone() }) }
        Ok(e)
    }
    /// Marks as read everything unread in the folder right now, and tells what it touched (to undo).
    pub async fn tutto_letto(&self, utente: &str, s: &Sorgente) -> Esito<(String, Vec<u32>)> {
        let (casella, cartella) = (s.casella.as_str(), s.cartella.as_str());
        // On a connection of its own: with tens of thousands of messages it takes minutes, and nobody must queue behind it,
        // not even the lists being prepared.
        let mut i = self.presa_su(utente, casella, &linea_letti(casella)).await?;
        let _segno = Segnando::nuovo(&self.segnando, casella);
        let a = i.apri(cartella).await?;
        let mut uids = i.cerca(&[P::C(if s.stella { "UNSEEN FLAGGED" } else { "UNSEEN" })], true).await?;
        uids.sort_unstable();
        // In pieces: a command with thousands of scattered numbers would be too long for some servers.
        for pezzo in uids.chunks(500) {
            i.segna(pezzo, true, "\\Seen").await?;
            self.corregge(casella, cartella, pezzo, Cambio::Letto(true));
        }
        Ok((a.validita, uids))
    }
    /// While everything is being marked as read the server reports each message: reloading every time would be pointless.
    pub fn segna_in_corso(&self, casella: &str) -> bool { blocca(&self.segnando).contains_key(casella) }
    pub async fn verifica_validita(&self, utente: &str, r: &Rif) -> Esito<()> {
        let mut i = self.presa(utente, &r.account_id).await?;
        apri_valida(&mut i, &r.folder, &r.uid_validity).await.map(drop)
    }
    /// Puts a message back in the inbox as if it had just arrived. `None` if it's gone.
    /// `prima` gets the Message-ID in advance, so it isn't announced as new mail.
    pub async fn riemergi(&self, utente: &str, r: &Rif, da_leggere: bool, prima: impl FnOnce(&str)) -> Esito<Option<Riemerso>> {
        let mut i = self.presa(utente, &r.account_id).await?;
        if i.apri(&r.folder).await?.validita != r.uid_validity { return Ok(None) }
        let m = match uno(&mut i, r.uid, "UID FLAGS RFC822.SIZE BODY.PEEK[HEADER.FIELDS (FROM SUBJECT MESSAGE-ID)]").await { Ok(m) => m, Err(Errore::Assente(_)) => return Ok(None), Err(e) => return Err(e) };
        let x = msg::riepilogo(m.sezioni.first().map_or(&[][..], |b| b), None, 0, None);
        let id = x.filo.message_id;
        if let Some(id) = &id { prima(id) }
        let mut out = Riemerso { uid: None, validita: None, da: x.from.into_iter().next(), oggetto: x.subject };
        let nuovo = if m.misura as usize <= self.max_messaggio {
            let b = sezione(&mut i, r.uid, "[]").await?;
            let f: Vec<&str> = m.flag.iter().map(String::as_str).filter(|f| !(["\\deleted", "\\recent"].contains(f) || da_leggere && *f == "\\seen")).collect();
            let n = i.aggiungi("INBOX", &f.join(" "), Some(adesso()), &b).await?;
            i.elimina(&[r.uid]).await?;
            n
        } else {
            if da_leggere { i.segna(&[r.uid], false, "\\Seen").await? }
            i.sposta(&[r.uid], "INBOX").await?.map(|n| (n.0, n.1[0]))
        };
        (out.validita, out.uid) = match (nuovo, id) {
            (Some((v, u)), _) => (Some(v), Some(u)),
            (None, Some(id)) => { let a = i.apri("INBOX").await?; (Some(a.validita), per_id(&mut i, &id).await?) }
            _ => (None, None),
        };
        self.corregge(&r.account_id, &r.folder, &[r.uid], Cambio::Via);
        Ok(Some(out))
    }
    /// Marks as answered: if it fails it doesn't matter.
    pub async fn risposto(&self, utente: &str, r: &Rif) {
        if let Ok(mut i) = self.presa(utente, &r.account_id).await && apri_valida(&mut i, &r.folder, &r.uid_validity).await.is_ok() { let _ = i.segna(&[r.uid], true, "\\Answered").await; }
        // A search just made would still show it as before.
        blocca(&self.cercate).retain(|_, x| x.1 != r.account_id);
    }
    pub async fn aggiungi(&self, utente: &str, casella: &str, cartella: &str, crudo: &[u8], flag: &str) -> Esito<Option<(String, u32)>> {
        self.presa(utente, casella).await?.aggiungi(cartella, flag, None, crudo).await
    }
    /// Whether that folder already has a message with this Message-ID.
    pub async fn contiene(&self, utente: &str, casella: &str, cartella: &str, id: &str) -> Esito<bool> {
        let mut i = self.presa(utente, casella).await?;
        i.apri(cartella).await?;
        Ok(per_id(&mut i, id).await?.is_some())
    }
    pub async fn togli_bozza(&self, utente: &str, r: &Rif) -> Esito<()> {
        let mut i = self.presa(utente, &r.account_id).await?;
        if i.apri(&r.folder).await?.validita == r.uid_validity { i.elimina(&[r.uid]).await? }
        Ok(())
    }
    /// How many unread messages in the inbox, across all mailboxes. `None` if one doesn't answer.
    pub async fn da_leggere(&self, utente: &str) -> Option<u32> {
        let mut n = 0;
        for a in self.db.caselle(utente).ok()? {
            let mut i = self.presa(utente, &a.id).await.ok()?;
            i.apri("INBOX").await.ok()?;
            n += i.cerca(&[P::C("UNSEEN")], true).await.ok()?.len() as u32;
        }
        Some(n)
    }
    /// Which of these messages are still unread in the inbox.
    pub async fn ancora_da_leggere(&self, utente: &str, casella: &str, validita: &str, uids: &[u32]) -> Esito<HashSet<u32>> {
        let mut i = self.presa(utente, casella).await?;
        if uids.is_empty() || i.apri("INBOX").await?.validita != validita { return Ok(HashSet::new()) }
        Ok(i.prendi(&compatta(uids), "UID FLAGS", true).await?.into_iter().filter(|m| !m.flag.contains("\\seen")).map(|m| m.uid).collect())
    }
}

/// Lists have their own connection: opening a message doesn't wait for them to finish.
/// The machine has little to spare: seven tenths of its processors were busy in the last minute.
fn carico_alto() -> bool {
    let Some(n) = std::fs::read_to_string("/proc/loadavg").ok().and_then(|s| s.split(' ').next()?.parse::<f32>().ok()) else { return false };
    n > 0.7 * std::thread::available_parallelism().map_or(1.0, |n| n.get() as f32)
}
/// By mailbox, folder and UIDVALIDITY.
fn raggruppa(l: &[Legame]) -> HashMap<(String, String, String), Vec<u32>> {
    let mut o: HashMap<_, Vec<u32>> = HashMap::new();
    for x in l { o.entry((x.casella.clone(), x.cartella.clone(), x.validita.clone())).or_default().push(x.uid) }
    o
}
fn linea_elenco(casella: &str) -> String { format!("{casella}\0elenco") }
fn criterio_stella(i: &Imap, cartella: &str) -> &'static str { if cartella != "INBOX" && gmail_tutti(cartella) && i.sa("X-GM-EXT-1") { "FLAGGED X-GM-RAW \"-in:inbox -in:drafts\" " } else { "FLAGGED " } }
fn gmail_tutti(cartella: &str) -> bool { cartella.starts_with("[Gmail]/") || cartella.starts_with("[Google Mail]/") }
/// Lists and messages prepared ahead, and marking everything as read: long jobs nobody must queue behind.
fn linea_fondo(casella: &str) -> String { format!("{casella}\0fondo") }
/// Marking everything as read.
fn linea_letti(casella: &str) -> String { format!("{casella}\0letti") }
/// "mailbox.rs:123", for the log.
fn dove(l: &Location<'_>) -> String { format!("{}:{}", l.file().rsplit('/').next().unwrap_or(""), l.line()) }
fn linea_per(casella: &str, fondo: bool) -> String { if fondo { linea_fondo(casella) } else { linea_elenco(casella) } }
/// Jobs that can wait: rest of the conversations and folder counts.
fn linea_fili(casella: &str) -> String { format!("{casella}\0fili") }
fn chiave_ricerca(utente: &str, s: &[Sorgente], f: &Filtro) -> String { format!("{utente}\0{}\0{}\0{}", f.non_letti, f.testo.trim().to_lowercase(), s.iter().map(Sorgente::chiave).collect::<Vec<_>>().join("\0")) }
fn chiave_pronto(utente: &str, s: &[Sorgente], limite: usize, non_letti: bool) -> String { format!("{utente}\0{limite}\0{non_letti}\0{}", s.iter().map(Sorgente::chiave).collect::<Vec<_>>().join("\0")) }
fn uguali(a: &[Riepilogo], b: &[Riepilogo]) -> bool {
    let k = |r: &Riepilogo| (r.folder.clone(), r.uid, r.seen, r.flagged, r.answered);
    a.len() == b.len() && a.iter().map(k).eq(b.iter().map(k))
}
fn con_flag(r: &mut Riepilogo, f: &HashSet<String>) {
    (r.seen, r.flagged, r.answered, r.draft) = (f.contains("\\seen"), f.contains("\\flagged"), f.contains("\\answered"), f.contains("\\draft"));
}
/// Some servers refuse complicated searches: try simpler and simpler ones.
/// The folders searched for starred messages. Gmail's "All mail" has everything the labels have.
fn con_stelle(l: &[VoceLista]) -> Vec<String> {
    if let Some(t) = l.iter().find(|x| apribile(x) && uso_di(l, x) == Some(Uso::All) && gmail_tutti(&x.path)) { return vec!["INBOX".into(), t.path.clone()] }
    let mut v: Vec<(bool, &str)> = l.iter().filter(|x| apribile(x) && x.path != "INBOX" && sospetta(l, &x.path) != Some(true)).filter_map(|x| {
        let u = uso_di(l, x);
        (!matches!(u, Some(Uso::All | Uso::Flagged | Uso::Drafts))).then_some((u.is_none(), x.path.as_str()))
    }).collect();
    v.sort_unstable();
    std::iter::once("INBOX".to_string()).chain(v.into_iter().take(MAX_SCALDATE).map(|x| x.1.to_string())).collect()
}
async fn cerca_con_ripieghi(i: &mut Imap, f: &Filtro, stella: &str, sotto: Option<u32>) -> Esito<Vec<u32>> {
    let mut a = String::new();
    if let Some(b) = sotto { a += &format!("UID 1:{} ", b - 1) }
    if f.non_letti { a += "UNSEEN " }
    a += stella;
    if f.testo.is_empty() { return i.cerca(&[P::C(a.trim_end())], true).await }
    let d = crate::query::leggi(&f.testo);
    let gmail = i.sa("X-GM-EXT-1");
    if d.testo.is_empty() {
        let mut c = con_filtri(&a, &d, gmail, vec![]);
        c.pop();
        return i.cerca(&c, true).await;
    }
    let q = || P::S(&d.testo);
    let mut rifiuto = None;
    for c in [
        con_filtri(&a, &d, gmail, vec![P::C("OR OR SUBJECT "), q(), P::C(" FROM "), q(), P::C(" OR TO "), q(), P::C(" BODY "), q()]),
        con_filtri(&a, &d, gmail, vec![P::C("TEXT "), q()]),
        con_filtri(&a, &d, gmail, vec![P::C("SUBJECT "), q()]),
    ] {
        match i.cerca(&c, true).await { Err(e @ Errore::Server(_)) => rifiuto = Some(e), r => return r }
    }
    // All refused: saying "no results" would suggest the message doesn't exist.
    Err(rifiuto.unwrap_or_else(|| Errore::Server(tr!("ricerca rifiutata"))))
}
/// Filters first, then the free words, if any.
fn con_filtri<'a>(a: &'a str, d: &'a crate::query::Domanda, gmail: bool, poi: Vec<P<'a>>) -> Vec<P<'a>> { let mut c = vec![P::C(a)]; c.extend(d.criteri(gmail)); c.extend(poi); c }

#[cfg(test)]
mod prove {
    use super::*;
    fn p(s: usize, l: &[(u32, i64)], esaurita: bool) -> Pagina { Pagina { s, validita: "1".into(), voci: l.iter().map(|&(uid, arrivo)| Voce { s, uid, arrivo, flag: HashSet::new() }).collect(), esaurita, azzerata: false } }
    #[test]
    fn due_archivi_uno_solo_e_speciale() {
        let v = |p: &str, a: &[&str]| VoceLista { path: p.into(), delim: "/".into(), attr: a.iter().map(|x| x.to_string()).collect(), non_letti: None, totale: None };
        let l = [v("INBOX", &[]), v("Archivio", &[]), v("Archive", &["\\archive"]), v("Bozze", &[]), v("Drafts", &[])];
        assert_eq!(l.iter().map(|x| uso_di(&l, x)).collect::<Vec<_>>(), [Some(Uso::Inbox), None, Some(Uso::Archive), Some(Uso::Drafts), None]);
    }
    #[test]
    fn spam_e_cestino() {
        let v = |p: &str, a: &[&str]| VoceLista { path: p.into(), delim: "/".into(), attr: a.iter().map(|x| x.to_string()).collect(), non_letti: None, totale: None };
        let l = [v("INBOX", &[]), v("Roba", &["\\junk"]), v("INBOX/Spam", &[]), v("Trash", &[]), v("Trash/Vecchi", &[]), v("Trashy", &[]), v("Lavoro", &[])];
        for p in ["Roba", "INBOX/Spam", "Trash", "Trash/Vecchi"] { assert_eq!(sospetta(&l, p), Some(true), "{p}") }
        for p in ["INBOX", "Trashy", "Lavoro"] { assert_eq!(sospetta(&l, p), Some(false), "{p}") }
        assert_eq!(sospetta(&l, "Ignota"), None);
    }
    #[test]
    fn dove_cercare_le_stelle() {
        let v = |p: &str, a: &[&str]| VoceLista { path: p.into(), delim: "/".into(), attr: a.iter().map(|x| x.to_string()).collect(), non_letti: None, totale: None };
        let l = [v("INBOX", &[]), v("Lavoro", &[]), v("Trash", &[]), v("Trash/Vecchi", &[]), v("Junk", &["\\junk"]), v("Drafts", &[]), v("Sent", &[])];
        assert_eq!(con_stelle(&l), ["INBOX", "Sent", "Lavoro"]);
        // Gmail: labels would repeat the same messages.
        let g = [v("INBOX", &[]), v("Viaggi", &[]), v("[Gmail]/Tutti i messaggi", &["\\all"]), v("[Gmail]/Speciali", &["\\flagged"]), v("[Gmail]/Cestino", &["\\trash"])];
        assert_eq!(con_stelle(&g), ["INBOX", "[Gmail]/Tutti i messaggi"]);
    }
    #[test]
    fn unione() {
        let s = [Sorgente::nuova("a", "INBOX"), Sorgente::nuova("b", "INBOX")];
        let (v, c, altro) = fondi(vec![p(0, &[(9, 90), (8, 50)], true), p(1, &[(5, 70), (4, 60)], false)], &s, 3, &Cursore::new());
        assert_eq!(v.iter().map(|v| (v.s, v.uid)).collect::<Vec<_>>(), [(0, 9), (1, 5), (1, 4)]);
        assert_eq!((c["a\0INBOX"].before_uid, c["b\0INBOX"].before_uid, altro), (9, 4, true));
        let (_, c, altro) = fondi(vec![p(0, &[(8, 50)], true), p(1, &[], true)], &s, 3, &c);
        assert!(!altro && c["a\0INBOX"].done && c["b\0INBOX"].before_uid == 4);
        assert_eq!(leggi_cursore(Some(&scrivi_cursore(&c)))["a\0INBOX"].before_uid, 8);
        assert!(leggi_cursore(Some("!!")).is_empty());
    }
    #[test]
    fn fili() {
        let f = Filo { message_id: Some("<c@x>".into()), in_reply_to: Some("<b@x>".into()), references: vec!["<a@x>".into(), "<b@x>".into()] };
        assert_eq!(termini(&f), [(Campo::Riferimenti, "<a@x>".into()), (Campo::Id, "<a@x>".into()), (Campo::Risposta, "<c@x>".into()), (Campo::Id, "<b@x>".into())]);
        assert!(termini(&Filo { message_id: Some("<a b>".into()), ..Default::default() }).is_empty());
    }
}
