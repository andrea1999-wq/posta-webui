//! Domains and senders, and whether they are who they say (DMARC).
use super::*;

/// Domain in lowercase ASCII form; also accepts "name@domain", "@domain" and "*.domain".
pub fn normal_domain(s: &str) -> Option<String> {
    let s = s.trim();
    let s = s.rsplit('@').next()?.trim_start_matches("*.").trim_end_matches('.');
    let a = idna::domain_to_ascii(s).ok().filter(|a| !a.is_empty() && a.len() <= 253)?;
    let l: Vec<&str> = a.split('.').collect();
    let ok = |x: &&str| {
        !x.is_empty()
            && x.len() <= 63
            && !x.starts_with('-')
            && !x.ends_with('-')
            && x.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    };
    (l.len() >= 2 && l.iter().all(ok) && !l[l.len() - 1].bytes().all(|c| c.is_ascii_digit())).then_some(a)
}
pub fn domain_seen(d: &str) -> serde_json::Value {
    serde_json::json!({"domain": d, "display": idna::domain_to_unicode(d).0})
}
pub fn sender_domain(m: &Read) -> Option<String> {
    m.from.first().filter(|a| a.address.contains('@')).and_then(|a| normal_domain(&a.address))
}
pub fn allowed_domain(d: &str, listing: &[String]) -> Option<String> {
    listing
        .iter()
        .filter(|a| d == a.as_str() || d.strip_suffix(a.as_str()).is_some_and(|x| x.ends_with('.')))
        .max_by_key(|a| a.len())
        .cloned()
}
/// An address or a domain, always written the same way.
pub fn normal_sender(s: &str) -> Option<String> {
    match s.trim().rsplit_once('@') {
        None => normal_domain(s),
        Some((n, d)) => (!n.is_empty() && n.len() <= 200 && !n.chars().any(|c| c.is_whitespace() || c.is_control()))
            .then(|| Some(format!("{}@{}", n.to_lowercase(), normal_domain(d)?)))?,
    }
}
/// The list entry concerning this sender: their address, otherwise the domain.
pub fn allowed_sender(from: &str, listing: &[String]) -> Option<String> {
    let from = normal_sender(from).filter(|a| a.contains('@'))?;
    if listing.contains(&from) {
        return Some(from);
    }
    let domains: Vec<String> = listing.iter().filter(|x| !x.contains('@')).cloned().collect();
    allowed_domain(from.rsplit_once('@')?.1, &domains)
}
/// Result of a sender check ("dmarc", "dkim") written by the server that delivered the message, if
/// it concerns this very domain. If the mailbox does no checks, the sender may have written the header.
pub fn check_outcome(m: &Read, method: &str, domain: &str) -> Option<String> {
    written_outcome(m.verify.as_ref()?, method, domain)
}
pub(super) fn written_outcome(verify: &str, method: &str, domain: &str) -> Option<String> {
    static COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\([^()]*\)").unwrap());
    static OUTCOME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*([a-z]+)\s*=\s*([a-z]+)").unwrap());
    static SIGNER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)\bheader\.(from|d|i)\s*=\s*"?([^\s";]+)"#).unwrap());
    // A real header is short; a very long one with a thousand parentheses would keep the processor busy.
    let mut v = verify.chars().take(8000).collect::<String>();
    loop {
        let n = COMMENT.replace_all(&v, " ").into_owned();
        if n == v {
            break;
        }
        v = n;
    }
    let dmarc = method == "dmarc";
    let l: Vec<String> = v
        .split(';')
        .skip(1)
        .filter_map(|p| {
            let e = OUTCOME.captures(p).filter(|c| c[1].eq_ignore_ascii_case(method))?;
            let who = SIGNER
                .captures_iter(p)
                .find(|c| c[1].eq_ignore_ascii_case("from") == dmarc)
                .and_then(|c| normal_domain(&c[2]));
            // A signature is valid for the signing domain and those below it.
            let counts = match who {
                Some(d) => d == domain || !dmarc && domain.strip_suffix(d.as_str()).is_some_and(|x| x.ends_with('.')),
                None => dmarc,
            };
            counts.then(|| e[2].to_lowercase())
        })
        .collect();
    // For DMARC the worst counts, for signatures one good one is enough.
    let searching = if dmarc { "fail" } else { "pass" };
    l.iter().find(|e| *e == searching).or(l.first()).cloned()
}
/// Did the server that delivered the message mark a forged sender?
pub fn dmarc_failed(m: &Read, domain: &str) -> bool {
    check_outcome(m, "dmarc", domain).as_deref() == Some("fail")
}
