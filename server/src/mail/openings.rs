//! Knowing whether a sent message was opened: an invisible image with an address made just for it. Added
//! only if the writer asks. Nothing is kept about who opens, neither address nor program: only when and how many times.
use crate::{api::{App, Ip}, crypto};
use axum::{Router, extract::{Path, State}, http::{HeaderMap, Method, StatusCode, header}, response::{IntoResponse, Response}, routing::get};
use serde_json::json;
use std::{net::IpAddr, sync::LazyLock};

const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff\x21\xf9\x04\x01\x00\x00\x00\x00\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x44\x01\x00\x3b";
pub const DOVE: &str = "/i/";

pub fn rotte() -> Router<App> { Router::new().route("/i/{nome}", get(apri)) }
/// How the addresses of these images begin on this server.
pub fn prefisso(base: &url::Url) -> String { format!("{}{DOVE}", base.origin().ascii_serialization()) }
pub fn nuovo_segno() -> String { crypto::b64u(&crypto::casuali::<16>()) }
/// How the address around the image ends. A dot this small can't be pressed: only a program that tries every link follows it.
const ESCA: &str = ".htm";
pub fn immagine(prefisso: &str, segno: &str) -> String { format!("<a href=\"{prefisso}{segno}{ESCA}\"><img src=\"{prefisso}{segno}.gif\" width=\"1\" height=\"1\" alt=\"\"></a>") }
/// The line that tells the recipient. The class lets the interface remove it when the message is resumed or quoted.
pub fn avviso() -> String { format!("<p class=\"posta-avviso\" style=\"margin:24px 0 0;font-size:12px;color:#777777\">{}</p>", tr!("Questo messaggio contiene un'immagine che avvisa chi l'ha scritto quando viene aperto.")) }

/// After it leaves, the filters of whoever receives it look at a message for a while: until then nobody can be said to have read it.
const CONTROLLI: i64 = 120_000;
/// Gmail asks for the images when the message is opened: there a short while is enough, for the copy just delivered.
const CONTROLLI_GMAIL: i64 = 20_000;
/// Programs that fetch images without anybody reading. The Edge of 2015 is Gmail, looking at the message as it arrives.
const PROGRAMMI: &[&str] = &["edge/12.246", "bot", "crawl", "spider", "headless", "curl/", "wget/", "python", "go-http-client", "java/", "existence discovery", "safelinks", "barracuda", "proofpoint", "mimecast", "symantec", "trendmicro", "forcepoint"];

/// First and last address of each network, in order. IPv4 and IPv6 apart.
static RETI: LazyLock<[Vec<(u128, u128)>; 2]> = LazyLock::new(|| {
    let mut r = [vec![], vec![]];
    for (ip, k) in include_str!("networks.txt").lines().filter_map(|x| { let (a, k) = x.split_once('/')?; Some((a.parse::<IpAddr>().ok()?, k.parse::<u32>().ok()?)) }) {
        let (sei, n) = numero(ip);
        let resto = u128::MAX.checked_shr(k + if sei { 0 } else { 96 }).unwrap_or(0);
        r[sei as usize].push((n, n | resto));
    }
    r
});
fn numero(ip: IpAddr) -> (bool, u128) { match ip.to_canonical() { IpAddr::V4(x) => (false, u32::from(x) as u128), IpAddr::V6(x) => (true, x.into()) } }
/// Servers, not people.
fn di_server(ip: &str) -> bool {
    let Ok(ip) = ip.parse() else { return false };
    let (sei, n) = numero(ip);
    let r = &RETI[sei as usize];
    r.partition_point(|x| x.0 <= n).checked_sub(1).is_some_and(|i| n <= r[i].1)
}
/// Why it looks fetched by a program, if it does. `passati`: milliseconds since the message left. Who asks is only looked at here, never written down.
fn da_solo(programma: &str, ip: &str, passati: i64) -> Option<&'static str> {
    let p = programma.trim().to_lowercase();
    // Apple Mail (and those who do the same) downloads images as soon as the message arrives, read or not, and only identifies itself like this.
    if p.is_empty() || p == "mozilla/5.0" { return Some("senza nome") }
    if p.contains("googleimageproxy") { return (passati < CONTROLLI_GMAIL).then_some("appena arrivata, Gmail") }
    if PROGRAMMI.iter().any(|x| p.contains(x)) { Some("programma") } else if di_server(ip) { Some("rete di server") } else { (passati < CONTROLLI).then_some("appena arrivata") }
}

