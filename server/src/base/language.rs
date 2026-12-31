//! The languages of what the server tells the user: errors, alerts, pages. The Italian text lives in the code and acts as
//! the key, the other languages are in i18n.json. Log, commands and descriptions for assistants stay in Italian.
use axum::{
    extract::Request,
    http::{HeaderMap, header},
    middleware::Next,
    response::Response,
};
use std::{
    collections::HashMap,
    fmt::{Display, Write},
    future::Future,
    sync::LazyLock,
};
use tokio::task::JoinHandle;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    It,
    En,
    De,
}
pub const LANGUAGES: [Language; 3] = [Language::It, Language::En, Language::De];

impl Language {
    pub fn short_code(self) -> &'static str {
        match self {
            Language::It => "it",
            Language::En => "en",
            Language::De => "de",
        }
    }
    pub fn from(s: &str) -> Option<Language> {
        LANGUAGES.into_iter().find(|l| l.short_code() == s)
    }
    /// The one the interface declares.
    pub fn declared(h: &HeaderMap) -> Option<Language> {
        h.get("x-lingua").and_then(|v| v.to_str().ok()).and_then(Language::from)
    }
    /// The language of a request: declared by the interface, chosen in the settings (in the cookie, for pages written
    /// here) or the browser's first that Posta knows. A browser with other languages gets English; a program that
    /// says nothing, Italian.
    fn of_request(h: &HeaderMap) -> Language {
        let browser = || {
            let l = h.get(header::ACCEPT_LANGUAGE)?.to_str().ok()?;
            let names: Vec<String> =
                l.split(',').take(20).filter_map(|p| p.trim().get(..2)).map(str::to_lowercase).collect();
            names.iter().find_map(|s| Language::from(s)).or_else(|| (!names.is_empty()).then_some(Language::En))
        };
        let choice = || {
            h.get_all(header::COOKIE)
                .iter()
                .filter_map(|v| v.to_str().ok())
                .flat_map(|v| v.split(';'))
                .find_map(|c| c.trim().strip_prefix("posta_lingua=").and_then(Language::from))
        };
        Language::declared(h).or_else(choice).or_else(browser).unwrap_or_default()
    }
}

tokio::task_local! { static NOW: Language; }
/// The listener's language. Outside a request it's Italian, unless set with `scope` or `sync_scope`.
pub fn current() -> Language {
    NOW.try_with(|l| *l).unwrap_or_default()
}
pub fn scope<F: Future>(l: Language, f: F) -> impl Future<Output = F::Output> {
    NOW.scope(l, f)
}
pub fn sync_scope<T>(l: Language, f: impl FnOnce() -> T) -> T {
    NOW.sync_scope(l, f)
}
/// `tokio::spawn` and `spawn_blocking` that carry along the caller's language.
pub fn spawn<F: Future<Output: Send + 'static> + Send + 'static>(f: F) -> JoinHandle<F::Output> {
    tokio::spawn(scope(current(), f))
}
pub fn spawn_blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> JoinHandle<T> {
    let l = current();
    tokio::task::spawn_blocking(move || sync_scope(l, f))
}
pub async fn request(r: Request, forward: Next) -> Response {
    scope(Language::of_request(r.headers()), forward.run(r)).await
}

static TEXTS: LazyLock<HashMap<String, [String; 2]>> =
    LazyLock::new(|| serde_json::from_str(include_str!("i18n.json")).expect("i18n.json"));

