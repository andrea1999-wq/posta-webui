//! Whether a newer version of this server is out: once a day it reads the latest release on GitHub. It says nothing about itself,
//! not even which version it is, and whoever manages the server can turn it off. Updating is done by hand, from the server.
use crate::{api::{App, Corpo}, auth::Io, db::Archivio, error::{Errore, Esito}, hub::Centro, network, types::{adesso, iso}, users::solo_gestore};
use axum::{Json, Router, extract::State, routing::{get, post}};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};

const DOVE: &str = "https://api.github.com/repos/andrea1999-wq/posta-webui/releases/latest";
const QUESTA: &str = env!("CARGO_PKG_VERSION");
const OGNI: i64 = 86_400_000;
/// Asked by hand more often than this, the answer is the one of before.
const RIPOSO: i64 = 60_000;
const MAX_RISPOSTA: usize = 512 << 10;
const MAX_NOTE: usize = 20_000;

/// What was read the last time.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
struct Letta { #[serde(default)] spento: bool, #[serde(default)] quando: i64, #[serde(default)] versione: String, #[serde(default)] note: String }

impl Archivio {
    fn versione_letta(&self) -> Esito<Letta> {
        let s: Option<String> = self.db().query_row("SELECT value FROM server_settings WHERE name = 'updates'", [], |r| r.get(0)).optional()?;
        Ok(s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }
    fn salva_versione(&self, l: &Letta) -> Esito<()> {
        self.esegui("INSERT INTO server_settings VALUES ('updates', ?1) ON CONFLICT(name) DO UPDATE SET value = ?1", [serde_json::to_string(l).unwrap_or_default()]).map(drop)
    }
}

/// "v1.21.0" or "1.21.0"; anything else isn't one of our versions.
fn numeri(s: &str) -> Option<[u32; 3]> {
    let l: Vec<u32> = s.strip_prefix('v').unwrap_or(s).split('.').map(|x| x.parse().ok().filter(|_| x.len() <= 6 && x.bytes().all(|b| b.is_ascii_digit()))).collect::<Option<_>>()?;
    l.try_into().ok()
}
fn piu_nuova(a: &str, b: &str) -> bool { matches!((numeri(a), numeri(b)), (Some(a), Some(b)) if a > b) }
/// Version and notes of a release, as GitHub tells it.
fn leggi(b: &[u8]) -> Option<(String, String)> {
    let v: Value = serde_json::from_slice(b).ok()?;
    let [a, b, c] = numeri(v["tag_name"].as_str()?)?;
    Some((format!("{a}.{b}.{c}"), v["body"].as_str().unwrap_or_default().chars().take(MAX_NOTE).collect()))
}
async fn scarica(finte: Option<&url::Url>) -> Esito<(String, String)> {
    let no = || Errore::Rete(tr!("GitHub non risponde: riprova più tardi"));
    let (c, u) = match finte {
        Some(f) => (reqwest::Client::builder().no_proxy().tls_backend_preconfigured(network::config_tls()).build().map_err(|e| Errore::Interno(e.to_string()))?, f.as_str()),
        None => (network::client_seguendo(Duration::from_secs(20)), DOVE),
    };
    // GitHub refuses whoever doesn't say a name.
    let mut r = c.get(u).header("user-agent", "posta").header("accept", "application/vnd.github+json").send().await.ok().and_then(|r| r.error_for_status().ok()).ok_or_else(no)?;
    let mut b = vec![];
    while let Some(p) = r.chunk().await.map_err(|_| no())? { if b.len() + p.len() > MAX_RISPOSTA { return Err(no()) } b.extend_from_slice(&p) }
    leggi(&b).ok_or_else(no)
}

impl Centro {
    /// Turned off while it was reading, it stays off.
    async fn cerca_versione(&self) -> Esito<()> {
        let (versione, note) = scarica(self.cfg.versioni_finte.as_ref()).await?;
        self.db.salva_versione(&Letta { spento: self.db.versione_letta()?.spento, quando: adesso(), versione, note })
    }
    /// It looks every hour whether a day has passed, so restarting often doesn't mean asking often.
    pub async fn giro_versioni(self: Arc<Self>) {
        tokio::time::sleep(Duration::from_secs(120)).await;
        loop {
            if self.db.versione_letta().is_ok_and(|l| !l.spento && adesso() - l.quando >= OGNI) && let Err(e) = self.cerca_versione().await { tracing::info!(errore = %e, "versione nuova non controllata") }
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    }
}

pub fn rotte() -> Router<App> { Router::new().route("/api/server/version", get(stato).put(accendi)).route("/api/server/version/check", post(controlla)) }

fn risposta(a: &App) -> Esito<Json<Value>> {
    let l = a.c.db.versione_letta()?;
    let nuova = !l.spento && piu_nuova(&l.versione, QUESTA);
    Ok(Json(json!({"version": QUESTA, "check": !l.spento, "checkedAt": (l.quando > 0).then(|| iso(l.quando)), "newer": nuova.then_some(&l.versione), "notes": if nuova { l.note.as_str() } else { "" }})))
}
async fn stato(State(a): State<App>, io: Io) -> Esito<Json<Value>> { solo_gestore(&a, &io)?; risposta(&a) }
#[derive(Deserialize)]
struct Acceso { check: bool }
async fn accendi(State(a): State<App>, io: Io, Corpo(d): Corpo<Acceso>) -> Esito<Json<Value>> {
    solo_gestore(&a, &io)?;
    let l = a.c.db.versione_letta()?;
    a.c.db.salva_versione(&Letta { spento: !d.check, ..l })?;
    risposta(&a)
}
async fn controlla(State(a): State<App>, io: Io) -> Esito<Json<Value>> {
    solo_gestore(&a, &io)?;
    if adesso() - a.c.db.versione_letta()?.quando >= RIPOSO { a.c.cerca_versione().await? }
    risposta(&a)
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn quale_viene_dopo() {
        assert_eq!((numeri("v1.21.0"), numeri("1.21.0")), (Some([1, 21, 0]), Some([1, 21, 0])));
        for x in ["", "v1.21", "1.21.0.1", "1.21.x", "1.+2.0", "ultima", "1.21.0-beta"] { assert_eq!(numeri(x), None, "{x}") }
        assert!(piu_nuova("1.21.0", "1.20.9") && piu_nuova("1.100.0", "1.21.0") && piu_nuova("2.0.0", "1.99.99"));
        assert!(!piu_nuova("1.21.0", "1.21.0") && !piu_nuova("1.20.0", "1.21.0") && !piu_nuova("", "1.0.0"));
        assert!(numeri(QUESTA).is_some());
    }
    #[test]
    fn cosa_dice_github() {
        assert_eq!(leggi(br#"{"tag_name":"v9.0.1","body":"- One"}"#), Some(("9.0.1".into(), "- One".into())));
        assert_eq!(leggi(br#"{"tag_name":"v9.0.1","body":null}"#), Some(("9.0.1".into(), String::new())));
        for x in [&br#"{"message":"Not Found"}"#[..], br#"{"tag_name":"<script>"}"#, b"<html>"] { assert_eq!(leggi(x), None) }
        let lungo = format!(r#"{{"tag_name":"v9.0.1","body":"{}"}}"#, "è".repeat(MAX_NOTE + 5));
        assert_eq!(leggi(lungo.as_bytes()).unwrap().1.chars().count(), MAX_NOTE);
    }
}
