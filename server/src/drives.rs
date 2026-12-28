//! Files too big for a message: they go to the user's own Google Drive or OneDrive and the message carries a read-only link.
//! The file passes through here in pieces, never whole and never on disk. With Google the permission only covers files made by Posta.
use crate::{crypto, db::Archivio, error::{Errore, Esito}, network, oauth::{self, Chi, Cliente, Scopo}, types::Deposito};
use reqwest::{Method, RequestBuilder, Response};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::{Arc, LazyLock, Mutex}, time::{Duration, Instant}};
use url::Url;

/// A multiple of what both want: 256 KB for Google, 320 KB for Microsoft.
pub const PEZZO: usize = 8 * 1_310_720;
const MAX_FILE: u64 = 50 * 1024 * 1024 * 1024;
const MAX_INSIEME: usize = 20;
const DURATA: Duration = Duration::from_secs(24 * 3600);

struct Finito { file: String, link: String }
struct Carico { utente: String, deposito: String, misura: u64, fatti: u64, /** The last piece had no answer: how much arrived must be asked. */ incerto: bool, dove: Url, finito: Option<Finito> }
/// Uploads under way or just finished, so they can still be taken back while writing.
#[derive(Default)]
pub struct Carichi(Mutex<HashMap<String, (Instant, String, Arc<tokio::sync::Mutex<Carico>>)>>);

/// The name as every service accepts it.
fn nome_pulito(n: &str) -> String {
    let n: String = n.chars().map(|c| if c.is_control() || "\"*:<>?/\\|#%".contains(c) { '_' } else { c }).take(150).collect();
    let n = n.trim().trim_matches('.').trim();
    if n.is_empty() { "file".into() } else { n.into() }
}
fn base(c: &Cliente) -> Url {
    c.finto.clone().unwrap_or_else(|| Url::parse(match c.chi { Chi::Google => "https://www.googleapis.com/", Chi::Microsoft => "https://graph.microsoft.com/" }).expect("indirizzo"))
}
fn indirizzo(c: &Cliente, pezzi: &[&str], domanda: &[(&str, &str)]) -> Url {
    let mut u = base(c);
    u.path_segments_mut().expect("indirizzo").clear().extend(pezzi);
    if !domanda.is_empty() { u.query_pairs_mut().extend_pairs(domanda); }
    u
}
/// Addresses coming from the service: only HTTPS, except in development.
fn sicuro(c: &Cliente, s: Option<&str>) -> Esito<Url> {
    s.and_then(|s| Url::parse(s).ok()).filter(|u| u.scheme() == "https" || c.finto.is_some()).ok_or_else(|| Errore::Server(tr!("{0} ha dato una risposta che non capisco", c.chi.disco())))
}
fn http(c: &Cliente) -> reqwest::Client {
    static HTTP: LazyLock<reqwest::Client> = LazyLock::new(network::client_http);
    if c.finto.is_some() { reqwest::Client::builder().tls_backend_preconfigured(network::config_tls()).no_proxy().build().expect("client HTTP") } else { HTTP.clone() }
}
/// Explains a refusal, without repeating its text.
fn spiega(c: &Cliente, codice: u16, corpo: &str) -> Errore {
    let n = c.chi.disco();
    let ha = |l: &[&str]| l.iter().any(|x| corpo.contains(x));
    if spenta(corpo) { return Errore::Server(tr!("Nel progetto di Google manca l'API di Drive: chi gestisce il server deve aprire \"Google Drive API\" e premere \"Abilita\"")) }
    if codice == 507 || ha(&["storageQuotaExceeded", "quotaLimitReached", "insufficientStorage"]) { return Errore::Server(tr!("Su {0} non c'è più spazio", n)) }
    match codice {
        401 | 403 => Errore::Server(tr!("{0} non ha accettato la richiesta: scollegalo e ricollegalo da Impostazioni, Scrittura ({1})", n, codice)),
        404 | 410 => Errore::Server(tr!("Il caricamento su {0} è scaduto: ricomincia", n)),
        429 | 500..=599 => Errore::Codice(503, tr!("{0} in questo momento non risponde", n)),
        x => Errore::Server(tr!("{0} ha rifiutato la richiesta ({1})", n, x)),
    }
}
async fn parti(c: &Cliente, r: RequestBuilder) -> Esito<Response> { r.send().await.map_err(|_| Errore::Codice(503, tr!("{0} in questo momento non risponde", c.chi.disco()))) }
async fn letta(c: &Cliente, r: Response) -> Esito<Value> {
    let (s, t) = (r.status(), r.text().await.unwrap_or_default());
    if s.is_success() { Ok(serde_json::from_str(&t).unwrap_or_default()) } else { Err(spiega(c, s.as_u16(), &t)) }
}
/// How many bytes have arrived, when a piece isn't the last: "bytes=0-99" with Google, ["100-"] with Microsoft.
fn arrivati(range: Option<&str>, corpo: &Value) -> Option<u64> {
    range.and_then(|r| r.rsplit('-').next()?.parse::<u64>().ok()).map(|n| n + 1)
        .or_else(|| corpo["nextExpectedRanges"][0].as_str()?.split('-').next()?.parse().ok())
}

