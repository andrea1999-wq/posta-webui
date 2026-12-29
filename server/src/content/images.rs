//! Remote images in messages and sender photos. The server downloads them and puts them in the message:
//! the sender doesn't see the reader's address (but can tell it was opened), and the browser contacts nobody.
use crate::{crypto, icons::Icone, message::norma_dominio, types::adesso, sanitize::immagine_remota, network};
use futures::{StreamExt, stream};
use hickory_resolver::{TokioResolver, proto::rr::RData};
use std::{collections::HashMap, sync::Mutex, time::{Duration, Instant}};
use url::Url;

const MAX: usize = 10 * 1024 * 1024;
const MAX_TOTALE: usize = 15 * 1024 * 1024;
const MAX_MEMORIA: usize = 64 * 1024 * 1024;

#[derive(Clone)]
pub struct Immagine { pub tipo: String, pub dati: Vec<u8> }
type Voce = (Option<Immagine>, Instant, Instant);

/// As `data:`, until the message weighs too much.
fn in_dati(v: impl IntoIterator<Item = (String, Option<Immagine>)>) -> HashMap<String, Option<String>> {
    let mut resta = MAX_TOTALE;
    v.into_iter().map(|(u, i)| {
        let d = i.filter(|i| i.dati.len() <= resta).map(|i| { resta -= i.dati.len(); format!("data:{};base64,{}", i.tipo, crypto::b64(&i.dati)) });
        (u, d)
    }).collect()
}
pub struct Immagini { http: reqwest::Client, finte: Option<Url>, /** What was already found, even before a restart. */ disco: Option<Icone>, /** Pictures of opened messages. */ pub cache: Option<std::sync::Arc<crate::cache::Cache>>, memoria: Mutex<HashMap<(String, String), Voce>>, /** How many times in a row each one failed. */ mancate: Mutex<HashMap<(String, String), u32>> }

const MAX_LOGO: usize = 256 * 1024;

/// Logo address in a BIMI record ("v=BIMI1; l=https://...svg; a=..."). Empty `l=`: the domain doesn't want one.
fn logo_bimi(txt: &str) -> Option<Url> {
    let mut campi = txt.split(';').filter_map(|c| c.split_once('=')).map(|(k, v)| (k.trim(), v.trim()));
    if !campi.next().is_some_and(|(k, v)| k.eq_ignore_ascii_case("v") && v.eq_ignore_ascii_case("BIMI1")) { return None }
    let l = campi.find(|c| c.0.eq_ignore_ascii_case("l"))?.1;
    immagine_remota(l).filter(|u| u.scheme() == "https")
}
/// Drawings only: no programs, embedded pages, events or outside links. Whatever fails is discarded whole.
/// The browser shows it in an `<img>` anyway, where it can't run or load anything.
fn svg_innocuo(b: &[u8]) -> bool {
    let Ok(t) = std::str::from_utf8(b) else { return false };
    let Ok(d) = roxmltree::Document::parse(t.trim_start_matches('\u{feff}').trim_start()) else { return false }; // refuses DTDs
    const SVG: &str = "http://www.w3.org/2000/svg";
    // Copies of copies grow out of measure when drawn.
    if d.descendants().filter(|n| n.tag_name().name() == "use").count() > 24 { return false }
    d.root_element().tag_name().name() == "svg" && d.root_element().tag_name().namespace() == Some(SVG)
        && d.descendants().filter(|n| n.is_element()).all(|n| {
            !["script", "foreignobject", "iframe", "object", "embed", "handler", "listener"].contains(&n.tag_name().name().to_lowercase().as_str())
                && n.attributes().all(|a| {
                    let k = a.name().to_lowercase();
                    !k.starts_with("on") && (k != "href" || a.value().trim_start().starts_with('#'))
                })
        })
}

/// The type is recognised from the bytes, not from what the server declares. SVGs stay out: they may contain programs.
fn tipo(b: &[u8]) -> Option<&'static str> {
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

