//! Knowing whether a sent message was opened: an invisible image with an address made just for it. Added
//! only if the writer asks. Nothing is kept about who opens, neither address nor program: only when and how many times.
use crate::{
    api::{App, Ip},
    crypto,
};
use axum::{
    Router,
    extract::{Path, State},
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::json;
use std::{net::IpAddr, sync::LazyLock};

const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff\x21\xf9\x04\x01\x00\x00\x00\x00\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x44\x01\x00\x3b";
pub const WHERE: &str = "/i/";

pub fn routes() -> Router<App> {
    Router::new().route("/i/{name}", get(open))
}
/// How the addresses of these images begin on this server.
pub fn prefix(base: &url::Url) -> String {
    format!("{}{WHERE}", base.origin().ascii_serialization())
}
pub fn new_marker() -> String {
    crypto::b64u(&crypto::random::<16>())
}
/// How the address around the image ends. A dot this small can't be pressed: only a program that tries every link follows it.
const BAIT: &str = ".htm";
pub fn image(prefix: &str, marker: &str) -> String {
    format!(
        "<a href=\"{prefix}{marker}{BAIT}\"><img src=\"{prefix}{marker}.gif\" width=\"1\" height=\"1\" alt=\"\"></a>"
    )
}
/// The line that tells the recipient. The class lets the interface remove it when the message is resumed or quoted.
pub fn notice() -> String {
    format!(
        "<p class=\"posta-avviso\" style=\"margin:24px 0 0;font-size:12px;color:#777777\">{}</p>",
        tr!("Questo messaggio contiene un'immagine che avvisa chi l'ha scritto quando viene aperto.")
    )
}

/// After it leaves, the filters of whoever receives it look at a message for a while: until then nobody can be said to have read it.
const CHECKS: i64 = 120_000;
/// Gmail asks for the images when the message is opened: there a short while is enough, for the copy just delivered.
const GMAIL_CHECKS: i64 = 20_000;
/// Programs that fetch images without anybody reading. The Edge of 2015 is Gmail, looking at the message as it arrives.
const PROGRAMS: &[&str] = &[
    "edge/12.246",
    "bot",
    "crawl",
    "spider",
    "headless",
    "curl/",
    "wget/",
    "python",
    "go-http-client",
    "java/",
    "existence discovery",
    "safelinks",
    "barracuda",
    "proofpoint",
    "mimecast",
    "symantec",
    "trendmicro",
    "forcepoint",
];

/// First and last address of each network, in order. IPv4 and IPv6 apart.
static NETWORKS: LazyLock<[Vec<(u128, u128)>; 2]> = LazyLock::new(|| {
    let mut r = [vec![], vec![]];
    for (ip, k) in include_str!("networks.txt").lines().filter_map(|x| {
        let (a, k) = x.split_once('/')?;
        Some((a.parse::<IpAddr>().ok()?, k.parse::<u32>().ok()?))
    }) {
        let (six, n) = number(ip);
        let rest = u128::MAX.checked_shr(k + if six { 0 } else { 96 }).unwrap_or(0);
        r[six as usize].push((n, n | rest));
    }
    r
});
fn number(ip: IpAddr) -> (bool, u128) {
    match ip.to_canonical() {
        IpAddr::V4(x) => (false, u32::from(x) as u128),
        IpAddr::V6(x) => (true, x.into()),
    }
}
/// Servers, not people.
fn of_server(ip: &str) -> bool {
    let Ok(ip) = ip.parse() else { return false };
    let (six, n) = number(ip);
    let r = &NETWORKS[six as usize];
    r.partition_point(|x| x.0 <= n).checked_sub(1).is_some_and(|i| n <= r[i].1)
}
/// Why it looks fetched by a program, if it does. `passed`: milliseconds since the message left. Who asks is only looked at here, never written down.
fn by_itself(program: &str, ip: &str, passed: i64) -> Option<&'static str> {
    let p = program.trim().to_lowercase();
    // Apple Mail (and those who do the same) downloads images as soon as the message arrives, read or not, and only identifies itself like this.
    if p.is_empty() || p == "mozilla/5.0" {
        return Some("senza nome");
    }
    if p.contains("googleimageproxy") {
        return (passed < GMAIL_CHECKS).then_some("appena arrivata, Gmail");
    }
    if PROGRAMS.iter().any(|x| p.contains(x)) {
        Some("programma")
    } else if of_server(ip) {
        Some("rete di server")
    } else {
        (passed < CHECKS).then_some("appena arrivata")
    }
}

