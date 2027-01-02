//! What works by itself: watches the inbox, alerts browsers and phones, sends waiting
//! mail and brings snoozed messages back.
use crate::{
    caldav::Calendars,
    compose,
    config::Config,
    crypto,
    db::{Database, Outgoing, Suspended},
    error::{AppError, Outcome},
    images::ImageStore,
    imap::Imap,
    language,
    mailbox::{Filter, ListSource, Mail, Turns},
    message as msg, openings,
    places::Places,
    push::{Delivery, MAX_CONTENT, Push},
    types::*,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    sync::{Notify, mpsc},
    task::AbortHandle,
    time::sleep,
};

mod awaited;
mod away;
mod browsers;
mod imported;
mod notices;
mod outbox;
mod snoozed;
#[cfg(test)]
mod tests;
mod watch;

use notices::*;

pub enum PushMessage {
    Event(Value),
    Close,
}
/// `device`: the PC or Android app, which gets alerts and not the other events. `reminders`: it said it can show
/// those of the appointments too.
struct Present {
    send: mpsc::Sender<PushMessage>,
    session: String,
    active: bool,
    device: bool,
    reminders: bool,
}
/// `app_only`: one message of a notification about several; browsers never saw it on its own.
struct Shown {
    mailbox: String,
    validity: String,
    uids: HashSet<u32>,
    expires: Instant,
    app_only: bool,
}

pub struct Hub {
    pub cfg: Config,
    pub db: Arc<Database>,
    pub mail: Arc<Mail>,
    pub images: ImageStore,
    pub push: Push,
    pub calendars: Calendars,
    pub places: Places,
    present: Mutex<HashMap<String, HashMap<u64, Present>>>,
    n: AtomicU64,
    guards: Mutex<HashMap<(String, String), AbortHandle>>,
    /// Notifications perhaps still visible on devices: user -> tag -> what they are about.
    shown: Mutex<HashMap<String, HashMap<String, Shown>>>,
    /// Latest alerts, for apps disconnected for a few minutes: user -> (number, content).
    recent: Mutex<HashMap<String, VecDeque<(i64, Value)>>>,
    /// Who has an app that shows reminders, also while it's disconnected for a moment.
    reminder_apps: Mutex<HashSet<String>>,
    /// Messages we put back in the inbox: not new mail.
    resurfaced: Mutex<HashMap<(String, String), Instant>>,
    imported: Mutex<HashMap<String, imported::Imported>>,
    retry: Mutex<HashMap<String, (i64, i64)>>,
    to_prepare: Mutex<HashSet<String>>,
    /// Held while a user's lists are being prepared, so the same ones are never read twice at the same time.
    preparing: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    to_warm: Mutex<HashSet<String>>,
    checks: Mutex<HashSet<(String, String)>>,
    rechecks: Mutex<HashSet<(String, String)>>,
    wake_outbox: Notify,
    wake_snoozes: Notify,
    wake_awaited: Notify,
    sends: Arc<tokio::sync::Semaphore>,
    attempt: std::sync::atomic::AtomicBool,
}

/// Message waiting to leave (encrypted in the store). `raw` still contains the Bcc.
#[derive(Serialize, Deserialize)]
pub struct Envelope {
    #[serde(rename = "crudo")]
    pub raw: String,
    pub answering: Option<Ref>,
    /// Name of the assistant that wrote it, if it wasn't the user.
    #[serde(default)]
    #[serde(rename = "assistente")]
    pub assistant: Option<String>,
}

#[derive(Default)]
struct News {
    uid: Option<u32>,
    validity: String,
    from: Option<MailAddress>,
    subject: String,
    preview: String,
    code: Option<String>,
}

/// How often everything is prepared again.
const ROUND: Duration = Duration::from_secs(10 * 60);
const NOTICE_LIFETIME: u32 = 24 * 3600;
const MAX_ATTEMPTS: u32 = 8;
/// Messages leaving at the same time: each sits in memory with its attachments.
const PARALLEL_SENDS: u32 = 4;
const MARK_VALID: Duration = Duration::from_secs(600);
const MAX_RECENT: usize = 50;
/// Characters of the message in a notification: phones show them all when it's opened out.
const PREVIEW: usize = 500;
/// More messages than these arriving together stay one notification in the apps too.
const MAX_SINGLE: usize = 15;
const MAX_DEVICES: usize = 20;
pub const MAX_FUTURE: i64 = 5 * 366 * 86_400_000;

