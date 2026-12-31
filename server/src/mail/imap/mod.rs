//! IMAP client: only what mail needs, without relying on external libraries for the protocol.
pub mod values;
use crate::{
    error::{AppError, Outcome},
    network,
    types::{Server, Tls},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{collections::HashSet, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    time::timeout,
};
use values::{Reader, V, compact_set, expand_set, from_utf7, tail_block, to_utf7};

mod commands;
mod dates;
#[cfg(test)]
mod tests;

use dates::*;

/// Commands sent together before waiting for their answers.
const PIPELINE: usize = 25;
/// Longest server silence during a command.
const WAIT: Duration = Duration::from_secs(60);
/// A single response can't exceed this size.
const MAX_REPLY: usize = 120 * 1024 * 1024;

pub trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

#[derive(Clone, Debug)]
pub struct Open {
    pub name: String,
    pub validity: String,
    pub exist: u32,
    pub next: u32,
}

#[derive(Debug)]
struct ApiResult {
    state: Option<Status>,
    values: Vec<V>,
}
#[derive(Debug, Clone)]
struct Status {
    kind: String,
    code: Vec<V>,
    text: String,
}

#[derive(Clone, Debug)]
pub struct ListedFolder {
    pub path: String,
    pub delim: String,
    pub attr: HashSet<String>,
    pub unread_count: Option<u32>,
    pub total: Option<u32>,
    pub mark: Option<FolderMark>,
}

/// The state of a folder as the server numbers it: as long as it stays the same, nothing inside has changed, flags included.
/// Only servers that count every change (CONDSTORE) can give one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderMark {
    pub validity: u64,
    pub changes: u64,
    pub total: u32,
    pub unread: u32,
}

#[derive(Default, Debug, Clone)]
pub struct Taken {
    pub uid: u32,
    pub flag: HashSet<String>,
    pub size: u64,
    /// ms
    pub arrival: Option<i64>,
    pub structure: Option<V>,
    pub sections: Vec<Vec<u8>>,
    /// Conversation number, only on Gmail.
    pub gm_thread: u64,
}