/// Whether whoever asks is a program and not a person, whenever it asks.
pub fn by_program(program: &str, ip: &str) -> bool {
    by_itself(program, ip, i64::MAX).is_some()
}
/// The answer is always the same, even for a mark that doesn't exist: from outside you can't tell which are real.
async fn open(State(a): State<App>, m: Method, h: HeaderMap, Ip(ip): Ip, Path(name): Path<String>) -> Response {
    let marker = |end: &str| name.strip_suffix(end).filter(|s| s.len() == 22 && !a.c.on_trial());
    let program = h.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
    let bait = name.ends_with(BAIT);
    let r = if let Some(s) = marker(BAIT) {
        a.c.db.mark_bait(s)
    } else if m == Method::GET
        && let Some(s) = marker(".gif")
    {
        a.c.db.mark_opening(s, |passed| {
            let why = by_itself(program, &ip, passed);
            // Only why and how long after: enough to understand an opening that doesn't show, and nothing about who it was.
            tracing::info!(seconds = passed / 1000, automatic = why.unwrap_or("no"), "pixel richiesto");
            why.is_some()
        })
    } else {
        Ok(None)
    };
    match r {
        Ok(Some((user, mailbox, id))) => {
            if let Ok(Some(l)) = a.c.db.openings_of(&user, &mailbox, &id) {
                a.c.event(&user, json!({"type": "reads", "accountId": mailbox, "messageId": id, "reads": l}))
            }
        }
        Ok(None) => {}
        Err(e) => tracing::warn!(error = %e, "apertura non segnata"),
    }
    // Whoever really managed to press it stays where they are.
    if bait {
        return StatusCode::NO_CONTENT.into_response();
    }
    // To be fetched every time, otherwise openings after the first aren't seen; and from any site, because webmails show it.
    ([(header::CONTENT_TYPE, "image/gif"), (header::CACHE_CONTROL, "private, no-store, max-age=0")], GIF)
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn address_and_programs() {
        let p = prefix(&url::Url::parse("https://posta.example.com").unwrap());
        assert_eq!(p, "https://posta.example.com/i/");
        let a = notice();
        assert!(crate::sanitize::clean(&a, Default::default()).html.contains("class=\"posta-avviso\""), "{a}");
        assert_eq!((new_marker().len(), GIF.len()), (22, 43));
        let i = image(&p, "x");
        assert!(i.contains("/i/x.gif") && i.contains("href=\"https://posta.example.com/i/x.htm\""));
    }
    #[test]
    fn people_and_programs() {
        const FIREFOX: &str = "Mozilla/5.0 (X11; Linux x86_64) Firefox/140.0";
        const GMAIL: &str = "Mozilla/5.0 (Windows NT 5.1; rv:11.0) Gecko Firefox/11.0 (via ggpht.com GoogleImageProxy)";
        let (home, after) = ("203.0.113.7", 3_600_000);
        for (p, ip, t, only) in [
            (FIREFOX, home, after, false),
            (FIREFOX, home, 5_000, true),
            (FIREFOX, "", after, false),
            ("", home, after, true),
            ("Mozilla/5.0", home, after, true),
            (GMAIL, "66.249.93.1", 60_000, false),
            (GMAIL, "66.249.93.1", 3_000, true),
            ("Mozilla/5.0 Chrome/42.0 Safari/537.36 Edge/12.246 Mozilla/5.0", "66.249.93.1", after, true),
            // The copy opened from a data centre: a filter that calls itself a browser.
            (FIREFOX, "40.94.1.1", after, true),
            (FIREFOX, "::ffff:40.94.1.1", after, true),
            ("python-requests/2.32", home, after, true),
        ] {
            assert_eq!(by_itself(p, ip, t).is_some(), only, "{p} {ip} {t}")
        }
    }
    #[test]
    fn networks() {
        assert!(
            NETWORKS.iter().all(|r| r.len() > 500 && r.windows(2).all(|x| x[0].1 < x[1].0)),
            "in ordine e senza sovrapporsi"
        );
        assert!(
            of_server("2a01:111::1")
                && !of_server("2001:db8::1")
                && !of_server("66.249.93.1")
                && !of_server("0.0.0.0")
                && !of_server("255.255.255.255")
                && !of_server("boh")
        );
    }
}
