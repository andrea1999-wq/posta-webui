//! The built-in antivirus: small enough to live next to the mail. It looks for the fingerprints of known viruses, for the YARA
//! rules of whoever studies them, and for what an attachment does by itself when it's opened (macros, scripts in PDFs), also
//! inside archives. The lists are downloaded and the files stay here: nothing about a message leaves the server.
//! Attachments are written by strangers: they are read by a separate process, without files or network (see `sanitize::Fence`).
use crate::{
    crypto,
    error::{AppError, Outcome},
    network,
    types::right_now,
};
use regex::{Regex, bytes};
use serde::{Deserialize, Serialize};
use std::{
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::LazyLock,
    time::Duration,
};

mod inside;
#[cfg(test)]
mod tests;

use inside::*;

const DAY: i64 = 86_400_000;
/// Rules ready to use, made on this machine: another version of the program makes them again.
const READY: &str = concat!("regole-", env!("CARGO_PKG_VERSION"), ".bin");
const RULES: &str = "https://github.com/YARAHQ/yara-forge/releases/latest/download/yara-forge-rules-core.zip";
/// Fingerprints and addresses are forgotten after this long: recent viruses are the ones that travel by mail.
const REMEMBERS: i64 = 180;
const TIME_LIMIT: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum What {
    Virus(String),
    #[serde(rename = "Sospetto")]
    Suspicion(String),
    #[serde(rename = "MacroCheParte")]
    SelfStartingMacro,
    Macro,
    #[serde(rename = "PdfCheParte")]
    SelfStartingPdf,
    #[serde(rename = "PdfAvvia")]
    PdfLaunches,
    #[serde(rename = "Programma")]
    Program,
}
/// `file`: which of those given; `inside`: the name of the one inside it, if it is an archive.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Match {
    pub file: usize,
    #[serde(rename = "dentro")]
    pub inside: Option<String>,
    #[serde(rename = "cosa")]
    pub what: What,
}

// ---- the lists ------------------------------------------------------------------------------------------------

#[derive(Clone)]
pub struct Lists {
    dir: PathBuf,
    key: Option<String>,
    /** Tests only: rules from a file instead of the network. */
    attempt: Option<PathBuf>,
}
impl Lists {
    pub fn fresh(data: &Path, key: Option<String>, attempt: Option<PathBuf>) -> Lists {
        Lists { dir: data.join("antivirus"), key, attempt }
    }
    pub fn of_server(c: &crate::config::Config) -> Lists {
        Lists::fresh(&c.data, c.abuse_key.clone(), c.fake_rules.clone())
    }
    pub fn prepared(&self) -> bool {
        self.dir.join(READY).exists()
    }
    /// Days since the rules were last downloaded.
    pub fn age(&self) -> Option<i64> {
        age(&self.dir.join("regole.yar")).map(|x| x / DAY)
    }

