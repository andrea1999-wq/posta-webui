//! Everything done on a mailbox: folders, unified lists, conversations, reading, actions.
//! Each mailbox has a single connection, reused and closed when nobody uses it.
//! List rows stay in memory, with the few messages most likely to be opened (see habits.rs); on disk, encrypted, what was just opened or arrived (see cache.rs).
use crate::{
    db::Database,
    error::{AppError, Outcome},
    images::ImageStore,
    imap::{FolderMark, Imap, ListedFolder, Open, P, Taken, values::compact_set},
    links::Link,
    message::{self as msg, Part, Read},
    sanitize::{Sources, clean_apart},
    types::*,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use futures::{StreamExt, stream::FuturesUnordered};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    ops::{Deref, DerefMut},
    panic::Location,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
use tokio::{
    sync::{Mutex as MutexA, OnceCell, OwnedMutexGuard, broadcast, oneshot},
    time::timeout,
};

/// Servers close idle connections whenever they like: readers retry once with a new one.
/// Only if it dropped right away: a server that doesn't answer shouldn't be waited for twice.
macro_rules! retry {
    ($e:expr) => {{
        let now = Instant::now();
        match $e {
            Err(AppError::Network(_)) if now.elapsed() < Duration::from_secs(5) => $e,
            r => r,
        }
    }};
}

mod actions;
mod answers;
mod background;
mod by_date;
mod folders;
mod kept;
mod lines;
mod list;
mod pages;
mod reading;
mod rows;
mod search;
#[cfg(test)]
mod tests;
mod threads;
mod turns;

pub use answers::answers;
use folders::*;
pub use folders::{can_open, folder_for, use_of, use_of_name};
use kept::*;
use lines::*;
pub use reading::*;
use rows::*;
use search::*;
pub use threads::*;
pub use turns::Turns;

type SharedLine = MutexA<Option<(Imap, Instant)>>;
#[derive(Default)]
struct Line {
    imap: Arc<SharedLine>,
    /** When they were asked for, not when they came. */
    folders: Mutex<Option<(Instant, Arc<Vec<ListedFolder>>)>>,
    /** The last time something changed in the mailbox, as far as we know. */
    changed: Mutex<Option<Instant>>,
    /** Which line of code is using it, and since when: the log names it to whoever had to wait. */
    keeps: Mutex<Option<(&'static Location<'static>, Instant)>>,
}

/// Connection in use. If a command was left halfway, it's thrown away on release.
pub struct Lease {
    g: OwnedMutexGuard<Option<(Imap, Instant)>>,
    line: Arc<Line>,
    mailbox: String,
}
impl Deref for Lease {
    type Target = Imap;
    fn deref(&self) -> &Imap {
        &self.g.as_ref().expect("collegata").0
    }
}
impl DerefMut for Lease {
    fn deref_mut(&mut self) -> &mut Imap {
        &mut self.g.as_mut().expect("collegata").0
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        if let Some((who, from)) = lock(&self.line.keeps).take()
            && from.elapsed() > KEPT
        {
            tracing::info!(mailbox = self.mailbox, who = %target(who), ms = from.elapsed().as_millis() as u64, "collegamento tenuto a lungo")
        }
        match self.g.as_mut() {
            Some((i, t)) if i.is_usable() => *t = Instant::now(),
            _ => *self.g = None,
        }
    }
}

/// Where a list comes from. `star`: only the starred messages of that folder.
#[derive(Clone, Debug, PartialEq)]
pub struct ListSource {
    pub mailbox: String,
    pub folder: String,
    pub star: bool,
}
impl ListSource {
    pub fn new(mailbox: impl Into<String>, folder: impl Into<String>) -> Self {
        ListSource { mailbox: mailbox.into(), folder: folder.into(), star: false }
    }
    fn key(&self) -> String {
        format!("{}\0{}{}", self.mailbox, self.folder, if self.star { "\0*" } else { "" })
    }
}
#[derive(Clone, Default)]
pub struct Filter {
    pub text: String,
    pub unread_count: bool,
    /** First page to keep ready even when requested without conversations (see `warm_up`). */
    pub keep: bool,
    /** Read ahead (see `bring_forward`): nobody is looking at it yet. */
    pub advance: bool,
    /** Nobody is waiting: the mailboxes take turns (see `turns.rs`). */
    pub in_turns: bool,
}
impl Filter {
    /// Nobody is waiting for it.
    fn at_bottom(&self) -> bool {
        self.keep || self.advance
    }
}

#[derive(Clone)]
struct Entry {
    s: usize,
    uid: u32,
    arrival: i64,
    flag: HashSet<String>,
}
#[derive(Clone)]
struct Page {
    s: usize,
    validity: String,
    items: Vec<Entry>,
    exhausted: bool,
    reset: bool,
    /** Listed by date: see `Mail::by_date`. */
    by_date: bool,
}
/// UIDVALIDITY of a folder listed by date, and its messages from the oldest: (arrival, UID).
type Date = (String, Vec<(i64, u32)>);

const MAX_CONNECTED: usize = 200;
/// How long the list waits for the rest of the conversations. If it takes longer it comes later, with a notice to the page.
const CONNECTED_WAIT: Duration = Duration::from_millis(700);
/// How long that search may last overall; it has its own connection and blocks nobody.
const CONNECTED_TIME: Duration = Duration::from_secs(90);
/// After a failed search the server is left alone for a while.
const REST: Duration = Duration::from_secs(10 * 60);
const MAX_QUEUE: usize = 3;
/// How long ready mailboxes wait for the others, for each of the two steps (index and rows).
const PATIENCE: Duration = Duration::from_millis(1500);
/// Past this time the log says which mailbox, and what, slowed things down.
const SLOW: Duration = Duration::from_millis(1500);
/// Whoever keeps a connection longer than this is named in the log.
const KEPT: Duration = Duration::from_secs(4);
/// Searching: how long the first results wait for the other mailboxes, and how long what a mailbox found stays good.
const SEARCH_PATIENCE: Duration = Duration::from_millis(400);
/// How long a message seen on a list counts as still there, and how many are remembered.
/// Mail kept as soon as it arrives: how old at most, and how much of it at a time.
const RECENT: i64 = 86_400_000;
const MAX_RECENT: usize = 40;
/// How many messages are remembered as already having their pictures here.
const MAX_READY: usize = 2000;
const VIEW: Duration = Duration::from_secs(15 * 60);
const MAX_VIEWS: usize = 4000;
/// Rows kept of a search, and how long one waits for its slower mailboxes.
const KEPT_SEARCH: usize = 60;
const HALF_DONE_SEARCH: Duration = Duration::from_secs(180);
const MAX_GONE: usize = 5000;
const SEARCH_ROWS: usize = 40;
const SEARCHED: Duration = Duration::from_secs(30);
const MAX_KNOWN: usize = 4000;
const MAX_PREPARED: usize = 400;
/// The name used to request the sent mail of all mailboxes together.
pub const SENT: &str = "\\Sent";
pub const SPAM: &str = "\\Junk";
pub const TRASH: &str = "\\Trash";
pub const DRAFTS: &str = "\\Drafts";
/// Starred messages, whatever folder they are in.
pub const STARS: &str = "\\Flagged";
/// How many rows of the unified inbox survive a restart.
const SAVED_ROWS: usize = 30;
/// How many folders per mailbox are prepared, and after how long they're redone.
/// Prepared lists older than this are read again at the next round, which comes every ten minutes.
const REFRESH_AFTER: Duration = Duration::from_secs(8 * 60);
/// How old the folder counts may be to decide what is worth reading again.
const COUNTS_GOOD: Duration = Duration::from_secs(20);
/// A list whose folders haven't changed isn't read again, but not forever: servers make mistakes too.
const UNCHANGED_GOOD: Duration = Duration::from_secs(60 * 60);
/// The same, for how many starred messages are unread.
const STARRED_GOOD: Duration = Duration::from_secs(10 * 60);
const SEARCH_SENT: Duration = Duration::from_secs(8);
const MAX_WARMED: usize = 25;
const STILL_WARM: Duration = Duration::from_secs(10 * 60);
const MAX_SUMMARIES: usize = 8000;
/// Sorting the mail into categories: how many messages of a folder at most, how many are looked at when little time has
/// passed since they all were, and how long that is good for.
const MAX_LINKS: u32 = 20_000;
const RECENT_LINKS: u32 = 300;
const GOOD_LINKS: Duration = Duration::from_secs(3 * 3600);
/// How long a mailbox may take at each round: with a lot of old mail the rest comes at the next ones.
const LINKS_TURN: Duration = Duration::from_secs(4 * 60);
/// Messages read together: a few hundred KB.
const LINKS_TOGETHER: usize = 50;

type Index = HashMap<(String, String), (String, HashMap<SearchTerm, (u32, Vec<u32>)>)>;

/// First page of a list as it was last time, to show right away while the real one is requested.
struct Ready {
    when: Instant,
    unread_count: bool,
    list_sources: Vec<ListSource>,
    messages: Vec<Row>,
    cursor: Option<String>,
    /** The state its folders were in, and when it was read from them. */
    read_at: Option<(Instant, Vec<FolderMark>)>,
}
/// (mailbox, folder) -> when they were counted, the folder's mark at that time, and how many starred messages are unread.
type StarredCounts = HashMap<(String, String), (Instant, FolderMark, usize)>;
/// (mailbox, listed folder) -> messages of the same conversations, with last time's flags.
type Known = HashMap<(String, String), HashMap<(String, u32), Row>>;
type Notice = Box<dyn Fn(&str) + Send + Sync>;
/// What happened to some messages, to correct what is kept in memory.
#[derive(Clone, Copy)]
enum Change {
    Read(bool),
    Star(bool),
    Removed,
}

pub struct Mail {
    pub db: Arc<Database>,
    pub internal: bool,
    max_message: usize,
    /** See `Sources::ours`. */
    ours: String,
    lines: Mutex<HashMap<String, Arc<Line>>>,
    memories: Mutex<KnownRows>,
    index: Mutex<Index>,
    known: Mutex<Known>,
    queued: Mutex<HashMap<String, usize>>,
    resting: Mutex<HashMap<String, Instant>>,
    prepared: Mutex<HashMap<String, Ready>>,
    starred: Mutex<StarredCounts>,
    /// Next pages already read ahead, and when.
    anticipate: Mutex<HashMap<String, Instant>>,
    /// Pages requested but still queued for the connection: whoever asks for the same thing waits for that one.
    in_line: Mutex<HashMap<String, broadcast::Sender<Page>>>,
    /// What each mailbox found for a search, or is still looking for: the next request joins it instead of starting over.
    searched: Mutex<HashMap<String, (Instant, String, Arc<OnceCell<Page>>)>>,
    /// Called when the rest of the conversations arrives after the list.
    pub notice: OnceLock<Notice>,
    pub subscriptions: crate::subscriptions::Subscriptions,
    /// Messages downloaded before anyone opens them.
    stock: Mutex<crate::habits::Stock>,
    /// Mailboxes being marked as read right now, and how many times.
    marking: Mutex<HashMap<String, usize>>,
    /// The unified inbox as last written to the store, per user: written again only when different.
    saved: Mutex<HashMap<String, String>>,
    /// Shared by all the lists read while nobody is waiting.
    pub(crate) turns: Turns,
    /// Opened or just arrived, on disk.
    pub(crate) cache: Option<Arc<crate::cache::Cache>>,
    /// Seen on a list a moment ago: when, read, starred and arrival. Enough to open it without asking whether it still exists.
    /// Their pictures were already downloaded ahead.
    ready: Mutex<HashSet<crate::habits::MessageKey>>,
    /// Searches still going, with what they found so far.
    half_done: Mutex<HashMap<String, (Instant, Vec<Value>)>>,
    /// Mailbox, folder and UID of what was deleted or moved from here: searches kept on disk don't know.
    gone: Mutex<HashSet<(String, String, u32)>>,
    views: Mutex<HashMap<crate::habits::MessageKey, (Instant, bool, bool, i64)>>,
    /// The last time someone asked for something.
    used: Mutex<Option<Instant>>,
    pub topics: Arc<crate::topics::Topics>,
    /// When each folder was last gone through from top to bottom, to sort its mail.
    gone_over: Mutex<HashMap<(String, String), Instant>>,
    /// For the folders listed by date.
    dates: Mutex<HashMap<(String, String), Date>>,
}

fn mark_slow(s: &ListSource, phase: &str, now: Instant) {
    let t = now.elapsed();
    if t > SLOW {
        tracing::info!(mailbox = s.mailbox, phase, ms = t.as_millis() as u64, "casella lenta")
    }
}
/// Results of the jobs, one per source, and the late sources. With a patience, when it runs out we go on if there's already
/// something good to show and none of those to wait for is missing. Late ones finish on their own:
/// what they read stays in memory for next time.
async fn collect_all<T: Send + 'static>(
    jobs: Vec<(usize, bool, tokio::task::JoinHandle<Outcome<T>>)>,
    patience: Option<Duration>,
    good: impl Fn(&T) -> bool,
) -> (Vec<(usize, Outcome<T>)>, Vec<usize>) {
    let end = patience.map(|p| tokio::time::Instant::now() + p);
    let mut are_missing: HashMap<usize, bool> = jobs.iter().map(|l| (l.0, l.1)).collect();
    let mut l: FuturesUnordered<_> = jobs
        .into_iter()
        .map(|(n, _, h)| async move { (n, h.await.unwrap_or_else(|e| Err(AppError::Internal(e.to_string())))) })
        .collect();
    let (mut outcomes, mut something) = (vec![], false);
    while !are_missing.is_empty() {
        let free_up = something && !are_missing.values().any(|to_await| *to_await);
        let r = match end {
            Some(f) if free_up => match tokio::time::timeout_at(f, l.next()).await {
                Ok(r) => r,
                Err(_) => break,
            },
            _ => l.next().await,
        };
        let Some((n, e)) = r else { break };
        are_missing.remove(&n);
        something |= e.as_ref().is_ok_and(&good);
        outcomes.push((n, e));
    }
    (outcomes, are_missing.into_keys().collect())
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Mail {
    pub fn new(db: Arc<Database>, internal: bool, max_message: usize, ours: String) -> Self {
        Mail {
            used: Default::default(),
            starred: Default::default(),
            dates: Default::default(),
            topics: Default::default(),
            cache: None,
            turns: Turns::new(0),
            views: Default::default(),
            ready: Default::default(),
            half_done: Default::default(),
            gone: Default::default(),
            gone_over: Default::default(),
            db,
            internal,
            max_message,
            ours,
            lines: Default::default(),
            memories: Default::default(),
            index: Default::default(),
            known: Default::default(),
            queued: Default::default(),
            resting: Default::default(),
            prepared: Default::default(),
            anticipate: Default::default(),
            in_line: Default::default(),
            searched: Default::default(),
            notice: OnceLock::new(),
            subscriptions: Default::default(),
            stock: Default::default(),
            marking: Default::default(),
            saved: Default::default(),
        }
    }
}
