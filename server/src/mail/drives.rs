//! Files too big for a message: they go to the user's own Google Drive or OneDrive and the message carries a read-only link.
//! The file passes through here in pieces, never whole and never on disk. With Google the permission only covers files made by Posta.
use crate::{
    crypto,
    db::Database,
    error::{AppError, Outcome},
    network,
    oauth::{self, Client, Provider, Purpose},
    types::Storage,
};
use reqwest::{Method, RequestBuilder, Response};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};
use url::Url;

/// A multiple of what both want: 256 KB for Google, 320 KB for Microsoft.
pub const PIECE: usize = 8 * 1_310_720;
const MAX_FILE: u64 = 50 * 1024 * 1024 * 1024;
const MAX_TOGETHER: usize = 20;
const LIFETIME: Duration = Duration::from_secs(24 * 3600);

struct UploadStep {
    file: String,
    link: String,
}
struct Upload {
    user: String,
    storage: String,
    size: u64,
    completed: u64,
    /** The last piece had no answer: how much arrived must be asked. */
    uncertain: bool,
    target: Url,
    finished: Option<UploadStep>,
}
/// Uploads under way or just finished, so they can still be taken back while writing.
#[derive(Default)]
pub struct Uploads(Mutex<HashMap<String, (Instant, String, Arc<tokio::sync::Mutex<Upload>>)>>);

/// The name as every service accepts it.
fn clean_name(n: &str) -> String {
    let n: String =
        n.chars().map(|c| if c.is_control() || "\"*:<>?/\\|#%".contains(c) { '_' } else { c }).take(150).collect();
    let n = n.trim().trim_matches('.').trim();
    if n.is_empty() { "file".into() } else { n.into() }
}
fn base(c: &Client) -> Url {
    c.fake.clone().unwrap_or_else(|| {
        Url::parse(match c.who {
            Provider::Google => "https://www.googleapis.com/",
            Provider::Microsoft => "https://graph.microsoft.com/",
        })
        .expect("indirizzo")
    })
}
fn address(c: &Client, pieces: &[&str], question: &[(&str, &str)]) -> Url {
    let mut u = base(c);
    u.path_segments_mut().expect("indirizzo").clear().extend(pieces);
    if !question.is_empty() {
        u.query_pairs_mut().extend_pairs(question);
    }
    u
}
/// Addresses coming from the service: only HTTPS, except in development.
fn safe_url(c: &Client, s: Option<&str>) -> Outcome<Url> {
    s.and_then(|s| Url::parse(s).ok())
        .filter(|u| u.scheme() == "https" || c.fake.is_some())
        .ok_or_else(|| AppError::Server(tr!("{0} ha dato una risposta che non capisco", c.who.disk())))
}
fn http(c: &Client) -> reqwest::Client {
    static HTTP: LazyLock<reqwest::Client> = LazyLock::new(network::client_http);
    if c.fake.is_some() {
        reqwest::Client::builder()
            .tls_backend_preconfigured(network::config_tls())
            .no_proxy()
            .build()
            .expect("client HTTP")
    } else {
        HTTP.clone()
    }
}
/// Explains a refusal, without repeating its text.
fn explain(c: &Client, code: u16, body: &str) -> AppError {
    let n = c.who.disk();
    let has = |l: &[&str]| l.iter().any(|x| body.contains(x));
    if disabled(body) {
        return AppError::Server(tr!(
            "Nel progetto di Google manca l'API di Drive: chi gestisce il server deve aprire \"Google Drive API\" e premere \"Abilita\""
        ));
    }
    if code == 507 || has(&["storageQuotaExceeded", "quotaLimitReached", "insufficientStorage"]) {
        return AppError::Server(tr!("Su {0} non c'è più spazio", n));
    }
    match code {
        401 | 403 => AppError::Server(tr!(
            "{0} non ha accettato la richiesta: scollegalo e ricollegalo da Impostazioni, Scrittura ({1})",
            n,
            code
        )),
        404 | 410 => AppError::Server(tr!("Il caricamento su {0} è scaduto: ricomincia", n)),
        429 | 500..=599 => AppError::Code(503, tr!("{0} in questo momento non risponde", n)),
        x => AppError::Server(tr!("{0} ha rifiutato la richiesta ({1})", n, x)),
    }
}
async fn parts(c: &Client, r: RequestBuilder) -> Outcome<Response> {
    r.send().await.map_err(|_| AppError::Code(503, tr!("{0} in questo momento non risponde", c.who.disk())))
}
async fn read_answer(c: &Client, r: Response) -> Outcome<Value> {
    let (s, t) = (r.status(), r.text().await.unwrap_or_default());
    if s.is_success() { Ok(serde_json::from_str(&t).unwrap_or_default()) } else { Err(explain(c, s.as_u16(), &t)) }
}
/// How many bytes have arrived, when a piece isn't the last: "bytes=0-99" with Google, ["100-"] with Microsoft.
fn bytes_received(range: Option<&str>, body: &Value) -> Option<u64> {
    range
        .and_then(|r| r.rsplit('-').next()?.parse::<u64>().ok())
        .map(|n| n + 1)
        .or_else(|| body["nextExpectedRanges"][0].as_str()?.split('-').next()?.parse().ok())
}

