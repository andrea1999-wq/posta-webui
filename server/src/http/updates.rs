//! Whether a newer version of this server is out: once a day it reads the latest release on GitHub. It says nothing about itself,
//! not even which version it is, and whoever manages the server can turn it off. Updating is done by hand, from the server.
use crate::{
    api::{App, JsonBody},
    auth::Me,
    db::Database,
    error::{AppError, Outcome},
    hub::Hub,
    network,
    types::{iso, right_now},
    users::managers_only,
};
use axum::{
    Json, Router,
    extract::State,
    routing::{get, post},
};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};

const WHERE: &str = "https://api.github.com/repos/andrea1999-wq/posta-webui/releases/latest";
const THIS: &str = env!("CARGO_PKG_VERSION");
const EVERY: i64 = 86_400_000;
/// Asked by hand more often than this, the answer is the one of before.
const REST: i64 = 60_000;
const MAX_REPLY: usize = 512 << 10;
const MAX_NOTE: usize = 20_000;

/// What was read the last time.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
struct Read {
    #[serde(default)]
    #[serde(rename = "spento")]
    disabled: bool,
    #[serde(default)]
    #[serde(rename = "quando")]
    when: i64,
    #[serde(default)]
    #[serde(rename = "versione")]
    version: String,
    #[serde(default)]
    note: String,
}

impl Database {
    fn read_version(&self) -> Outcome<Read> {
        let s: Option<String> = self
            .db()
            .query_row("SELECT value FROM server_settings WHERE name = 'updates'", [], |r| r.get(0))
            .optional()?;
        Ok(s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }
    fn save_version(&self, l: &Read) -> Outcome<()> {
        self.execute(
            "INSERT INTO server_settings VALUES ('updates', ?1) ON CONFLICT(name) DO UPDATE SET value = ?1",
            [serde_json::to_string(l).unwrap_or_default()],
        )
        .map(drop)
    }
}

/// "v1.21.0" or "1.21.0"; anything else isn't one of our versions.
fn numbers(s: &str) -> Option<[u32; 3]> {
    let l: Vec<u32> = s
        .strip_prefix('v')
        .unwrap_or(s)
        .split('.')
        .map(|x| x.parse().ok().filter(|_| x.len() <= 6 && x.bytes().all(|b| b.is_ascii_digit())))
        .collect::<Option<_>>()?;
    l.try_into().ok()
}
fn newest(a: &str, b: &str) -> bool {
    matches!((numbers(a), numbers(b)), (Some(a), Some(b)) if a > b)
}
/// Version and notes of a release, as GitHub tells it.
fn read(b: &[u8]) -> Option<(String, String)> {
    let v: Value = serde_json::from_slice(b).ok()?;
    let [a, b, c] = numbers(v["tag_name"].as_str()?)?;
    Some((format!("{a}.{b}.{c}"), v["body"].as_str().unwrap_or_default().chars().take(MAX_NOTE).collect()))
}
async fn download(fake: Option<&url::Url>) -> Outcome<(String, String)> {
    let no = || AppError::Network(tr!("GitHub non risponde: riprova più tardi"));
    let (c, u) = match fake {
        Some(f) => (
            reqwest::Client::builder()
                .no_proxy()
                .tls_backend_preconfigured(network::config_tls())
                .build()
                .map_err(|e| AppError::Internal(e.to_string()))?,
            f.as_str(),
        ),
        None => (network::following_client(Duration::from_secs(20)), WHERE),
    };
    // GitHub refuses whoever doesn't say a name.
    let mut r = c
        .get(u)
        .header("user-agent", "posta")
        .header("accept", "application/vnd.github+json")
        .send()
        .await
        .ok()
        .and_then(|r| r.error_for_status().ok())
        .ok_or_else(no)?;
    let mut b = vec![];
    while let Some(p) = r.chunk().await.map_err(|_| no())? {
        if b.len() + p.len() > MAX_REPLY {
            return Err(no());
        }
        b.extend_from_slice(&p)
    }
    read(&b).ok_or_else(no)
}

impl Hub {
    /// Turned off while it was reading, it stays off.
    async fn look_for_version(&self) -> Outcome<()> {
        let (version, note) = download(self.cfg.fake_versions.as_ref()).await?;
        self.db.save_version(&Read { disabled: self.db.read_version()?.disabled, when: right_now(), version, note })
    }
    /// It looks every hour whether a day has passed, so restarting often doesn't mean asking often.
    pub async fn version_round(self: Arc<Self>) {
        tokio::time::sleep(Duration::from_secs(120)).await;
        loop {
            if self.db.read_version().is_ok_and(|l| !l.disabled && right_now() - l.when >= EVERY)
                && let Err(e) = self.look_for_version().await
            {
                tracing::info!(error = %e, "versione nuova non controllata")
            }
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    }
}

pub fn routes() -> Router<App> {
    Router::new().route("/api/server/version", get(state).put(enable)).route("/api/server/version/check", post(check))
}

fn response(a: &App) -> Outcome<Json<Value>> {
    let l = a.c.db.read_version()?;
    let new = !l.disabled && newest(&l.version, THIS);
    Ok(Json(json!({
        "version": THIS,
        "check": !l.disabled,
        "checkedAt": (l.when > 0).then(|| iso(l.when)),
        "newer": new.then_some(&l.version),
        "notes": if new { l.note.as_str() } else { "" },
    })))
}
async fn state(State(a): State<App>, me: Me) -> Outcome<Json<Value>> {
    managers_only(&a, &me)?;
    response(&a)
}
#[derive(Deserialize)]
struct Enabled {
    check: bool,
}
async fn enable(State(a): State<App>, me: Me, JsonBody(d): JsonBody<Enabled>) -> Outcome<Json<Value>> {
    managers_only(&a, &me)?;
    let l = a.c.db.read_version()?;
    a.c.db.save_version(&Read { disabled: !d.check, ..l })?;
    response(&a)
}
async fn check(State(a): State<App>, me: Me) -> Outcome<Json<Value>> {
    managers_only(&a, &me)?;
    if right_now() - a.c.db.read_version()?.when >= REST {
        a.c.look_for_version().await?
    }
    response(&a)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn which_comes_next() {
        assert_eq!((numbers("v1.21.0"), numbers("1.21.0")), (Some([1, 21, 0]), Some([1, 21, 0])));
        for x in ["", "v1.21", "1.21.0.1", "1.21.x", "1.+2.0", "ultima", "1.21.0-beta"] {
            assert_eq!(numbers(x), None, "{x}")
        }
        assert!(newest("1.21.0", "1.20.9") && newest("1.100.0", "1.21.0") && newest("2.0.0", "1.99.99"));
        assert!(!newest("1.21.0", "1.21.0") && !newest("1.20.0", "1.21.0") && !newest("", "1.0.0"));
        assert!(numbers(THIS).is_some());
    }
    #[test]
    fn what_github_says() {
        assert_eq!(read(br#"{"tag_name":"v9.0.1","body":"- One"}"#), Some(("9.0.1".into(), "- One".into())));
        assert_eq!(read(br#"{"tag_name":"v9.0.1","body":null}"#), Some(("9.0.1".into(), String::new())));
        for x in [&br#"{"message":"Not Found"}"#[..], br#"{"tag_name":"<script>"}"#, b"<html>"] {
            assert_eq!(read(x), None)
        }
        let long = format!(r#"{{"tag_name":"v9.0.1","body":"{}"}}"#, "è".repeat(MAX_NOTE + 5));
        assert_eq!(read(long.as_bytes()).unwrap().1.chars().count(), MAX_NOTE);
    }
}
