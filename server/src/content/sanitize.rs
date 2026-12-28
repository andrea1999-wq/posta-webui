//! Every message is considered hostile. Everything that isn't plain formatting is removed here;
//! the browser then shows the result in an isolated frame, without scripts and without network.
use crate::{crypto, css, error::{Errore, Esito}, trackers};
use regex::Regex;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{borrow::Cow, cell::RefCell, collections::{BTreeSet, HashMap, HashSet}, sync::{Arc, LazyLock, Mutex}};

macro_rules! re { ($n:ident, $r:expr) => { static $n: LazyLock<Regex> = LazyLock::new(|| Regex::new($r).unwrap()); } }
re!(DATI_SICURI, r"(?i)^data:image/(png|jpe?g|gif|webp|avif|bmp|x-icon|vnd\.microsoft\.icon);base64,[a-z0-9+/=]+$");
re!(COLLEGAMENTO, r"(?i)^(https?://|mailto:|tel:)");
re!(PARTE, r"^[1-9]\d{0,4}(\.[1-9]\d{0,4}){0,9}$");

const TAG: &[&str] = &["a", "abbr", "address", "article", "aside", "b", "bdi", "bdo", "big", "blockquote", "br", "caption", "center", "cite", "code", "col", "colgroup",
    "dd", "del", "details", "dfn", "div", "dl", "dt", "em", "figcaption", "figure", "font", "footer", "h1", "h2", "h3", "h4", "h5", "h6", "header", "hr", "i", "img",
    "ins", "kbd", "li", "main", "mark", "nav", "ol", "p", "pre", "q", "s", "samp", "section", "small", "span", "strike", "strong", "sub", "summary", "sup", "table",
    "tbody", "td", "tfoot", "th", "thead", "time", "tr", "tt", "u", "ul", "var", "wbr"];
const VIA_CON_CONTENUTO: &[&str] = &["script", "style", "textarea", "option", "noscript", "title", "template", "xmp", "noembed", "noframes", "iframe", "object", "svg", "math", "select", "button", "audio", "video"];

pub fn parte_valida(s: &str) -> bool { PARTE.is_match(s) }
pub fn norma_cid(c: &str) -> String { c.trim().trim_start_matches('<').trim_end_matches('>').to_lowercase() }

/// Where an image attached to the message is.
#[derive(Clone, Serialize, Deserialize)]
pub enum Allegata { Dati(String), /** IMAP part the browser will load later. */ Parte(String) }

#[derive(Default, Serialize, Deserialize)]
pub struct Fonti {
    pub remote: bool,
    /// Remote images already downloaded by the server, as `data:`.
    pub scaricate: HashMap<String, Option<String>>,
    /// Attached images, by normalised Content-ID.
    pub cid: HashMap<String, Allegata>,
    /// How the images this server uses to know whether a message was opened begin: rereading one's own message, or
    /// a reply quoting it, isn't an opening, and they aren't other people's content to report.
    #[serde(default)]
    pub nostre: String,
    /// Tracking pixels are treated like other images. Off by default: they aren't downloaded even with images on.
    #[serde(default)]
    pub lascia_pixel: bool,
}
#[derive(Default)]
struct Conto { bloccate: usize, segnali: usize, immagini: usize, tabelle: usize, viste: Vec<String>, cid: HashSet<String>, trovate: trackers::Trovate, pixel: HashSet<String>, chi: BTreeSet<String>, passati: BTreeSet<String> }

#[derive(Serialize, Deserialize)]
pub struct Pulito { pub html: String, pub css: String, pub bloccate: usize, pub elaborato: bool, pub cid: HashSet<String>, /** Remote images found. */ pub remote: Vec<String>, /** Tracking pixels and who is behind them: they don't count among the blocked ones. */ pub pixel: usize, pub traccia: Vec<String>, /** Pixels discovered only after downloading them: the sender may already know. */ pub passati: Vec<String> }

/// Address the server agrees to fetch.
pub fn immagine_remota(u: &str) -> Option<url::Url> {
    let u = url::Url::parse(u).ok()?;
    (matches!(u.scheme(), "http" | "https") && u.username().is_empty() && u.password().is_none() && matches!(u.port(), None | Some(80 | 443)) && u.host_str().is_some()).then_some(u)
}

