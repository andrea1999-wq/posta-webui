//! The built-in antivirus: small enough to live next to the mail. It looks for the fingerprints of known viruses, for the YARA
//! rules of whoever studies them, and for what an attachment does by itself when it's opened (macros, scripts in PDFs), also
//! inside archives. The lists are downloaded and the files stay here: nothing about a message leaves the server.
//! Attachments are written by strangers: they are read by a separate process, without files or network (see `sanitize::recinto`).
use crate::{crypto, error::{Errore, Esito}, network, types::adesso};
use regex::{Regex, bytes};
use serde::{Deserialize, Serialize};
use std::{io::{Cursor, Read, Write}, path::{Path, PathBuf}, sync::LazyLock, time::Duration};

const GIORNO: i64 = 86_400_000;
/// Rules ready to use, made on this machine: another version of the program makes them again.
const PRONTE: &str = concat!("regole-", env!("CARGO_PKG_VERSION"), ".bin");
const REGOLE: &str = "https://github.com/YARAHQ/yara-forge/releases/latest/download/yara-forge-rules-core.zip";
/// Fingerprints and addresses are forgotten after this long: recent viruses are the ones that travel by mail.
const RICORDA: i64 = 180;
const TEMPO: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Cosa { Virus(String), Sospetto(String), MacroCheParte, Macro, PdfCheParte, PdfAvvia, Programma }
/// `file`: which of those given; `dentro`: the name of the one inside it, if it is an archive.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trovato { pub file: usize, pub dentro: Option<String>, pub cosa: Cosa }

// ---- the lists ------------------------------------------------------------------------------------------------

#[derive(Clone)]
pub struct Elenchi { dir: PathBuf, chiave: Option<String>, /** Tests only: rules from a file instead of the network. */ prova: Option<PathBuf> }
impl Elenchi {
    pub fn nuovi(dati: &Path, chiave: Option<String>, prova: Option<PathBuf>) -> Elenchi { Elenchi { dir: dati.join("antivirus"), chiave, prova } }
    pub fn del_server(c: &crate::config::Config) -> Elenchi { Elenchi::nuovi(&c.dati, c.chiave_abuse.clone(), c.regole_finte.clone()) }
    pub fn pronti(&self) -> bool { self.dir.join(PRONTE).exists() }
    /// Days since the rules were last downloaded.
    pub fn eta(&self) -> Option<i64> { eta(&self.dir.join("regole.yar")).map(|x| x / GIORNO) }

