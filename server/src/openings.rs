//! Knowing whether a sent message was opened: an invisible image with an address made just for it. Added
//! only if the writer asks. Nothing is kept about who opens, neither address nor program: only when and how many times.
use crate::{api::App, crypto};
use axum::{Router, extract::{Path, State}, http::{HeaderMap, Method, header}, response::IntoResponse, routing::get};
use serde_json::json;

const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff\x21\xf9\x04\x01\x00\x00\x00\x00\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x44\x01\x00\x3b";
pub const DOVE: &str = "/i/";

pub fn rotte() -> Router<App> { Router::new().route("/i/{nome}", get(apri)) }
/// How the addresses of these images begin on this server.
pub fn prefisso(base: &url::Url) -> String { format!("{}{DOVE}", base.origin().ascii_serialization()) }
pub fn nuovo_segno() -> String { crypto::b64u(&crypto::casuali::<16>()) }
pub fn immagine(prefisso: &str, segno: &str) -> String { format!("<img src=\"{prefisso}{segno}.gif\" width=\"1\" height=\"1\" alt=\"\">") }
/// The line that tells the recipient. The class lets the interface remove it when the message is resumed or quoted.
pub fn avviso() -> String { format!("<p class=\"posta-avviso\" style=\"margin:24px 0 0;font-size:12px;color:#777777\">{}</p>", tr!("Questo messaggio contiene un'immagine che avvisa chi l'ha scritto quando viene aperto.")) }

/// Apple Mail (and those who do the same) downloads images as soon as the message arrives, read or not, and only identifies itself like this.
fn da_solo(h: &HeaderMap) -> bool { matches!(h.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).map_or("", str::trim), "" | "Mozilla/5.0") }

/// The answer is always the same, even for a mark that doesn't exist: from outside you can't tell which are real.
async fn apri(State(a): State<App>, m: Method, h: HeaderMap, Path(nome): Path<String>) -> impl IntoResponse {
    if m == Method::GET && !a.c.in_prova() && let Some(s) = nome.strip_suffix(".gif").filter(|s| s.len() == 22) {
        match a.c.db.segna_apertura(s, da_solo(&h)) {
            Ok(Some((utente, casella, id))) => if let Ok(Some(l)) = a.c.db.lettura(&utente, &casella, &id) { a.c.evento(&utente, json!({"type": "reads", "accountId": casella, "messageId": id, "reads": l})) },
            Ok(None) => {}
            Err(e) => tracing::warn!(errore = %e, "apertura non segnata"),
        }
    }
    // To be fetched every time, otherwise openings after the first aren't seen; and from any site, because webmails show it.
    ([(header::CONTENT_TYPE, "image/gif"), (header::CACHE_CONTROL, "private, no-store, max-age=0")], GIF)
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn indirizzo_e_programmi() {
        let p = prefisso(&url::Url::parse("https://posta.example.com").unwrap());
        assert_eq!(p, "https://posta.example.com/i/");
        let a = avviso();
        assert!(crate::sanitize::pulisci(&a, Default::default()).html.contains("class=\"posta-avviso\""), "{a}");
        assert_eq!((nuovo_segno().len(), GIF.len()), (22, 43));
        let h = |v: &str| { let mut h = HeaderMap::new(); h.insert(header::USER_AGENT, v.parse().unwrap()); h };
        assert!(da_solo(&h("Mozilla/5.0")) && da_solo(&HeaderMap::new()) && !da_solo(&h("Mozilla/5.0 (X11; Linux x86_64) Firefox/140.0")));
    }
}