    /// Downloads what is old. What fails stays as it was and is tried again next time.
    pub async fn update(&self) {
        if let Err(e) = std::fs::create_dir_all(&self.dir) {
            tracing::warn!(error = %e, "antivirus: cartella");
            return;
        }
        if let Err(e) = self.rules().await {
            tracing::warn!(error = %e, "antivirus: regole non aggiornate")
        }
        let Some(k) = &self.key else { return };
        for (service, file) in [("mb-api", "impronte"), ("urlhaus-api", "siti")] {
            if age(&self.dir.join(file)).is_some_and(|x| x < 5 * 3_600_000) {
                continue;
            }
            // The key is in the address: errors must not repeat it.
            match download(&format!("https://{service}.abuse.ch/v2/files/exports/{k}/recent.csv"), 60 << 20, true).await
            {
                Ok(b) => {
                    let Ok(entries) = tokio::task::spawn_blocking(move || {
                        if file == "siti" { sites(rows(&b)) } else { fingerprints(rows(&b)) }
                    })
                    .await
                    else {
                        continue;
                    };
                    if entries.is_empty() {
                        tracing::warn!(file, "antivirus: elenco vuoto, forse la chiave non è valida");
                        continue;
                    }
                    if let Err(e) = merge(&self.dir.join(file), entries, right_now() / DAY) {
                        tracing::warn!(error = %e, file, "antivirus")
                    }
                }
                Err(e) => tracing::warn!(error = %e, file, "antivirus: elenco non aggiornato"),
            }
        }
    }
    async fn rules(&self) -> Outcome<()> {
        let (source, ready) = (self.dir.join("regole.yar"), self.dir.join(READY));
        let older = age(&source).is_none_or(|x| x > DAY);
        if older {
            let text = match &self.attempt {
                Some(f) => std::fs::read_to_string(f).map_err(internal)?,
                None => {
                    let b = download(RULES, 30 << 20, false).await?;
                    let f = tokio::task::spawn_blocking(move || unpack(&b, 60 << 20)).await.map_err(internal)?;
                    let text = f
                        .into_iter()
                        .find(|x| x.0.ends_with(".yar"))
                        .ok_or_else(|| AppError::Internal("regole illeggibili".into()))?
                        .1;
                    String::from_utf8_lossy(&text).into_owned()
                }
            };
            write(&source, text.as_bytes()).map_err(internal)?;
        }
        if !older && ready.exists() {
            return Ok(());
        }
        // Elsewhere, and with little priority: it takes memory, which goes away with that process.
        let s = tokio::process::Command::new("/proc/self/exe")
            .arg("regole")
            .arg(&source)
            .arg(&ready)
            .env_clear()
            .current_dir("/")
            .kill_on_drop(true)
            .status();
        let s = tokio::time::timeout(Duration::from_secs(1200), s)
            .await
            .map_err(|_| AppError::Internal("tempo scaduto".into()))?
            .map_err(internal)?;
        if !s.success() {
            return Err(AppError::Internal(format!("preparazione: {s}")));
        }
        for x in std::fs::read_dir(&self.dir).map_err(internal)?.flatten() {
            let n = x.file_name().to_string_lossy().into_owned();
            if n.starts_with("regole-") && n != READY {
                let _ = std::fs::remove_file(x.path());
            }
        }
        tracing::info!("antivirus: regole aggiornate");
        Ok(())
    }
    /// What there is in these files. An error if they couldn't be looked at.
    pub async fn look_at(&self, file: &[(String, &[u8])]) -> Outcome<Vec<Match>> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        if file.is_empty() {
            return Ok(vec![]);
        }
        let mut p = tokio::process::Command::new("/proc/self/exe")
            .arg("esamina")
            .arg(&self.dir)
            .env_clear()
            .current_dir("/")
            .kill_on_drop(true)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(internal)?;
        let (mut inside, mut outside, mut out) =
            (p.stdin.take().expect("aperto"), p.stdout.take().expect("aperto"), vec![]);
        let job = async {
            let send_out = async {
                for (name, data) in file {
                    for x in [name.as_bytes(), data] {
                        inside.write_all(&(x.len() as u32).to_le_bytes()).await?;
                        inside.write_all(x).await?;
                    }
                }
                drop(inside);
                std::io::Result::Ok(())
            };
            let (a, b) = tokio::join!(send_out, outside.read_to_end(&mut out));
            a.and(b.map(drop))?;
            p.wait().await
        };
        let s = tokio::time::timeout(TIME_LIMIT, job)
            .await
            .map_err(|_| AppError::Internal("antivirus: tempo scaduto".into()))?
            .map_err(internal)?;
        if !s.success() {
            return Err(AppError::Internal(format!("antivirus: {s}")));
        }
        serde_json::from_slice(&out).map_err(internal)
    }
    /// Which of these addresses are known to spread viruses; true if it's that very page, false if only the site.
    pub fn dangerous(&self, addresses: &[url::Url]) -> Vec<(url::Url, bool)> {
        let Ok(l) = std::fs::read(self.dir.join("siti")) else { return vec![] };
        addresses
            .iter()
            .filter_map(|u| {
                let page = search(&l, &item(&page(u)));
                (page || u.host_str().is_some_and(|h| search(&l, &item(&site(h))))).then(|| (u.clone(), page))
            })
            .collect()
    }
}
fn internal(e: impl std::fmt::Display) -> AppError {
    AppError::Internal(e.to_string())
}
fn age(f: &Path) -> Option<i64> {
    std::fs::metadata(f).ok()?.modified().ok()?.elapsed().ok().map(|x| x.as_millis() as i64)
}
/// Whoever is reading keeps the old one until the new one is whole.
fn write(f: &Path, b: &[u8]) -> std::io::Result<()> {
    let t = f.with_extension("nuovo");
    std::fs::write(&t, b)?;
    std::fs::rename(t, f)
}
/// `gz`: asks for it compressed, to be opened with `rows`. The list of sites is 74 MB, sent slowly: compressed it is 8.
async fn download(u: &str, max: usize, gz: bool) -> Outcome<Vec<u8>> {
    let e = |e: reqwest::Error| AppError::Network(e.without_url().to_string());
    let c = network::following_client(Duration::from_secs(600));
    let mut r = c
        .get(u)
        .header("accept-encoding", if gz { "gzip" } else { "identity" })
        .send()
        .await
        .map_err(e)?
        .error_for_status()
        .map_err(e)?;
    let mut b = vec![];
    while let Some(p) = r.chunk().await.map_err(e)? {
        if b.len() + p.len() > max {
            return Err(AppError::Network("troppo grande".into()));
        }
        b.extend_from_slice(&p)
    }
    Ok(b)
}