    /// Downloads what is old. What fails stays as it was and is tried again next time.
    pub async fn aggiorna(&self) {
        if let Err(e) = std::fs::create_dir_all(&self.dir) { tracing::warn!(errore = %e, "antivirus: cartella"); return }
        if let Err(e) = self.regole().await { tracing::warn!(errore = %e, "antivirus: regole non aggiornate") }
        let Some(k) = &self.chiave else { return };
        for (servizio, file) in [("mb-api", "impronte"), ("urlhaus-api", "siti")] {
            if eta(&self.dir.join(file)).is_some_and(|x| x < 5 * 3_600_000) { continue }
            // The key is in the address: errors must not repeat it.
            match scarica(&format!("https://{servizio}.abuse.ch/v2/files/exports/{k}/recent.csv"), 60 << 20, true).await {
                Ok(b) => {
                    let Ok(nuove) = tokio::task::spawn_blocking(move || if file == "siti" { siti(righe(&b)) } else { impronte(righe(&b)) }).await else { continue };
                    if nuove.is_empty() { tracing::warn!(file, "antivirus: elenco vuoto, forse la chiave non è valida"); continue }
                    if let Err(e) = unisci(&self.dir.join(file), nuove, adesso() / GIORNO) { tracing::warn!(errore = %e, file, "antivirus") }
                }
                Err(e) => tracing::warn!(errore = %e, file, "antivirus: elenco non aggiornato"),
            }
        }
    }
    async fn regole(&self) -> Esito<()> {
        let (fonte, pronte) = (self.dir.join("regole.yar"), self.dir.join(PRONTE));
        let vecchie = eta(&fonte).is_none_or(|x| x > GIORNO);
        if vecchie {
            let testo = match &self.prova {
                Some(f) => std::fs::read_to_string(f).map_err(interno)?,
                None => {
                    let b = scarica(REGOLE, 30 << 20, false).await?;
                    let f = tokio::task::spawn_blocking(move || spacchetta(&b, 60 << 20)).await.map_err(interno)?;
                    let testo = f.into_iter().find(|x| x.0.ends_with(".yar")).ok_or_else(|| Errore::Interno("regole illeggibili".into()))?.1;
                    String::from_utf8_lossy(&testo).into_owned()
                }
            };
            scrivi(&fonte, testo.as_bytes()).map_err(interno)?;
        }
        if !vecchie && pronte.exists() { return Ok(()) }
        // Elsewhere, and with little priority: it takes memory, which goes away with that process.
        let s = tokio::process::Command::new("/proc/self/exe").arg("regole").arg(&fonte).arg(&pronte).env_clear().current_dir("/").kill_on_drop(true).status();
        let s = tokio::time::timeout(Duration::from_secs(1200), s).await.map_err(|_| Errore::Interno("tempo scaduto".into()))?.map_err(interno)?;
        if !s.success() { return Err(Errore::Interno(format!("preparazione: {s}"))) }
        for x in std::fs::read_dir(&self.dir).map_err(interno)?.flatten() {
            let n = x.file_name().to_string_lossy().into_owned();
            if n.starts_with("regole-") && n != PRONTE { let _ = std::fs::remove_file(x.path()); }
        }
        tracing::info!("antivirus: regole aggiornate");
        Ok(())
    }
    /// What there is in these files. An error if they couldn't be looked at.
    pub async fn guarda(&self, file: &[(String, &[u8])]) -> Esito<Vec<Trovato>> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        if file.is_empty() { return Ok(vec![]) }
        let mut p = tokio::process::Command::new("/proc/self/exe").arg("esamina").arg(&self.dir).env_clear().current_dir("/").kill_on_drop(true)
            .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().map_err(interno)?;
        let (mut dentro, mut fuori, mut out) = (p.stdin.take().expect("aperto"), p.stdout.take().expect("aperto"), vec![]);
        let lavoro = async {
            let manda = async {
                for (nome, dati) in file {
                    for x in [nome.as_bytes(), dati] { dentro.write_all(&(x.len() as u32).to_le_bytes()).await?; dentro.write_all(x).await?; }
                }
                drop(dentro);
                std::io::Result::Ok(())
            };
            let (a, b) = tokio::join!(manda, fuori.read_to_end(&mut out));
            a.and(b.map(drop))?;
            p.wait().await
        };
        let s = tokio::time::timeout(TEMPO, lavoro).await.map_err(|_| Errore::Interno("antivirus: tempo scaduto".into()))?.map_err(interno)?;
        if !s.success() { return Err(Errore::Interno(format!("antivirus: {s}"))) }
        serde_json::from_slice(&out).map_err(interno)
    }
    /// Which of these addresses are known to spread viruses; true if it's that very page, false if only the site.
    pub fn pericolosi(&self, indirizzi: &[url::Url]) -> Vec<(url::Url, bool)> {
        let Ok(l) = std::fs::read(self.dir.join("siti")) else { return vec![] };
        indirizzi.iter().filter_map(|u| {
            let pagina = cerca(&l, &voce(&pagina(u)));
            (pagina || u.host_str().is_some_and(|h| cerca(&l, &voce(&sito(h))))).then(|| (u.clone(), pagina))
        }).collect()
    }
}
fn interno(e: impl std::fmt::Display) -> Errore { Errore::Interno(e.to_string()) }
fn eta(f: &Path) -> Option<i64> { std::fs::metadata(f).ok()?.modified().ok()?.elapsed().ok().map(|x| x.as_millis() as i64) }
/// Whoever is reading keeps the old one until the new one is whole.
fn scrivi(f: &Path, b: &[u8]) -> std::io::Result<()> { let t = f.with_extension("nuovo"); std::fs::write(&t, b)?; std::fs::rename(t, f) }
/// `gz`: asks for it compressed, to be opened with `righe`. The list of sites is 74 MB, sent slowly: compressed it is 8.
async fn scarica(u: &str, max: usize, gz: bool) -> Esito<Vec<u8>> {
    let e = |e: reqwest::Error| Errore::Rete(e.without_url().to_string());
    let c = network::client_seguendo(Duration::from_secs(600));
    let mut r = c.get(u).header("accept-encoding", if gz { "gzip" } else { "identity" }).send().await.map_err(e)?.error_for_status().map_err(e)?;
    let mut b = vec![];
    while let Some(p) = r.chunk().await.map_err(e)? { if b.len() + p.len() > max { return Err(Errore::Rete("troppo grande".into())) } b.extend_from_slice(&p) }
    Ok(b)
}

