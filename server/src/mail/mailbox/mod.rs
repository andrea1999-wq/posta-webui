//! Everything done on a mailbox: folders, unified lists, conversations, reading, actions.
//! Each mailbox has a single connection, reused and closed when nobody uses it.
//! List rows stay in memory, with the few messages most likely to be opened (see habits.rs); on disk, encrypted, what was just opened or arrived (see cache.rs).
use crate::{db::Archivio, error::{Errore, Esito}, imap::{Aperta, Imap, P, Preso, VoceLista, values::compatta}, images::Immagini, links::Legame, message::{self as msg, Letto, Parte}, sanitize::{Fonti, pulisci_a_parte}, types::*};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use futures::{StreamExt, stream::FuturesUnordered};
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, ops::{Deref, DerefMut}, panic::Location, sync::{Arc, Mutex, OnceLock}, time::{Duration, Instant}};
use tokio::{sync::{Mutex as MutexA, broadcast, OnceCell, OwnedMutexGuard, oneshot}, time::timeout};

/// Servers close idle connections whenever they like: readers retry once with a new one.
/// Only if it dropped right away: a server that doesn't answer shouldn't be waited for twice.
macro_rules! riprova {
    ($e:expr) => {{
        let ora = Instant::now();
        match $e { Err(Errore::Rete(_)) if ora.elapsed() < Duration::from_secs(5) => $e, r => r }
    }};
}

mod threads;
mod folders;
mod lines;
mod kept;
mod background;
mod pages;
mod by_date;
mod search;
mod list;
mod reading;
mod actions;
mod answers;
#[cfg(test)]
mod tests;

pub use threads::*;
use folders::*;
pub use folders::{apribile, cartella_per, uso_del_nome, uso_di};
use lines::*;
use kept::*;
use search::*;
pub use reading::*;
pub use answers::answers;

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
struct Pagina { s: usize, validita: String, voci: Vec<Voce>, esaurita: bool, azzerata: bool, /** Listed by date: see `Posta::per_data`. */ per_data: bool }
/// UIDVALIDITY of a folder listed by date, and its messages from the oldest: (arrival, UID).
type Date = (String, Vec<(i64, u32)>);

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
    /// For the folders listed by date.
    date: Mutex<HashMap<(String, String), Date>>,
}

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

impl Posta {
    pub fn nuova(db: Arc<Archivio>, interni: bool, max_messaggio: usize, nostre: String) -> Self {
        Posta { usata: Default::default(), date: Default::default(), argomenti: Default::default(), cache: None, viste: Default::default(), pronte: Default::default(), a_meta: Default::default(), andati: Default::default(), ripassate: Default::default(), db, interni, max_messaggio, nostre, linee: Default::default(), ricordi: Default::default(), indice: Default::default(), noti: Default::default(), in_coda: Default::default(), riposo: Default::default(), pronti: Default::default(), anticipate: Default::default(), in_fila: Default::default(), cercate: Default::default(), avviso: OnceLock::new(), iscrizioni: Default::default(), scorta: Default::default(), segnando: Default::default(), salvati: Default::default() }
    }
}