fn risorsa(u: &str, f: &Fonti, c: &mut Conto) -> Option<Allegata> {
    let u = u.trim();
    if u.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("cid:")) {
        let k = norma_cid(&percent_encoding::percent_decode_str(&u[4..]).decode_utf8_lossy());
        let r = f.cid.get(&k)?.clone();
        if let Allegata::Dati(d) = &r && !DATI_SICURI.is_match(d) { return None }
        c.cid.insert(k);
        return Some(r);
    }
    if u.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("data:")) {
        let d: String = u.chars().filter(|c| !c.is_whitespace()).collect();
        return DATI_SICURI.is_match(&d).then_some(Allegata::Dati(d));
    }
    let intero = trackers::intero(u);
    let basso = intero.to_lowercase();
    if basso.starts_with("http://") || basso.starts_with("https://") {
        if !f.nostre.is_empty() && basso.starts_with(&f.nostre) { return None }
        if let Ok(x) = url::Url::parse(&intero) && let Some(chi) = trackers::noto(&x).or_else(|| c.trovate.invisibili.contains(&intero).then(|| trackers::nome(&x))) {
            c.pixel.insert(intero.clone());
            c.chi.insert(chi);
            if !f.lascia_pixel { return None }
        }
        if immagine_remota(&intero).is_some() {
            c.viste.push(intero.clone());
            if f.remote && let Some(Some(d)) = f.scaricate.get(&intero) && DATI_SICURI.is_match(d) {
                // It didn't tell its size, and it's really a dot: it has already been requested, and the reader must know.
                if c.trovate.mute.contains(&intero) && trackers::un_punto(d) && let Ok(x) = url::Url::parse(&intero) { c.passati.insert(trackers::nome(&x)); }
                return Some(Allegata::Dati(d.clone()))
            }
        }
        c.bloccate += 1;
    }
    None
}
fn solo_dati(a: Option<Allegata>) -> Option<String> {
    match a { Some(Allegata::Dati(d)) => Some(d), _ => None }
}

/// Content of the <style> elements, as a browser delimits it.
pub fn fogli(html: &str) -> Vec<&str> {
    let basso = html.to_ascii_lowercase();
    let (mut out, mut i) = (vec![], 0);
    while let Some(p) = basso[i..].find("<style").map(|p| i + p) {
        i = p + 6;
        if !basso[i..].starts_with([' ', '\t', '\r', '\n', '/', '>']) { continue }
        let Some(a) = basso[i..].find('>').map(|x| i + x + 1) else { break };
        let f = basso[a..].find("</style").map_or(html.len(), |x| a + x);
        out.push(&html[a..f]);
        i = f;
    }
    out
}

/// `<body>` can't go inside our page: it becomes a block, so its colours still wrap the message.
fn corpo_in_blocco(html: &str) -> Cow<'_, str> {
    static CORPO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)<body\b((?:"[^"]*"|'[^']*'|[^"'>])*)>"#).unwrap());
    static TINTA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)(?:^|\s)(bgcolor|text)\s*=\s*["']?\s*(#?[a-z0-9]{3,20})\b"#).unwrap());
    static STILE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)(^|\s)style\s*=\s*(["'])"#).unwrap());
    CORPO.replace_all(html, |c: &regex::Captures| {
        // On a block these attributes mean nothing: as style they do. What the message's own style says comes after and wins.
        let tinte: String = TINTA.captures_iter(&c[1]).map(|t| format!("{}: {}; ", if t[1].eq_ignore_ascii_case("text") { "color" } else { "background-color" }, &t[2])).collect();
        let attributi = if tinte.is_empty() { c[1].to_string() } else if STILE.is_match(&c[1]) { STILE.replace(&c[1], |s: &regex::Captures| format!("{}style={}{tinte}", &s[1], &s[2])).into_owned() } else { format!("{} style=\"{tinte}\"", c[1].trim_end_matches('/')) };
        format!("<div{attributi}>")
    })
}

/// The HTML reader compares every attribute with all the previous ones of its tag: with 100,000 it means
/// billions of comparisons. No real message has a thousand, so the ones after that are dropped here.
/// It follows the states of the HTML standard but not comments and raw text: whoever gets around it only
/// finds the limits of the separate process.
const MAX_ATTRIBUTI: usize = 1000;
fn pochi_attributi(html: &str) -> Cow<'_, str> {
    #[derive(Clone, Copy)]
    enum S { Testo, Tag, Prima, Nome, Dopo, Uguale, Virgolette(u8), Valore }
    let b = html.as_bytes();
    let (mut s, mut n, mut preso, mut taglio, mut out) = (S::Testo, 0, 0, None, String::new());
    for (i, &c) in b.iter().enumerate() {
        let vuoto = matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 12);
        let nuovo = match s {
            S::Testo => {
                let j = if b.get(i + 1) == Some(&b'/') { i + 2 } else { i + 1 };
                if c == b'<' && b.get(j).is_some_and(u8::is_ascii_alphabetic) { n = 0; s = S::Tag }
                continue
            }
            S::Virgolette(q) => { if c == q { s = S::Prima } continue }
            _ if c == b'>' => {
                // Both ends of the cut are next to an ASCII character, so never inside a letter.
                if let Some(t) = taglio.take() { out.push_str(&html[preso..t]); preso = i }
                s = S::Testo;
                continue
            }
            S::Tag => { if vuoto || (c == b'/' && b[i - 1] != b'<') { s = S::Prima } false }
            S::Prima => !vuoto && c != b'/',
            S::Nome | S::Dopo if c == b'/' => { s = S::Prima; false }
            S::Nome | S::Dopo if c == b'=' => { s = S::Uguale; false }
            S::Nome => { if vuoto { s = S::Dopo } false }
            S::Dopo => !vuoto,
            S::Uguale => { if !vuoto { s = if c == b'"' || c == b'\'' { S::Virgolette(c) } else { S::Valore } } false }
            S::Valore => { if vuoto { s = S::Prima } false }
        };
        if nuovo { n += 1; s = S::Nome; if n > MAX_ATTRIBUTI && taglio.is_none() { taglio = Some(i) } }
    }
    if preso == 0 && taglio.is_none() { return html.into() }
    out.push_str(&html[preso..taglio.unwrap_or(html.len())]);
    out.into()
}