/// The lines of a list, compressed or not, without holding it all open in memory. Comments are left out.
fn righe(b: &[u8]) -> impl Iterator<Item = String> + '_ {
    use std::io::{BufRead, BufReader, Read};
    let aperto: Box<dyn Read + '_> = if b.starts_with(&[0x1f, 0x8b]) { Box::new(flate2::read::MultiGzDecoder::new(b)) } else { Box::new(b) };
    BufReader::new(aperto.take(400 << 20)).split(b'\n').map_while(Result::ok).filter(|l| !l.starts_with(b"#")).map(|l| String::from_utf8_lossy(&l).into_owned())
}

// Fingerprints and addresses: 16 bytes of hash and the day they were seen, in order.
type Voce = [u8; 16];
fn voce(s: &str) -> Voce { let h = crypto::sha256_hex(s.as_bytes()); std::array::from_fn(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap_or(0)) }
fn cerca(l: &[u8], v: &Voce) -> bool { l.as_chunks::<20>().0.binary_search_by(|x| x[..16].cmp(&v[..])).is_ok() }
fn unisci(f: &Path, nuove: Vec<Voce>, oggi: i64) -> std::io::Result<()> {
    let mut m: std::collections::BTreeMap<Voce, u32> = std::fs::read(f).unwrap_or_default().as_chunks::<20>().0.iter().map(|x| (x[..16].try_into().unwrap(), u32::from_le_bytes(x[16..].try_into().unwrap()))).collect();
    m.extend(nuove.into_iter().map(|v| (v, oggi as u32)));
    m.retain(|_, g| oggi - i64::from(*g) < RICORDA);
    scrivi(f, &m.into_iter().flat_map(|(v, g)| v.into_iter().chain(g.to_le_bytes())).collect::<Vec<u8>>())
}
fn impronte(csv: impl Iterator<Item = String>) -> Vec<Voce> {
    static SHA256: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[0-9a-fA-F]{64}\b").unwrap());
    csv.filter_map(|l| SHA256.find(&l).map(|x| voce(&x.as_str().to_lowercase()))).collect()
}
fn pagina(u: &url::Url) -> String { let mut u = u.clone(); u.set_fragment(None); let s = u.as_str(); format!("p:{}", s.split_once("://").map_or(s, |x| x.1).trim_end_matches('/')) }
fn sito(h: &str) -> String { format!("s:{}", h.trim_end_matches('.').to_lowercase()) }
fn siti(csv: impl Iterator<Item = String>) -> Vec<Voce> {
    static INDIRIZZO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"https?://[^",\s]+"#).unwrap());
    // Where anyone can leave a file: one virus there says nothing about the rest.
    const DI_TUTTI: &[&str] = &["google.com", "googleusercontent.com", "googleapis.com", "github.com", "githubusercontent.com", "github.io", "gitlab.com", "bitbucket.org", "dropbox.com", "dropboxusercontent.com", "discordapp.com", "discord.com", "onedrive.live.com",
        "1drv.ms", "sharepoint.com", "windows.net", "amazonaws.com", "cloudfront.net", "mediafire.com", "mega.nz", "archive.org", "telegram.org", "t.me", "pastebin.com", "wetransfer.com", "box.com", "firebasestorage.app", "web.app", "pages.dev", "r2.dev", "workers.dev", "bit.ly", "tinyurl.com", "wordpress.com", "blogspot.com", "catbox.moe", "transfer.sh"];
    let mut out = vec![];
    for l in csv {
        let Some(u) = INDIRIZZO.find(&l).and_then(|x| url::Url::parse(x.as_str()).ok()) else { continue };
        let Some(h) = u.host_str().map(str::to_lowercase) else { continue };
        if h.ends_with("abuse.ch") { continue }
        out.push(voce(&pagina(&u)));
        if !DI_TUTTI.iter().any(|d| h == *d || h.strip_suffix(d).is_some_and(|x| x.ends_with('.'))) { out.push(voce(&sito(&h))) }
    }
    out
}

// ---- inside the files (in the separate process) ------------------------------------------------------------------