fn translate(key: &'static str) -> &'static str {
    let n = match current() {
        Language::It => return key,
        Language::En => 0,
        Language::De => 1,
    };
    TEXTS.get(key).map_or(key, |t| &t[n])
}
/// Puts the values in place of {0}, {1}…: each language can move them, and what is in the values isn't read again.
pub fn compose(key: &'static str, values: &[&dyn Display]) -> String {
    let (mut o, mut r) = (String::new(), translate(key));
    while let Some(i) = r.find('{') {
        o.push_str(&r[..i]);
        let v = r
            .get(i + 1..i + 3)
            .and_then(|s| s.strip_suffix('}'))
            .and_then(|n| n.parse::<usize>().ok())
            .and_then(|n| values.get(n));
        r = match v {
            Some(v) => {
                let _ = write!(o, "{v}");
                &r[i + 3..]
            }
            None => {
                o.push('{');
                &r[i + 1..]
            }
        };
    }
    o + r
}
/// `tr!("Ciao {0}", nome)`: the text in the listener's language.
macro_rules! tr {
    ($key:literal $(, $value:expr)* $(,)?) => { $crate::language::compose($key, &[$(&$value as &dyn std::fmt::Display),*]) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn chooses_the_language() {
        let h = |n: &'static str, v: &str| {
            let mut h = HeaderMap::new();
            h.insert(n, v.parse().unwrap());
            h
        };
        for (v, l) in [
            ("it-IT,it;q=0.9,en;q=0.8", Language::It),
            ("fr-FR, de-CH;q=0.9, en;q=0.8", Language::De),
            ("fr", Language::En),
            ("*", Language::It),
            ("", Language::It),
            ("x", Language::It),
        ] {
            assert_eq!(Language::of_request(&h("accept-language", v)), l, "{v}");
        }
        assert_eq!(Language::of_request(&HeaderMap::new()), Language::It);
        let mut x = h("accept-language", "it");
        x.insert("cookie", "a=b; posta_lingua=en".parse().unwrap());
        assert_eq!(Language::of_request(&x), Language::En);
        x.insert("x-lingua", "de".parse().unwrap());
        assert_eq!(Language::of_request(&x), Language::De);
        x.insert("x-lingua", "xx".parse().unwrap());
        assert_eq!((Language::of_request(&x), Language::declared(&x)), (Language::En, None));
    }
    #[test]
    fn puts_the_values_without_rereading_them() {
        assert_eq!(tr!("{0} non risponde", "{0}{1}"), "{0}{1} non risponde");
        assert_eq!(sync_scope(Language::De, || tr!("(senza oggetto)")), "(kein Betreff)");
        assert_eq!(tr!("(senza oggetto)"), "(senza oggetto)");
        assert_eq!(sync_scope(Language::En, || compose("manca {0} {9} {", &[&1])), "manca 1 {9} {");
    }
    #[tokio::test]
    async fn the_language_follows_spawned_jobs() {
        let l = scope(Language::De, async {
            (
                spawn(async { spawn_blocking(current).await.unwrap() }).await.unwrap(),
                tokio::spawn(async { current() }).await.unwrap(),
            )
        })
        .await;
        assert_eq!(l, (Language::De, Language::It));
    }
    /// Every `tr!` in the code is translated, nothing is left over, and all the values are there.
    #[test]
    fn the_texts_are_complete() {
        let re = regex::Regex::new(r#"\btr!\(\s*"((?:[^"\\]|\\.)*)"((?:\s*,)?)"#).unwrap();
        let mut used = HashSet::new();
        let mut folders = vec![std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(c) = folders.pop() {
            for f in std::fs::read_dir(c).unwrap().map(|f| f.unwrap().path()) {
                if f.is_dir() {
                    folders.push(f);
                    continue;
                }
                if f.extension().is_none_or(|e| e != "rs") || f.ends_with("tests.rs") {
                    continue;
                }
                let s = std::fs::read_to_string(&f).unwrap();
                // The tests are below the code, or in a file of their own.
                let s = s.split("#[cfg(test)]\nmod tests {").next().unwrap();
                for m in re.captures_iter(s).filter(|m| !s[..m.get(0).unwrap().start()].ends_with("/// `")) {
                    let k: String = serde_json::from_str(&format!("\"{}\"", &m[1])).unwrap();
                    assert_eq!(k.contains("{0}"), !m[2].is_empty(), "valori e segnaposto non tornano: {k}");
                    used.insert(k);
                }
            }
        }
        assert!(used.len() > 200, "{}", used.len());
        let slots = |s: &str| {
            let mut l: Vec<_> =
                regex::Regex::new(r"\{\d\}").unwrap().find_iter(s).map(|m| m.as_str().to_string()).collect();
            l.sort();
            l
        };
        let are_missing: Vec<_> = used.iter().filter(|k| !TEXTS.contains_key(*k)).collect();
        assert!(are_missing.is_empty(), "da tradurre: {are_missing:#?}");
        for (k, t) in TEXTS.iter() {
            assert!(used.contains(k), "non serve più: {k}");
            for t in t {
                assert!(!t.trim().is_empty() && slots(t) == slots(k), "{k} -> {t}");
            }
        }
    }
}
