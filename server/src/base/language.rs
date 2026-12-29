//! The languages of what the server tells the user: errors, alerts, pages. The Italian text lives in the code and acts as
//! the key, the other languages are in i18n.json. Log, commands and descriptions for assistants stay in Italian.
use axum::{extract::Request, http::{HeaderMap, header}, middleware::Next, response::Response};
use std::{collections::HashMap, fmt::{Display, Write}, future::Future, sync::LazyLock};
use tokio::task::JoinHandle;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lingua { #[default] It, En, De }
pub const LINGUE: [Lingua; 3] = [Lingua::It, Lingua::En, Lingua::De];

impl Lingua {
    pub fn sigla(self) -> &'static str { match self { Lingua::It => "it", Lingua::En => "en", Lingua::De => "de" } }
    pub fn da(s: &str) -> Option<Lingua> { LINGUE.into_iter().find(|l| l.sigla() == s) }
    /// The one the interface declares.
    pub fn detta(h: &HeaderMap) -> Option<Lingua> { h.get("x-lingua").and_then(|v| v.to_str().ok()).and_then(Lingua::da) }
    /// The language of a request: declared by the interface, chosen in the settings (in the cookie, for pages written
    /// here) or the browser's first that Posta knows. A browser with other languages gets English; a program that
    /// says nothing, Italian.
    fn di(h: &HeaderMap) -> Lingua {
        let browser = || {
            let l = h.get(header::ACCEPT_LANGUAGE)?.to_str().ok()?;
            let nomi: Vec<String> = l.split(',').take(20).filter_map(|p| p.trim().get(..2)).map(str::to_lowercase).collect();
            nomi.iter().find_map(|s| Lingua::da(s)).or_else(|| (!nomi.is_empty()).then_some(Lingua::En))
        };
        let scelta = || h.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|c| c.trim().strip_prefix("posta_lingua=").and_then(Lingua::da));
        Lingua::detta(h).or_else(scelta).or_else(browser).unwrap_or_default()
    }
}

tokio::task_local! { static ADESSO: Lingua; }
/// The listener's language. Outside a request it's Italian, unless set with `con` or `qui`.
pub fn adesso() -> Lingua { ADESSO.try_with(|l| *l).unwrap_or_default() }
pub fn con<F: Future>(l: Lingua, f: F) -> impl Future<Output = F::Output> { ADESSO.scope(l, f) }
pub fn qui<T>(l: Lingua, f: impl FnOnce() -> T) -> T { ADESSO.sync_scope(l, f) }
/// `tokio::spawn` and `spawn_blocking` that carry along the caller's language.
pub fn avvia<F: Future<Output: Send + 'static> + Send + 'static>(f: F) -> JoinHandle<F::Output> { tokio::spawn(con(adesso(), f)) }
pub fn fuori<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> JoinHandle<T> {
    let l = adesso();
    tokio::task::spawn_blocking(move || qui(l, f))
}
pub async fn richiesta(r: Request, avanti: Next) -> Response { con(Lingua::di(r.headers()), avanti.run(r)).await }

static TESTI: LazyLock<HashMap<String, [String; 2]>> = LazyLock::new(|| serde_json::from_str(include_str!("i18n.json")).expect("i18n.json"));

