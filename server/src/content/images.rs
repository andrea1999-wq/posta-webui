//! Remote images in messages and sender photos. The server downloads them and puts them in the message:
//! the sender doesn't see the reader's address (but can tell it was opened), and the browser contacts nobody.
use crate::{crypto, icons::Icons, message::normal_domain, network, sanitize::remote_image, types::right_now};
use futures::{StreamExt, stream};
use hickory_resolver::{TokioResolver, proto::rr::RData};
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};
use url::Url;

const MAX: usize = 10 * 1024 * 1024;
const MAX_TOTAL: usize = 15 * 1024 * 1024;
/// Pictures in memory. Those of messages are on the disk too: here are only the ones in use right now.
const MAX_MEMORY: usize = 24 * 1024 * 1024;
const MAX_ENTRIES: usize = 5000;

#[derive(Clone)]
pub struct Image {
    pub kind: String,
    pub data: Vec<u8>,
}
/// What was found (or that there was nothing), until when it holds, and when it was last used.
struct Entry {
    found: Option<Image>,
    until: Instant,
    used: Instant,
}
impl Entry {
    fn weight(&self) -> usize {
        self.found.as_ref().map_or(0, |i| i.data.len())
    }
}

/// The latest pictures, by user and address. The weight is kept up to date instead of being added up at every picture.
#[derive(Default)]
struct Remembered {
    entries: HashMap<(String, String), Entry>,
    weight: usize,
}
impl Remembered {
    fn get(&mut self, key: &(String, String), now: Instant) -> Option<Option<Image>> {
        let entry = self.entries.get_mut(key).filter(|e| e.until > now)?;
        entry.used = now;
        Some(entry.found.clone())
    }
    fn remove(&mut self, key: &(String, String)) {
        if let Some(entry) = self.entries.remove(key) {
            self.weight -= entry.weight()
        }
    }
    fn insert(&mut self, key: (String, String), found: Option<Image>, until: Instant, now: Instant) {
        self.remove(&key);
        let entry = Entry { found, until, used: now };
        self.weight += entry.weight();
        self.entries.insert(key, entry);
        if self.entries.len() <= MAX_ENTRIES && self.weight <= MAX_MEMORY {
            return;
        }
        let weight = &mut self.weight;
        self.entries.retain(|_, e| {
            let valid = e.until > now;
            if !valid {
                *weight -= e.weight()
            }
            valid
        });
        // A little more than needed goes, so that the next pictures don't have to look for room again.
        let mut oldest: Vec<_> = self.entries.iter().map(|(key, e)| (e.used, key.clone())).collect();
        oldest.sort_unstable();
        for (_, key) in oldest {
            if self.entries.len() <= MAX_ENTRIES / 10 * 9 && self.weight <= MAX_MEMORY / 10 * 9 {
                break;
            }
            self.remove(&key);
        }
    }
}

/// As `data:`, until the message weighs too much.
fn in_data(v: impl IntoIterator<Item = (String, Option<Image>)>) -> HashMap<String, Option<String>> {
    let mut budget = MAX_TOTAL;
    v.into_iter()
        .map(|(u, i)| {
            let d = i.filter(|i| i.data.len() <= budget).map(|i| {
                budget -= i.data.len();
                format!("data:{};base64,{}", i.kind, crypto::b64(&i.data))
            });
            (u, d)
        })
        .collect()
}
pub struct ImageStore {
    http: reqwest::Client,
    fake: Option<Url>,
    /** What was already found, even before a restart. */
    disk: Option<Icons>,
    /** Pictures of opened messages. */
    pub cache: Option<std::sync::Arc<crate::cache::Cache>>,
    memory: Mutex<Remembered>,
    /** How many times in a row each one failed. */
    misses: Mutex<HashMap<(String, String), u32>>,
}

const MAX_LOGO: usize = 256 * 1024;
/// It says who is asking. Without "compatible": some sites take it for a robot and close the connection, and the logos were missing.
const USER_AGENT: &str = "Mozilla/5.0 (Posta image proxy)";

