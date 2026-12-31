//! Configuration from environment variables. Without `POSTA_SVILUPPO=1` the strict rules always apply.
use crate::oauth::{Client, Provider};
use std::{collections::HashMap, net::SocketAddr, path::PathBuf};
use url::Url;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Registration {
    Open,
    First,
    Closed,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub listening: SocketAddr,
    pub base: Url,
    pub key: String,
    pub data: PathBuf,
    pub web: PathBuf,
    /// The server sits behind a single trusted proxy: the client's address is the last in X-Forwarded-For.
    pub proxy: bool,
    pub registration: Registration,
    /// Allows IMAP/SMTP servers on internal addresses.
    pub internal_hosts: bool,
    pub max_message: usize,
    /// Room for what was just opened or arrived, in MB (0 = none).
    pub cache_mb: usize,
    /// How long after starting it begins to sort the mail into categories.
    pub categories_after: u64,
    pub max_attachments: usize,
    pub vapid_contact: String,
    /// clamd socket, if the server has an antivirus.
    pub antivirus: Option<PathBuf>,
    /// The built-in antivirus (virus.rs): opt-in, independent of ClamAV.
    pub virus: bool,
    /// Free key of abuse.ch, for the fingerprints of known viruses and the sites that spread them.
    pub abuse_key: Option<String>,
    /// Development only: YARA rules read from this file instead of the network.
    pub fake_rules: Option<PathBuf>,
    /// Development only: sign-in without password on /auth/dev-login.
    pub development: bool,
    /// Development only: remote images are requested from this address instead of the network.
    pub fake_images: Option<Url>,
    /// Development only: unsubscribe requests are sent to this address.
    pub fake_unsubscriptions: Option<Url>,
    /// Development only: push notifications are delivered to this address.
    pub fake_push: Option<Url>,
    /// Development only: automatic configurations are requested from this address.
    pub fake_search: Option<Url>,
    /// Development only: the latest version is asked to this address.
    pub fake_versions: Option<Url>,
    /// Service that searches places and addresses (photon.komoot.io, OpenStreetMap data); `None`: turned off.
    pub places: Option<Url>,
    /// The apps registered by the server's manager to sign in on Google's and Microsoft's site. Posta users don't see them.
    pub oauth: HashMap<Provider, Client>,
}

