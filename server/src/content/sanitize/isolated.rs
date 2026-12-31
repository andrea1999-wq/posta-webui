//! The separate process that reads what strangers wrote.
//!
//! Reading hostile HTML can cost minutes of computation or exhaust the stack, and no list of tricks is complete.
//! So every message is read by a process of its own, without keys in the environment, without files or network and
//! with limits on time and memory: if it hangs or crashes, the server doesn't notice.
//!
//! Starting such a process from nothing costs far more than the message itself: a large program to load and dozens of
//! expressions to compile. So one process, the *nursery*, does all that once and then waits. For each job it splits in
//! two (`fork`): the copy shuts itself in, reads its one job, answers and ends. The nursery itself never reads anything
//! a stranger wrote: it only receives the channel of the job and hands it to the copy.
use super::*;
use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, SendAncillaryBuffer, SendAncillaryMessage, SendFlags,
    recvmsg, sendmsg,
};
use std::{
    fs::File,
    io::{self, IoSlice, IoSliceMut, Read, Write},
    mem::MaybeUninit,
    os::{
        fd::{AsFd, FromRawFd, OwnedFd},
        unix::net::UnixStream,
    },
    process::Stdio,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::{Child, Command},
    sync::Semaphore,
};

/// How long one job may take.
const JOB_TIME: Duration = Duration::from_secs(10);
/// Address space of the process that reads one message.
const JOB_MEMORY: u64 = 384 * 1024 * 1024;
/// How many messages are read at the same moment.
const PARALLEL_JOBS: usize = 2;
/// After this many jobs the nursery is replaced: a new one has everything at different addresses.
const NURSERY_JOBS: usize = 500;

#[derive(Serialize, Deserialize)]
pub enum Job<'a> {
    Incoming {
        #[serde(borrow)]
        html: Cow<'a, str>,
        sources: Cow<'a, Sources>,
    },
    Outgoing {
        #[serde(borrow)]
        html: Cow<'a, str>,
    },
    /// A file that may be an electronic invoice, in base64.
    Invoices {
        #[serde(borrow)]
        data: Cow<'a, str>,
    },
}

// ---- in the server -------------------------------------------------------------------------------

struct Nursery {
    process: Mutex<Child>,
    control: UnixStream,
    jobs: AtomicUsize,
}