/// Pieces of a command: ready text or values to protect.
pub enum P<'a> {
    C(&'a str),
    S(&'a str),
    B(&'a [u8]),
}

pub struct Imap {
    me: BufReader<Box<dyn Stream>>,
    n: u32,
    capabilities: HashSet<String>,
    pub opened: Option<Open>,
    /// A command was left halfway (network error or interrupted request): the connection must be thrown away.
    half_done: bool,
}

fn of_network(e: std::io::Error) -> AppError {
    AppError::Network(tr!("collegamento con il server di posta interrotto ({0})", e))
}
fn expired() -> AppError {
    AppError::Network(tr!("il server di posta non risponde"))
}
/// The server refused the command: the connection is still good.
fn refusal(s: &Status) -> AppError {
    AppError::Server(tr!("Il server di posta ha rifiutato la richiesta: {0}", s.text))
}

impl Imap {
    pub async fn connect(s: &Server, internal_hosts: bool) -> Outcome<Imap> {
        let name = format!("IMAP {}", s.host);
        timeout(Duration::from_secs(30), Self::connect_now(s, internal_hosts))
            .await
            .unwrap_or_else(|_| Err(AppError::Network(tr!("impossibile collegarsi (tempo scaduto)"))))
            .map_err(|e| match e {
                AppError::Network(m) => AppError::Network(format!("{name}: {m}")),
                AppError::Server(m) => AppError::Server(format!("{name}: {m}")),
                e => e,
            })
    }
    async fn connect_now(s: &Server, internal_hosts: bool) -> Outcome<Imap> {
        let tcp = network::connect(&s.host, s.port, internal_hosts).await?;
        let stream: Box<dyn Stream> =
            if s.tls == Tls::Tls { Box::new(network::tls(&s.host, tcp).await?) } else { Box::new(tcp) };
        let mut c =
            Imap { me: BufReader::new(stream), n: 0, capabilities: HashSet::new(), opened: None, half_done: false };
        let greeting = c.read(WAIT).await?.1;
        let already_inside = match &greeting.state {
            Some(st) if st.kind == "OK" => false,
            Some(st) if st.kind == "PREAUTH" => true,
            _ => return Err(AppError::Server(tr!("il server ha rifiutato il collegamento"))),
        };
        if s.tls == Tls::Starttls {
            // What arrives before encryption can't be trusted: start from scratch.
            c.command(&[P::C("STARTTLS")]).await?;
            if !c.me.buffer().is_empty() {
                return Err(AppError::Server(tr!("risposta sospetta prima della cifratura")));
            }
            let bare = c.me.into_inner();
            c = Imap {
                me: BufReader::new(Box::new(network::tls(&s.host, bare).await?)),
                n: 1,
                capabilities: HashSet::new(),
                opened: None,
                half_done: false,
            };
        }
        c.read_capabilities().await?;
        if !already_inside {
            c.sign_in(&crate::oauth::ready(s).await?).await.inspect_err(|_| crate::oauth::forget_token(s))?;
        }
        c.read_capabilities().await?;
        Ok(c)
    }
    async fn read_capabilities(&mut self) -> Outcome<()> {
        let (r, _) = self.command(&[P::C("CAPABILITY")]).await?;
        self.capabilities = r
            .iter()
            .filter(|r| r.values.first().is_some_and(|v| v.is("CAPABILITY")))
            .flat_map(|r| r.values[1..].iter().filter_map(V::text))
            .map(|s| s.to_uppercase())
            .collect();
        Ok(())
    }
    pub fn supports(&self, c: &str) -> bool {
        self.capabilities.contains(c)
    }

    async fn sign_in(&mut self, s: &Server) -> Outcome<()> {
        let outcome = if s.oauth.is_some() {
            let g = STANDARD.encode(format!("user={}\x01auth=Bearer {}\x01\x01", s.user, s.password));
            self.with_continuation("AUTHENTICATE XOAUTH2", g.as_bytes()).await
        } else if self.supports("LOGINDISABLED")
            || !(s.user.is_ascii() && s.password.is_ascii()) && self.supports("AUTH=PLAIN")
        {
            let g = STANDARD.encode(format!("\0{}\0{}", s.user, s.password));
            self.with_continuation("AUTHENTICATE PLAIN", g.as_bytes()).await
        } else {
            self.command(&[P::C("LOGIN "), P::S(&s.user), P::C(" "), P::S(&s.password)]).await.map(drop)
        };
        outcome.map_err(|e| match (e, &s.oauth) {
            (AppError::Server(_), Some(c)) => AppError::Server(crate::oauth::imap_refusal(c.who)),
            (AppError::Server(_), None) => AppError::Server(tr!("accesso rifiutato, controlla nome utente e password")),
            (e, _) => e,
        })
    }

    // ---- reading and writing -------------------------------------------------------------------

    async fn read(&mut self, wait: Duration) -> Outcome<(Vec<u8>, ApiResult)> {
        let mut b: Vec<u8> = vec![];
        loop {
            let from = b.len();
            let mut limited = (&mut self.me).take(8 * 1024 * 1024);
            let n =
                timeout(wait, limited.read_until(b'\n', &mut b)).await.map_err(|_| expired())?.map_err(of_network)?;
            if n == 0 || b.last() != Some(&b'\n') {
                return Err(AppError::Network(tr!("il server di posta ha chiuso il collegamento")));
            }
            let Some(k) = tail_block(&b[from..]) else { break };
            if from == 0 && headline(&b).is_some_and(|t| t.1.is_some()) {
                break;
            }
            if b.len() + k > MAX_REPLY {
                return Err(AppError::Server(tr!("risposta troppo grande")));
            }
            let mut lacks = k;
            while lacks > 0 {
                let q = b.len();
                b.resize(q + lacks.min(256 * 1024), 0);
                let seen =
                    timeout(wait, self.me.read(&mut b[q..])).await.map_err(|_| expired())?.map_err(of_network)?;
                if seen == 0 {
                    return Err(AppError::Network(tr!("il server di posta ha chiuso il collegamento")));
                }
                b.truncate(q + seen);
                lacks -= seen;
            }
        }
        let (label, state, rest) = match headline(&b) {
            Some((e, Some(s), _)) => (e.to_vec(), Some(s), &b[..0]),
            Some((e, None, r)) => (e.to_vec(), None, r),
            None => (vec![], None, &b[..]),
        };
        let r = ApiResult { state, values: Reader::parse_all(rest) };
        if label == b"*" {
            self.update(&r);
        }
        Ok((label, r))
    }
    /// Keeps up with what the server announces on its own.
    fn update(&mut self, r: &ApiResult) {
        let Some(a) = self.opened.as_mut() else { return };
        if let [n, kind, ..] = &r.values[..]
            && let Some(n) = n.number()
        {
            if kind.is("EXISTS") {
                a.exist = n as u32
            }
            if kind.is("EXPUNGE") {
                a.exist = a.exist.saturating_sub(1)
            }
        }
    }
    async fn write(&mut self, b: &[u8]) -> Outcome<()> {
        timeout(WAIT, async {
            self.me.write_all(b).await?;
            self.me.flush().await
        })
        .await
        .map_err(|_| expired())?
        .map_err(of_network)
    }
    /// Sends a command and collects the responses until it completes.
    async fn command(&mut self, pieces: &[P<'_>]) -> Outcome<(Vec<ApiResult>, Status)> {
        if self.half_done {
            return Err(expired());
        }
        self.half_done = true;
        let now = std::time::Instant::now();
        let r = self.command_now(pieces).await;
        // Only the command name: the rest may contain names, searches and passwords.
        if now.elapsed() > Duration::from_secs(1)
            && let Some(P::C(c)) = pieces.first()
        {
            let name =
                c.split_whitespace().take(if c.starts_with("UID") { 2 } else { 1 }).collect::<Vec<_>>().join(" ");
            tracing::info!(command = name, ms = now.elapsed().as_millis() as u64, "comando lento");
        }
        // Only an explicit refusal leaves the connection in a known state.
        if matches!(r, Ok(_) | Err(AppError::Server(_))) {
            self.half_done = false;
        }
        r
    }
    fn label(&mut self) -> String {
        self.n += 1;
        format!("P{}", self.n)
    }
    async fn command_now(&mut self, pieces: &[P<'_>]) -> Outcome<(Vec<ApiResult>, Status)> {
        let tag = self.label();
        let mut request = format!("{tag} ").into_bytes();
        let mut collected = vec![];
        for p in pieces {
            let data = match p {
                P::C(s) => {
                    request.extend(s.as_bytes());
                    continue;
                }
                P::S(s) if s.len() < 1000 && s.bytes().all(|c| (0x20..0x7f).contains(&c)) => {
                    quote(&mut request, s);
                    continue;
                }
                P::S(s) => s.as_bytes(),
                P::B(b) => b,
            };
            request.extend(format!("{{{}}}\r\n", data.len()).as_bytes());
            self.write(&request).await?;
            request.clear();
            loop {
                let (e, r) = self.read(WAIT).await?;
                if e == b"+" {
                    break;
                }
                if e == tag.as_bytes() {
                    return Err(refusal(&r.state.unwrap_or(Status {
                        kind: "NO".into(),
                        code: vec![],
                        text: "rifiutato".into(),
                    })));
                }
                collected.push(r);
            }
            for c in data.chunks(64 * 1024) {
                self.write(c).await?;
            }
        }
        request.extend(b"\r\n");
        self.write(&request).await?;
        self.up_to(&tag, collected).await
    }
    /// Sends many short commands without waiting for each answer: a hundred small questions cost a few round trips.
    /// What the server refuses is skipped. Each command must fit on one line.
    async fn pipeline(&mut self, commands: &[Vec<u8>]) -> Outcome<Vec<ApiResult>> {
        if self.half_done {
            return Err(expired());
        }
        self.half_done = true;
        let mut answers = vec![];
        for batch in commands.chunks(PIPELINE) {
            let (mut out, mut waiting) = (vec![], HashSet::new());
            for command in batch {
                let tag = self.label();
                out.extend_from_slice(tag.as_bytes());
                out.push(b' ');
                out.extend_from_slice(command);
                out.extend_from_slice(b"\r\n");
                waiting.insert(tag.into_bytes());
            }
            self.write(&out).await?;
            // The server may finish them in any order.
            while !waiting.is_empty() {
                let (tag, answer) = self.read(WAIT).await?;
                if waiting.remove(&tag) {
                    continue;
                }
                if answer.state.as_ref().is_some_and(|s| s.kind == "BYE") {
                    return Err(AppError::Network(tr!("il server di posta ha chiuso il collegamento")));
                }
                answers.push(answer);
            }
        }
        self.half_done = false;
        Ok(answers)
    }
    async fn up_to(&mut self, tag: &str, mut collected: Vec<ApiResult>) -> Outcome<(Vec<ApiResult>, Status)> {
        let mut byte = 0usize;
        loop {
            let (e, r) = self.read(WAIT).await?;
            if e == tag.as_bytes() {
                return match r.state {
                    Some(s) if s.kind == "OK" => Ok((collected, s)),
                    Some(s) => Err(refusal(&s)),
                    None => Err(AppError::Network(tr!("risposta incomprensibile dal server di posta"))),
                };
            }
            if r.state.as_ref().is_some_and(|s| s.kind == "BYE") {
                return Err(AppError::Network(tr!("il server di posta ha chiuso il collegamento")));
            }
            byte += r.values.len();
            if byte > 50_000_000 {
                return Err(AppError::Network(tr!("risposta troppo grande")));
            }
            collected.push(r);
        }
    }
    async fn with_continuation(&mut self, cmd: &str, response: &[u8]) -> Outcome<()> {
        self.half_done = true;
        let tag = self.label();
        self.write(format!("{tag} {cmd}\r\n").as_bytes()).await?;
        loop {
            let (e, r) = self.read(WAIT).await?;
            if e == b"+" {
                break;
            }
            if e == tag.as_bytes() {
                return Err(refusal(r.state.as_ref().unwrap_or(&Status {
                    kind: "NO".into(),
                    code: vec![],
                    text: String::new(),
                })));
            }
        }
        self.write(&[response, b"\r\n"].concat()).await?;
        let r = loop {
            let (e, r) = self.read(WAIT).await?;
            // With XOAUTH2 the reason for refusal comes as another challenge: answer empty and the NO follows.
            if e == b"+" {
                self.write(b"\r\n").await?;
                continue;
            }
            let Some(s) = &r.state else { continue };
            if e == tag.as_bytes() {
                break if s.kind == "OK" { Ok(()) } else { Err(refusal(s)) };
            }
            if s.kind == "BYE" {
                return Err(AppError::Network(tr!("il server di posta ha chiuso il collegamento")));
            }
        };
        if matches!(r, Ok(_) | Err(AppError::Server(_))) {
            self.half_done = false;
        }
        r
    }
}
#[derive(Default, Debug, Clone, Copy)]
pub struct News {
    pub arrivals: bool,
    pub changes: bool,
}

/// As a quoted string: only for printable ASCII.
fn quote(out: &mut Vec<u8>, text: &str) {
    out.push(b'"');
    for c in text.bytes() {
        if c == b'"' || c == b'\\' {
            out.push(b'\\')
        }
        out.push(c);
    }
    out.push(b'"');
}
/// Tag of the line and, for OK/NO/BAD/BYE/PREAUTH, the status already read; otherwise the rest.
fn headline(b: &[u8]) -> Option<(&[u8], Option<Status>, &[u8])> {
    let p = b.iter().position(|c| *c == b' ' || *c == b'\r')?;
    let (tag, rest) = (&b[..p], b[p..].trim_ascii_start());
    if tag == b"+" {
        return Some((tag, None, &b[..0]));
    }
    let end = rest.iter().position(|c| *c == b' ' || *c == b'\r' || *c == b'\n').unwrap_or(rest.len());
    let kind = String::from_utf8_lossy(&rest[..end]).to_uppercase();
    if !["OK", "NO", "BAD", "BYE", "PREAUTH"].contains(&kind.as_str()) {
        return Some((tag, None, rest));
    }
    let mut t = rest[end..].trim_ascii();
    let mut code = vec![];
    if t.first() == Some(&b'[')
        && let Some(f) = t.iter().position(|c| *c == b']')
    {
        code = Reader::parse_all(&t[1..f]);
        t = t[f + 1..].trim_ascii();
    }
    Some((tag, Some(Status { kind, code, text: String::from_utf8_lossy(t).chars().take(300).collect() }), &b[..0]))
}
