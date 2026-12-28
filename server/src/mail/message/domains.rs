//! Domains and senders, and whether they are who they say (DMARC).
use super::*;

/// Domain in lowercase ASCII form; also accepts "name@domain", "@domain" and "*.domain".
pub fn norma_dominio(s: &str) -> Option<String> {
    let s = s.trim();
    let s = s.rsplit('@').next()?.trim_start_matches("*.").trim_end_matches('.');
    let a = idna::domain_to_ascii(s).ok().filter(|a| !a.is_empty() && a.len() <= 253)?;
    let l: Vec<&str> = a.split('.').collect();
    let ok = |x: &&str| !x.is_empty() && x.len() <= 63 && !x.starts_with('-') && !x.ends_with('-') && x.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-');
    (l.len() >= 2 && l.iter().all(ok) && !l[l.len() - 1].bytes().all(|c| c.is_ascii_digit())).then_some(a)
}
pub fn vista_dominio(d: &str) -> serde_json::Value {
    serde_json::json!({"domain": d, "display": idna::domain_to_unicode(d).0})
}
pub fn dominio_mittente(m: &Letto) -> Option<String> { m.da.first().filter(|a| a.address.contains('@')).and_then(|a| norma_dominio(&a.address)) }
pub fn dominio_permesso(d: &str, elenco: &[String]) -> Option<String> {
    elenco.iter().filter(|a| d == a.as_str() || d.strip_suffix(a.as_str()).is_some_and(|x| x.ends_with('.'))).max_by_key(|a| a.len()).cloned()
}
/// An address or a domain, always written the same way.
pub fn norma_mittente(s: &str) -> Option<String> {
    match s.trim().rsplit_once('@') {
        None => norma_dominio(s),
        Some((n, d)) => (!n.is_empty() && n.len() <= 200 && !n.chars().any(|c| c.is_whitespace() || c.is_control())).then(|| Some(format!("{}@{}", n.to_lowercase(), norma_dominio(d)?)))?,
    }
}
/// The list entry concerning this sender: their address, otherwise the domain.
pub fn mittente_permesso(da: &str, elenco: &[String]) -> Option<String> {
    let da = norma_mittente(da).filter(|a| a.contains('@'))?;
    if elenco.contains(&da) { return Some(da) }
    let domini: Vec<String> = elenco.iter().filter(|x| !x.contains('@')).cloned().collect();
    dominio_permesso(da.rsplit_once('@')?.1, &domini)
}
/// Result of a sender check ("dmarc", "dkim") written by the server that delivered the message, if
/// it concerns this very domain. If the mailbox does no checks, the sender may have written the header.
pub fn esito_verifica(m: &Letto, metodo: &str, dominio: &str) -> Option<String> { esito_scritto(m.verifica.as_ref()?, metodo, dominio) }
pub(super) fn esito_scritto(verifica: &str, metodo: &str, dominio: &str) -> Option<String> {
    static COMMENTO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\([^()]*\)").unwrap());
    static ESITO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*([a-z]+)\s*=\s*([a-z]+)").unwrap());
    static DA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)\bheader\.(from|d|i)\s*=\s*"?([^\s";]+)"#).unwrap());
    // A real header is short; a very long one with a thousand parentheses would keep the processor busy.
    let mut v = verifica.chars().take(8000).collect::<String>();
    loop { let n = COMMENTO.replace_all(&v, " ").into_owned(); if n == v { break } v = n; }
    let dmarc = metodo == "dmarc";
    let l: Vec<String> = v.split(';').skip(1).filter_map(|p| {
        let e = ESITO.captures(p).filter(|c| c[1].eq_ignore_ascii_case(metodo))?;
        let chi = DA.captures_iter(p).find(|c| c[1].eq_ignore_ascii_case("from") == dmarc).and_then(|c| norma_dominio(&c[2]));
        // A signature is valid for the signing domain and those below it.
        let suo = match chi { Some(d) => d == dominio || !dmarc && dominio.strip_suffix(d.as_str()).is_some_and(|x| x.ends_with('.')), None => dmarc };
        suo.then(|| e[2].to_lowercase())
    }).collect();
    // For DMARC the worst counts, for signatures one good one is enough.
    let cerco = if dmarc { "fail" } else { "pass" };
    l.iter().find(|e| *e == cerco).or(l.first()).cloned()
}
/// Did the server that delivered the message mark a forged sender?
pub fn dmarc_fallito(m: &Letto, dominio: &str) -> bool { esito_verifica(m, "dmarc", dominio).as_deref() == Some("fail") }