/// Logo address in a BIMI record ("v=BIMI1; l=https://...svg; a=..."). Empty `l=`: the domain doesn't want one.
fn logo_bimi(txt: &str) -> Option<Url> {
    let mut fields = txt.split(';').filter_map(|c| c.split_once('=')).map(|(k, v)| (k.trim(), v.trim()));
    if !fields.next().is_some_and(|(k, v)| k.eq_ignore_ascii_case("v") && v.eq_ignore_ascii_case("BIMI1")) {
        return None;
    }
    let l = fields.find(|c| c.0.eq_ignore_ascii_case("l"))?.1;
    remote_image(l).filter(|u| u.scheme() == "https")
}
/// Drawings only: no programs, embedded pages, events or outside links. Whatever fails is discarded whole.
/// The browser shows it in an `<img>` anyway, where it can't run or load anything.
fn harmless_svg(b: &[u8]) -> bool {
    let Ok(t) = std::str::from_utf8(b) else { return false };
    let Ok(d) = roxmltree::Document::parse(t.trim_start_matches('\u{feff}').trim_start()) else { return false }; // refuses DTDs
    const SVG: &str = "http://www.w3.org/2000/svg";
    // Copies of copies grow out of measure when drawn.
    if d.descendants().filter(|n| n.tag_name().name() == "use").count() > 24 {
        return false;
    }
    d.root_element().tag_name().name() == "svg"
        && d.root_element().tag_name().namespace() == Some(SVG)
        && d.descendants().filter(|n| n.is_element()).all(|n| {
            !["script", "foreignobject", "iframe", "object", "embed", "handler", "listener"]
                .contains(&n.tag_name().name().to_lowercase().as_str())
                && n.attributes().all(|a| {
                    let k = a.name().to_lowercase();
                    !k.starts_with("on") && (k != "href" || a.value().trim_start().starts_with('#'))
                })
        })
}

/// The type is recognised from the bytes, not from what the server declares. SVGs stay out: they may contain programs.
fn kind(b: &[u8]) -> Option<&'static str> {
    Some(match b {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xff, 0xd8, 0xff, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        [_, _, _, _, b'f', b't', b'y', b'p', b'a', b'v', b'i', ..] => "image/avif",
        [b'B', b'M', ..] => "image/bmp",
        [0, 0, 1, 0, ..] => "image/x-icon",
        _ => return None,
    })
}

const SIDE: u32 = 128;
/// A sender's picture as a small PNG: not everything that shows it can draw SVG or ICO. Nothing if it can't be read.
fn normalize(i: Image) -> Option<Image> {
    let d = if i.kind == "image/svg+xml" {
        let t = resvg::usvg::Tree::from_data(&i.data, &Default::default(), &Default::default()).ok()?;
        let (l, a) = (t.size().width(), t.size().height());
        let k = SIDE as f32 / l.max(a);
        let side = |x: f32| ((x * k).round() as u32).clamp(1, SIDE);
        let mut p = resvg::tiny_skia::Pixmap::new(side(l), side(a))?;
        resvg::render(&t, resvg::tiny_skia::Transform::from_scale(k, k), &mut p.as_mut());
        let points = p
            .pixels()
            .iter()
            .flat_map(|c| {
                let c = c.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect();
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_raw(p.width(), p.height(), points)?)
    } else {
        let mut r = image::ImageReader::new(std::io::Cursor::new(&i.data)).with_guessed_format().ok()?;
        let mut limits = image::Limits::default();
        (limits.max_image_width, limits.max_image_height, limits.max_alloc) =
            (Some(4096), Some(4096), Some(64 * 1024 * 1024));
        r.limits(limits);
        r.decode().ok()?
    };
    let d = if d.width().max(d.height()) > SIDE { d.thumbnail(SIDE, SIDE) } else { d };
    let mut o = std::io::Cursor::new(vec![]);
    d.write_to(&mut o, image::ImageFormat::Png).ok()?;
    Some(Image { kind: "image/png".into(), data: o.into_inner() })
}

/// A picture that no longer exists isn't asked for at every opening, with whoever reads waiting for it; one that failed for a
/// moment comes back soon.
fn retry_in(times: u32) -> Duration {
    Duration::from_secs(match times {
        0 | 1 => 60,
        2 => 600,
        3 => 2 * 3600,
        _ => 12 * 3600,
    })
}

async fn ready(i: Image) -> Option<Image> {
    // Limit peak memory even when an inbox loads dozens of pictures at once.
    static SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let slot = SLOT.acquire().await.ok()?;
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        normalize(i)
    })
    .await
    .ok()?
}

fn site_icons(site: &str) -> [String; 4] {
    [
        format!("https://{site}/favicon.ico"),
        format!("https://www.{site}/favicon.ico"),
        format!("https://icons.duckduckgo.com/ip3/{site}.ico"),
        format!("https://icons.duckduckgo.com/ip3/www.{site}.ico"),
    ]
}

