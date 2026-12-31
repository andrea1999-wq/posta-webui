//! The links of the signatures decided by whoever manages the server, when they ask to know how many follow them: they go through this server,
//! which adds one to the day and sends on. Nothing is kept about who: neither address, nor program, nor which message it came from.
use crate::{
    api::{App, Ip},
    error::Outcome,
    openings,
};
use axum::{
    Router,
    extract::{Path, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use regex::Regex;
use std::sync::LazyLock;

pub const WHERE: &str = "/c/";
pub fn routes() -> Router<App> {
    Router::new().route("/c/{token}", get(follow))
}

/// Puts the counted address in place of each web link. `mark` gives the token of an address. What isn't a page (mail, telephone) stays as it is.
pub fn with_counted_links(html: &str, base: &url::Url, mark: impl Fn(&str) -> Outcome<String>) -> Outcome<String> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(<a\b[^>]*?\bhref=")(https?://[^"]+)""#).unwrap());
    let here = base.origin().ascii_serialization();
    let (mut out, mut last) = (String::with_capacity(html.len()), 0);
    for c in LINK.captures_iter(html) {
        let Some(m) = c.get(2) else { continue };
        let plain = m
            .as_str()
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&");
        let Ok(u) = url::Url::parse(&plain) else { continue };
        if u.origin().ascii_serialization() == here {
            continue;
        }
        out += &html[last..m.start()];
        out += &format!("{here}{WHERE}{}", mark(u.as_str())?);
        last = m.end();
    }
    Ok(out + &html[last..])
}
/// Only where the signatures already lead: any other mark is a page that isn't there, so nobody can use this to hide an address.
async fn follow(State(a): State<App>, m: Method, h: HeaderMap, Ip(ip): Ip, Path(token): Path<String>) -> Response {
    let url = match a.c.db.office_url(&token) {
        Ok(u) => u,
        Err(e) => return e.into_response(),
    };
    let Some(to) = url.and_then(|u| HeaderValue::from_str(&u).ok()) else {
        return (StatusCode::NOT_FOUND, tr!("Non trovato")).into_response();
    };
    let program = h.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
    // The filters of whoever receives a message follow every link in it.
    if m == Method::GET
        && !a.c.on_trial()
        && !openings::by_program(program, &ip)
        && let Err(e) = a.c.db.office_count(&token)
    {
        tracing::warn!(error = %e, "clic non contato")
    }
    (
        StatusCode::FOUND,
        [(header::LOCATION, to), (header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"))],
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_pages_elsewhere() {
        let base = url::Url::parse("https://posta.example.com/").unwrap();
        let html = "<p><a href=\"https://a.example/x?b=1&amp;c=2\" target=\"_blank\">A</a> <a href=\"mailto:a@a.example\">B</a> <a style=\"color:red\" href=\"https://posta.example.com/y\">C</a> <img src=\"https://a.example/z.png\"></p>";
        let r = with_counted_links(html, &base, |u| {
            assert_eq!(u, "https://a.example/x?b=1&c=2");
            Ok("SEGNO".into())
        })
        .unwrap();
        assert_eq!(r, html.replace("https://a.example/x?b=1&amp;c=2", "https://posta.example.com/c/SEGNO"));
    }
}
