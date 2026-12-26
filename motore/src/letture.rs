//! Sapere se un messaggio spedito è stato aperto: un'immagine invisibile con un indirizzo fatto apposta per lui. Si mette
//! solo se chi scrive lo chiede. Di chi apre non si conserva niente, né indirizzo né programma: solo quando e quante volte.
use crate::{api::App, cifra};
use axum::{Router, extract::{Path, State}, http::{HeaderMap, Method, header}, response::IntoResponse, routing::get};
use serde_json::json;

const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff\x21\xf9\x04\x01\x00\x00\x00\x00\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x44\x01\x00\x3b";
pub const DOVE: &str = "/i/";

pub fn rotte() -> Router<App> { Router::new().route("/i/{nome}", get(apri)) }
/// Come cominciano gli indirizzi di queste immagini su questo server.
pub fn prefisso(base: &url::Url) -> String { format!("{}{DOVE}", base.origin().ascii_serialization()) }
pub fn nuovo_segno() -> String { cifra::b64u(&cifra::casuali::<16>()) }
pub fn immagine(prefisso: &str, segno: &str) -> String { format!("<img src=\"{prefisso}{segno}.gif\" width=\"1\" height=\"1\" alt=\"\">") }
/// La riga che lo dice a chi riceve. La classe serve all'interfaccia per toglierla quando il messaggio si riprende o si cita.
pub fn avviso() -> String { format!("<p class=\"posta-avviso\" style=\"margin:24px 0 0;font-size:12px;color:#777777\">{}</p>", tr!("Questo messaggio contiene un'immagine che avvisa chi l'ha scritto quando viene aperto.")) }

/// Apple Mail (e chi fa come lui) scarica le immagini appena arriva il messaggio, letto o no, e si presenta solo così.
fn da_solo(h: &HeaderMap) -> bool { matches!(h.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).map_or("", str::trim), "" | "Mozilla/5.0") }

/// La risposta è sempre la stessa, anche per un segno che non esiste: da fuori non si capisce quali sono veri.
async fn apri(State(a): State<App>, m: Method, h: HeaderMap, Path(nome): Path<String>) -> impl IntoResponse {
    if m == Method::GET && !a.c.in_prova() && let Some(s) = nome.strip_suffix(".gif").filter(|s| s.len() == 22) {
        match a.c.db.segna_apertura(s, da_solo(&h)) {
            Ok(Some((utente, casella, id))) => if let Ok(Some(l)) = a.c.db.lettura(&utente, &casella, &id) { a.c.evento(&utente, json!({"type": "reads", "accountId": casella, "messageId": id, "reads": l})) },
            Ok(None) => {}
            Err(e) => tracing::warn!(errore = %e, "apertura non segnata"),
        }
    }
    // Da rileggere ogni volta, altrimenti le aperture dopo la prima non si vedono; e da qualunque sito, perché la mostrano le webmail.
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
        assert!(crate::pulizia::pulisci(&a, Default::default()).html.contains("class=\"posta-avviso\""), "{a}");
        assert_eq!((nuovo_segno().len(), GIF.len()), (22, 43));
        let h = |v: &str| { let mut h = HeaderMap::new(); h.insert(header::USER_AGENT, v.parse().unwrap()); h };
        assert!(da_solo(&h("Mozilla/5.0")) && da_solo(&HeaderMap::new()) && !da_solo(&h("Mozilla/5.0 (X11; Linux x86_64) Firefox/140.0")));
    }
}
