//! Searching for a place or an address while writing an event. The data is OpenStreetMap's, through Photon: it needs no
//! key, and only our server is seen asking, never the user's browser. Nothing is written to disk.
use crate::{
    config::Config,
    error::{AppError, Outcome},
    network,
};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};
use url::Url;

/// How many places are offered.
const FOUND: usize = 6;
/// The same words within a day aren't asked again.
const KEPT: Duration = Duration::from_secs(86_400);
const MAX_KEPT: usize = 500;
/// More than this isn't the answer to a search for a place.
const MAX_ANSWER: usize = 512 * 1024;
const MAX_WORDS: usize = 200;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Place {
    /// "Colosseo", or street and number.
    pub title: String,
    /// Where it is: street, city, country.
    pub detail: String,
    /// All of it on one line, as it's written in the event.
    pub address: String,
}

pub struct Places {
    service: Option<Url>,
    http: reqwest::Client,
    kept: Mutex<HashMap<String, (Instant, Vec<Place>)>>,
}

impl Places {
    pub fn new(cfg: &Config) -> Self {
        // In the tests the service is on this same computer.
        let http = if cfg.development {
            reqwest::Client::builder()
                .tls_backend_preconfigured(network::config_tls())
                .no_proxy()
                .build()
                .expect("client HTTP")
        } else {
            network::client_http()
        };
        Places { service: cfg.places.clone(), http, kept: Default::default() }
    }
    pub fn available(&self) -> bool {
        self.service.is_some()
    }

    /// `language`: names are in the place's own language, unless the service knows the user's.
    pub async fn search(&self, words: &str, language: &str) -> Outcome<Vec<Place>> {
        let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
        if words.chars().count() > MAX_WORDS {
            return Err(AppError::Data(tr!("Richiesta non valida")));
        }
        let Some(service) = self.service.as_ref().filter(|_| words.chars().count() > 2) else { return Ok(vec![]) };
        let key = format!("{language} {}", words.to_lowercase());
        if let Some(l) = self.known(&key) {
            return Ok(l);
        }
        let l = self.ask(service, &words, language).await?;
        self.keep(key, &l);
        Ok(l)
    }
    async fn ask(&self, service: &Url, words: &str, language: &str) -> Outcome<Vec<Place>> {
        let mut u = service.clone();
        u.query_pairs_mut()
            .append_pair("q", words)
            .append_pair("limit", &FOUND.to_string())
            .append_pair("lang", if matches!(language, "en" | "de") { language } else { "default" });
        let silent = |_| AppError::Network(tr!("La ricerca dei luoghi non risponde: scrivi l'indirizzo a mano"));
        let mut r = self
            .http
            .get(u)
            .header("user-agent", "Posta-webmail")
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(silent)?;
        let mut body = vec![];
        while let Some(piece) = r.chunk().await.map_err(silent)? {
            body.extend_from_slice(&piece);
            if body.len() > MAX_ANSWER {
                return Err(AppError::Server(tr!("La ricerca dei luoghi ha dato una risposta che non si capisce")));
            }
        }
        let v: Value = serde_json::from_slice(&body)
            .map_err(|_| AppError::Server(tr!("La ricerca dei luoghi ha dato una risposta che non si capisce")))?;
        Ok(read(&v))
    }
    fn known(&self, key: &str) -> Option<Vec<Place>> {
        let kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        kept.get(key).filter(|x| x.0.elapsed() < KEPT).map(|x| x.1.clone())
    }
    fn keep(&self, key: String, l: &[Place]) {
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        kept.retain(|_, x| x.0.elapsed() < KEPT);
        if kept.len() >= MAX_KEPT {
            kept.clear()
        }
        kept.insert(key, (Instant::now(), l.to_vec()));
    }
}

/// The places in the service's answer (GeoJSON), without repetitions.
fn read(v: &Value) -> Vec<Place> {
    let mut l: Vec<Place> = vec![];
    for p in v["features"].as_array().into_iter().flatten().filter_map(|f| place(&f["properties"])) {
        if !l.contains(&p) {
            l.push(p)
        }
    }
    l
}
fn place(p: &Value) -> Option<Place> {
    let s = |k: &str| {
        p[k].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(120).collect::<String>().trim().to_string()
    };
    let join = |l: &[String], with: &str| l.iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(with);
    let (name, city) = (s("name"), s("city"));
    let street = join(&[s("street"), s("housenumber")], " ");
    let town = join(&[s("postcode"), if city.is_empty() { s("county") } else { city.clone() }], " ");
    let title = if name.is_empty() { street.clone() } else { name.clone() };
    if title.is_empty() {
        return None;
    }
    // A town is already the title: no need to say it's in itself.
    let detail: Vec<String> =
        [street, town, s("country")].into_iter().filter(|x| !x.is_empty() && *x != title).collect();
    let detail = join(&detail, ", ");
    let address = join(&[title.clone(), detail.clone()], ", ");
    Some(Place { title, detail, address })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn how_they_are_written() {
        let l = read(&json!({
            "features": [
                {
                    "properties": {
                        "name": "Colosseo",
                        "street": "Piazza del Colosseo",
                        "postcode": "00184",
                        "city": "Roma",
                        "country": "Italia",
                    },
                },
                {
                    "properties": {
                        "name": "Colosseo",
                        "street": "Piazza del Colosseo",
                        "postcode": "00184",
                        "city": "Roma",
                        "country": "Italia",
                    },
                },
                {"properties": {"street": "Via Roma", "housenumber": "1", "city": "Milano", "country": "Italia"}},
                {"properties": {"name": "Roma", "country": "Italia"}},
                {"properties": {"country": "Italia"}},
                {},
            ],
        }));
        assert_eq!(
            l.iter().map(|p| p.address.as_str()).collect::<Vec<_>>(),
            ["Colosseo, Piazza del Colosseo, 00184 Roma, Italia", "Via Roma 1, Milano, Italia", "Roma, Italia"]
        );
        assert_eq!((l[1].title.as_str(), l[1].detail.as_str()), ("Via Roma 1", "Milano, Italia"));
        assert!(read(&json!({"error": "no"})).is_empty());
    }
}
