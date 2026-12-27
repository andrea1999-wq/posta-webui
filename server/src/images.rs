//! Remote images in messages and sender photos. The server downloads them and puts them in the message:
//! the sender doesn't see the reader's address (but can tell it was opened), and the browser contacts nobody.
use crate::{crypto, message::norma_dominio, sanitize::immagine_remota, network};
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

pub struct Immagini { http: reqwest::Client, finte: Option<Url>, memoria: Mutex<HashMap<(String, String), Voce>> }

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

impl Immagini {
    pub fn nuove(finte: Option<Url>) -> Self { Immagini { http: network::client_http(), finte, memoria: Default::default() } }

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
        Some(Immagine { tipo: "image/svg+xml".into(), dati })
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
            let r = client.get(vero.as_str()).timeout(Duration::from_secs(10)).header("user-agent", "Mozilla/5.0 (compatible; caricatore di immagini)").header("accept", "image/avif,image/webp,image/png,image/jpeg,image/gif,image/*;q=0.8").send().await.ok()?;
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
    /// Each address -> ready `data:`, or nothing if it couldn't be loaded. Never fails.
    pub async fn scarica_tutte(&self, utente: &str, urls: Vec<String>) -> HashMap<String, Option<String>> {
        let entro = Instant::now() + Duration::from_secs(20);
        let v: Vec<(String, Option<Immagine>)> = stream::iter(urls.into_iter().take(100)).map(|u| async move {
            let k = (utente.to_string(), u.clone());
            if let Some(i) = self.ricordata(&k) { return (u, i) }
            let Some(x) = immagine_remota(&u).filter(|_| Instant::now() < entro) else { return (u, None) };
            let host = x.host_str().unwrap_or("").to_string();
            let i = self.chiedi(x).await;
            // Only the server's name: the whole address can say who the reader is.
            if i.is_none() { tracing::info!(host, "immagine remota non caricata") }
            self.ricorda(k, i.clone(), Duration::from_secs(if i.is_some() { 600 } else { 60 }));
            (u, i)
        }).buffered(6).collect().await;
        let mut resta = MAX_TOTALE;
        v.into_iter().map(|(u, i)| {
            let d = i.filter(|i| i.dati.len() <= resta).map(|i| { resta -= i.dati.len(); format!("data:{};base64,{}", i.tipo, crypto::b64(&i.dati)) });
            (u, d)
        }).collect()
    }
    async fn icona(&self, u: &str) -> Option<Immagine> { self.chiedi(Url::parse(u).ok()?).await.filter(|i| i.dati.len() <= 512 * 1024) }
    /// Photo of a sender: Gravatar, Libravatar, official logo (BIMI) or icon of their domain (not for public mail services).
    pub async fn foto(&self, utente: &str, indirizzo: &str) -> Option<Immagine> {
        let email = indirizzo.trim().to_lowercase();
        let k = (utente.to_string(), format!("foto:{email}"));
        if let Some(i) = self.ricordata(&k) { return i }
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
            i = self.logo(&sito).await;
            // Some sites only answer with "www.".
            for u in [format!("https://{sito}/favicon.ico"), format!("https://www.{sito}/favicon.ico")] {
                if i.is_some() { break }
                i = self.icona(&u).await;
            }
        }
        self.ricorda(k, i.clone(), Duration::from_secs(if i.is_some() { 86400 } else { 3600 }));
        i
    }
}
#[cfg(test)]
mod prove {
    use super::*;
    #[tokio::test]
    async fn niente_indirizzi_interni() {
        let i = Immagini::nuove(None);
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
    /// With the real Internet: `cargo test loghi_veri -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn loghi_veri() {
        let i = Immagini::nuove(None);
        for d in std::env::var("DOMINI").unwrap_or("paypal.de".into()).split(',') { println!("{d}: {:?}", i.foto("u", &format!("servizio@{d}")).await.map(|i| (i.tipo, i.dati.len()))) }
    }
}