impl ImageStore {
    pub fn new(fake: Option<Url>, disk: Option<Icons>) -> Self {
        ImageStore {
            http: network::client_http(),
            fake,
            disk,
            cache: None,
            memory: Default::default(),
            misses: Default::default(),
        }
    }
    /// What the lists say of a sender's picture: its version, empty if there isn't one, nothing if nobody has looked yet.
    pub fn version(&self, user: &str, address: &str) -> Option<String> {
        self.disk.as_ref()?.version(user, &address.trim().to_lowercase(), right_now())
    }
    /// Looks up the pictures of these senders before anyone asks, a few at a time.
    pub async fn prepare_photo(&self, user: &str, who: Vec<String>) {
        if self.fake.is_some() || self.disk.is_none() {
            return;
        }
        // Two lists prepared together would look up the same ones twice.
        static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _first = ONE.lock().await;
        let are_missing: Vec<String> = who.into_iter().filter(|x| self.version(user, x).is_none()).take(200).collect();
        if are_missing.is_empty() {
            return;
        }
        let (now, how_many) = (Instant::now(), are_missing.len());
        let found = stream::iter(are_missing)
            .map(|x| async move { self.photo(user, &x).await.is_some() })
            .buffer_unordered(3)
            .filter(|x| std::future::ready(*x))
            .count()
            .await;
        tracing::info!(how_many, found, ms = now.elapsed().as_millis() as u64, "icone dei mittenti cercate");
    }
    fn from_disk(&self, user: &str, who: &str) -> Option<Option<Image>> {
        self.disk.as_ref()?.get(user, who, right_now())
    }
    fn on_the_disk(&self, user: &str, who: &str, i: Option<&Image>) {
        if let Some(d) = &self.disk
            && let Err(e) = d.put(user, who, i, right_now())
        {
            tracing::warn!(error = %e, "icona non salvata")
        }
    }