impl Nursery {
    fn start() -> io::Result<Self> {
        let (control, theirs) = UnixStream::pair()?;
        // /proc/self/exe stays valid even if the program is updated while running.
        let process = Command::new("/proc/self/exe")
            .arg("pulisci")
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::from(OwnedFd::from(theirs)))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        Ok(Nursery { process: Mutex::new(process), control, jobs: AtomicUsize::new(0) })
    }

    /// Asks for a new copy of the process. What is written on the result is read by that copy and by nobody else.
    fn open_job(&self) -> io::Result<tokio::net::UnixStream> {
        let (ours, theirs) = UnixStream::pair()?;
        let descriptors = [theirs.as_fd()];
        let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut attached = SendAncillaryBuffer::new(&mut space);
        attached.push(SendAncillaryMessage::ScmRights(&descriptors));
        sendmsg(&self.control, &[IoSlice::new(b"j")], &mut attached, SendFlags::NOSIGNAL)?;
        ours.set_nonblocking(true)?;
        self.jobs.fetch_add(1, Ordering::Relaxed);
        tokio::net::UnixStream::from_std(ours)
    }

    fn is_usable(&self) -> bool {
        let running = matches!(lock(&self.process).try_wait(), Ok(None));
        running && self.jobs.load(Ordering::Relaxed) < NURSERY_JOBS
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The one in use. A replaced one sees its control channel close after the last job that was using it, and ends.
static NURSERY: Mutex<Option<Arc<Nursery>>> = Mutex::new(None);

fn current_nursery() -> io::Result<Arc<Nursery>> {
    let mut slot = lock(&NURSERY);
    if let Some(nursery) = slot.as_ref().filter(|n| n.is_usable()) {
        return Ok(nursery.clone());
    }
    let nursery = Arc::new(Nursery::start()?);
    *slot = Some(nursery.clone());
    Ok(nursery)
}

fn discard(nursery: &Arc<Nursery>) {
    lock(&NURSERY).take_if(|current| Arc::ptr_eq(current, nursery));
}

/// Sends the job and collects the answer. An empty answer means that nobody ever began reading it.
async fn exchange(nursery: &Nursery, job: &[u8]) -> io::Result<Vec<u8>> {
    let mut channel = match nursery.open_job() {
        Err(e) if matches!(e.kind(), io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset) => return Ok(vec![]),
        other => other?,
    };
    let (mut input, mut output) = channel.split();
    let mut answer = vec![];
    let send = async {
        output.write_all(job).await?;
        output.shutdown().await
    };
    let (sent, received) = tokio::join!(send, input.read_to_end(&mut answer));
    if answer.is_empty() {
        return Ok(answer);
    }
    sent?;
    received?;
    Ok(answer)
}

async fn run<T: DeserializeOwned>(job: &Job<'_>) -> Outcome<T> {
    static SLOTS: Semaphore = Semaphore::const_new(PARALLEL_JOBS);
    let failed = |e: &dyn std::fmt::Display| AppError::Internal(format!("pulizia del messaggio: {e}"));
    let job = serde_json::to_vec(job).map_err(|e| failed(&e))?;
    let _slot = SLOTS.acquire().await;
    // The system may have stopped the nursery to make room: then the job was never read, and a new one gets it. A job
    // that was read isn't tried again, because each attempt may take up all the time allowed.
    for _ in 0..2 {
        let nursery = current_nursery().map_err(|e| failed(&e))?;
        match tokio::time::timeout(JOB_TIME, exchange(&nursery, &job)).await {
            Ok(Ok(answer)) if !answer.is_empty() => return serde_json::from_slice(&answer).map_err(|e| failed(&e)),
            Ok(Ok(_)) => discard(&nursery),
            Ok(Err(e)) => return Err(failed(&e)),
            Err(_) => {
                // Its copy is still busy with it, up to the limit on computing time: the next jobs start from a new nursery.
                discard(&nursery);
                return Err(failed(&"tempo scaduto"));
            }
        }
    }
    Err(failed(&"il processo isolato non risponde"))
}

/// `None` if the message is built so that it can't be read.
pub async fn clean_apart(html: &str, sources: &Sources) -> Option<Cleaned> {
    run(&Job::Incoming { html: html.into(), sources: Cow::Borrowed(sources) })
        .await
        .inspect_err(|e| tracing::warn!(error = %e, "messaggio non mostrato"))
        .ok()
}

/// The invoices written in a file; none if it isn't an invoice, or if it can't be read within the limits.
pub async fn invoices_apart(b: &[u8]) -> Vec<crate::invoices::Invoice> {
    run(&Job::Invoices { data: crypto::b64(b).into() })
        .await
        .inspect_err(|e| tracing::warn!(error = %e, "fattura non letta"))
        .unwrap_or_default()
}

/// Cleaned HTML and plain text version of what is about to leave.
pub async fn outgoing_apart(html: &str) -> Outcome<(String, String)> {
    run(&Job::Outgoing { html: html.into() }).await.map_err(|e| {
        tracing::warn!(error = %e, "testo da spedire non leggibile");
        AppError::Data(tr!("Il testo è costruito in modo anomalo, forse nella parte citata: toglila e riprova."))
    })
}

// ---- in the separate process ---------------------------------------------------------------------

/// From here on the process can only read what it was given, write the result and use memory: no
/// files, no network, no other programs. Even someone finding a flaw in the HTML reader would reach
/// neither the database nor the key. What isn't listed doesn't stop the process, it answers "forbidden".
pub struct Fence(seccompiler::BpfProgram);

impl Fence {
    /// `more`: calls a particular job also needs.
    pub fn new(more: &[libc::c_long]) -> Result<Self, String> {
        use seccompiler::{SeccompAction, SeccompFilter};
        const ALLOWED: &[libc::c_long] = &[
            libc::SYS_read,
            libc::SYS_readv,
            libc::SYS_write,
            libc::SYS_writev,
            libc::SYS_close,
            libc::SYS_fstat,
            libc::SYS_lseek,
            libc::SYS_mmap,
            libc::SYS_munmap,
            libc::SYS_mremap,
            libc::SYS_madvise,
            libc::SYS_brk,
            libc::SYS_futex,
            libc::SYS_getrandom,
            libc::SYS_clock_gettime,
            libc::SYS_sched_yield,
            libc::SYS_rt_sigreturn,
            libc::SYS_rt_sigprocmask,
            libc::SYS_rt_sigaction,
            libc::SYS_sigaltstack,
            libc::SYS_exit,
            libc::SYS_exit_group,
        ];
        let failed = |e: &dyn std::fmt::Display| format!("recinto: {e}");
        let architecture = std::env::consts::ARCH.try_into().map_err(|e| failed(&e))?;
        let rules = ALLOWED.iter().chain(more).map(|call| (*call, vec![])).collect();
        let forbidden = SeccompAction::Errno(libc::EPERM as u32);
        let filter =
            SeccompFilter::new(rules, forbidden, SeccompAction::Allow, architecture).map_err(|e| failed(&e))?;
        Ok(Fence(filter.try_into().map_err(|e| failed(&e))?))
    }

    pub fn close(&self) -> Result<(), String> {
        let failed = || format!("recinto: {}", io::Error::last_os_error());
        let program = libc::sock_fprog {
            len: self.0.len().try_into().map_err(|_| "recinto: troppo lungo")?,
            filter: self.0.as_ptr().cast::<libc::sock_filter>().cast_mut(),
        };
        // With prctl and not `seccompiler::apply_filter`: that one uses the "seccomp" call, which the systemd service doesn't allow.
        // SAFETY: `program` points to instructions alive until the end of the call; `seccompiler::sock_filter` has the same C layout as libc's.
        unsafe {
            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                return Err(failed());
            }
            if libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &raw const program) != 0 {
                return Err(failed());
            }
        }
        Ok(())
    }
}