const LATO: u32 = 128;
/// A sender's picture as a small PNG: not everything that shows it can draw SVG or ICO. Nothing if it can't be read.
fn normale(i: Immagine) -> Option<Immagine> {
    let d = if i.tipo == "image/svg+xml" {
        let t = resvg::usvg::Tree::from_data(&i.dati, &Default::default(), &Default::default()).ok()?;
        let (l, a) = (t.size().width(), t.size().height());
        let k = LATO as f32 / l.max(a);
        let lato = |x: f32| ((x * k).round() as u32).clamp(1, LATO);
        let mut p = resvg::tiny_skia::Pixmap::new(lato(l), lato(a))?;
        resvg::render(&t, resvg::tiny_skia::Transform::from_scale(k, k), &mut p.as_mut());
        let punti = p.pixels().iter().flat_map(|c| { let c = c.demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] }).collect();
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_raw(p.width(), p.height(), punti)?)
    } else {
        let mut r = image::ImageReader::new(std::io::Cursor::new(&i.dati)).with_guessed_format().ok()?;
        let mut limiti = image::Limits::default();
        (limiti.max_image_width, limiti.max_image_height, limiti.max_alloc) = (Some(4096), Some(4096), Some(64 * 1024 * 1024));
        r.limits(limiti);
        r.decode().ok()?
    };
    let d = if d.width().max(d.height()) > LATO { d.thumbnail(LATO, LATO) } else { d };
    let mut o = std::io::Cursor::new(vec![]);
    d.write_to(&mut o, image::ImageFormat::Png).ok()?;
    Some(Immagine { tipo: "image/png".into(), dati: o.into_inner() })
}

/// A picture that no longer exists isn't asked for at every opening, with whoever reads waiting for it; one that failed for a
/// moment comes back soon.
fn riprova_fra(volte: u32) -> Duration { Duration::from_secs(match volte { 0 | 1 => 60, 2 => 600, 3 => 2 * 3600, _ => 12 * 3600 }) }

async fn pronta(i: Immagine) -> Option<Immagine> {
    // Limit peak memory even when an inbox loads dozens of pictures at once.
    static SLOT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let slot = SLOT.acquire().await.ok()?;
    tokio::task::spawn_blocking(move || { let _slot = slot; normale(i) }).await.ok()?
}

fn icone_sito(sito: &str) -> [String; 4] {
    [format!("https://{sito}/favicon.ico"), format!("https://www.{sito}/favicon.ico"),
     format!("https://icons.duckduckgo.com/ip3/{sito}.ico"), format!("https://icons.duckduckgo.com/ip3/www.{sito}.ico")]
}

impl Immagini {
    pub fn nuove(finte: Option<Url>, disco: Option<Icone>) -> Self { Immagini { http: network::client_http(), finte, disco, cache: None, memoria: Default::default(), mancate: Default::default() } }
    /// What the lists say of a sender's picture: its version, empty if there isn't one, nothing if nobody has looked yet.
    pub fn versione(&self, utente: &str, indirizzo: &str) -> Option<String> { self.disco.as_ref()?.versione(utente, &indirizzo.trim().to_lowercase(), adesso()) }
    /// Looks up the pictures of these senders before anyone asks, a few at a time.
    pub async fn prepara_foto(&self, utente: &str, chi: Vec<String>) {
        if self.finte.is_some() || self.disco.is_none() { return }
        // Two lists prepared together would look up the same ones twice.
        static UNO: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _uno = UNO.lock().await;
        let mancano: Vec<String> = chi.into_iter().filter(|x| self.versione(utente, x).is_none()).take(200).collect();
        if mancano.is_empty() { return }
        let (ora, quanti) = (Instant::now(), mancano.len());
        let trovate = stream::iter(mancano).map(|x| async move { self.foto(utente, &x).await.is_some() }).buffer_unordered(3).filter(|x| std::future::ready(*x)).count().await;
        tracing::info!(quanti, trovate, ms = ora.elapsed().as_millis() as u64, "icone dei mittenti cercate");
    }
    fn dal_disco(&self, utente: &str, chi: &str) -> Option<Option<Immagine>> { self.disco.as_ref()?.prendi(utente, chi, adesso()) }
    fn sul_disco(&self, utente: &str, chi: &str, i: Option<&Immagine>) {
        if let Some(d) = &self.disco && let Err(e) = d.metti(utente, chi, i, adesso()) { tracing::warn!(errore = %e, "icona non salvata") }
    }