/// The lines of a list, compressed or not, without holding it all open in memory. Comments are left out.
fn rows(b: &[u8]) -> impl Iterator<Item = String> + '_ {
    use std::io::{BufRead, BufReader, Read};
    let is_open: Box<dyn Read + '_> =
        if b.starts_with(&[0x1f, 0x8b]) { Box::new(flate2::read::MultiGzDecoder::new(b)) } else { Box::new(b) };
    BufReader::new(is_open.take(400 << 20))
        .split(b'\n')
        .map_while(Result::ok)
        .filter(|l| !l.starts_with(b"#"))
        .map(|l| String::from_utf8_lossy(&l).into_owned())
}

// Fingerprints and addresses: 16 bytes of hash and the day they were seen, in order.
type Entry = [u8; 16];
fn item(s: &str) -> Entry {
    let h = crypto::sha256_hex(s.as_bytes());
    std::array::from_fn(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap_or(0))
}
fn search(l: &[u8], v: &Entry) -> bool {
    l.as_chunks::<20>().0.binary_search_by(|x| x[..16].cmp(&v[..])).is_ok()
}
fn merge(f: &Path, entries: Vec<Entry>, today: i64) -> std::io::Result<()> {
    let mut m: std::collections::BTreeMap<Entry, u32> = std::fs::read(f)
        .unwrap_or_default()
        .as_chunks::<20>()
        .0
        .iter()
        .map(|x| (x[..16].try_into().unwrap(), u32::from_le_bytes(x[16..].try_into().unwrap())))
        .collect();
    m.extend(entries.into_iter().map(|v| (v, today as u32)));
    m.retain(|_, g| today - i64::from(*g) < REMEMBERS);
    write(f, &m.into_iter().flat_map(|(v, g)| v.into_iter().chain(g.to_le_bytes())).collect::<Vec<u8>>())
}
fn fingerprints(csv: impl Iterator<Item = String>) -> Vec<Entry> {
    static SHA256: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[0-9a-fA-F]{64}\b").unwrap());
    csv.filter_map(|l| SHA256.find(&l).map(|x| item(&x.as_str().to_lowercase()))).collect()
}
fn page(u: &url::Url) -> String {
    let mut u = u.clone();
    u.set_fragment(None);
    let s = u.as_str();
    format!("p:{}", s.split_once("://").map_or(s, |x| x.1).trim_end_matches('/'))
}
fn site(h: &str) -> String {
    format!("s:{}", h.trim_end_matches('.').to_lowercase())
}
fn sites(csv: impl Iterator<Item = String>) -> Vec<Entry> {
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"https?://[^",\s]+"#).unwrap());
    // Where anyone can leave a file: one virus there says nothing about the rest.
    const OF_EVERYONE: &[&str] = &[
        "google.com",
        "googleusercontent.com",
        "googleapis.com",
        "github.com",
        "githubusercontent.com",
        "github.io",
        "gitlab.com",
        "bitbucket.org",
        "dropbox.com",
        "dropboxusercontent.com",
        "discordapp.com",
        "discord.com",
        "onedrive.live.com",
        "1drv.ms",
        "sharepoint.com",
        "windows.net",
        "amazonaws.com",
        "cloudfront.net",
        "mediafire.com",
        "mega.nz",
        "archive.org",
        "telegram.org",
        "t.me",
        "pastebin.com",
        "wetransfer.com",
        "box.com",
        "firebasestorage.app",
        "web.app",
        "pages.dev",
        "r2.dev",
        "workers.dev",
        "bit.ly",
        "tinyurl.com",
        "wordpress.com",
        "blogspot.com",
        "catbox.moe",
        "transfer.sh",
    ];
    let mut out = vec![];
    for l in csv {
        let Some(u) = ADDRESS.find(&l).and_then(|x| url::Url::parse(x.as_str()).ok()) else { continue };
        let Some(h) = u.host_str().map(str::to_lowercase) else { continue };
        if h.ends_with("abuse.ch") {
            continue;
        }
        out.push(item(&page(&u)));
        if !OF_EVERYONE.iter().any(|d| h == *d || h.strip_suffix(d).is_some_and(|x| x.ends_with('.'))) {
            out.push(item(&site(&h)))
        }
    }
    out
}