pub fn pulisci(html: &str, f: Arc<Fonti>) -> Pulito {
    let html = &*pochi_attributi(html);
    let stili = fogli(html);
    let conto = RefCell::new(Conto { trovate: trackers::cerca(html, &stili), ..Default::default() });
    let css = stili.iter().map(|s| css::foglio(s, &mut |u| solo_dati(risorsa(u, &f, &mut conto.borrow_mut())))).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
    if css::quante_regole(&css) >= 5 { conto.borrow_mut().segnali += 2 }

    // ammonia can change an attribute's value but not its name: images to load later
    // come out with a random mark, replaced at the end.
    let segno = format!("parte-{}-", crypto::b64u(&crypto::casuali::<12>()));
    let conto = Arc::new(Mutex::new(conto.into_inner()));
    let mut p = ammonia::Builder::empty();
    p.tags(TAG.iter().copied().collect()).clean_content_tags(VIA_CON_CONTENUTO.iter().copied().collect())
        .generic_attributes(["style", "class", "dir", "lang", "title", "align", "valign", "width", "height", "bgcolor"].into())
        .tag_attributes(HashMap::from([
            ("a", ["href", "name"].into()), ("img", ["src", "alt", "border", "hspace", "vspace"].into()), ("font", ["color", "face", "size"].into()),
            ("table", ["border", "cellpadding", "cellspacing", "background", "frame", "rules", "summary"].into()),
            ("td", ["colspan", "rowspan", "background", "nowrap", "abbr", "headers", "scope"].into()), ("th", ["colspan", "rowspan", "background", "nowrap", "abbr", "headers", "scope"].into()),
            ("tr", ["background"].into()), ("div", ["background"].into()), ("col", ["span"].into()), ("colgroup", ["span"].into()), ("ol", ["start", "type", "reversed"].into()),
            ("ul", ["type"].into()), ("li", ["value", "type"].into()), ("time", ["datetime"].into()), ("hr", ["size", "noshade", "color"].into()), ("details", ["open"].into()),
        ]))
        .set_tag_attribute_value("a", "target", "_blank")
        .link_rel(Some("noopener noreferrer nofollow"))
        .url_schemes(["http", "https", "mailto", "tel", "cid", "data"].into())
        .url_relative(ammonia::UrlRelative::PassThrough);
    let (segno2, conto2) = (segno.clone(), conto.clone());
    p.attribute_filter(move |tag, attr, v| -> Option<Cow<'_, str>> {
        let mut c = conto2.lock().unwrap_or_else(|e| e.into_inner());
        match attr {
            "style" => {
                let s = css::in_linea(v, &mut |u| solo_dati(risorsa(u, &f, &mut c)));
                if s.to_lowercase().contains("background") { c.segnali += 1 }
                (!s.is_empty()).then_some(Cow::Owned(s))
            }
            "bgcolor" => { c.segnali += 1; v.chars().all(|x| x.is_ascii_alphanumeric() || "# (),.%".contains(x)).then(|| v.into()) }
            "background" => { c.segnali += 1; solo_dati(risorsa(v, &f, &mut c)).map(Cow::Owned) }
            "href" => { let h = v.trim(); 
                // The bait around our own read pixel (openings.rs): whoever rereads or quotes the message must not follow it.
                let nostro = !f.nostre.is_empty() && h.to_lowercase().starts_with(&f.nostre);
                (tag == "a" && !nostro && COLLEGAMENTO.is_match(h)).then(|| h.to_string().into()) }
            "src" => {
                c.immagini += 1;
                match risorsa(v, &f, &mut c)? {
                    Allegata::Dati(d) => Some(d.into()),
                    Allegata::Parte(p) => parte_valida(&p).then(|| format!("{segno2}{p}").into()),
                }
            }
            "width" if tag == "table" => {
                c.tabelle += 1;
                if v.ends_with('%') || v.trim().trim_end_matches("px").parse::<u32>().is_ok_and(|n| n >= 400) { c.segnali += 1 }
                Some(v.into())
            }
            _ => Some(v.into()),
        }
    });
    let out = p.clean(&corpo_in_blocco(html)).to_string();
    drop(p);
    let mut c = std::mem::take(&mut *conto.lock().unwrap_or_else(|e| e.into_inner()));
    if c.immagini >= 3 { c.segnali += 1 }
    if c.tabelle >= 2 { c.segnali += 1 }
    let da_dopo = Regex::new(&format!(r#" src="{}([0-9.]+)""#, regex::escape(&segno))).expect("espressione valida");
    c.viste.sort();
    c.viste.dedup();
    Pulito { html: da_dopo.replace_all(&out, " data-posta-part=\"$1\"").into_owned(), css, bloccate: c.bloccate, elaborato: c.segnali >= 3, cid: c.cid, remote: c.viste, pixel: c.pixel.len(), traccia: c.chi.into_iter().collect(), passati: c.passati.into_iter().collect() }
}

/// HTML written by the user in the editor: this is cleaned too before leaving.
pub fn pulisci_in_uscita(html: &str) -> String {
    let html = &*pochi_attributi(html);
    let mut p = ammonia::Builder::empty();
    p.tags(["a", "b", "blockquote", "br", "code", "div", "em", "h1", "h2", "h3", "h4", "hr", "i", "img", "li", "ol", "p", "pre", "s", "span", "strike", "strong", "sub", "sup", "table", "tbody", "td", "th", "thead", "tr", "u", "ul", "font", "center"].into())
        .clean_content_tags(VIA_CON_CONTENUTO.iter().copied().collect())
        .generic_attributes(["style", "dir", "align"].into())
        .tag_attributes(HashMap::from([("a", ["href", "title"].into()), ("img", ["src", "alt", "width", "height"].into()), ("font", ["color", "face", "size"].into()),
            ("td", ["colspan", "rowspan"].into()), ("th", ["colspan", "rowspan"].into()), ("blockquote", ["type"].into())]))
        .url_schemes(["http", "https", "mailto", "tel", "data"].into())
        .url_relative(ammonia::UrlRelative::Deny)
        .link_rel(None)
        .attribute_filter(|tag, attr, v| match attr {
            "href" => COLLEGAMENTO.is_match(v.trim()).then(|| v.into()),
            "src" => { let d: String = v.chars().filter(|c| !c.is_whitespace()).collect(); (tag == "img" && (DATI_SICURI.is_match(&d) || immagine_remota(v).is_some())).then(|| if d.starts_with("data:") { d.into() } else { v.into() }) }
            "style" => Some(css::in_linea(v, &mut |_| None)).filter(|s| !s.is_empty()).map(Cow::Owned),
            _ => Some(v.into()),
        });
    p.clean(html).to_string()
}
pub fn testo_da_html(html: &str) -> String {
    html2text::config::plain_no_decorate().no_table_borders().link_footnotes(false).allow_width_overflow().string_from_read(html.as_bytes(), 76)
        .unwrap_or_else(|_| mail_parser::decoders::html::html_to_text(html))
}
pub fn scappa(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

// ---- separate process ----------------------------------------------------------------------------

/// Reading hostile HTML can cost minutes of computation or exhaust the stack, and no list of tricks
/// is complete. So it's done in a separate process, without keys in the environment and with limits on
/// time and memory: if it hangs or crashes, the server doesn't notice.
#[derive(Serialize, Deserialize)]
pub enum Lavoro<'a> { Arrivo { html: Cow<'a, str>, fonti: Cow<'a, Fonti> }, Uscita { html: Cow<'a, str> }, Fatture { dati: Cow<'a, str> } }
impl Clone for Fonti { fn clone(&self) -> Self { Fonti { remote: self.remote, scaricate: self.scaricate.clone(), cid: self.cid.clone(), nostre: self.nostre.clone(), lascia_pixel: self.lascia_pixel } } }

const TEMPO: std::time::Duration = std::time::Duration::from_secs(10);

async fn a_parte<T: DeserializeOwned>(l: &Lavoro<'_>) -> Esito<T> {
    use tokio::{io::{AsyncReadExt, AsyncWriteExt}, process::Command, sync::Semaphore};
    static POSTI: Semaphore = Semaphore::const_new(2);
    let guasto = |e: &dyn std::fmt::Display| Errore::Interno(format!("pulizia del messaggio: {e}"));
    let dati = serde_json::to_vec(l).map_err(|e| guasto(&e))?;
    let _posto = POSTI.acquire().await;
    // /proc/self/exe stays valid even if the program is updated while running.
    let mut p = Command::new("/proc/self/exe").arg("pulisci").env_clear().current_dir("/").kill_on_drop(true)
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().map_err(|e| guasto(&e))?;
    let (mut dentro, mut fuori) = (p.stdin.take().expect("aperto"), p.stdout.take().expect("aperto"));
    let mut out = vec![];
    let lavoro = async {
        let scrivi = async { let r = dentro.write_all(&dati).await; drop(dentro); r };
        let (a, b) = tokio::join!(scrivi, fuori.read_to_end(&mut out));
        a.and(b)?;
        p.wait().await
    };
    match tokio::time::timeout(TEMPO, lavoro).await {
        Ok(Ok(s)) if s.success() => serde_json::from_slice(&out).map_err(|e| guasto(&e)),
        Ok(Ok(s)) => Err(guasto(&s)),
        Ok(Err(e)) => Err(guasto(&e)),
        Err(_) => Err(guasto(&"tempo scaduto")),
    }
}
/// From here on the process can only read what it was given, write the result and use memory: no
/// files, no network, no other programs. Even someone finding a flaw in the HTML reader would reach
/// neither the database nor the key. What isn't listed doesn't stop the process, it answers "forbidden".
/// `altre`: calls a particular job also needs.
pub fn recinto(altre: &[libc::c_long]) -> Result<(), String> {
    use seccompiler::{BpfProgram, SeccompAction, SeccompFilter};
    let l = [libc::SYS_read, libc::SYS_readv, libc::SYS_write, libc::SYS_writev, libc::SYS_close, libc::SYS_fstat, libc::SYS_lseek, libc::SYS_mmap, libc::SYS_munmap, libc::SYS_mremap, libc::SYS_madvise, libc::SYS_brk,
        libc::SYS_futex, libc::SYS_getrandom, libc::SYS_clock_gettime, libc::SYS_sched_yield, libc::SYS_rt_sigreturn, libc::SYS_rt_sigprocmask, libc::SYS_rt_sigaction, libc::SYS_sigaltstack, libc::SYS_exit, libc::SYS_exit_group];
    let f = SeccompFilter::new(l.iter().chain(altre).map(|n| (*n, vec![])).collect(), SeccompAction::Errno(libc::EPERM as u32), SeccompAction::Allow, std::env::consts::ARCH.try_into().map_err(|e| format!("recinto: {e}"))?).map_err(|e| format!("recinto: {e}"))?;
    let p: BpfProgram = f.try_into().map_err(|e| format!("recinto: {e}"))?;
    let sbagliato = || format!("recinto: {}", std::io::Error::last_os_error());
    let prog = libc::sock_fprog { len: p.len().try_into().map_err(|_| "recinto: troppo lungo")?, filter: p.as_ptr().cast::<libc::sock_filter>().cast_mut() };
    // With prctl and not `seccompiler::apply_filter`: that one uses the "seccomp" call, which the systemd service doesn't allow.
    // SAFETY: `prog` points to instructions alive until the end of the call; `seccompiler::sock_filter` has the same C layout as libc's.
    unsafe {
        if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 { return Err(sbagliato()) }
        if libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &raw const prog) != 0 { return Err(sbagliato()) }
    }
    Ok(())
}
fn limite(r: rustix::process::Resource, n: u64) -> Result<(), String> { rustix::process::setrlimit(r, rustix::process::Rlimit { current: Some(n), maximum: Some(n) }).map_err(|e| e.to_string()) }
/// For whoever reads what strangers wrote: little time, no file.
pub fn limiti(secondi: u64) -> Result<(), String> {
    use rustix::process::Resource;
    // If the machine runs out of memory, the system must stop this process and not the server.
    let _ = std::fs::write("/proc/self/oom_score_adj", "1000");
    limite(Resource::Cpu, secondi)?;
    limite(Resource::Fsize, 0)?;
    limite(Resource::Core, 0)
}
/// The child process: reads a job, writes the result, ends.
pub fn figlio() -> Result<(), String> {
    limiti(TEMPO.as_secs())?;
    limite(rustix::process::Resource::As, 384 * 1024 * 1024)?;
    recinto(&[])?;
    let l: Lavoro = serde_json::from_reader(std::io::BufReader::new(std::io::stdin())).map_err(|e| e.to_string())?;
    let out = std::io::BufWriter::new(std::io::stdout());
    match l {
        Lavoro::Arrivo { html, fonti } => serde_json::to_writer(out, &pulisci(&html, Arc::new(fonti.into_owned()))),
        Lavoro::Fatture { dati } => serde_json::to_writer(out, &crate::invoices::leggi(&base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &*dati).map_err(|e| e.to_string())?)),
        Lavoro::Uscita { html } => { let h = pulisci_in_uscita(&html); let t = testo_da_html(&h); serde_json::to_writer(out, &(h, t)) }
    }.map_err(|e| e.to_string())
}
/// `None` if the message is built so that it can't be read.
pub async fn pulisci_a_parte(html: &str, fonti: &Fonti) -> Option<Pulito> {
    a_parte(&Lavoro::Arrivo { html: html.into(), fonti: Cow::Borrowed(fonti) }).await.inspect_err(|e| tracing::warn!(errore = %e, "messaggio non mostrato")).ok()
}
/// The invoices written in a file; none if it isn't an invoice, or if it can't be read within the limits.
pub async fn fatture_a_parte(b: &[u8]) -> Vec<crate::invoices::Fattura> {
    a_parte(&Lavoro::Fatture { dati: crypto::b64(b).into() }).await.inspect_err(|e| tracing::warn!(errore = %e, "fattura non letta")).unwrap_or_default()
}
/// Cleaned HTML and plain text version of what is about to leave.
pub async fn uscita_a_parte(html: &str) -> Esito<(String, String)> {
    a_parte(&Lavoro::Uscita { html: html.into() }).await.map_err(|e| { tracing::warn!(errore = %e, "testo da spedire non leggibile"); Errore::Dati(tr!("Il testo è costruito in modo anomalo, forse nella parte citata: toglila e riprova.")) })
}