impl Config {
    pub fn from_environment(read: impl Fn(&str) -> Option<String>) -> Result<Config, String> {
        let v = |n: &str| read(n).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let yes =
            |n: &str| v(n).is_some_and(|s| ["1", "si", "sì", "true", "yes", "on"].contains(&s.to_lowercase().as_str()));
        let mb = |n: &str, d: usize| -> Result<usize, String> {
            v(n).map_or(Ok(d), |s| s.parse().map_err(|_| format!("{n} deve essere un numero"))).map(|m| m * 1024 * 1024)
        };
        let development = yes("POSTA_SVILUPPO");
        let listening: SocketAddr = v("POSTA_ASCOLTO")
            .unwrap_or("127.0.0.1:8080".into())
            .parse()
            .map_err(|_| "POSTA_ASCOLTO deve essere indirizzo:porta")?;
        // The key can be in a file (Docker/systemd secrets), so it doesn't show up in the environment.
        let key = match v("POSTA_CHIAVE_FILE") {
            Some(f) => std::fs::read_to_string(&f).map_err(|e| format!("POSTA_CHIAVE_FILE: {e}"))?.trim().to_string(),
            None => v("POSTA_CHIAVE").unwrap_or_default(),
        };
        if key.len() < 32 {
            return Err("POSTA_CHIAVE (o POSTA_CHIAVE_FILE) deve contenere almeno 32 caratteri casuali".into());
        }
        let base = Url::parse(&v("POSTA_INDIRIZZO").unwrap_or(format!("http://localhost:{}", listening.port())))
            .map_err(|_| "POSTA_INDIRIZZO non è un indirizzo valido")?;
        let host = base.host_str().ok_or("POSTA_INDIRIZZO non ha un nome host")?.to_string();
        if base.scheme() != "https" && !development && !["localhost", "127.0.0.1"].contains(&host.as_str()) {
            return Err("POSTA_INDIRIZZO deve essere https: senza, password e posta viaggerebbero in chiaro".into());
        }
        if development && (!listening.ip().is_loopback() || !["localhost", "127.0.0.1"].contains(&host.as_str())) {
            return Err("POSTA_SVILUPPO lascia entrare senza password: funziona solo su localhost".into());
        }
        let registration = match v("POSTA_REGISTRAZIONE").unwrap_or("chiusa".into()).as_str() {
            "aperta" => Registration::Open,
            "primo" => Registration::First,
            "chiusa" => Registration::Closed,
            _ => return Err("POSTA_REGISTRAZIONE deve essere aperta, primo o chiusa".into()),
        };
        let fake = |n: &str| v(n).filter(|_| development).and_then(|s| Url::parse(&s).ok());
        let mut oauth = HashMap::new();
        // The tests' fake services have the IMAP and SMTP ports in the query (`?imap=…&smtp=…`).
        let mut app = |who, id: &str, secret: &str, attempt| {
            oauth.insert(
                who,
                Client {
                    who,
                    usage: crate::oauth::Purpose::Mail,
                    id: id.into(),
                    secret: secret.into(),
                    fake: fake(attempt),
                    save: None,
                },
            );
        };
        if let Some(f) = v("POSTA_GOOGLE_FILE") {
            // The file exactly as Google gives it. Errors never repeat its content.
            let j: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&f).map_err(|e| format!("POSTA_GOOGLE_FILE: {e}"))?)
                    .unwrap_or_default();
            let field = |k: &str| j["web"][k].as_str().unwrap_or_default();
            let (id, secret) = (field("client_id"), field("client_secret"));
            if !Provider::Google.validate(id, secret) {
                return Err("POSTA_GOOGLE_FILE deve essere il file JSON di un client \"Applicazione web\" scaricato da Google, con il segreto".into());
            }
            app(Provider::Google, id, secret, "POSTA_PROVA_GOOGLE");
        }
        if let Some(id) = v("POSTA_MICROSOFT_ID") {
            if !Provider::Microsoft.validate(&id, "") {
                return Err("POSTA_MICROSOFT_ID ha questa forma: 00000000-0000-0000-0000-000000000000".into());
            }
            app(Provider::Microsoft, &id.to_lowercase(), "", "POSTA_PROVA_MICROSOFT");
        }
        Ok(Config {
            listening,
            key,
            data: v("POSTA_DATI").unwrap_or("./dati".into()).into(),
            web: v("POSTA_WEB").unwrap_or("./dist/web".into()).into(),
            proxy: yes("POSTA_PROXY"),
            registration,
            internal_hosts: yes("POSTA_HOST_INTERNI"),
            max_message: mb("POSTA_MAX_MESSAGGIO_MB", 50)?,
            cache_mb: mb("POSTA_CACHE_MB", 150)? / 1024 / 1024,
            categories_after: v("POSTA_PROVA_CATEGORIE")
                .filter(|_| development)
                .and_then(|s| s.parse().ok())
                .unwrap_or(90),
            max_attachments: mb("POSTA_MAX_ALLEGATI_MB", 25)?,
            vapid_contact: v("POSTA_PUSH_CONTATTO").unwrap_or(if base.scheme() == "https" {
                base.origin().ascii_serialization()
            } else {
                format!("mailto:postmaster@{host}")
            }),
            antivirus: v("POSTA_ANTIVIRUS").map(PathBuf::from),
            // While developing nothing is downloaded, unless there are rules made for that.
            virus: if development { v("POSTA_PROVA_VIRUS").is_some() } else { yes("POSTA_VIRUS") },
            abuse_key: v("POSTA_ABUSE_CHIAVE")
                .filter(|k| k.len() <= 200 && k.chars().all(|c| c.is_ascii_alphanumeric())),
            fake_rules: v("POSTA_PROVA_VIRUS").filter(|_| development).map(PathBuf::from),
            fake_images: fake("POSTA_PROVA_IMMAGINI"),
            fake_unsubscriptions: fake("POSTA_PROVA_DISDETTE"),
            fake_push: fake("POSTA_PROVA_PUSH"),
            fake_search: fake("POSTA_PROVA_RICERCA"),
            fake_versions: fake("POSTA_PROVA_VERSIONI"),
            places: match v("POSTA_LUOGHI").as_deref() {
                Some("0" | "no") => None,
                Some(u) => Some(Url::parse(u).ok().filter(|u| development || u.scheme() == "https").ok_or(
                    "POSTA_LUOGHI deve essere un indirizzo https, oppure 0 per spegnere la ricerca dei luoghi",
                )?),
                None => Some(Url::parse("https://photon.komoot.io/api/").expect("indirizzo dei luoghi")),
            },
            oauth,
            development,
            base,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn with(v: &[(&str, &str)]) -> Result<Config, String> {
        Config::from_environment(|n| v.iter().find(|x| x.0 == n).map(|x| x.1.to_string()))
    }
    const K: (&str, &str) = ("POSTA_CHIAVE", "0123456789012345678901234567890123");
    #[test]
    fn strict_by_default() {
        assert!(with(&[]).is_err());
        let c = with(&[K]).unwrap();
        assert!(c.registration == Registration::Closed && !c.internal_hosts && !c.development && !c.proxy);
        assert!(with(&[K, ("POSTA_INDIRIZZO", "http://posta.example.com")]).is_err());
        assert!(with(&[K, ("POSTA_INDIRIZZO", "https://posta.example.com")]).is_ok());
        for x in [("POSTA_INDIRIZZO", "https://posta.example.com"), ("POSTA_ASCOLTO", "0.0.0.0:8080")] {
            assert!(with(&[K, ("POSTA_SVILUPPO", "1"), x]).is_err())
        }
        let c = with(&[
            K,
            ("POSTA_PROVA_IMMAGINI", "http://127.0.0.1:1"),
            ("POSTA_PROVA_MICROSOFT", "http://127.0.0.1:1"),
            ("POSTA_MICROSOFT_ID", "AAAAAAAA-2222-3333-4444-555555555555"),
        ])
        .unwrap();
        assert!(
            c.fake_images.is_none()
                && c.oauth.len() == 1
                && c.oauth[&Provider::Microsoft].fake.is_none()
                && c.oauth[&Provider::Microsoft].id.starts_with("aaaaaaaa-")
        );
    }
    #[test]
    fn google_and_microsoft_apps() {
        assert!(with(&[K]).unwrap().oauth.is_empty());
        for id in ["altro", "11111111-2222-3333-4444-55555555555", "1111111g-2222-3333-4444-555555555555"] {
            assert!(with(&[K, ("POSTA_MICROSOFT_ID", id)]).is_err(), "{id}")
        }
        let f = std::env::temp_dir().join(format!("posta-google-{}", crate::crypto::new_id()));
        let attempt = |t: &str| {
            std::fs::write(&f, t).unwrap();
            with(&[K, ("POSTA_GOOGLE_FILE", f.to_str().unwrap())])
        };
        let c = attempt(
            r#"{"web":{"client_id":"1-a.apps.googleusercontent.com","client_secret":"sss","redirect_uris":[]}}"#,
        )
        .unwrap();
        assert!(
            c.oauth[&Provider::Google].id == "1-a.apps.googleusercontent.com"
                && c.oauth[&Provider::Google].secret == "sss"
                && !format!("{:?}", c.oauth).contains("sss")
        );
        // A client for desktop programs, an ID that isn't Google's, a missing secret, an unrelated file.
        for t in [
            r#"{"installed":{"client_id":"1-a.apps.googleusercontent.com","client_secret":"sss"}}"#,
            r#"{"web":{"client_id":"altro","client_secret":"sss"}}"#,
            r#"{"web":{"client_id":"1-a.apps.googleusercontent.com"}}"#,
            "sss",
        ] {
            assert!(attempt(t).is_err_and(|e| !e.contains("sss")), "{t}")
        }
        std::fs::remove_file(&f).unwrap();
        assert!(with(&[K, ("POSTA_GOOGLE_FILE", f.to_str().unwrap())]).is_err());
    }
}