impl Carichi {
    fn uno(&self, utente: &str, id: &str) -> Esito<Arc<tokio::sync::Mutex<Carico>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).get(id).filter(|c| c.1 == utente).map(|c| c.2.clone()).ok_or_else(|| Errore::Assente(tr!("Caricamento non trovato: ricomincia")))
    }
    async fn chiama(&self, c: &Cliente, d: &Deposito, metodo: Method, u: Url) -> Esito<RequestBuilder> {
        Ok(http(c).request(metodo, u).bearer_auth(oauth::gettone(c, &d.email, &d.rinnovo).await?))
    }
    pub async fn comincia(&self, db: &Archivio, utente: &str, deposito: &str, nome: &str, tipo: &str, misura: u64) -> Esito<Value> {
        if misura == 0 || misura > MAX_FILE { return Err(Errore::Dati(tr!("Questo file non si può caricare"))) }
        let (d, c) = db.deposito(utente, deposito)?;
        let nome = nome_pulito(nome);
        let r = match c.chi {
            Chi::Google => {
                let tipo = if tipo.len() < 200 && tipo.contains('/') && tipo.bytes().all(|b| b.is_ascii_graphic()) { tipo } else { "application/octet-stream" };
                self.chiama(&c, &d, Method::POST, indirizzo(&c, &["upload", "drive", "v3", "files"], &[("uploadType", "resumable"), ("fields", "id,webViewLink")])).await?
                    .header("X-Upload-Content-Type", tipo).header("X-Upload-Content-Length", misura).header("content-type", "application/json; charset=UTF-8").body(json!({"name": nome}).to_string())
            }
            Chi::Microsoft => self.chiama(&c, &d, Method::POST, indirizzo(&c, &["v1.0", "me", "drive", "root:", "Posta", &format!("{nome}:"), "createUploadSession"], &[])).await?
                .header("content-type", "application/json").body(json!({"item": {"@microsoft.graph.conflictBehavior": "rename"}}).to_string()),
        };
        let r = parti(&c, r).await?;
        let a = r.headers().get("location").and_then(|v| v.to_str().ok()).map(String::from);
        let v = letta(&c, r).await?;
        let dove = sicuro(&c, a.as_deref().or(v["uploadUrl"].as_str()))?;
        let id = crypto::nuovo_id();
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|_, x| x.0.elapsed() < DURATA);
        if m.values().filter(|x| x.1 == utente).count() >= MAX_INSIEME && let Some(k) = m.iter().filter(|x| x.1.1 == utente).min_by_key(|x| x.1.0).map(|x| x.0.clone()) { m.remove(&k); }
        m.insert(id.clone(), (Instant::now(), utente.into(), Arc::new(tokio::sync::Mutex::new(Carico { utente: utente.into(), deposito: deposito.into(), misura, fatti: 0, incerto: false, dove, finito: None }))));
        Ok(json!({"id": id, "chunk": PEZZO}))
    }
    /// A piece starting at `da`. The answer says where to go on from, or gives the link when the file is all there.
    pub async fn pezzo(&self, db: &Archivio, utente: &str, id: &str, da: u64, dati: Vec<u8>) -> Esito<Value> {
        let k = self.uno(utente, id)?;
        let mut k = k.lock().await;
        if let Some(f) = &k.finito { return Ok(json!({"next": k.misura, "url": f.link})) }
        // A piece sent again after a dropped connection: only from where the service is.
        if !k.incerto && da != k.fatti { return Ok(json!({"next": k.fatti})) }
        let fine = da + dati.len() as u64;
        if dati.is_empty() || dati.len() > PEZZO || fine > k.misura || (fine < k.misura && dati.len() != PEZZO) { return Err(Errore::Dati(tr!("Richiesta non valida"))) }
        let (d, c) = db.deposito(&k.utente, &k.deposito)?;
        // The address of the upload is itself the permission: the token must not go there.
        let chiede = k.incerto;
        let r = match (chiede, c.chi) {
            (true, Chi::Google) => http(&c).put(k.dove.clone()).header("content-range", format!("bytes */{}", k.misura)).header("content-length", 0),
            (true, Chi::Microsoft) => http(&c).get(k.dove.clone()),
            _ => http(&c).put(k.dove.clone()).timeout(Duration::from_secs(600)).header("content-range", format!("bytes {da}-{}/{}", fine - 1, k.misura)).body(dati),
        };
        k.incerto = true;
        let r = parti(&c, r).await?;
        let s = r.status().as_u16();
        if s != 429 && s < 500 { k.incerto = false; }
        let range = r.headers().get("range").and_then(|v| v.to_str().ok()).map(String::from);
        if s == 308 || s == 202 || (chiede && c.chi == Chi::Microsoft && s == 200) {
            let v = serde_json::from_str(&r.text().await.unwrap_or_default()).unwrap_or_default();
            // Google without "Range" has received nothing.
            k.fatti = arrivati(range.as_deref(), &v).unwrap_or(if chiede { 0 } else if s == 308 { da } else { fine }).min(k.misura);
            return Ok(json!({"next": k.fatti}));
        }
        let v = letta(&c, r).await?;
        let file = v["id"].as_str().filter(|x| !x.is_empty()).ok_or_else(|| Errore::Server(tr!("{0} ha dato una risposta che non capisco", c.chi.disco())))?.to_string();
        let link = match self.apri_a_tutti(&c, &d, &file, v["webViewLink"].as_str()).await {
            Ok(l) => l,
            // Useless without a link: it must not take up space.
            Err(e) => { let _ = self.togli_file(&c, &d, &file).await; self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(id); return Err(e) }
        };
        k.fatti = k.misura;
        k.finito = Some(Finito { file, link: link.clone() });
        Ok(json!({"next": k.misura, "url": link}))
    }
    /// Anyone with the link can read, nobody can change.
    async fn apri_a_tutti(&self, c: &Cliente, d: &Deposito, file: &str, vista: Option<&str>) -> Esito<String> {
        let (u, corpo) = match c.chi {
            Chi::Google => (indirizzo(c, &["drive", "v3", "files", file, "permissions"], &[]), json!({"role": "reader", "type": "anyone"})),
            Chi::Microsoft => (indirizzo(c, &["v1.0", "me", "drive", "items", file, "createLink"], &[]), json!({"type": "view", "scope": "anonymous"})),
        };
        let r = parti(c, self.chiama(c, d, Method::POST, u).await?.header("content-type", "application/json").body(corpo.to_string())).await?;
        if matches!(r.status().as_u16(), 400 | 403) { return Err(Errore::Server(tr!("{0} non permette di creare link pubblici: con un account di lavoro lo decide l'amministratore", c.chi.disco()))) }
        let v = letta(c, r).await?;
        Ok(sicuro(c, if c.chi == Chi::Google { vista } else { v["link"]["webUrl"].as_str() })?.into())
    }
    async fn togli_file(&self, c: &Cliente, d: &Deposito, file: &str) -> Esito<()> {
        let u = match c.chi { Chi::Google => indirizzo(c, &["drive", "v3", "files", file], &[]), Chi::Microsoft => indirizzo(c, &["v1.0", "me", "drive", "items", file], &[]) };
        let r = parti(c, self.chiama(c, d, Method::DELETE, u).await?).await?;
        if r.status().as_u16() == 404 { return Ok(()) }
        letta(c, r).await.map(drop)
    }
    /// Changed one's mind: the upload stops, or the file just uploaded is deleted. Only what was uploaded from here.
    pub async fn annulla(&self, db: &Archivio, utente: &str, id: &str) -> Esito<()> {
        let k = self.uno(utente, id)?;
        let k = k.lock().await;
        let (d, c) = db.deposito(&k.utente, &k.deposito)?;
        match &k.finito {
            Some(f) => self.togli_file(&c, &d, &f.file).await?,
            None => { let _ = http(&c).delete(k.dove.clone()).header("content-length", 0).send().await; }
        }
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
        Ok(())
    }
}
/// Whether Google's Drive API is on in the server's project. `None`: it can't be told now, for other reasons.
pub async fn api_accesa(db: &Archivio, utente: &str, id: &str) -> Option<bool> {
    let (d, c) = db.deposito(utente, id).ok()?;
    if c.chi != Chi::Google { return Some(true) }
    let r = http(&c).get(indirizzo(&c, &["drive", "v3", "about"], &[("fields", "kind")])).bearer_auth(oauth::gettone(&c, &d.email, &d.rinnovo).await.ok()?).send().await.ok()?;
    if r.status().is_success() { return Some(true) }
    spenta(&r.text().await.unwrap_or_default()).then_some(false)
}
fn spenta(corpo: &str) -> bool { ["accessNotConfigured", "SERVICE_DISABLED"].iter().any(|x| corpo.contains(x)) }
/// Connects, or connects again, the Drive or OneDrive someone just signed in to.
pub async fn collega(db: &Archivio, utente: &str, chi: Chi, codice: &str, verifica: &str, ritorno: &str) -> Esito<String> {
    let c = db.cliente(chi)?.per(Scopo::File);
    let g = oauth::scambia(&c, codice, verifica, ritorno).await?;
    oauth::dimentica(&c, &g.email);
    db.salva_deposito(utente, chi, &g.email, &g.rinnovo)?;
    Ok(g.email)
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn nomi_dei_file() {
        assert_eq!(nome_pulito("a/b:c?.pdf"), "a_b_c_.pdf");
        assert_eq!((nome_pulito(".."), nome_pulito(" .segreto "), nome_pulito("Città 100%.zip")), ("file".into(), "segreto".into(), "Città 100_.zip".into()));
        assert_eq!(nome_pulito(&"x".repeat(999)).len(), 150);
    }
    #[test]
    fn indirizzi_e_pezzi() {
        let g = Cliente::nuovo(Chi::Google, "i".into(), "s".into());
        let m = Cliente::nuovo(Chi::Microsoft, "i".into(), String::new());
        assert_eq!(indirizzo(&m, &["v1.0", "me", "drive", "root:", "Posta", "Città.zip:", "createUploadSession"], &[]).as_str(), "https://graph.microsoft.com/v1.0/me/drive/root:/Posta/Citt%C3%A0.zip:/createUploadSession");
        // An id with odd characters stays inside its piece of the address.
        assert_eq!(indirizzo(&g, &["drive", "v3", "files", "a/../b?c"], &[]).path(), "/drive/v3/files/a%2F..%2Fb%3Fc");
        assert!(sicuro(&g, Some("http://example.com/")).is_err() && sicuro(&g, Some("javascript:x")).is_err() && sicuro(&g, None).is_err() && sicuro(&g, Some("https://example.com/x")).is_ok());
        assert_eq!((arrivati(Some("bytes=0-99"), &Value::Null), arrivati(None, &json!({"nextExpectedRanges": ["327680-"]})), arrivati(None, &Value::Null)), (Some(100), Some(327_680), None));
        assert!(PEZZO % (256 * 1024) == 0 && PEZZO % (320 * 1024) == 0);
    }
    #[test]
    fn rifiuti_spiegati() {
        let g = Cliente::nuovo(Chi::Google, "i".into(), "s".into());
        assert!(spiega(&g, 403, r#"{"reason":"accessNotConfigured"}"#).to_string().contains("Google Drive API"));
        assert!(spiega(&g, 403, "storageQuotaExceeded").to_string().contains("spazio"));
        assert!(!spiega(&g, 400, "<b>male</b>").to_string().contains("male"));
    }
}