/// The files of a ZIP, up to `max` bytes in all: an archive of a few KB can open into gigabytes.
fn spacchetta(b: &[u8], max: usize) -> Vec<(String, Vec<u8>)> {
    let due = |i: usize| b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as usize);
    let quattro = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize);
    let (mut out, mut resta) = (vec![], max);
    let mut leggi = || -> Option<()> {
        let da = b.len().saturating_sub(66_000);
        let mut i = quattro(da + b[da..].windows(4).rposition(|w| w == b"PK\x05\x06")? + 16)?;
        while out.len() < 500 && resta > 0 && b.get(i..i + 4) == Some(&b"PK\x01\x02"[..]) {
            let (segni, modo, pesa, nome, extra, nota, dove) = (due(i + 8)?, due(i + 10)?, quattro(i + 20)?, due(i + 28)?, due(i + 30)?, due(i + 32)?, quattro(i + 42)?);
            let n = String::from_utf8_lossy(b.get(i + 46..i + 46 + nome)?).into_owned();
            i += 46 + nome + extra + nota;
            if segni & 1 != 0 || n.ends_with('/') { continue }
            let (Some(x), Some(y)) = (due(dove.saturating_add(26)), due(dove.saturating_add(28))) else { continue };
            let inizio = dove + 30 + x + y;
            let Some(c) = b.get(inizio..inizio.saturating_add(pesa).min(b.len())) else { continue };
            let mut d = vec![];
            // A broken file is read as far as it goes.
            let _ = match modo { 0 => c.take(resta as u64).read_to_end(&mut d), 8 => flate2::read::DeflateDecoder::new(c).take(resta as u64).read_to_end(&mut d), _ => continue };
            resta -= d.len();
            out.push((n, d));
        }
        Some(())
    };
    let _ = leggi();
    out
}
/// Decompresses the code of a macro (MS-OVBA 2.4.1).
fn srotola(b: &[u8]) -> Vec<u8> {
    let (mut out, mut i) = (vec![], 1);
    while let Some(t) = b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]])) {
        if t & 0x7000 != 0x3000 || out.len() > 2 << 20 { break }
        let fine = (i + 3 + (t & 0xfff) as usize).min(b.len());
        let inizio = out.len();
        i += 2;
        if t & 0x8000 == 0 { out.extend(&b[i.min(fine)..fine]); i = fine; continue }
        while i < fine {
            let segni = b[i];
            i += 1;
            for k in 0..8 {
                if i >= fine { break }
                if segni >> k & 1 == 0 { out.push(b[i]); i += 1; continue }
                let Some(x) = b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]])) else { return out };
                i += 2;
                let fatti = out.len() - inizio;
                let bit = (4..12).find(|n| 1usize << n >= fatti).unwrap_or(12);
                let (lungo, dietro) = ((x & (0xffff >> bit)) as usize + 3, (x >> (16 - bit)) as usize + 1);
                if dietro > fatti { return out }
                for _ in 0..lungo { out.push(out[out.len() - dietro]) }
            }
        }
    }
    out
}
/// The macros of an old Office document, or of the part of a new one that holds them.
fn macro_di(b: &[u8]) -> String {
    let Ok(mut c) = cfb::CompoundFile::open(Cursor::new(b)) else { return String::new() };
    let vie: Vec<PathBuf> = c.walk().filter(|e| e.is_stream() && e.len() < 5 << 20).map(|e| e.path().to_path_buf()).take(500).collect();
    let mut out = String::new();
    for v in vie {
        let mut d = vec![];
        if c.open_stream(&v).is_err() || c.open_stream(&v).is_ok_and(|mut s| s.read_to_end(&mut d).is_err()) { continue }
        // The code starts with "Attribute VB_": compressed it reads "\0Attribut\0e", after a byte and the header of the block.
        for p in d.windows(9).enumerate().filter(|x| x.1 == b"\0Attribut").map(|x| x.0).filter(|p| *p >= 3 && d[p - 3] == 1) { out.push_str(&String::from_utf8_lossy(&srotola(&d[p - 3..]))) }
        if out.len() > 5 << 20 { break }
    }
    out
}
fn macro_note(t: &str) -> Option<Cosa> {
    static PARTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(auto_?(open|exec|close|new|exit)|document_?(open|close|new|beforeclose)|workbook_?(open|activate|close|beforeclose)|\w+_(painted|layout|mousemove|windowactivate))\b").unwrap());
    static AGISCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\b(shell|shellexecute\w?|createobject|getobject|wscript|powershell|mshta|urldownloadtofile\w?|xmlhttp|winhttp\w*|adodb\.stream|callbyname|virtualalloc\w*|rtlmovememory|createthread|macscript)\b|cmd(\.exe)?\s*/c"#).unwrap());
    // Every document with macros has the empty modules of its sheets: those do nothing.
    if !t.lines().any(|r| { let r = r.trim().to_lowercase(); ["sub ", "function ", "private sub ", "public sub ", "private function ", "public function "].iter().any(|x| r.starts_with(x)) }) { return None }
    Some(if PARTE.is_match(t) && AGISCE.is_match(t) { Cosa::MacroCheParte } else { Cosa::Macro })
}
/// Scripts that start by themselves, or that open programs. Part of a PDF is compressed: that is looked at too.
fn pdf_note(b: &[u8]) -> Option<Cosa> {
    static SCRIPT: LazyLock<bytes::Regex> = LazyLock::new(|| bytes::Regex::new(r"(?-u)/(JavaScript|JS)\b").unwrap());
    static DA_SOLO: LazyLock<bytes::Regex> = LazyLock::new(|| bytes::Regex::new(r"(?-u)/(OpenAction|AA)\b").unwrap());
    static AVVIA: LazyLock<bytes::Regex> = LazyLock::new(|| bytes::Regex::new(r"(?-u)/S\s*/Launch\b").unwrap());
    static FLUSSO: LazyLock<bytes::Regex> = LazyLock::new(|| bytes::Regex::new(r"(?-u)/ObjStm\b[^>]*>>\s*stream\r?\n").unwrap());
    let (mut tutto, mut resta) = (vec![], 20u64 << 20);
    for x in FLUSSO.find_iter(b).take(2000) {
        let n = tutto.len();
        let _ = flate2::read::ZlibDecoder::new(&b[x.end()..]).take(resta).read_to_end(&mut tutto);
        resta = resta.saturating_sub((tutto.len() - n) as u64);
        tutto.push(b'\n');
    }
    let ha = |r: &bytes::Regex| r.is_match(b) || r.is_match(&tutto);
    if ha(&AVVIA) { Some(Cosa::PdfAvvia) } else if ha(&SCRIPT) && ha(&DA_SOLO) { Some(Cosa::PdfCheParte) } else { None }
}