#[cfg(test)]
mod prove {
    use super::*;
    const PIXEL: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";
    fn cid() -> HashMap<String, Allegata> { [("logo@example.com".into(), Allegata::Dati(PIXEL.into())), ("dopo@x".into(), Allegata::Parte("2.1".into()))].into() }
    fn giro(html: &str, remote: bool, dati: Option<&str>) -> Pulito {
        let p = pulisci(html, Fonti { cid: cid(), ..Default::default() }.into());
        if !remote { return p }
        let m = p.remote.iter().map(|u| (u.clone(), dati.map(String::from))).collect();
        pulisci(html, Fonti { remote: true, scaricate: m, cid: cid(), ..Default::default() }.into())
    }
    fn innocuo(nome: &str, p: &Pulito) {
        let tutto = format!("{}\n{}", p.html, p.css).replace("&quot;", "\"").replace("&#39;", "'");
        for r in [r"(?i)<script", r"(?i)<[^>]*\son[a-z]+\s*=", r"(?i)javascript:", r"(?i)vbscript:", r"(?i)expression\s*\(", r"(?i)<(iframe|frame|frameset|object|embed|applet|form|input|button|select|textarea|meta|link|base|svg|math|video|audio|isindex)\b",
            r"(?i)@import", r"(?i)-moz-binding|behavior\s*:", r"(?i)</style", r#"(?i)\b(src|background)\s*=\s*["']?(https?:|/)"#, r#"(?i)url\(\s*["']?(https?:|/|h)"#] {
            assert!(!Regex::new(r).unwrap().is_match(&tutto), "{nome}: {r}\n{tutto}");
        }
        for h in Regex::new(r#"(?i)href\s*=\s*["']?((https?:)?//[^"'\s>]+)"#).unwrap().captures_iter(&tutto) { assert!(h[1].contains("//ok.example.com"), "{nome}: {}", &h[1]) }
    }
    #[test]
    fn messaggi_ostili() {
        let d = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/hostile");
        let mut n = 0;
        for f in std::fs::read_dir(d).unwrap() {
            let f = f.unwrap().path();
            let h = std::fs::read_to_string(&f).unwrap();
            for r in [false, true] { innocuo(&f.display().to_string(), &giro(&h, r, Some(PIXEL))) }
            n += 1;
        }
        assert!(n >= 8);
        let leggi = |n: &str| std::fs::read_to_string(format!("{d}/{n}")).unwrap();
        let s = giro(&leggi("script-tags.html"), false, None);
        assert!(s.html.contains("<p>Hello</p>") && !s.html.contains("document.cookie"), "{}", s.html);
        let l = giro(&leggi("javascript-urls.html"), false, None).html;
        assert!(l.contains("https://ok.example.com/page") && l.contains("noopener noreferrer nofollow") && l.contains("_blank") && l.contains("mailto:user@example.com") && !l.contains("/relative/path") && !l.contains("data:text"), "{l}");
        let r = giro(&leggi("remote-pixels.html"), false, None);
        assert!(r.bloccate + r.pixel >= 5 && r.pixel >= 2 && !r.html.contains("tracker.example.com") && r.html.contains(PIXEL) && !r.html.contains("srcset"), "{} {}", r.bloccate, r.html);
        let a = giro(&leggi("remote-pixels.html"), true, Some(PIXEL));
        assert!(!a.remote.iter().any(|u| u.contains(":8443")), "le porte non comuni non si scaricano mai");
        assert_eq!(giro("<img src='https://img.example.com:8443/a.png' width=600>", true, Some(PIXEL)).bloccate, 1);
        let c = giro(&leggi("css-expressions.html"), false, None);
        assert!(c.css.contains("color: red") && !c.css.contains("blue") && c.html.contains("color: green"), "{}\n{}", c.css, c.html);
        let v = giro(&leggi("svg-payloads.html"), false, None);
        assert!(v.html.contains("<p>after</p>") && !v.html.contains("alert") && !v.html.to_lowercase().contains("svg"), "{}", v.html);
        assert!(!giro(&leggi("forms.html"), false, None).html.contains("textarea content"));
        assert!(!giro(&leggi("meta-refresh.html"), false, None).html.contains("Title text"));
    }
    /// The fence applies to the thread requesting it: the test runs in a separate thread.
    #[test]
    fn nel_recinto_si_pulisce_e_basta() {
        std::thread::spawn(|| {
            let segreto = std::env::temp_dir().join(format!("posta-recinto-{}", crypto::nuovo_id()));
            std::fs::write(&segreto, "x").unwrap();
            let ascolta = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let dove = ascolta.local_addr().unwrap();
            recinto(&[]).unwrap();
            let vietato = |e: std::io::Error| assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied);
            vietato(std::fs::read(&segreto).unwrap_err());
            vietato(std::fs::write(&segreto, "y").unwrap_err());
            vietato(std::fs::remove_file(&segreto).unwrap_err());
            vietato(std::net::TcpStream::connect(dove).unwrap_err());
            vietato(std::process::Command::new("/bin/true").spawn().unwrap_err());
            vietato(std::fs::read("/proc/self/environ").unwrap_err());
            let grande = "<table><tr><td style='color:red'>x</td></tr></table>".repeat(20_000);
            assert!(giro(&grande, false, None).html.contains("color") && pulisci_in_uscita("<p>a</p>").contains("a") && testo_da_html("<p>a</p>").contains('a'));
        }).join().unwrap();
    }
    #[test]
    fn sfondo_del_corpo() {
        for (h, vuole) in [
            (r##"<html><head><title>x</title></head><body bgcolor="#0a1b2c" text="white" class="k"><p style="color:#fff">Ciao</p></body></html>"##, "background-color: #0a1b2c; color: white"),
            (r#"<BODY style="margin:0;background-color:#000000"><p>Ciao</p></BODY>"#, "margin: 0; background-color: #000000"),
            (r#"<body bgcolor=navy style='background: red'>Ciao</body>"#, "background-color: navy; background: red"),
        ] {
            let o = giro(h, false, None).html;
            assert!(o.starts_with("<div") && o.contains(vuole) && o.contains("Ciao") && !o.contains("body"), "{o}");
        }
        let o = giro(r#"<body onload="x()" style="background:url(https://t.example.com/a)" bgcolor="red;position:fixed"><script>1</script>Ciao"#, false, None).html;
        assert!(!o.contains("onload") && !o.contains("script") && !o.contains("example.com") && !o.contains("position"), "{o}");
    }
    #[test]
    fn immagini() {
        for cattivo in ["https://img.example.com/a.png", "/api/x", "data:image/svg+xml;base64,PHN2Zz4=", "data:text/html;base64,PGI+", "javascript:alert(1)"] {
            let o = giro(r#"<img src="https://img.example.com/a.png" alt="A" width="40">"#, true, Some(cattivo));
            assert!(!o.html.contains("src=") && o.html.contains("alt=\"A\"") && o.bloccate == 1, "{}", o.html);
        }
        let o = giro(r#"<img src="cid:dopo@x"><p>testo src="parte-2"</p><img data-posta-part="9" alt="z">"#, false, None);
        assert!(o.html.contains(r#"<img data-posta-part="2.1""#) && !o.html.contains("part=\"9\"") && o.cid.contains("dopo@x"), "{}", o.html);
        let sfondo = r#"<style>.h{background-image:url(https://img.example.com/h.png);color:red}</style><div style="background: url('https://img.example.com/b.png') no-repeat; padding: 4px">x</div>"#;
        let si = giro(sfondo, true, Some(PIXEL));
        assert!(si.css.contains(PIXEL) && si.html.contains(PIXEL) && si.bloccate == 0);
        let no = giro(sfondo, true, None);
        assert!(no.css.contains("color: red") && no.html.contains("padding: 4px") && no.bloccate == 2 && !no.html.contains("url("));
    }
    #[test]
    fn pixel_di_tracciamento() {
        let h = r#"<img src="https://img.example.com/foto.png" width="600"><img src="https://x.awstrack.me/I0/1"><img src="https://negozio.example.com/a?u=7" width="1" height="1"><div style="background:url(https://www.google-analytics.com/collect?a)">x</div>"#;
        for immagini in [false, true] {
            let p = giro(h, immagini, Some(PIXEL));
            assert_eq!((p.pixel, p.traccia.join(","), p.remote.len(), p.bloccate), (3, "Amazon,Google,negozio.example.com".into(), 1, usize::from(!immagini)), "{}", p.html);
            assert_eq!(p.html.matches(PIXEL).count(), usize::from(immagini));
        }
        let p = pulisci(h, Fonti { lascia_pixel: true, ..Default::default() }.into());
        assert_eq!((p.pixel, p.remote.len(), p.bloccate), (3, 4, 4));
        // What can't be recognised before is recognised after, and we say so.
        let muto = r#"<img src="https://negozio.example.com/9f3"><img src="https://negozio.example.com/logo.png" alt="Logo">"#;
        assert_eq!(giro(muto, false, None).passati.len(), 0);
        let dopo = giro(muto, true, Some(PIXEL));
        assert_eq!((dopo.pixel, dopo.passati.join(",")), (0, "negozio.example.com".into()));
        let nostro = pulisci(r#"<img src="https://posta.example.com/i/a.gif" width="1" height="1">"#, Fonti { nostre: "https://posta.example.com/i/".into(), ..Default::default() }.into());
        assert_eq!((nostro.pixel, nostro.bloccate), (0, 0));
        let esca = pulisci(&crate::openings::immagine("https://posta.example.com/i/", "a"), Fonti { nostre: "https://posta.example.com/i/".into(), ..Default::default() }.into());
        assert!(!esca.html.contains("/i/"), "{}", esca.html);
    }
    #[test]
    fn attributi_a_migliaia() {
        let tanti = |sep: &str| (0..100_000).map(|i| format!("a{i}{sep}")).collect::<String>();
        for sep in [" ", "=1 ", "/", "=\"à > b\"", " = 'x' ", "\n"] {
            let h = format!("<b>à</b><p title=\"è\" {}>dopo</p {}><i>fine</i>", tanti(sep), tanti(sep));
            let c = pochi_attributi(&h);
            assert!(c.len() < 40_000 && c.starts_with("<b>à</b><p title=\"è\" a0") && c.contains(">dopo</p ") && c.ends_with("><i>fine</i>"), "{sep:?} {}", c.len());
        }
        // Never closed: the tag is cut, not the server's time.
        assert!(pochi_attributi(&format!("<p {}", tanti(" "))).len() < 10_000);
        // Ordinary messages pass untouched, also with many words in the text and in the values.
        let parole = "una parola = ' \" / ".repeat(3000);
        for h in [format!("<p class=x title='{}'>a < b</p>", "parola ".repeat(3000)), format!("<p>{parole}</p>"), "<br/><td a=1 b = \"2\"c='3'>".repeat(2000), String::new()] {
            assert!(matches!(pochi_attributi(&h), Cow::Borrowed(x) if x == h));
        }
        let p = pulisci(&format!("<p style=\"color:red\" {}>ciao</p>", tanti("=1 ")), Default::default());
        assert!(p.html.contains("color") && p.html.contains("ciao"), "{}", p.html);
    }
    #[test]
    fn semplici_ed_elaborati() {
        assert!(!giro("<div>Ciao,<br><b>domani</b></div><blockquote>q</blockquote>", false, None).elaborato);
        assert!(giro(r##"<style>.a{color:red}.b{color:blue}.c{padding:0}.d{margin:0}.e{font-size:12px}</style><table width="600" bgcolor="#f0f0f0"><tr><td style="background-color:#fff">x</td></tr></table>"##, false, None).elaborato);
    }
    #[test]
    fn in_uscita() {
        let o = pulisci_in_uscita(r#"<p onclick=x style="color:red;background:url(http://x)">Ciao <a href="javascript:x">a</a><a href="https://ok">b</a></p><img src="/api/attachment"><img src="data:image/png;base64,AAAA"><script>1</script>"#);
        assert!(o.contains(r#"<p style="color:red">"#) || o.contains(r#"<p style="color: red">"#), "{o}");
        assert!(!o.contains("javascript") && !o.contains("/api/") && !o.contains("script") && o.contains("https://ok") && o.contains("data:image/png;base64,AAAA"), "{o}");
        assert!(testo_da_html("<p>Here is the <b>report</b>.</p>").contains("Here is the"));
    }
    #[test]
    fn in_uscita_resta_cio_che_fa_la_barra() {
        for (h, resta) in [
            (r#"<font style="font-size: 23px;">a</font>"#, &["font-size: 23px"][..]),
            (r#"<span style="font-family: &quot;Trebuchet MS&quot;, Helvetica, sans-serif; color: rgb(211, 47, 47); background-color: rgb(255, 241, 118);">a</span>"#, &["Trebuchet MS", "color: rgb(211, 47, 47)", "background-color: rgb(255, 241, 118)"]),
            (r#"<div style="text-align: justify;">a</div><h1>b</h1><h2>c</h2><hr><blockquote style="margin: 0 0 0 40px; border: none; padding: 0px;">d</blockquote>"#, &["text-align: justify", "<h1>b</h1>", "<h2>c</h2>", "<hr>", "margin: 0 0 0 40px", "border: none"]),
            (r#"<table style="border-collapse:collapse;width:100%"><tbody><tr><td style="border:1px solid #adb5bd;padding:6px 9px;min-width:40px;vertical-align:top">a</td></tr></tbody></table>"#, &["<table", "border-collapse: collapse", "width: 100%", "<td", "border: 1px solid #adb5bd", "padding: 6px 9px"]),
            (r#"<img src="data:image/png;base64,AAAA" alt="" width="250" style="max-width: 100%; height: auto; width: 250px;">"#, &["width=\"250\"", "max-width: 100%", "height: auto", "width: 250px"]),
        ] {
            let o = pulisci_in_uscita(h);
            for r in resta { assert!(o.contains(r), "{r} manca in {o}"); }
        }
    }
}