struct Eyes<'a> {
    rules: Option<yara_x::Scanner<'a>>,
    fingerprints: Vec<u8>,
    budget: usize,
    files_seen: usize,
}
impl Eyes<'_> {
    fn look_at(&mut self, file: usize, inside: Option<&str>, name: &str, b: &[u8], below: u8, out: &mut Vec<Match>) {
        self.files_seen += 1;
        if self.files_seen > 500 || out.len() > 100 {
            return;
        }
        let mut of = |what| {
            let t = Match { file, inside: inside.map(String::from), what };
            if !out.contains(&t) {
                out.push(t)
            }
        };
        if search(&self.fingerprints, &item(&crypto::sha256_hex(b))) {
            of(What::Virus("MalwareBazaar".into()))
        }
        if let Some(s) = &mut self.rules
            && let Ok(r) = s.scan(b)
        {
            for x in r.matching_rules() {
                let vote = x
                    .metadata()
                    .find_map(|(k, v)| match v {
                        yara_x::MetaValue::Integer(n) if k == "score" => Some(n),
                        _ => None,
                    })
                    .unwrap_or(75);
                let n = x.identifier().to_string();
                of(if vote >= 75 && !n.to_uppercase().contains("SUSP") { What::Virus(n) } else { What::Suspicion(n) });
            }
        }
        if b.starts_with(&[0xd0, 0xcf, 0x11, 0xe0])
            && let Some(c) = macro_note(&macros_in(b))
        {
            of(c)
        }
        // The heading may be a little further on: readers accept it.
        if b[..b.len().min(1024)].windows(5).any(|w| w == b"%PDF-")
            && let Some(c) = pdf_note(b)
        {
            of(c)
        }
        // At the first level check.rs already tells what the names say.
        if inside.is_some() && (b.starts_with(b"MZ") || b.starts_with(b"\x7fELF")) {
            of(What::Program)
        }
        if below == 0 {
            return;
        }
        let mut children = vec![];
        if b.starts_with(b"PK\x03\x04") {
            children = unpack(b, self.budget)
        } else if b.starts_with(&[0x1f, 0x8b]) {
            let mut d = vec![];
            let _ = flate2::read::MultiGzDecoder::new(b).take(self.budget as u64).read_to_end(&mut d);
            children.push((name.trim_end_matches(".gz").into(), d))
        }
        self.budget = self.budget.saturating_sub(children.iter().map(|x| x.1.len()).sum());
        for (n, d) in children {
            self.look_at(file, Some(inside.unwrap_or(&n)), &n, &d, below - 1, out)
        }
    }
}
fn examine(file: &[(String, Vec<u8>)], rules: Option<yara_x::Scanner>, fingerprints: Vec<u8>) -> Vec<Match> {
    let (mut o, mut out) = (Eyes { rules, fingerprints, budget: 60 << 20, files_seen: 0 }, vec![]);
    for (i, (n, b)) in file.iter().enumerate() {
        o.look_at(i, None, n, b, 3, &mut out)
    }
    // An archive that isn't compressed shows what it holds: where it really is, is enough.
    let inside: Vec<(usize, What)> =
        out.iter().filter(|t| t.inside.is_some()).map(|t| (t.file, t.what.clone())).collect();
    out.retain(|t| t.inside.is_some() || !inside.contains(&(t.file, t.what.clone())));
    out
}
/// `mail examine <folder>`: reads the files from the input and writes what it found. Lists first, then the fence, then the files.
pub fn child(dir: &str) -> Result<(), String> {
    let e = |e: &dyn std::fmt::Display| e.to_string();
    let dir = Path::new(dir);
    crate::sanitize::limits(TIME_LIMIT.as_secs())?;
    let rules = yara_x::Rules::deserialize_from(std::io::BufReader::new(
        std::fs::File::open(dir.join(READY)).map_err(|x| e(&x))?,
    ))
    .map_err(|x| e(&x))?;
    let mut eye = yara_x::Scanner::new(&rules);
    // The first look prepares everything it needs from the system.
    eye.scan(b"prova").map_err(|x| e(&x))?;
    let fingerprints = std::fs::read(dir.join("impronte")).unwrap_or_default();
    crate::sanitize::Fence::new(&[
        libc::SYS_mprotect,
        libc::SYS_gettid,
        libc::SYS_tgkill,
        libc::SYS_clock_nanosleep,
        libc::SYS_nanosleep,
        libc::SYS_sched_getaffinity,
    ])?
    .close()?;
    let mut b = vec![];
    std::io::stdin().lock().read_to_end(&mut b).map_err(|x| e(&x))?;
    let (mut r, mut pieces) = (&b[..], vec![]);
    while !r.is_empty() {
        let (n, after) = r.split_first_chunk::<4>().ok_or("dati a metà")?;
        let (x, after) = after.split_at_checked(u32::from_le_bytes(*n) as usize).ok_or("dati a metà")?;
        pieces.push(x.to_vec());
        r = after;
    }
    drop(b);
    let mut file = vec![];
    let mut l = pieces.into_iter();
    while let (Some(n), Some(d)) = (l.next(), l.next()) {
        file.push((String::from_utf8_lossy(&n).into_owned(), d))
    }
    let t = serde_json::to_vec(&examine(&file, Some(eye), fingerprints)).map_err(|x| e(&x))?;
    std::io::stdout().write_all(&t).map_err(|x| e(&x))
}
/// The rules, and how many couldn't be read.
fn compile(text: &str) -> (yara_x::Rules, usize) {
    static START: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^(?:private |global )*rule ").unwrap());
    let mut c = yara_x::Compiler::new();
    if c.add_source(text).is_ok() {
        return (c.build(), 0);
    }
    // One at a time: one that this version doesn't understand must not take the others with it.
    let mut c = yara_x::Compiler::new();
    let cuts: Vec<usize> = START.find_iter(text).map(|x| x.start()).collect();
    let modules: String = text[..cuts.first().copied().unwrap_or(0)]
        .lines()
        .filter(|l| l.starts_with("import "))
        .map(|l| format!("{l}\n"))
        .collect();
    let mut routes = 0;
    for (i, from) in cuts.iter().enumerate() {
        let rule = format!("{modules}{}", &text[*from..cuts.get(i + 1).copied().unwrap_or(text.len())]);
        if c.add_source(rule.as_str()).is_err() {
            routes += 1
        }
    }
    (c.build(), routes)
}
/// `mail rules <source> <ready>`: prepares the rules once, so that every check starts at once.
pub fn prepare(source: &str, ready: &str) -> Result<(), String> {
    let _ = std::fs::write("/proc/self/oom_score_adj", "1000");
    let _ = rustix::process::nice(19);
    let text = std::fs::read_to_string(source).map_err(|e| e.to_string())?;
    let (r, routes) = compile(&text);
    drop(text);
    let n = r.iter().count();
    if n == 0 {
        return Err("nessuna regola".into());
    }
    let t = Path::new(ready).with_extension("nuovo");
    r.serialize_into(std::io::BufWriter::new(std::fs::File::create(&t).map_err(|e| e.to_string())?))
        .map_err(|e| e.to_string())?;
    std::fs::rename(t, ready).map_err(|e| e.to_string())?;
    tracing::info!(rules = n, skipped = routes, "antivirus: regole pronte");
    Ok(())
}