fn traduci(chiave: &'static str) -> &'static str {
    let n = match adesso() { Lingua::It => return chiave, Lingua::En => 0, Lingua::De => 1 };
    TESTI.get(chiave).map_or(chiave, |t| &t[n])
}
/// Puts the values in place of {0}, {1}…: each language can move them, and what is in the values isn't read again.
pub fn componi(chiave: &'static str, valori: &[&dyn Display]) -> String {
    let (mut o, mut r) = (String::new(), traduci(chiave));
    while let Some(i) = r.find('{') {
        o.push_str(&r[..i]);
        let v = r.get(i + 1..i + 3).and_then(|s| s.strip_suffix('}')).and_then(|n| n.parse::<usize>().ok()).and_then(|n| valori.get(n));
        r = match v { Some(v) => { let _ = write!(o, "{v}"); &r[i + 3..] } None => { o.push('{'); &r[i + 1..] } };
    }
    o + r
}
/// `tr!("Ciao {0}", nome)`: the text in the listener's language.
macro_rules! tr {
    ($chiave:literal $(, $valore:expr)* $(,)?) => { $crate::language::componi($chiave, &[$(&$valore as &dyn std::fmt::Display),*]) };
}

#[cfg(test)]
mod prove {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn sceglie_la_lingua() {
        let h = |n: &'static str, v: &str| { let mut h = HeaderMap::new(); h.insert(n, v.parse().unwrap()); h };
        for (v, l) in [("it-IT,it;q=0.9,en;q=0.8", Lingua::It), ("fr-FR, de-CH;q=0.9, en;q=0.8", Lingua::De), ("fr", Lingua::En), ("*", Lingua::It), ("", Lingua::It), ("x", Lingua::It)] { assert_eq!(Lingua::di(&h("accept-language", v)), l, "{v}"); }
        assert_eq!(Lingua::di(&HeaderMap::new()), Lingua::It);
        let mut x = h("accept-language", "it");
        x.insert("cookie", "a=b; posta_lingua=en".parse().unwrap());
        assert_eq!(Lingua::di(&x), Lingua::En);
        x.insert("x-lingua", "de".parse().unwrap());
        assert_eq!(Lingua::di(&x), Lingua::De);
        x.insert("x-lingua", "xx".parse().unwrap());
        assert_eq!((Lingua::di(&x), Lingua::detta(&x)), (Lingua::En, None));
    }
    #[test]
    fn mette_i_valori_senza_rileggerli() {
        assert_eq!(tr!("{0} non risponde", "{0}{1}"), "{0}{1} non risponde");
        assert_eq!(qui(Lingua::De, || tr!("(senza oggetto)")), "(kein Betreff)");
        assert_eq!(tr!("(senza oggetto)"), "(senza oggetto)");
        assert_eq!(qui(Lingua::En, || componi("manca {0} {9} {", &[&1])), "manca 1 {9} {");
    }
    #[tokio::test]
    async fn la_lingua_segue_i_lavori_a_parte() {
        let l = con(Lingua::De, async { (avvia(async { fuori(adesso).await.unwrap() }).await.unwrap(), tokio::spawn(async { adesso() }).await.unwrap()) }).await;
        assert_eq!(l, (Lingua::De, Lingua::It));
    }
    /// Every `tr!` in the code is translated, nothing is left over, and all the values are there.
    #[test]
    fn i_testi_sono_completi() {
        let re = regex::Regex::new(r#"\btr!\(\s*"((?:[^"\\]|\\.)*)"((?:\s*,)?)"#).unwrap();
        let mut usati = HashSet::new();
        let mut cartelle = vec![std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(c) = cartelle.pop() {
            for f in std::fs::read_dir(c).unwrap().map(|f| f.unwrap().path()) {
                if f.is_dir() { cartelle.push(f); continue }
                if f.extension().is_none_or(|e| e != "rs") || f.ends_with("tests.rs") { continue }
                let s = std::fs::read_to_string(&f).unwrap();
                // The tests are below the code, or in a file of their own.
                let s = s.split("#[cfg(test)]\nmod prove {").next().unwrap();
                for m in re.captures_iter(s).filter(|m| !s[..m.get(0).unwrap().start()].ends_with("/// `")) {
                    let k: String = serde_json::from_str(&format!("\"{}\"", &m[1])).unwrap();
                    assert_eq!(k.contains("{0}"), !m[2].is_empty(), "valori e segnaposto non tornano: {k}");
                    usati.insert(k);
                }
            }
        }
        assert!(usati.len() > 200, "{}", usati.len());
        let posti = |s: &str| { let mut l: Vec<_> = regex::Regex::new(r"\{\d\}").unwrap().find_iter(s).map(|m| m.as_str().to_string()).collect(); l.sort(); l };
        let mancano: Vec<_> = usati.iter().filter(|k| !TESTI.contains_key(*k)).collect();
        assert!(mancano.is_empty(), "da tradurre: {mancano:#?}");
        for (k, t) in TESTI.iter() {
            assert!(usati.contains(k), "non serve più: {k}");
            for t in t { assert!(!t.trim().is_empty() && posti(t) == posti(k), "{k} -> {t}"); }
        }
    }
}