impl Uploads {
    fn upload(&self, user: &str, id: &str) -> Outcome<Arc<tokio::sync::Mutex<Upload>>> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .filter(|c| c.1 == user)
            .map(|c| c.2.clone())
            .ok_or_else(|| AppError::Missing(tr!("Caricamento non trovato: ricomincia")))
    }
    async fn call(&self, c: &Client, d: &Storage, method: Method, u: Url) -> Outcome<RequestBuilder> {
        Ok(http(c).request(method, u).bearer_auth(oauth::token(c, &d.email, &d.renewal).await?))
    }
    pub async fn begin(
        &self,
        db: &Database,
        user: &str,
        storage: &str,
        name: &str,
        kind: &str,
        size: u64,
    ) -> Outcome<Value> {
        if size == 0 || size > MAX_FILE {
            return Err(AppError::Data(tr!("Questo file non si può caricare")));
        }
        let (d, c) = db.storage(user, storage)?;
        let name = clean_name(name);
        let r = match c.who {
            Provider::Google => {
                let kind = if kind.len() < 200 && kind.contains('/') && kind.bytes().all(|b| b.is_ascii_graphic()) {
                    kind
                } else {
                    "application/octet-stream"
                };
                self.call(
                    &c,
                    &d,
                    Method::POST,
                    address(
                        &c,
                        &["upload", "drive", "v3", "files"],
                        &[("uploadType", "resumable"), ("fields", "id,webViewLink")],
                    ),
                )
                .await?
                .header("X-Upload-Content-Type", kind)
                .header("X-Upload-Content-Length", size)
                .header("content-type", "application/json; charset=UTF-8")
                .body(json!({"name": name}).to_string())
            }
            Provider::Microsoft => self
                .call(
                    &c,
                    &d,
                    Method::POST,
                    address(
                        &c,
                        &["v1.0", "me", "drive", "root:", "Posta", &format!("{name}:"), "createUploadSession"],
                        &[],
                    ),
                )
                .await?
                .header("content-type", "application/json")
                .body(json!({"item": {"@microsoft.graph.conflictBehavior": "rename"}}).to_string()),
        };
        let r = parts(&c, r).await?;
        let a = r.headers().get("location").and_then(|v| v.to_str().ok()).map(String::from);
        let v = read_answer(&c, r).await?;
        let target = safe_url(&c, a.as_deref().or(v["uploadUrl"].as_str()))?;
        let id = crypto::new_id();
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|_, x| x.0.elapsed() < LIFETIME);
        if m.values().filter(|x| x.1 == user).count() >= MAX_TOGETHER
            && let Some(k) = m.iter().filter(|x| x.1.1 == user).min_by_key(|x| x.1.0).map(|x| x.0.clone())
        {
            m.remove(&k);
        }
        m.insert(
            id.clone(),
            (
                Instant::now(),
                user.into(),
                Arc::new(tokio::sync::Mutex::new(Upload {
                    user: user.into(),
                    storage: storage.into(),
                    size,
                    completed: 0,
                    uncertain: false,
                    target,
                    finished: None,
                })),
            ),
        );
        Ok(json!({"id": id, "chunk": PIECE}))
    }
    /// A piece starting at `from`. The answer says where to go on from, or gives the link when the file is all there.
    pub async fn piece(&self, db: &Database, user: &str, id: &str, from: u64, data: Vec<u8>) -> Outcome<Value> {
        let k = self.upload(user, id)?;
        let mut k = k.lock().await;
        if let Some(f) = &k.finished {
            return Ok(json!({"next": k.size, "url": f.link}));
        }
        // A piece sent again after a dropped connection: only from where the service is.
        if !k.uncertain && from != k.completed {
            return Ok(json!({"next": k.completed}));
        }
        let end = from + data.len() as u64;
        if data.is_empty() || data.len() > PIECE || end > k.size || (end < k.size && data.len() != PIECE) {
            return Err(AppError::Data(tr!("Richiesta non valida")));
        }
        let (d, c) = db.storage(&k.user, &k.storage)?;
        // The address of the upload is itself the permission: the token must not go there.
        let asks = k.uncertain;
        let r = match (asks, c.who) {
            (true, Provider::Google) => http(&c)
                .put(k.target.clone())
                .header("content-range", format!("bytes */{}", k.size))
                .header("content-length", 0),
            (true, Provider::Microsoft) => http(&c).get(k.target.clone()),
            _ => http(&c)
                .put(k.target.clone())
                .timeout(Duration::from_secs(600))
                .header("content-range", format!("bytes {from}-{}/{}", end - 1, k.size))
                .body(data),
        };
        k.uncertain = true;
        let r = parts(&c, r).await?;
        let s = r.status().as_u16();
        if s != 429 && s < 500 {
            k.uncertain = false;
        }
        let range = r.headers().get("range").and_then(|v| v.to_str().ok()).map(String::from);
        if s == 308 || s == 202 || (asks && c.who == Provider::Microsoft && s == 200) {
            let v = serde_json::from_str(&r.text().await.unwrap_or_default()).unwrap_or_default();
            // Google without "Range" has received nothing.
            k.completed = bytes_received(range.as_deref(), &v)
                .unwrap_or(if asks {
                    0
                } else if s == 308 {
                    from
                } else {
                    end
                })
                .min(k.size);
            return Ok(json!({"next": k.completed}));
        }
        let v = read_answer(&c, r).await?;
        let file = v["id"]
            .as_str()
            .filter(|x| !x.is_empty())
            .ok_or_else(|| AppError::Server(tr!("{0} ha dato una risposta che non capisco", c.who.disk())))?
            .to_string();
        let link = match self.open_to_all(&c, &d, &file, v["webViewLink"].as_str()).await {
            Ok(l) => l,
            // Useless without a link: it must not take up space.
            Err(e) => {
                let _ = self.remove_file(&c, &d, &file).await;
                self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
                return Err(e);
            }
        };
        k.completed = k.size;
        k.finished = Some(UploadStep { file, link: link.clone() });
        Ok(json!({"next": k.size, "url": link}))
    }
    /// Anyone with the link can read, nobody can change.
    async fn open_to_all(&self, c: &Client, d: &Storage, file: &str, view: Option<&str>) -> Outcome<String> {
        let (u, body) = match c.who {
            Provider::Google => (
                address(c, &["drive", "v3", "files", file, "permissions"], &[]),
                json!({"role": "reader", "type": "anyone"}),
            ),
            Provider::Microsoft => (
                address(c, &["v1.0", "me", "drive", "items", file, "createLink"], &[]),
                json!({"type": "view", "scope": "anonymous"}),
            ),
        };
        let r = parts(
            c,
            self.call(c, d, Method::POST, u).await?.header("content-type", "application/json").body(body.to_string()),
        )
        .await?;
        if matches!(r.status().as_u16(), 400 | 403) {
            return Err(AppError::Server(tr!(
                "{0} non permette di creare link pubblici: con un account di lavoro lo decide l'amministratore",
                c.who.disk()
            )));
        }
        let v = read_answer(c, r).await?;
        Ok(safe_url(c, if c.who == Provider::Google { view } else { v["link"]["webUrl"].as_str() })?.into())
    }
    async fn remove_file(&self, c: &Client, d: &Storage, file: &str) -> Outcome<()> {
        let u = match c.who {
            Provider::Google => address(c, &["drive", "v3", "files", file], &[]),
            Provider::Microsoft => address(c, &["v1.0", "me", "drive", "items", file], &[]),
        };
        let r = parts(c, self.call(c, d, Method::DELETE, u).await?).await?;
        if r.status().as_u16() == 404 {
            return Ok(());
        }
        read_answer(c, r).await.map(drop)
    }
    /// Changed one's mind: the upload stops, or the file just uploaded is deleted. Only what was uploaded from here.
    pub async fn cancel(&self, db: &Database, user: &str, id: &str) -> Outcome<()> {
        let k = self.upload(user, id)?;
        let k = k.lock().await;
        let (d, c) = db.storage(&k.user, &k.storage)?;
        match &k.finished {
            Some(f) => self.remove_file(&c, &d, &f.file).await?,
            None => {
                let _ = http(&c).delete(k.target.clone()).header("content-length", 0).send().await;
            }
        }
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
        Ok(())
    }
}
/// Whether Google's Drive API is on in the server's project. `None`: it can't be told now, for other reasons.
pub async fn api_enabled(db: &Database, user: &str, id: &str) -> Option<bool> {
    let (d, c) = db.storage(user, id).ok()?;
    if c.who != Provider::Google {
        return Some(true);
    }
    let r = http(&c)
        .get(address(&c, &["drive", "v3", "about"], &[("fields", "kind")]))
        .bearer_auth(oauth::token(&c, &d.email, &d.renewal).await.ok()?)
        .send()
        .await
        .ok()?;
    if r.status().is_success() {
        return Some(true);
    }
    disabled(&r.text().await.unwrap_or_default()).then_some(false)
}
fn disabled(body: &str) -> bool {
    ["accessNotConfigured", "SERVICE_DISABLED"].iter().any(|x| body.contains(x))
}
/// Connects, or connects again, the Drive or OneDrive someone just signed in to.
pub async fn connect(
    db: &Database,
    user: &str,
    who: Provider,
    code: &str,
    verify: &str,
    return_url: &str,
) -> Outcome<String> {
    let c = db.client(who)?.for_purpose(Purpose::File);
    let g = oauth::exchange_code(&c, code, verify, return_url).await?;
    oauth::forget(&c, &g.email);
    db.save_storage(user, who, &g.email, &g.renewal)?;
    Ok(g.email)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_names() {
        assert_eq!(clean_name("a/b:c?.pdf"), "a_b_c_.pdf");
        assert_eq!(
            (clean_name(".."), clean_name(" .segreto "), clean_name("Città 100%.zip")),
            ("file".into(), "segreto".into(), "Città 100_.zip".into())
        );
        assert_eq!(clean_name(&"x".repeat(999)).len(), 150);
    }
    #[test]
    fn addresses_and_pieces() {
        let g = Client::new(Provider::Google, "i".into(), "s".into());
        let m = Client::new(Provider::Microsoft, "i".into(), String::new());
        assert_eq!(
            address(&m, &["v1.0", "me", "drive", "root:", "Posta", "Città.zip:", "createUploadSession"], &[]).as_str(),
            "https://graph.microsoft.com/v1.0/me/drive/root:/Posta/Citt%C3%A0.zip:/createUploadSession"
        );
        // An id with odd characters stays inside its piece of the address.
        assert_eq!(address(&g, &["drive", "v3", "files", "a/../b?c"], &[]).path(), "/drive/v3/files/a%2F..%2Fb%3Fc");
        assert!(
            safe_url(&g, Some("http://example.com/")).is_err()
                && safe_url(&g, Some("javascript:x")).is_err()
                && safe_url(&g, None).is_err()
                && safe_url(&g, Some("https://example.com/x")).is_ok()
        );
        assert_eq!(
            (
                bytes_received(Some("bytes=0-99"), &Value::Null),
                bytes_received(None, &json!({"nextExpectedRanges": ["327680-"]})),
                bytes_received(None, &Value::Null)
            ),
            (Some(100), Some(327_680), None)
        );
        assert!(PIECE % (256 * 1024) == 0 && PIECE % (320 * 1024) == 0);
    }
    #[test]
    fn refusals_explained() {
        let g = Client::new(Provider::Google, "i".into(), "s".into());
        assert!(explain(&g, 403, r#"{"reason":"accessNotConfigured"}"#).to_string().contains("Google Drive API"));
        assert!(explain(&g, 403, "storageQuotaExceeded").to_string().contains("spazio"));
        assert!(!explain(&g, 400, "<b>male</b>").to_string().contains("male"));
    }
}
