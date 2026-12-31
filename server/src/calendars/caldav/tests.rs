use super::*;

use crate::crypto;
fn c(internal: bool) -> Calendars {
    Calendars::fresh(
        Arc::new(
            Database::open(
                std::path::Path::new(":memory:"),
                Arc::new(crypto::Keys::new("0123456789012345678901234567890123")),
            )
            .unwrap(),
        ),
        internal,
    )
}
fn u(s: &str) -> Url {
    Url::parse(s).unwrap()
}
#[test]
fn addresses() {
    let x = c(false);
    assert_eq!(x.address("webcal://x.it/a.ics").unwrap().as_str(), "https://x.it/a.ics");
    assert_eq!(x.address(" sync.x.it ").unwrap().as_str(), "https://sync.x.it/");
    for s in [
        "http://x.it/",
        "https://192.168.1.1/",
        "https://127.1/",
        "https://0x7f000001/",
        "https://[::1]/",
        "file:///etc/passwd",
        "https://a:b@x.it/",
        "",
    ] {
        assert!(x.address(s).is_err(), "{s}")
    }
}
#[tokio::test]
async fn ready_periods() {
    let x = c(false);
    let u = x.db.create_user("anna", None).unwrap().unwrap();
    let (from, a, tz) = (1_780_000_000, 1_780_086_400, "Europe/Rome");
    assert!(x.ready_events(&u, from, a, tz).unwrap().is_none(), "nothing is made up");
    assert!(x.kept_events(&u, from, a, tz).await.unwrap().get("stale").is_none());
    assert_eq!(x.ready_events(&u, from, a, tz).unwrap().unwrap()["stale"], true);
    assert!(x.ready_events("altro", from, a, tz).unwrap().is_none(), "each user has their own");
    for i in 1..20 {
        x.kept_events(&u, from + i, a, tz).await.unwrap();
    }
    assert_eq!(x.ready_periods().len(), MAX_PERIODS);
    assert!(x.ready_events(&u, from, a, tz).unwrap().is_none());
    for p in x.ready_periods().values_mut() {
        p.data = Value::Null;
        p.done = Instant::now().checked_sub(REFRESH_AFTER).unwrap()
    }
    x.go_over(&u).await;
    assert!(
        x.ready_periods().values().all(|p| p.data["events"].is_array() && p.done.elapsed() < REFRESH_AFTER),
        "refreshed without anyone asking"
    );
}
#[test]
fn credentials_only_to_the_same_service() {
    for (a, b, ok) in [
        ("https://caldav.icloud.com/", "https://p42-caldav.icloud.com/1/", true),
        ("https://x.it/", "https://x.it/dav/", true),
        ("https://dav.x.it/", "https://x.it/", true),
        ("https://x.it/", "https://y.it/", false),
        ("https://dav.x.it/", "https://dav.y.it/", false),
        ("https://x.it/", "http://x.it/", false),
        ("https://x.it/", "https://x.it:8443/", false),
        ("https://dav.x.it/", "https://finto-x.it/", false),
    ] {
        assert_eq!(same_service(&u(a), &u(b)), ok, "{a} {b}")
    }
}
#[test]
fn event_only_inside_the_calendar() {
    let (x, b) = (c(false), u("https://x.it/cal/anna/casa/"));
    assert!(x.address_inside(&b, "/cal/anna/casa/1.ics").is_ok());
    for h in [
        "/cal/anna/lavoro/1.ics",
        "/cal/anna/casa/",
        "/cal/anna/casa/../lavoro/1.ics",
        "/cal/anna/casa/%2e%2e/lavoro/1.ics",
        "/cal/anna/casa/..%2flavoro%2f1.ics",
        "https://y.it/cal/anna/casa/1.ics",
        "//y.it/cal/anna/casa/1.ics",
        "1.ics",
        "/cal/anna/casa/1.ics?x",
        "",
    ] {
        assert!(x.address_inside(&b, h).is_err(), "{h}")
    }
    let g = u("https://apidata.googleusercontent.com/caldav/v2/anna%40example.com/events/");
    for h in ["/caldav/v2/anna%40example.com/events/1%40google.com.ics", "/caldav/v2/anna@example.com/events/1.ics"] {
        assert!(x.address_inside(&g, h).is_ok(), "{h}")
    }
    for h in ["/caldav/v2/luca%40example.com/events/1.ics", "/caldav/v2/anna%40example.com/altro/1.ics"] {
        assert!(x.address_inside(&g, h).is_err(), "{h}")
    }
}
#[tokio::test]
async fn google_token_goes_only_to_google() {
    let g = Client {
        who: Provider::Google,
        usage: Purpose::Calendar,
        id: "i".into(),
        secret: "s".into(),
        fake: None,
        save: None,
    };
    let who = SignInRequest::Token { c: g, user: "a@example.com".into(), token: "g".into() };
    for h in [
        "https://x.it/",
        "https://altro.googleusercontent.com/caldav/v2/",
        "http://apidata.googleusercontent.com/caldav/v2/",
        "https://apidata.googleusercontent.com:8443/",
    ] {
        assert!(matches!(c(true).ask("GET", &u(h), Some(&who), &[], None).await, Err(AppError::Internal(_))), "{h}")
    }
}
#[test]
fn why_google_refuses() {
    let r = |code: u16, text: &str| ApiResult {
        state: StatusCode::from_u16(code).unwrap(),
        url: u("https://apidata.googleusercontent.com/caldav/v2/a/events/1.ics"),
        etag: None,
        text: text.into(),
    };
    for t in [
        r#"{"error":{"errors":[{"reason":"rateLimitExceeded"}]}}"#,
        "User Rate Limit Exceeded",
        "Calendar usage limits exceeded.",
        "<code>quotaExceeded</code>",
    ] {
        assert!(matches!(google_refusal(&r(403, t)), Some(AppError::Code(429, _))), "{t}")
    }
    assert!(matches!(google_refusal(&r(503, "")), Some(AppError::Network(_))));
    assert!(google_refusal(&r(403, "<code>forbidden</code>")).is_none());
    let (code, line) =
        reason("<errors><error><code>forbidden</code><m>Calendar of anna@example.com</m></error></errors>");
    assert_eq!((code.as_deref(), line.as_str()), (Some("forbidden"), "forbidden Calendar of …"));
    assert_eq!(reason("").0, None);
}
