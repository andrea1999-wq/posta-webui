//! Searching, with a way out for servers that refuse a criterion.
use super::*;

pub(super) async fn search_with_fallbacks(
    i: &mut Imap,
    f: &Filter,
    star: &str,
    below: Option<u32>,
) -> Outcome<Vec<u32>> {
    let mut a = String::new();
    if let Some(b) = below {
        a += &format!("UID 1:{} ", b - 1)
    }
    if f.unread_count {
        a += "UNSEEN "
    }
    a += star;
    if f.text.is_empty() {
        return i.search(&[P::C(a.trim_end())], true).await;
    }
    let d = crate::query::read(&f.text);
    let gmail = i.supports("X-GM-EXT-1");
    if d.text.is_empty() {
        let mut c = with_filters(&a, &d, gmail, vec![]);
        c.pop();
        return i.search(&c, true).await;
    }
    let q = || P::S(&d.text);
    let mut refusal = None;
    for c in [
        with_filters(
            &a,
            &d,
            gmail,
            vec![P::C("OR OR SUBJECT "), q(), P::C(" FROM "), q(), P::C(" OR TO "), q(), P::C(" BODY "), q()],
        ),
        with_filters(&a, &d, gmail, vec![P::C("TEXT "), q()]),
        with_filters(&a, &d, gmail, vec![P::C("SUBJECT "), q()]),
    ] {
        match i.search(&c, true).await {
            Err(e @ AppError::Server(_)) => refusal = Some(e),
            r => return r,
        }
    }
    // All refused: saying "no results" would suggest the message doesn't exist.
    Err(refusal.unwrap_or_else(|| AppError::Server(tr!("ricerca rifiutata"))))
}
/// Filters first, then the free words, if any.
pub(super) fn with_filters<'a>(
    a: &'a str,
    d: &'a crate::query::ParsedQuery,
    gmail: bool,
    then: Vec<P<'a>>,
) -> Vec<P<'a>> {
    let mut c = vec![P::C(a)];
    c.extend(d.criteria(gmail));
    c.extend(then);
    c
}
