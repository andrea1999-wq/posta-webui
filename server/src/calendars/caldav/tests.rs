use super::*;

use crate::crypto;
fn c(interni: bool) -> Calendari { Calendari::nuovi(Arc::new(Archivio::apri(std::path::Path::new(":memory:"), Arc::new(crypto::Chiavi::nuove("0123456789012345678901234567890123"))).unwrap()), interni) }
fn u(s: &str) -> Url { Url::parse(s).unwrap() }
#[test]
fn indirizzi() {
    let x = c(false);
    assert_eq!(x.indirizzo("webcal://x.it/a.ics").unwrap().as_str(), "https://x.it/a.ics");
    assert_eq!(x.indirizzo(" sync.x.it ").unwrap().as_str(), "https://sync.x.it/");
    for s in ["http://x.it/", "https://192.168.1.1/", "https://127.1/", "https://0x7f000001/", "https://[::1]/", "file:///etc/passwd", "https://a:b@x.it/", ""] { assert!(x.indirizzo(s).is_err(), "{s}") }
}
#[tokio::test]
async fn periodi_pronti() {
    let x = c(false);
    let u = x.db.crea_utente("anna", None).unwrap().unwrap();
    let (da, a, tz) = (1_780_000_000, 1_780_086_400, "Europe/Rome");
    assert!(x.eventi_pronti(&u, da, a, tz).unwrap().is_none(), "nothing is made up");
    assert!(x.eventi_tenuti(&u, da, a, tz).await.unwrap().get("stale").is_none());
    assert_eq!(x.eventi_pronti(&u, da, a, tz).unwrap().unwrap()["stale"], true);
    assert!(x.eventi_pronti("altro", da, a, tz).unwrap().is_none(), "each user has their own");
    for i in 1..20 { x.eventi_tenuti(&u, da + i, a, tz).await.unwrap(); }
    assert_eq!(x.p().len(), MAX_PERIODI);
    assert!(x.eventi_pronti(&u, da, a, tz).unwrap().is_none());
    for p in x.p().values_mut() { p.dati = Value::Null; p.fatto = Instant::now().checked_sub(DA_RIFARE).unwrap() }
    x.ripassa(&u).await;
    assert!(x.p().values().all(|p| p.dati["events"].is_array() && p.fatto.elapsed() < DA_RIFARE), "refreshed without anyone asking");
}
#[test]
fn credenziali_solo_allo_stesso_servizio() {
    for (a, b, ok) in [("https://caldav.icloud.com/", "https://p42-caldav.icloud.com/1/", true), ("https://x.it/", "https://x.it/dav/", true), ("https://dav.x.it/", "https://x.it/", true), ("https://x.it/", "https://y.it/", false), ("https://dav.x.it/", "https://dav.y.it/", false), ("https://x.it/", "http://x.it/", false), ("https://x.it/", "https://x.it:8443/", false), ("https://dav.x.it/", "https://finto-x.it/", false)] { assert_eq!(stesso_servizio(&u(a), &u(b)), ok, "{a} {b}") }
}
#[test]
fn evento_solo_dentro_il_calendario() {
    let (x, b) = (c(false), u("https://x.it/cal/anna/casa/"));
    assert!(x.dentro(&b, "/cal/anna/casa/1.ics").is_ok());
    for h in ["/cal/anna/lavoro/1.ics", "/cal/anna/casa/", "/cal/anna/casa/../lavoro/1.ics", "/cal/anna/casa/%2e%2e/lavoro/1.ics", "/cal/anna/casa/..%2flavoro%2f1.ics", "https://y.it/cal/anna/casa/1.ics", "//y.it/cal/anna/casa/1.ics", "1.ics", "/cal/anna/casa/1.ics?x", ""] { assert!(x.dentro(&b, h).is_err(), "{h}") }
    let g = u("https://apidata.googleusercontent.com/caldav/v2/anna%40example.com/events/");
    for h in ["/caldav/v2/anna%40example.com/events/1%40google.com.ics", "/caldav/v2/anna@example.com/events/1.ics"] { assert!(x.dentro(&g, h).is_ok(), "{h}") }
    for h in ["/caldav/v2/luca%40example.com/events/1.ics", "/caldav/v2/anna%40example.com/altro/1.ics"] { assert!(x.dentro(&g, h).is_err(), "{h}") }
}
#[tokio::test]
async fn il_gettone_di_google_va_solo_a_google() {
    let g = Cliente { chi: Chi::Google, uso: Scopo::Calendario, id: "i".into(), segreto: "s".into(), finto: None, salva: None };
    let chi = Entra::Gettone { c: g, utente: "a@example.com".into(), gettone: "g".into() };
    for h in ["https://x.it/", "https://altro.googleusercontent.com/caldav/v2/", "http://apidata.googleusercontent.com/caldav/v2/", "https://apidata.googleusercontent.com:8443/"] { assert!(matches!(c(true).chiedi("GET", &u(h), Some(&chi), &[], None).await, Err(Errore::Interno(_))), "{h}") }
}