    async fn ask(&self, u: Url) -> Option<Image> {
        let data = self.download(u, MAX).await?;
        Some(Image { kind: kind(&data)?.into(), data })
    }
    /// Official logo the domain publishes in DNS (BIMI). In tests DNS isn't touched.
    async fn logo(&self, domain: &str) -> Option<Image> {
        if self.fake.is_some() {
            return None;
        }
        let dns = TokioResolver::builder_tokio()
            .and_then(|b| b.build())
            .map_err(|e| tracing::warn!(error = %e, "DNS non disponibile per i loghi"))
            .ok()?;
        let r = tokio::time::timeout(Duration::from_secs(5), dns.txt_lookup(format!("default._bimi.{domain}.")))
            .await
            .ok()?
            .ok()?;
        let u = r.answers().iter().find_map(|r| {
            if let RData::TXT(t) = &r.data {
                logo_bimi(&t.txt_data.iter().map(|p| String::from_utf8_lossy(p)).collect::<String>())
            } else {
                None
            }
        })?;
        let data = self.download(u, MAX_LOGO).await.filter(|d| harmless_svg(d))?;
        ready(Image { kind: "image/svg+xml".into(), data }).await
    }
    async fn download(&self, u: Url, max: usize) -> Option<Vec<u8>> {
        let mut u = u;
        for jump in 0..5 {
            // An ordinary address redirecting to a tracking service: don't go there.
            if jump > 0 && crate::trackers::known_tracker(&u).is_some() {
                return None;
            }
            // reqwest doesn't ask the resolver about numeric addresses: they must be checked here.
            let internal = match u.host()? {
                url::Host::Ipv4(a) => !network::public(a.into()),
                url::Host::Ipv6(a) => !network::public(a.into()),
                url::Host::Domain(_) => false,
            };
            if internal {
                return None;
            }
            let (client, real) = match &self.fake {
                Some(f) => {
                    let mut x = f.clone();
                    x.query_pairs_mut().append_pair("url", u.as_str());
                    (
                        reqwest::Client::builder()
                            .no_proxy()
                            .tls_backend_preconfigured(network::config_tls())
                            .build()
                            .ok()?,
                        x,
                    )
                }
                None => (self.http.clone(), u.clone()),
            };
            let r = client
                .get(real.as_str())
                .timeout(Duration::from_secs(10))
                .header("user-agent", USER_AGENT)
                .header("accept", "image/webp,image/png,image/jpeg,image/gif,image/*;q=0.8")
                .send()
                .await
                .ok()?;
            if r.status().is_redirection() {
                u = remote_image(u.join(r.headers().get("location")?.to_str().ok()?).ok()?.as_str())?;
                continue;
            }
            if r.status() != 200 || r.content_length().is_some_and(|n| n as usize > max) {
                return None;
            }
            let mut r = r;
            let mut data = vec![];
            while let Some(p) = r.chunk().await.ok()? {
                data.extend_from_slice(&p);
                if data.len() > max {
                    return None;
                }
            }
            return Some(data);
        }
        None
    }
    fn remembered(&self, k: &(String, String)) -> Option<Option<Image>> {
        self.memory.lock().unwrap_or_else(|e| e.into_inner()).get(k, Instant::now())
    }
    fn remember(&self, k: (String, String), i: Option<Image>, lasting: Duration) {
        let now = Instant::now();
        self.memory.lock().unwrap_or_else(|e| e.into_inner()).insert(k, i, now + lasting, now);
    }
    /// Counts the failures of an address; found again, it starts over.
    fn missed(&self, k: &(String, String), yes: bool) -> u32 {
        let mut m = self.misses.lock().unwrap_or_else(|e| e.into_inner());
        if !yes {
            m.remove(k);
            return 0;
        }
        if m.len() > 5000 {
            m.clear()
        }
        let n = m.entry(k.clone()).or_default();
        *n += 1;
        *n
    }
    /// Each address -> ready `data:`, or nothing if it couldn't be loaded. Never fails.
    pub async fn download_all(&self, user: &str, urls: Vec<String>) -> HashMap<String, Option<String>> {
        let within = Instant::now() + Duration::from_secs(20);
        let v: Vec<(String, Option<Image>)> = stream::iter(urls.into_iter().take(100))
            .map(|u| async move {
                let k = (user.to_string(), u.clone());
                if let Some(i) = self.remembered(&k) {
                    return (u, i);
                }
                let Some(x) = remote_image(&u) else { return (u, None) };
                let cache = self.cache.as_ref().filter(|_| self.fake.is_none());
                if let Some(i) = cache.and_then(|c| c.image(user, &u, right_now())) {
                    self.remember(k, Some(i.clone()), Duration::from_secs(600));
                    return (u, Some(i));
                }
                if Instant::now() >= within {
                    return (u, None);
                }
                let host = x.host_str().unwrap_or("").to_string();
                let i = self.ask(x).await;
                // Only the server's name: the whole address can say who the reader is.
                if i.is_none() {
                    tracing::info!(host, "immagine remota non caricata")
                }
                if let (Some(c), Some(i)) = (cache, &i)
                    && let Err(e) = c.put_image(user, &u, i, right_now())
                {
                    tracing::warn!(error = %e, "immagine non tenuta su disco")
                }
                let lasting = if i.is_some() {
                    self.missed(&k, false);
                    Duration::from_secs(600)
                } else {
                    retry_in(self.missed(&k, true))
                };
                self.remember(k, i.clone(), lasting);
                (u, i)
            })
            .buffered(6)
            .collect()
            .await;
        in_data(v)
    }
    /// Only those this user has already seen, without asking anyone for anything: for quoting a message as it was on screen.
    pub fn already_downloaded(&self, user: &str, urls: Vec<String>) -> HashMap<String, Option<String>> {
        in_data(urls.into_iter().take(100).filter_map(|u| {
            let i = self
                .remembered(&(user.to_string(), u.clone()))
                .flatten()
                .or_else(|| self.cache.as_ref().filter(|_| self.fake.is_none())?.image(user, &u, right_now()))?;
            Some((u, Some(i)))
        }))
    }
    async fn icon(&self, u: &str) -> Option<Image> {
        let data = self.download(Url::parse(u).ok()?, 512 * 1024).await?;
        ready(Image { kind: kind(&data)?.into(), data }).await
    }
    /// Photo of a sender: Gravatar, Libravatar, official logo (BIMI) or icon of their domain (not for public mail services), asked of the site and then of DuckDuckGo.
    pub async fn photo(&self, user: &str, address: &str) -> Option<Image> {
        let email = address.trim().to_lowercase();
        let k = (user.to_string(), format!("foto:{email}"));
        if let Some(i) = self.remembered(&k) {
            return i;
        }
        if let Some(i) = self.from_disk(user, &email) {
            self.remember(k, i.clone(), Duration::from_secs(86400));
            return i;
        }
        let domain = normal_domain(&email)?;
        let h = crypto::sha256_hex(email.as_bytes());
        let u = [
            format!("https://gravatar.com/avatar/{h}?s=96&d=404"),
            format!("https://seccdn.libravatar.org/avatar/{h}?s=96&d=404"),
        ];
        let mut i = None;
        for u in u {
            i = self.icon(&u).await;
            if i.is_some() {
                break;
            }
        }
        const PUBLIC: &[&str] = &[
            "gmail.com",
            "googlemail.com",
            "outlook.com",
            "hotmail.com",
            "live.com",
            "msn.com",
            "yahoo.com",
            "yahoo.it",
            "icloud.com",
            "me.com",
            "mac.com",
            "libero.it",
            "virgilio.it",
            "tiscali.it",
            "alice.it",
            "tim.it",
            "proton.me",
            "protonmail.com",
            "gmx.de",
            "gmx.net",
            "web.de",
            "t-online.de",
            "freenet.de",
            "aol.com",
        ];
        if i.is_none() && !PUBLIC.contains(&domain.as_str()) {
            let p: Vec<&str> = domain.split('.').collect();
            // Never the full name: with "customer123.shop.com" the sender would know who saw the message.
            let n = if p.len() > 2
                && p[p.len() - 1].len() == 2
                && ["co", "com", "org", "net", "gov", "edu", "ac", "gob", "or", "ne"].contains(&p[p.len() - 2])
            {
                3
            } else {
                2
            };
            let site = p[p.len().saturating_sub(n)..].join(".");
            // One per site: who writes from another address of the same one has the same logo.
            let of_site = format!("@{site}");
            if let Some(x) = self.from_disk(user, &of_site) {
                i = x
            } else {
                i = self.logo(&site).await;
                // Some sites only answer with "www.", and others only to browsers: DuckDuckGo keeps the icons of those. It's told the site, never the address.
                for u in site_icons(&site) {
                    if i.is_some() {
                        break;
                    }
                    i = self.icon(&u).await;
                }
                self.on_the_disk(user, &of_site, i.as_ref());
            }
        }
        self.on_the_disk(user, &email, i.as_ref());
        self.remember(k, i.clone(), Duration::from_secs(if i.is_some() { 86400 } else { 3600 }));
        i
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memory_keeps_the_latest_used() {
        let (mut m, start) = (Remembered::default(), Instant::now());
        let key = |n: usize| ("io".to_string(), n.to_string());
        let picture = || Some(Image { kind: "image/png".into(), data: vec![0; MAX_MEMORY / 8] });
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        for n in 0..8 {
            m.insert(key(n), picture(), at(600), at(n as u64))
        }
        m.insert(key(0), picture(), at(600), at(8));
        assert_eq!((m.entries.len(), m.weight), (8, MAX_MEMORY / 8 * 8), "written again, it counts once");
        assert!(m.get(&key(1), at(9)).is_some());
        m.insert(key(8), picture(), at(600), at(10));
        assert!(m.get(&key(2), at(11)).is_none() && [0, 1, 8].iter().all(|n| m.get(&key(*n), at(11)).is_some()));
        assert_eq!(m.weight, m.entries.values().map(Entry::weight).sum::<usize>());
        assert!(m.weight <= MAX_MEMORY && m.get(&key(0), at(601)).is_none(), "after a while it is asked for again");
    }
    #[test]
    fn missing_ones_are_asked_less_and_less() {
        let i = ImageStore::new(None, None);
        let k = ("io".to_string(), "https://x.example/a.png".to_string());
        assert_eq!([1, 2, 3, 4, 5].map(|_| retry_in(i.missed(&k, true)).as_secs()), [60, 600, 7200, 43200, 43200]);
        i.missed(&k, false);
        assert_eq!(i.missed(&k, true), 1);
    }
    #[test]
    fn quote_only_those_already_seen() {
        let i = ImageStore::new(None, None);
        let u = |n: &str| format!("https://x.example/{n}.png");
        i.remember(
            ("io".into(), u("vista")),
            Some(Image { kind: "image/png".into(), data: vec![1, 2, 3] }),
            Duration::from_secs(600),
        );
        i.remember(("io".into(), u("mancata")), None, Duration::from_secs(600));
        let all = || vec![u("vista"), u("mancata"), u("mai")];
        assert_eq!(
            i.already_downloaded("io", all()),
            HashMap::from([(u("vista"), Some("data:image/png;base64,AQID".into()))])
        );
        assert!(i.already_downloaded("un altro", all()).is_empty(), "ognuno le sue");
    }
    #[tokio::test]
    async fn no_internal_addresses() {
        let i = ImageStore::new(None, None);
        for u in
            ["http://127.0.0.1/x.png", "http://[::1]/x.png", "http://169.254.169.254/latest", "http://localhost/x.png"]
        {
            assert!(i.ask(Url::parse(u).unwrap()).await.is_none(), "{u}")
        }
        assert!(kind(b"<svg xmlns=").is_none() && kind(b"GIF89a") == Some("image/gif"));
    }
    #[test]
    fn bimi_logos() {
        let l = |t: &str| logo_bimi(t).map(|u| u.to_string());
        assert_eq!(
            l("v=BIMI1; l=https://img.example.com/logo.svg; a=https://img.example.com/x.pem").as_deref(),
            Some("https://img.example.com/logo.svg")
        );
        for t in [
            "v=BIMI1; l=; a=",
            "v=BIMI1; l=http://example.com/a.svg",
            "v=spf1 l=https://example.com/a.svg",
            "l=https://example.com/a.svg",
            "v=BIMI1; l=https://example.com:8443/a.svg",
        ] {
            assert!(l(t).is_none(), "{t}")
        }
    }
    #[test]
    fn svg_only_drawings() {
        let s = |x: &str| {
            harmless_svg(format!("<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\">{x}</svg>").as_bytes())
        };
        assert!(s("<title>A</title><path d=\"M0 0h1\"/><use xlink:href=\"#a\"/>"));
        for x in [
            "<script>1</script>",
            "<a><SCRIPT/></a>",
            "<foreignObject/>",
            "<g onload=\"x()\"/>",
            "<image href=\"https://example.com/x.png\"/>",
            "<use xlink:href=\"javascript:1\"/>",
        ] {
            assert!(!s(x), "{x}")
        }
        assert!(
            !harmless_svg(b"<html/>")
                && !harmless_svg(b"<!DOCTYPE svg [<!ENTITY a \"b\">]><svg xmlns=\"http://www.w3.org/2000/svg\"/>")
        );
    }
    #[test]
    fn the_site_first_then_duckduckgo() {
        assert_eq!(
            site_icons("example.org"),
            [
                "https://example.org/favicon.ico",
                "https://www.example.org/favicon.ico",
                "https://icons.duckduckgo.com/ip3/example.org.ico",
                "https://icons.duckduckgo.com/ip3/www.example.org.ico"
            ]
        );
    }
    #[test]
    fn photos_become_png() {
        let i = |kind: &str, data: Vec<u8>| normalize(Image { kind: kind.into(), data });
        let sizes = |x: &Image| {
            let d = image::load_from_memory(&x.data).unwrap();
            (x.kind.clone(), d.width(), d.height())
        };
        let s = i("image/svg+xml", br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 5"><rect width="10" height="5" fill="#f00"/></svg>"##.to_vec()).unwrap();
        assert_eq!(sizes(&s), ("image/png".into(), 128, 64));
        assert_eq!(image::load_from_memory(&s.data).unwrap().to_rgba8().get_pixel(60, 30).0, [255, 0, 0, 255]);
        let drawing = |l: u32, a: u32, f| {
            let mut o = std::io::Cursor::new(vec![]);
            image::DynamicImage::new_rgba8(l, a).write_to(&mut o, f).unwrap();
            o.into_inner()
        };
        let ico = drawing(32, 32, image::ImageFormat::Ico);
        assert_eq!(kind(&ico), Some("image/x-icon"));
        assert_eq!(sizes(&i("image/x-icon", ico).unwrap()), ("image/png".into(), 32, 32));
        assert_eq!(
            sizes(&i("image/png", drawing(512, 256, image::ImageFormat::Png)).unwrap()),
            ("image/png".into(), 128, 64)
        );
        for (t, d) in [
            ("image/png", b"\x89PNG rotta".to_vec()),
            ("image/svg+xml", b"<svg".to_vec()),
            ("image/png", drawing(5000, 1, image::ImageFormat::Png)),
        ] {
            assert!(i(t, d).is_none(), "{t}")
        }
        assert!(!harmless_svg(
            format!("<svg xmlns=\"http://www.w3.org/2000/svg\">{}</svg>", "<use href=\"#a\"/>".repeat(25)).as_bytes()
        ));
    }
    /// With the real Internet: `cargo test true_logos -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn true_logos() {
        let i = ImageStore::new(None, None);
        for d in std::env::var("DOMINI").unwrap_or("paypal.de".into()).split(',') {
            println!("{d}: {:?}", i.photo("u", &format!("servizio@{d}")).await.map(|i| (i.kind, i.data.len())))
        }
    }
}