fn limit(resource: rustix::process::Resource, amount: u64) -> Result<(), String> {
    let both = rustix::process::Rlimit { current: Some(amount), maximum: Some(amount) };
    rustix::process::setrlimit(resource, both).map_err(|e| e.to_string())
}

/// For whoever reads what strangers wrote: little time, no file.
pub fn limits(seconds: u64) -> Result<(), String> {
    use rustix::process::Resource;
    // If the machine runs out of memory, the system must stop this process and not the server.
    let _ = std::fs::write("/proc/self/oom_score_adj", "1000");
    limit(Resource::Cpu, seconds)?;
    limit(Resource::Fsize, 0)?;
    limit(Resource::Core, 0)
}

/// Uses everything once on a harmless message, so that the copies find it ready.
fn warm_up() {
    let sample = "<html><head><style>.a{color:red;background:url(https://img.example.com/a.png)}@media print{p{margin:0 /* x */}}</style></head>\
        <body bgcolor=\"#ffffff\" style=\"margin:0\"><table width=\"600\"><tr><td style=\"background:url('https://img.example.com/b.png')\">\
        <a href=\"https://example.com/una-pagina-dal-nome-lunghissimo\">https://example.com/una-pagina-dal-nome-lunghissimo</a>\
        <img src=\"https://img.example.com/c.png\" width=\"1\" height=\"1\"><img src=\"cid:a@example.com\">\
        <img src=\"data:image/png;base64,AAAA\"> &egrave; &nbsp;</td></tr></table></body></html>";
    let _ = clean(sample, Arc::new(Sources { remote: true, ..Default::default() }));
    let _ = text_from_html(&clean_outgoing(sample));
}