    async fn chiedi(&self, u: Url) -> Option<Immagine> {
        let dati = self.scarica(u, MAX).await?;
        Some(Immagine { tipo: tipo(&dati)?.into(), dati })
    }
    /// Official logo the domain publishes in DNS (BIMI). In tests DNS isn't touched.
    async fn logo(&self, dominio: &str) -> Option<Immagine> {
        if self.finte.is_some() { return None }
        let dns = TokioResolver::builder_tokio().and_then(|b| b.build()).map_err(|e| tracing::warn!(errore = %e, "DNS non disponibile per i loghi")).ok()?;
        let r = tokio::time::timeout(Duration::from_secs(5), dns.txt_lookup(format!("default._bimi.{dominio}."))).await.ok()?.ok()?;
        let u = r.answers().iter().find_map(|r| if let RData::TXT(t) = &r.data { logo_bimi(&t.txt_data.iter().map(|p| String::from_utf8_lossy(p)).collect::<String>()) } else { None })?;
        let dati = self.scarica(u, MAX_LOGO).await.filter(|d| svg_innocuo(d))?;
        pronta(Immagine { tipo: "image/svg+xml".into(), dati }).await
    }
    async fn scarica(&self, u: Url, max: usize) -> Option<Vec<u8>> {
        let mut u = u;
        for salto in 0..5 {
            // An ordinary address redirecting to a tracking service: don't go there.
            if salto > 0 && crate::trackers::noto(&u).is_some() { return None }
            // reqwest doesn't ask the resolver about numeric addresses: they must be checked here.
            let interno = match u.host()? { url::Host::Ipv4(a) => !network::pubblico(a.into()), url::Host::Ipv6(a) => !network::pubblico(a.into()), url::Host::Domain(_) => false };
            if interno { return None }
            let (client, vero) = match &self.finte {
                Some(f) => { let mut x = f.clone(); x.query_pairs_mut().append_pair("url", u.as_str()); (reqwest::Client::builder().no_proxy().tls_backend_preconfigured(network::config_tls()).build().ok()?, x) }
                None => (self.http.clone(), u.clone()),
            };
            let r = client.get(vero.as_str()).timeout(Duration::from_secs(10)).header("user-agent", "Mozilla/5.0 (compatible; caricatore di immagini)").header("accept", "image/webp,image/png,image/jpeg,image/gif,image/*;q=0.8").send().await.ok()?;
            if r.status().is_redirection() {
                u = immagine_remota(u.join(r.headers().get("location")?.to_str().ok()?).ok()?.as_str())?;
                continue;
            }
            if r.status() != 200 || r.content_length().is_some_and(|n| n as usize > max) { return None }
            let mut r = r;
            let mut dati = vec![];
            while let Some(p) = r.chunk().await.ok()? { dati.extend_from_slice(&p); if dati.len() > max { return None } }
            return Some(dati);
        }
        None
    }
    fn ricordata(&self, k: &(String, String)) -> Option<Option<Immagine>> {
        let mut m = self.memoria.lock().unwrap_or_else(|e| e.into_inner());
        let v = m.get_mut(k).filter(|v| v.1 > Instant::now())?;
        v.2 = Instant::now();
        Some(v.0.clone())
    }
    fn ricorda(&self, k: (String, String), i: Option<Immagine>, per: Duration) {
        let mut m = self.memoria.lock().unwrap_or_else(|e| e.into_inner());
        let ora = Instant::now();
        m.insert(k, (i, ora + per, ora));
        m.retain(|_, v| v.1 > ora);
        while m.len() > 5000 || m.values().map(|v| v.0.as_ref().map_or(0, |i| i.dati.len())).sum::<usize>() > MAX_MEMORIA {
            let Some(k) = m.iter().min_by_key(|v| v.1.2).map(|v| v.0.clone()) else { break };
            m.remove(&k);
        }
    }
    /// Counts the failures of an address; found again, it starts over.
    fn mancata(&self, k: &(String, String), si: bool) -> u32 {
        let mut m = self.mancate.lock().unwrap_or_else(|e| e.into_inner());
        if !si { m.remove(k); return 0 }
        if m.len() > 5000 { m.clear() }
        let n = m.entry(k.clone()).or_default();
        *n += 1;
        *n
    }
    /// Each address -> ready `data:`, or nothing if it couldn't be loaded. Never fails.
    pub async fn scarica_tutte(&self, utente: &str, urls: Vec<String>) -> HashMap<String, Option<String>> {
        let entro = Instant::now() + Duration::from_secs(20);
        let v: Vec<(String, Option<Immagine>)> = stream::iter(urls.into_iter().take(100)).map(|u| async move {
            let k = (utente.to_string(), u.clone());
            if let Some(i) = self.ricordata(&k) { return (u, i) }
            let Some(x) = immagine_remota(&u) else { return (u, None) };
            let cache = self.cache.as_ref().filter(|_| self.finte.is_none());
            if let Some(i) = cache.and_then(|c| c.immagine(utente, &u, adesso())) { self.ricorda(k, Some(i.clone()), Duration::from_secs(600)); return (u, Some(i)) }
            if Instant::now() >= entro { return (u, None) }
            let host = x.host_str().unwrap_or("").to_string();
            let i = self.chiedi(x).await;
            // Only the server's name: the whole address can say who the reader is.
            if i.is_none() { tracing::info!(host, "immagine remota non caricata") }
            if let (Some(c), Some(i)) = (cache, &i) && let Err(e) = c.metti_immagine(utente, &u, i, adesso()) { tracing::warn!(errore = %e, "immagine non tenuta su disco") }
            let per = if i.is_some() { self.mancata(&k, false); Duration::from_secs(600) } else { riprova_fra(self.mancata(&k, true)) };
            self.ricorda(k, i.clone(), per);
            (u, i)
        }).buffered(6).collect().await;
        in_dati(v)
    }
    /// Only those this user has already seen, without asking anyone for anything: for quoting a message as it was on screen.
    pub fn gia_scaricate(&self, utente: &str, urls: Vec<String>) -> HashMap<String, Option<String>> {
        in_dati(urls.into_iter().take(100).filter_map(|u| {
            let i = self.ricordata(&(utente.to_string(), u.clone())).flatten().or_else(|| self.cache.as_ref().filter(|_| self.finte.is_none())?.immagine(utente, &u, adesso()))?;
            Some((u, Some(i)))
        }))
    }
    async fn icona(&self, u: &str) -> Option<Immagine> {
        let dati = self.scarica(Url::parse(u).ok()?, 512 * 1024).await?;
        pronta(Immagine { tipo: tipo(&dati)?.into(), dati }).await
    }
    /// Photo of a sender: Gravatar, Libravatar, official logo (BIMI) or icon of their domain (not for public mail services), asked of the site and then of DuckDuckGo.
    pub async fn foto(&self, utente: &str, indirizzo: &str) -> Option<Immagine> {
        let email = indirizzo.trim().to_lowercase();
        let k = (utente.to_string(), format!("foto:{email}"));
        if let Some(i) = self.ricordata(&k) { return i }
        if let Some(i) = self.dal_disco(utente, &email) { self.ricorda(k, i.clone(), Duration::from_secs(86400)); return i }
        let dominio = norma_dominio(&email)?;
        let h = crypto::sha256_hex(email.as_bytes());
        let u = [format!("https://gravatar.com/avatar/{h}?s=96&d=404"), format!("https://seccdn.libravatar.org/avatar/{h}?s=96&d=404")];
        let mut i = None;
        for u in u {
            i = self.icona(&u).await;
            if i.is_some() { break }
        }
        const PUBBLICI: &[&str] = &["gmail.com", "googlemail.com", "outlook.com", "hotmail.com", "live.com", "msn.com", "yahoo.com", "yahoo.it", "icloud.com", "me.com", "mac.com", "libero.it", "virgilio.it", "tiscali.it", "alice.it", "tim.it", "proton.me", "protonmail.com", "gmx.de", "gmx.net", "web.de", "t-online.de", "freenet.de", "aol.com"];
        if i.is_none() && !PUBBLICI.contains(&dominio.as_str()) {
            let p: Vec<&str> = dominio.split('.').collect();
            // Never the full name: with "customer123.shop.com" the sender would know who saw the message.
            let n = if p.len() > 2 && p[p.len() - 1].len() == 2 && ["co", "com", "org", "net", "gov", "edu", "ac", "gob", "or", "ne"].contains(&p[p.len() - 2]) { 3 } else { 2 };
            let sito = p[p.len().saturating_sub(n)..].join(".");
            // One per site: who writes from another address of the same one has the same logo.
            let del_sito = format!("@{sito}");
            if let Some(x) = self.dal_disco(utente, &del_sito) { i = x } else {
                i = self.logo(&sito).await;
                // Some sites only answer with "www.", and others only to browsers: DuckDuckGo keeps the icons of those. It's told the site, never the address.
                for u in icone_sito(&sito) {
                    if i.is_some() { break }
                    i = self.icona(&u).await;
                }
                self.sul_disco(utente, &del_sito, i.as_ref());
            }
        }
        self.sul_disco(utente, &email, i.as_ref());
        self.ricorda(k, i.clone(), Duration::from_secs(if i.is_some() { 86400 } else { 3600 }));
        i
    }
}
#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn le_mancanti_si_chiedono_sempre_meno() {
        let i = Immagini::nuove(None, None);
        let k = ("io".to_string(), "https://x.example/a.png".to_string());
        assert_eq!([1, 2, 3, 4, 5].map(|_| riprova_fra(i.mancata(&k, true)).as_secs()), [60, 600, 7200, 43200, 43200]);
        i.mancata(&k, false);
        assert_eq!(i.mancata(&k, true), 1);
    }
    #[test]
    fn da_citare_solo_quelle_gia_viste() {
        let i = Immagini::nuove(None, None);
        let u = |n: &str| format!("https://x.example/{n}.png");
        i.ricorda(("io".into(), u("vista")), Some(Immagine { tipo: "image/png".into(), dati: vec![1, 2, 3] }), Duration::from_secs(600));
        i.ricorda(("io".into(), u("mancata")), None, Duration::from_secs(600));
        let tutte = || vec![u("vista"), u("mancata"), u("mai")];
        assert_eq!(i.gia_scaricate("io", tutte()), HashMap::from([(u("vista"), Some("data:image/png;base64,AQID".into()))]));
        assert!(i.gia_scaricate("un altro", tutte()).is_empty(), "ognuno le sue");
    }
    #[tokio::test]
    async fn niente_indirizzi_interni() {
        let i = Immagini::nuove(None, None);
        for u in ["http://127.0.0.1/x.png", "http://[::1]/x.png", "http://169.254.169.254/latest", "http://localhost/x.png"] { assert!(i.chiedi(Url::parse(u).unwrap()).await.is_none(), "{u}") }
        assert!(tipo(b"<svg xmlns=").is_none() && tipo(b"GIF89a") == Some("image/gif"));
    }
    #[test]
    fn loghi_bimi() {
        let l = |t: &str| logo_bimi(t).map(|u| u.to_string());
        assert_eq!(l("v=BIMI1; l=https://img.example.com/logo.svg; a=https://img.example.com/x.pem").as_deref(), Some("https://img.example.com/logo.svg"));
        for t in ["v=BIMI1; l=; a=", "v=BIMI1; l=http://example.com/a.svg", "v=spf1 l=https://example.com/a.svg", "l=https://example.com/a.svg", "v=BIMI1; l=https://example.com:8443/a.svg"] { assert!(l(t).is_none(), "{t}") }
    }
    #[test]
    fn svg_solo_disegni() {
        let s = |x: &str| svg_innocuo(format!("<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\">{x}</svg>").as_bytes());
        assert!(s("<title>A</title><path d=\"M0 0h1\"/><use xlink:href=\"#a\"/>"));
        for x in ["<script>1</script>", "<a><SCRIPT/></a>", "<foreignObject/>", "<g onload=\"x()\"/>", "<image href=\"https://example.com/x.png\"/>", "<use xlink:href=\"javascript:1\"/>"] { assert!(!s(x), "{x}") }
        assert!(!svg_innocuo(b"<html/>") && !svg_innocuo(b"<!DOCTYPE svg [<!ENTITY a \"b\">]><svg xmlns=\"http://www.w3.org/2000/svg\"/>"));
    }
    #[test]
    fn prima_il_sito_poi_duckduckgo() {
        assert_eq!(icone_sito("example.org"), [
            "https://example.org/favicon.ico", "https://www.example.org/favicon.ico",
            "https://icons.duckduckgo.com/ip3/example.org.ico", "https://icons.duckduckgo.com/ip3/www.example.org.ico"
        ]);
    }
    #[test]
    fn le_foto_diventano_png() {
        let i = |tipo: &str, dati: Vec<u8>| normale(Immagine { tipo: tipo.into(), dati });
        let misure = |x: &Immagine| { let d = image::load_from_memory(&x.dati).unwrap(); (x.tipo.clone(), d.width(), d.height()) };
        let s = i("image/svg+xml", br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 5"><rect width="10" height="5" fill="#f00"/></svg>"##.to_vec()).unwrap();
        assert_eq!(misure(&s), ("image/png".into(), 128, 64));
        assert_eq!(image::load_from_memory(&s.dati).unwrap().to_rgba8().get_pixel(60, 30).0, [255, 0, 0, 255]);
        let disegno = |l: u32, a: u32, f| { let mut o = std::io::Cursor::new(vec![]); image::DynamicImage::new_rgba8(l, a).write_to(&mut o, f).unwrap(); o.into_inner() };
        let ico = disegno(32, 32, image::ImageFormat::Ico);
        assert_eq!(tipo(&ico), Some("image/x-icon"));
        assert_eq!(misure(&i("image/x-icon", ico).unwrap()), ("image/png".into(), 32, 32));
        assert_eq!(misure(&i("image/png", disegno(512, 256, image::ImageFormat::Png)).unwrap()), ("image/png".into(), 128, 64));
        for (t, d) in [("image/png", b"\x89PNG rotta".to_vec()), ("image/svg+xml", b"<svg".to_vec()), ("image/png", disegno(5000, 1, image::ImageFormat::Png))] { assert!(i(t, d).is_none(), "{t}") }
        assert!(!svg_innocuo(format!("<svg xmlns=\"http://www.w3.org/2000/svg\">{}</svg>", "<use href=\"#a\"/>".repeat(25)).as_bytes()));
    }
    /// With the real Internet: `cargo test loghi_veri -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn loghi_veri() {
        let i = Immagini::nuove(None, None);
        for d in std::env::var("DOMINI").unwrap_or("paypal.de".into()).split(',') { println!("{d}: {:?}", i.foto("u", &format!("servizio@{d}")).await.map(|i| (i.tipo, i.dati.len()))) }
    }
}
