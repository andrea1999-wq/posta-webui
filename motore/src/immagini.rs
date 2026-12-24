//! Immagini remote dei messaggi e foto dei mittenti. Le scarica il server e le mette nel messaggio:
//! chi ha spedito non vede l'indirizzo di chi legge (ma può capire che ha aperto), e il browser non contatta nessuno.
use crate::{cifra, messaggio::norma_dominio, pulizia::immagine_remota, rete};
use futures::{StreamExt, stream};
use std::{collections::HashMap, sync::Mutex, time::{Duration, Instant}};
use url::Url;

const MAX: usize = 10 * 1024 * 1024;
const MAX_TOTALE: usize = 15 * 1024 * 1024;
const MAX_MEMORIA: usize = 64 * 1024 * 1024;

#[derive(Clone)]
pub struct Immagine { pub tipo: String, pub dati: Vec<u8> }
type Voce = (Option<Immagine>, Instant, Instant);

pub struct Immagini { http: reqwest::Client, finte: Option<Url>, memoria: Mutex<HashMap<(String, String), Voce>> }

/// Il tipo si riconosce dai byte, non da ciò che dichiara il server. Gli SVG restano fuori: possono contenere programmi.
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
    pub fn nuove(finte: Option<Url>) -> Self { Immagini { http: rete::client_http(), finte, memoria: Default::default() } }

    async fn chiedi(&self, u: Url) -> Option<Immagine> {
        let mut u = u;
        for _ in 0..5 {
            // reqwest non chiede al risolutore gli indirizzi numerici: vanno controllati qui.
            let interno = match u.host()? { url::Host::Ipv4(a) => !rete::pubblico(a.into()), url::Host::Ipv6(a) => !rete::pubblico(a.into()), url::Host::Domain(_) => false };
            if interno { return None }
            let (client, vero) = match &self.finte {
                Some(f) => { let mut x = f.clone(); x.query_pairs_mut().append_pair("url", u.as_str()); (reqwest::Client::builder().no_proxy().tls_backend_preconfigured(rete::config_tls()).build().ok()?, x) }
                None => (self.http.clone(), u.clone()),
            };
            let r = client.get(vero.as_str()).timeout(Duration::from_secs(10)).header("user-agent", "Mozilla/5.0 (compatible; caricatore di immagini)").header("accept", "image/avif,image/webp,image/png,image/jpeg,image/gif,image/*;q=0.8").send().await.ok()?;
            if r.status().is_redirection() {
                u = immagine_remota(u.join(r.headers().get("location")?.to_str().ok()?).ok()?.as_str())?;
                continue;
            }
            if r.status() != 200 || r.content_length().is_some_and(|n| n as usize > MAX) { return None }
            let mut r = r;
            let mut dati = vec![];
            while let Some(p) = r.chunk().await.ok()? { dati.extend_from_slice(&p); if dati.len() > MAX { return None } }
            return Some(Immagine { tipo: tipo(&dati)?.into(), dati });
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
    /// Ogni indirizzo -> `data:` pronto, oppure nulla se non si è potuta caricare. Non fallisce mai.
    pub async fn scarica_tutte(&self, utente: &str, urls: Vec<String>) -> HashMap<String, Option<String>> {
        let entro = Instant::now() + Duration::from_secs(20);
        let v: Vec<(String, Option<Immagine>)> = stream::iter(urls.into_iter().take(100)).map(|u| async move {
            let k = (utente.to_string(), u.clone());
            if let Some(i) = self.ricordata(&k) { return (u, i) }
            let Some(x) = immagine_remota(&u).filter(|_| Instant::now() < entro) else { return (u, None) };
            let i = self.chiedi(x).await;
            self.ricorda(k, i.clone(), Duration::from_secs(if i.is_some() { 600 } else { 60 }));
            (u, i)
        }).buffered(6).collect().await;
        let mut resta = MAX_TOTALE;
        v.into_iter().map(|(u, i)| {
            let d = i.filter(|i| i.dati.len() <= resta).map(|i| { resta -= i.dati.len(); format!("data:{};base64,{}", i.tipo, cifra::b64(&i.dati)) });
            (u, d)
        }).collect()
    }
    /// Foto di un mittente: Gravatar, Libravatar, icona del suo dominio (non per i servizi di posta pubblici).
    pub async fn foto(&self, utente: &str, indirizzo: &str) -> Option<Immagine> {
        let email = indirizzo.trim().to_lowercase();
        let k = (utente.to_string(), format!("foto:{email}"));
        if let Some(i) = self.ricordata(&k) { return i }
        let dominio = norma_dominio(&email)?;
        let h = cifra::sha256_hex(email.as_bytes());
        let mut u = vec![format!("https://gravatar.com/avatar/{h}?s=96&d=404"), format!("https://seccdn.libravatar.org/avatar/{h}?s=96&d=404")];
        const PUBBLICI: &[&str] = &["gmail.com", "googlemail.com", "outlook.com", "hotmail.com", "live.com", "msn.com", "yahoo.com", "yahoo.it", "icloud.com", "me.com", "mac.com", "libero.it", "virgilio.it", "tiscali.it", "alice.it", "tim.it", "proton.me", "protonmail.com", "gmx.de", "gmx.net", "web.de", "t-online.de", "freenet.de", "aol.com"];
        if !PUBBLICI.contains(&dominio.as_str()) {
            let p: Vec<&str> = dominio.split('.').collect();
            // Mai il nome intero: con "cliente123.negozio.it" chi spedisce saprebbe chi ha visto il messaggio.
            let n = if p.len() > 2 && p[p.len() - 1].len() == 2 && ["co", "com", "org", "net", "gov", "edu", "ac", "gob", "or", "ne"].contains(&p[p.len() - 2]) { 3 } else { 2 };
            u.push(format!("https://{}/favicon.ico", p[p.len().saturating_sub(n)..].join(".")));
        }
        let mut i = None;
        for u in u {
            i = match Url::parse(&u) { Ok(u) => self.chiedi(u).await.filter(|i| i.dati.len() <= 512 * 1024), Err(_) => None };
            if i.is_some() { break }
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
}