/// The channel of the next job. Nothing when the server is gone.
fn next_job(control: &UnixStream) -> Result<Option<OwnedFd>, String> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut attached = RecvAncillaryBuffer::new(&mut space);
    let mut signal = [0u8; 1];
    let received = loop {
        match recvmsg(control, &mut [IoSliceMut::new(&mut signal)], &mut attached, RecvFlags::CMSG_CLOEXEC) {
            Err(rustix::io::Errno::INTR) => {}
            other => break other.map_err(|e| e.to_string())?,
        }
    };
    if received.bytes == 0 {
        return Ok(None);
    }
    let channel = attached.drain().find_map(|message| match message {
        RecvAncillaryMessage::ScmRights(mut descriptors) => descriptors.next(),
        _ => None,
    });
    channel.map(Some).ok_or_else(|| "manca il canale del lavoro".into())
}

/// The process that waits for jobs and makes a copy of itself for each.
pub fn child() -> Result<(), String> {
    limits(JOB_TIME.as_secs())?;
    limit(rustix::process::Resource::As, JOB_MEMORY)?;
    let fence = Fence::new(&[])?;
    warm_up();
    // SAFETY: standard input is the control channel the server opened, and nothing else in this process uses it.
    let control = unsafe { UnixStream::from_raw_fd(0) };
    // SAFETY: only asks the system to forget the copies that ended, instead of keeping their outcome for someone who will never ask.
    unsafe { libc::signal(libc::SIGCHLD, libc::SIG_IGN) };
    while let Some(channel) = next_job(&control)? {
        // SAFETY: this process has a single thread, so the copy can't inherit a lock held by another one.
        if unsafe { libc::fork() } == 0 {
            // The jobs of the others are none of its business.
            drop(control);
            return serve(channel, &fence);
        }
        // If the system refused the copy, the channel closes here and the server notices that nobody read the job.
    }
    // SAFETY: waits for the last copies, so that none is left without a parent; the alarm is for one that never ends.
    unsafe {
        libc::alarm(2 * JOB_TIME.as_secs() as libc::c_uint);
        libc::wait(std::ptr::null_mut());
    }
    Ok(())
}

/// Reads a job, writes the result, ends.
fn serve(channel: OwnedFd, fence: &Fence) -> Result<(), String> {
    // SAFETY: changes only what happens to this process when the nursery ends.
    unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) };
    fence.close()?;
    let text = |e: &dyn std::fmt::Display| e.to_string();
    // As a file, because `read` and `write` are allowed in here, and the calls of sockets aren't.
    let mut channel = File::from(channel);
    // A space means nothing to whoever reads the result, but says that the job was taken.
    channel.write_all(b" ").map_err(|e| text(&e))?;
    let mut job = vec![];
    channel.read_to_end(&mut job).map_err(|e| text(&e))?;
    let mut out = io::BufWriter::new(channel);
    match serde_json::from_slice(&job).map_err(|e| text(&e))? {
        Job::Incoming { html, sources } => {
            serde_json::to_writer(&mut out, &clean(&html, Arc::new(sources.into_owned())))
        }
        Job::Outgoing { html } => {
            let clean = clean_outgoing(&html);
            let plain = text_from_html(&clean);
            serde_json::to_writer(&mut out, &(clean, plain))
        }
        Job::Invoices { data } => {
            let engine = &base64::engine::general_purpose::STANDARD;
            let file = base64::Engine::decode(engine, &*data).map_err(|e| text(&e))?;
            serde_json::to_writer(&mut out, &crate::invoices::read(&file))
        }
    }
    .map_err(|e| text(&e))?;
    out.flush().map_err(|e| text(&e))
}