fn b<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
/// Memory in use, as the system counts it.
fn memory_mb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find_map(|l| l.strip_prefix("VmRSS:")?.split_whitespace().next()?.parse::<u64>().ok()))
        .unwrap_or(0)
        / 1024
}
/// Future time in ISO format, no more than five years ahead.
pub fn future_time(s: &str) -> Outcome<i64> {
    let t = from_iso(s).ok_or_else(|| AppError::Data(tr!("Data e ora non valide")))?;
    if t <= right_now() {
        return Err(AppError::Data(tr!("Scegli un momento futuro")));
    }
    if t - right_now() > MAX_FUTURE {
        return Err(AppError::Data(tr!("Al massimo cinque anni")));
    }
    Ok(t)
}

impl Hub {
    pub fn new(cfg: Config) -> Outcome<Arc<Self>> {
        let keys = Arc::new(crypto::Keys::new(&cfg.key));
        let db = Database::open(&cfg.data.join("posta.db"), keys.clone())?;
        db.enable(cfg.oauth.clone())?;
        let db = Arc::new(db);
        // Older versions kept a copy of the mail here.
        crate::cache::Cache::erase(&cfg.data.join("mail.db"));
        let file = cfg.data.join("cache.db");
        let cache = if cfg.cache_mb == 0 {
            crate::cache::Cache::erase(&file);
            None
        } else {
            crate::cache::Cache::open(&file, &keys, cfg.cache_mb)
                .map_err(|e| tracing::warn!(error = %e, "cache delle mail spenta"))
                .ok()
                .map(Arc::new)
        };
        let mut mail = Mail::new(db.clone(), cfg.internal_hosts, cfg.max_message, openings::prefix(&cfg.base));
        mail.cache = cache.clone();
        mail.turns = Turns::new(cfg.background_mailboxes);
        let mut images = ImageStore::new(
            cfg.fake_images.clone(),
            crate::icons::Icons::open(&cfg.data.join("icone.db"), &keys)
                .map_err(|e| tracing::warn!(error = %e, "icone non salvate su disco"))
                .ok(),
        );
        images.cache = cache;
        let c = Arc::new(Hub {
            mail: Arc::new(mail),
            images,
            places: Places::new(&cfg),
            calendars: Calendars::fresh(db.clone(), cfg.internal_hosts),
            push: Push::new(&keys.vapid, cfg.vapid_contact.clone(), cfg.fake_push.clone())?,
            db,
            cfg,
            present: Default::default(),
            n: AtomicU64::new(1),
            guards: Default::default(),
            shown: Default::default(),
            recent: Default::default(),
            reminder_apps: Default::default(),
            resurfaced: Default::default(),
            imported: Default::default(),
            retry: Default::default(),
            to_prepare: Default::default(),
            preparing: Default::default(),
            to_warm: Default::default(),
            checks: Default::default(),
            rechecks: Default::default(),
            attempt: Default::default(),
            wake_outbox: Notify::new(),
            sends: Arc::new(tokio::sync::Semaphore::new(PARALLEL_SENDS as usize)),
            wake_snoozes: Notify::new(),
            wake_awaited: Notify::new(),
        });
        let w = Arc::downgrade(&c);
        let _ = c.mail.notice.set(Box::new(move |u| {
            if let Some(c) = w.upgrade() {
                c.event(u, json!({"type": "threads"}))
            }
        }));
        Ok(c)
    }
    /// A mark left in the data folder by whoever updates. Valid for a few minutes: forgotten there it must not stop Posta.
    fn marker(&self, name: &str) -> bool {
        let f = self.cfg.data.join(name);
        let Ok(m) = std::fs::metadata(&f) else { return false };
        let fresh = m.modified().ok().and_then(|t| t.elapsed().ok()).is_none_or(|e| e < MARK_VALID);
        if !fresh {
            let _ = std::fs::remove_file(&f);
        }
        fresh
    }
    /// Version just installed and not yet confirmed: if it fails the previous data comes back, so meanwhile it doesn't send
    /// or accept requests, which would otherwise be lost or leave twice.
    pub fn on_trial(&self) -> bool {
        self.attempt.load(Ordering::Relaxed)
    }
    pub fn start_up(self: &Arc<Self>) -> Outcome<()> {
        if !self.marker("in-prova") {
            return self.work_on();
        }
        self.attempt.store(true, Ordering::Relaxed);
        tracing::info!("versione in prova: si comincia a lavorare quando è confermata");
        let c = self.clone();
        tokio::spawn(async move {
            while c.marker("in-prova") {
                sleep(Duration::from_millis(300)).await
            }
            if let Err(e) = c.work_on() {
                tracing::error!(error = %e, "avvio non riuscito");
                std::process::exit(1)
            }
            c.attempt.store(false, Ordering::Relaxed);
            tracing::info!("versione confermata");
        });
        Ok(())
    }
    fn work_on(self: &Arc<Self>) -> Outcome<()> {
        if self.marker("tornata-indietro") {
            let n = self.db.outgoing_after_return(
                || tr!("Un aggiornamento di Posta è stato annullato mentre questo messaggio partiva."),
                false,
            )?;
            if n > 0 {
                tracing::warn!(n, "invii da controllare dopo il ritorno alla versione di prima")
            }
            let _ = std::fs::remove_file(self.cfg.data.join("tornata-indietro"));
        }
        let n = self.db.outgoing_interrupted()?;
        if n > 0 {
            tracing::warn!(n, "invii interrotti dall'ultimo arresto: vanno controllati a mano")
        }
        for u in self.db.users_with_push()? {
            self.guards(&u)
        }
        let c = self.clone();
        tokio::spawn(async move {
            loop {
                c.outbox_round().await
            }
        });
        let c = self.clone();
        tokio::spawn(async move {
            loop {
                c.snooze_round().await
            }
        });
        let c = self.clone();
        tokio::spawn(async move {
            loop {
                c.awaited_round().await
            }
        });
        tokio::spawn(self.mail.clone().ready_lists());
        tokio::spawn(self.clone().version_round());
        tokio::spawn(self.clone().reminder_round());
        // Lists, folders, tracked messages and calendar are ready before the click, even when no mail comes in.
        let c = self.clone();
        tokio::spawn(async move {
            sleep(Duration::from_secs(60)).await;
            loop {
                let mut l: Vec<String> = c.db.all_mailboxes().unwrap_or_default().into_iter().map(|(u, _)| u).collect();
                l.dedup();
                for u in l {
                    c.prepare(&u);
                    if let Err(e) = c.away_round(&u).await {
                        tracing::info!(error = %e, "risposta automatica non preparata")
                    }
                    if let Err(e) = c.mail.complete_tracked(&u).await {
                        tracing::info!(error = %e, "pixel non preparati")
                    }
                    c.calendars.go_over(&u).await;
                    // One user alone must not push everybody else's mail out of the shared room.
                    if let Ok(crate::users::Quotas { cache: Some(mb @ 1..), .. }) = c.db.quotas(&u) {
                        c.mail.thin_out(&u, mb)
                    }
                }
                sleep(ROUND).await;
            }
        });
        // Categories: what arrived, what changed, and a bit more of the old mail at every round.
        let c = self.clone();
        tokio::spawn(async move {
            sleep(Duration::from_secs(c.cfg.categories_after)).await;
            loop {
                let l = c.db.all_mailboxes().unwrap_or_default();
                c.mail.update_topics(&l, Duration::from_secs(if c.cfg.categories_after < 90 { 0 } else { 60 })).await;
                sleep(ROUND).await;
            }
        });
        // The lists of the antivirus. Not right away: whoever restarts wants their mail first.
        if self.cfg.virus {
            let e = crate::virus::Lists::of_server(&self.cfg);
            let at_once = self.cfg.fake_rules.is_some();
            tokio::spawn(async move {
                if !at_once {
                    sleep(Duration::from_secs(300)).await
                }
                loop {
                    e.update().await;
                    sleep(Duration::from_secs(6 * 3600)).await
                }
            });
        }
        // How it is doing, every five minutes: without this a slow hour leaves no trace of why.
        let c = self.clone();
        tokio::spawn(async move {
            loop {
                sleep(Duration::from_secs(300)).await;
                let ((opened, in_use), memory_mb) = (c.mail.hyperlinks(), memory_mb());
                let (pages, app) = b(&c.present)
                    .values()
                    .flat_map(|l| l.values())
                    .fold((0, 0), |(p, a), x| if x.device { (p, a + 1) } else { (p + 1, a) });
                tracing::info!(memory_mb, hyperlinks = opened, in_use, pages, app, "stato");
            }
        });
        let c = self.clone();
        tokio::spawn(async move {
            loop {
                sleep(Duration::from_secs(60)).await;
                c.mail.close_idle(Duration::from_secs(20 * 60)).await
            }
        });
        Ok(())
    }
}