struct Occhi<'a> { regole: Option<yara_x::Scanner<'a>>, impronte: Vec<u8>, resta: usize, visti: usize }
impl Occhi<'_> {
    fn guarda(&mut self, file: usize, dentro: Option<&str>, nome: &str, b: &[u8], sotto: u8, out: &mut Vec<Trovato>) {
        self.visti += 1;
        if self.visti > 500 || out.len() > 100 { return }
        let mut di = |cosa| { let t = Trovato { file, dentro: dentro.map(String::from), cosa }; if !out.contains(&t) { out.push(t) } };
        if cerca(&self.impronte, &voce(&crypto::sha256_hex(b))) { di(Cosa::Virus("MalwareBazaar".into())) }
        if let Some(s) = &mut self.regole && let Ok(r) = s.scan(b) {
            for x in r.matching_rules() {
                let voto = x.metadata().find_map(|(k, v)| match v { yara_x::MetaValue::Integer(n) if k == "score" => Some(n), _ => None }).unwrap_or(75);
                let n = x.identifier().to_string();
                di(if voto >= 75 && !n.to_uppercase().contains("SUSP") { Cosa::Virus(n) } else { Cosa::Sospetto(n) });
            }
        }
        if b.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]) && let Some(c) = macro_note(&macro_di(b)) { di(c) }
        // The heading may be a little further on: readers accept it.
        if b[..b.len().min(1024)].windows(5).any(|w| w == b"%PDF-") && let Some(c) = pdf_note(b) { di(c) }
        // At the first level check.rs already tells what the names say.
        if dentro.is_some() && (b.starts_with(b"MZ") || b.starts_with(b"\x7fELF")) { di(Cosa::Programma) }
        if sotto == 0 { return }
        let mut figli = vec![];
        if b.starts_with(b"PK\x03\x04") { figli = spacchetta(b, self.resta) }
        else if b.starts_with(&[0x1f, 0x8b]) { let mut d = vec![]; let _ = flate2::read::MultiGzDecoder::new(b).take(self.resta as u64).read_to_end(&mut d); figli.push((nome.trim_end_matches(".gz").into(), d)) }
        self.resta = self.resta.saturating_sub(figli.iter().map(|x| x.1.len()).sum());
        for (n, d) in figli { self.guarda(file, Some(dentro.unwrap_or(&n)), &n, &d, sotto - 1, out) }
    }
}
fn esamina(file: &[(String, Vec<u8>)], regole: Option<yara_x::Scanner>, impronte: Vec<u8>) -> Vec<Trovato> {
    let (mut o, mut out) = (Occhi { regole, impronte, resta: 60 << 20, visti: 0 }, vec![]);
    for (i, (n, b)) in file.iter().enumerate() { o.guarda(i, None, n, b, 3, &mut out) }
    // An archive that isn't compressed shows what it holds: where it really is, is enough.
    let dentro: Vec<(usize, Cosa)> = out.iter().filter(|t| t.dentro.is_some()).map(|t| (t.file, t.cosa.clone())).collect();
    out.retain(|t| t.dentro.is_some() || !dentro.contains(&(t.file, t.cosa.clone())));
    out
}
/// `posta esamina <folder>`: reads the files from the input and writes what it found. Lists first, then the fence, then the files.
pub fn figlio(dir: &str) -> Result<(), String> {
    let e = |e: &dyn std::fmt::Display| e.to_string();
    let dir = Path::new(dir);
    crate::sanitize::limiti(TEMPO.as_secs())?;
    let regole = yara_x::Rules::deserialize_from(std::io::BufReader::new(std::fs::File::open(dir.join(PRONTE)).map_err(|x| e(&x))?)).map_err(|x| e(&x))?;
    let mut occhio = yara_x::Scanner::new(&regole);
    // The first look prepares everything it needs from the system.
    occhio.scan(b"prova").map_err(|x| e(&x))?;
    let impronte = std::fs::read(dir.join("impronte")).unwrap_or_default();
    crate::sanitize::recinto(&[libc::SYS_mprotect, libc::SYS_gettid, libc::SYS_tgkill, libc::SYS_clock_nanosleep, libc::SYS_nanosleep, libc::SYS_sched_getaffinity])?;
    let mut b = vec![];
    std::io::stdin().lock().read_to_end(&mut b).map_err(|x| e(&x))?;
    let (mut r, mut pezzi) = (&b[..], vec![]);
    while !r.is_empty() {
        let (n, dopo) = r.split_first_chunk::<4>().ok_or("dati a metà")?;
        let (x, dopo) = dopo.split_at_checked(u32::from_le_bytes(*n) as usize).ok_or("dati a metà")?;
        pezzi.push(x.to_vec());
        r = dopo;
    }
    drop(b);
    let mut file = vec![];
    let mut l = pezzi.into_iter();
    while let (Some(n), Some(d)) = (l.next(), l.next()) { file.push((String::from_utf8_lossy(&n).into_owned(), d)) }
    let t = serde_json::to_vec(&esamina(&file, Some(occhio), impronte)).map_err(|x| e(&x))?;
    std::io::stdout().write_all(&t).map_err(|x| e(&x))
}
/// The rules, and how many couldn't be read.
fn compila(testo: &str) -> (yara_x::Rules, usize) {
    static INIZIO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^(?:private |global )*rule ").unwrap());
    let mut c = yara_x::Compiler::new();
    if c.add_source(testo).is_ok() { return (c.build(), 0) }
    // One at a time: one that this version doesn't understand must not take the others with it.
    let mut c = yara_x::Compiler::new();
    let taglio: Vec<usize> = INIZIO.find_iter(testo).map(|x| x.start()).collect();
    let moduli: String = testo[..taglio.first().copied().unwrap_or(0)].lines().filter(|l| l.starts_with("import ")).map(|l| format!("{l}\n")).collect();
    let mut rotte = 0;
    for (i, da) in taglio.iter().enumerate() {
        let regola = format!("{moduli}{}", &testo[*da..taglio.get(i + 1).copied().unwrap_or(testo.len())]);
        if c.add_source(regola.as_str()).is_err() { rotte += 1 }
    }
    (c.build(), rotte)
}
/// `posta regole <source> <ready>`: prepares the rules once, so that every check starts at once.
pub fn prepara(fonte: &str, pronte: &str) -> Result<(), String> {
    let _ = std::fs::write("/proc/self/oom_score_adj", "1000");
    let _ = rustix::process::nice(19);
    let testo = std::fs::read_to_string(fonte).map_err(|e| e.to_string())?;
    let (r, rotte) = compila(&testo);
    drop(testo);
    let n = r.iter().count();
    if n == 0 { return Err("nessuna regola".into()) }
    let t = Path::new(pronte).with_extension("nuovo");
    r.serialize_into(std::io::BufWriter::new(std::fs::File::create(&t).map_err(|e| e.to_string())?)).map_err(|e| e.to_string())?;
    std::fs::rename(t, pronte).map_err(|e| e.to_string())?;
    tracing::info!(regole = n, saltate = rotte, "antivirus: regole pronte");
    Ok(())
}