/// Whether whoever asks is a program and not a person, whenever it asks.
pub fn by_program(program: &str, ip: &str) -> bool { da_solo(program, ip, i64::MAX).is_some() }
/// The answer is always the same, even for a mark that doesn't exist: from outside you can't tell which are real.
async fn apri(State(a): State<App>, m: Method, h: HeaderMap, Ip(ip): Ip, Path(nome): Path<String>) -> Response {
    let segno = |fine: &str| nome.strip_suffix(fine).filter(|s| s.len() == 22 && !a.c.in_prova());
    let programma = h.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
    let esca = nome.ends_with(ESCA);
    let r = if let Some(s) = segno(ESCA) { a.c.db.segna_esca(s) } else if m == Method::GET && let Some(s) = segno(".gif") { a.c.db.segna_apertura(s, |passati| {
        let perche = da_solo(programma, &ip, passati);
        // Only why and how long after: enough to understand an opening that doesn't show, and nothing about who it was.
        tracing::info!(secondi = passati / 1000, automatica = perche.unwrap_or("no"), "pixel richiesto");
        perche.is_some()
    }) } else { Ok(None) };
    match r {
        Ok(Some((utente, casella, id))) => if let Ok(Some(l)) = a.c.db.lettura(&utente, &casella, &id) { a.c.evento(&utente, json!({"type": "reads", "accountId": casella, "messageId": id, "reads": l})) },
        Ok(None) => {}
        Err(e) => tracing::warn!(errore = %e, "apertura non segnata"),
    }
    // Whoever really managed to press it stays where they are.
    if esca { return StatusCode::NO_CONTENT.into_response() }
    // To be fetched every time, otherwise openings after the first aren't seen; and from any site, because webmails show it.
    ([(header::CONTENT_TYPE, "image/gif"), (header::CACHE_CONTROL, "private, no-store, max-age=0")], GIF).into_response()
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
        let i = immagine(&p, "x");
        assert!(i.contains("/i/x.gif") && i.contains("href=\"https://posta.example.com/i/x.htm\""));
    }
    #[test]
    fn persone_e_programmi() {
        const FIREFOX: &str = "Mozilla/5.0 (X11; Linux x86_64) Firefox/140.0";
        const GMAIL: &str = "Mozilla/5.0 (Windows NT 5.1; rv:11.0) Gecko Firefox/11.0 (via ggpht.com GoogleImageProxy)";
        let (casa, dopo) = ("203.0.113.7", 3_600_000);
        for (p, ip, t, solo) in [(FIREFOX, casa, dopo, false), (FIREFOX, casa, 5_000, true), (FIREFOX, "", dopo, false), ("", casa, dopo, true), ("Mozilla/5.0", casa, dopo, true),
            (GMAIL, "66.249.93.1", 60_000, false), (GMAIL, "66.249.93.1", 3_000, true), ("Mozilla/5.0 Chrome/42.0 Safari/537.36 Edge/12.246 Mozilla/5.0", "66.249.93.1", dopo, true),
            // The copy opened from a data centre: a filter that calls itself a browser.
            (FIREFOX, "40.94.1.1", dopo, true), (FIREFOX, "::ffff:40.94.1.1", dopo, true), ("python-requests/2.32", casa, dopo, true)] { assert_eq!(da_solo(p, ip, t).is_some(), solo, "{p} {ip} {t}") }
    }
    #[test]
    fn reti() {
        assert!(RETI.iter().all(|r| r.len() > 500 && r.windows(2).all(|x| x[0].1 < x[1].0)), "in ordine e senza sovrapporsi");
        assert!(di_server("2a01:111::1") && !di_server("2001:db8::1") && !di_server("66.249.93.1") && !di_server("0.0.0.0") && !di_server("255.255.255.255") && !di_server("boh"));
    }
}