#[cfg(test)]
mod prove {
    use super::*;
    fn zip(f: &[(&str, &[u8])]) -> Vec<u8> { crate::zip::archivio("x", &f.iter().map(|(n, d)| crate::compose::File { nome: (*n).into(), tipo: String::new(), dati: d.to_vec() }).collect::<Vec<_>>()) }
    fn senza(b: &[u8]) -> Vec<Cosa> { esamina(&[("a".into(), b.to_vec())], None, vec![]).into_iter().map(|t| t.cosa).collect() }
    #[test]
    fn regole_anche_negli_archivi() {
        let (r, rotte) = compila("rule VERO { meta: score = 80 strings: $a = \"finto-virus\" condition: $a }\nrule ROTTA { condition: boh }\nrule SUSP_FORSE { strings: $a = \"finto-forse\" condition: $a }\n");
        assert_eq!((r.iter().count(), rotte), (2, 1), "una regola sbagliata non toglie le altre");
        // What is written on disk works the same.
        let r = yara_x::Rules::deserialize(r.serialize().unwrap()).unwrap();
        let file = [("pulito.txt".to_string(), b"ciao".to_vec()), ("a.zip".into(), zip(&[("dentro.zip", &zip(&[("b.bin", b"un finto-virus qui")])), ("c.txt", b"finto-forse")]))];
        let l = esamina(&file, Some(yara_x::Scanner::new(&r)), vec![]);
        assert_eq!(l.iter().map(|t| (t.file, &t.cosa)).collect::<Vec<_>>(), [(1, &Cosa::Virus("VERO".into())), (1, &Cosa::Sospetto("SUSP_FORSE".into()))]);
        assert!(l[0].dentro.as_deref().is_some_and(|d| d.ends_with("dentro.zip")));
    }
    #[test]
    fn impronte_note() {
        let l = impronte(righe(format!("# sha256\n\"2026-12-27\", \"{}\", \"d41d8cd98f00b204e9800998ecf8427e\"\n", crypto::sha256_hex(b"cattivo")).as_bytes()));
        let d = std::env::temp_dir().join(format!("posta-virus-{}", crypto::nuovo_id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("impronte");
        unisci(&f, l, 1000).unwrap();
        unisci(&f, vec![voce("altro")], 1001).unwrap();
        let b = std::fs::read(&f).unwrap();
        assert_eq!(b.len(), 40);
        assert_eq!(esamina(&[("a".into(), b"cattivo".to_vec()), ("b".into(), b"buono".to_vec())], None, b), [Trovato { file: 0, dentro: None, cosa: Cosa::Virus("MalwareBazaar".into()) }]);
        unisci(&f, vec![], 1000 + RICORDA).unwrap();
        assert_eq!(std::fs::read(&f).unwrap().len(), 20, "le vecchie si dimenticano");
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn siti_noti() {
        let d = std::env::temp_dir().join(format!("posta-siti-{}", crypto::nuovo_id()));
        let e = Elenchi::nuovi(&d, None, None);
        std::fs::create_dir_all(&e.dir).unwrap();
        // Compressed, as it comes from the service.
        let gz = { use std::io::Write; let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::default()); z.write_all("# id,url\n\"1\",\"2026-12-27\",\"http://cattivo.example/a.exe\",\"online\",\"https://urlhaus.abuse.ch/url/1/\"\n\"2\",\"2026-12-27\",\"https://github.com/x/y/z.zip\",\"online\"\n".as_bytes()).unwrap(); z.finish().unwrap() };
        unisci(&e.dir.join("siti"), siti(righe(&gz)), 1).unwrap();
        let u = |s: &str| url::Url::parse(s).unwrap();
        let l = e.pericolosi(&[u("https://cattivo.example/a.exe#x"), u("https://cattivo.example/altro"), u("https://github.com/x/y/z.zip"), u("https://github.com/anna"), u("https://urlhaus.abuse.ch/url/1/")]);
        assert_eq!(l.iter().map(|x| x.1).collect::<Vec<_>>(), [true, false, true]);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn pdf() {
        assert_eq!(senza(b"%PDF-1.7\n1 0 obj <</OpenAction 2 0 R>> 2 0 obj <</S /JavaScript /JS (app.alert(1))>>"), [Cosa::PdfCheParte]);
        assert_eq!(senza(b"%PDF-1.7\n<</OpenAction <</S /Launch /F (cmd.exe)>>>>"), [Cosa::PdfAvvia]);
        assert_eq!(senza(b"%PDF-1.7\n<</JS (calcola())>> un modulo da riempire"), []);
        let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
        z.write_all(b"<</AA 3 0 R>> <</S/JavaScript/JS(x)>>").unwrap();
        let b = [&b"%PDF-1.7\n<</Type /ObjStm /N 2>>\nstream\n"[..], &z.finish().unwrap(), b"\nendstream"].concat();
        assert_eq!(senza(&b), [Cosa::PdfCheParte], "anche nella parte compressa");
    }
    /// The example of the specification (MS-OVBA 3.2.2).
    #[test]
    fn macro_compresse() {
        let b = [0x01, 0x2F, 0xB0, 0x00, 0x23, 0x61, 0x61, 0x61, 0x62, 0x63, 0x64, 0x65, 0x82, 0x66, 0x00, 0x70, 0x61, 0x67, 0x68, 0x69, 0x6A, 0x01, 0x38, 0x08, 0x61, 0x6B, 0x6C, 0x00, 0x30, 0x6D, 0x6E, 0x6F, 0x70, 0x06, 0x71, 0x02, 0x70, 0x04, 0x10, 0x72, 0x73, 0x74, 0x75, 0x76, 0x10, 0x77, 0x78, 0x79, 0x7A, 0x00, 0x3C];
        assert_eq!(String::from_utf8_lossy(&srotola(&b)), "#aaabcdefaaaaghijaaaaaklaaamnopqaaaaaaaaaaaarstuvwxyzaaa");
        for i in 0..b.len() { srotola(&b[..i]); }
    }
    #[test]
    fn macro_nei_documenti() {
        // Uncompressed block of literals: eight letters after every zero.
        let doc = |codice: &str| {
            let mut d = vec![];
            for p in codice.as_bytes().chunks(8) { d.push(0); d.extend(p) }
            let t = (0xb000 | (d.len() - 1)) as u16;
            let mut c = cfb::CompoundFile::create(Cursor::new(vec![])).unwrap();
            c.create_storage("/VBA").unwrap();
            c.create_stream("/VBA/Module1").unwrap().write_all(&[&[7, 7, 7, 1][..], &t.to_le_bytes(), &d].concat()).unwrap();
            c.into_inner().into_inner()
        };
        let cattivo = doc("Attribute VB_Name = \"Module1\"\r\nSub AutoOpen()\r\nCreateObject(\"WScript.Shell\").Run \"x\"\r\nEnd Sub\r\n");
        assert_eq!(senza(&cattivo), [Cosa::MacroCheParte]);
        assert_eq!(senza(&zip(&[("vbaProject.bin", &cattivo)])), [Cosa::MacroCheParte], "nei documenti nuovi sta in un archivio");
        assert_eq!(senza(&doc("Attribute VB_Name = \"Module1\"\r\nSub Somma()\r\nEnd Sub\r\n")), [Cosa::Macro]);
        assert_eq!(senza(&doc("Attribute VB_Name = \"Foglio1\"\r\n")), []);
    }
    #[test]
    fn archivi_costruiti_male() {
        let b = zip(&[("a.txt", &[0; 5000])]);
        assert_eq!(spacchetta(&b, 1000)[0].1.len(), 1000, "non oltre il limite");
        for i in 0..b.len() { let mut x = b.clone(); x[i] ^= 0xff; spacchetta(&x, 10_000); spacchetta(&b[..i], 10_000); }
        assert_eq!(senza(&zip(&[("a.txt", b"MZ programma")])), [Cosa::Programma]);
    }
}
