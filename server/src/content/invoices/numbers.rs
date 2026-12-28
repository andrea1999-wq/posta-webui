//! Numbers and dates, as they are written in the reader's language.
use super::*;

pub(super) const UNITA: i128 = 100_000_000;
/// In hundred-millionths: no rounding surprises in the sums.
pub(super) fn decimale(s: &str) -> Option<i128> {
    let s = s.trim();
    let (segno, s) = match s.strip_prefix('-') { Some(x) => (-1, x), None => (1, s.strip_prefix('+').unwrap_or(s)) };
    let (i, d) = s.split_once(['.', ',']).unwrap_or((s, ""));
    if i.is_empty() && d.is_empty() || i.len() > 18 || !i.bytes().chain(d.bytes()).all(|c| c.is_ascii_digit()) { return None }
    let d: String = d.chars().chain("00000000".chars()).take(8).collect();
    Some(segno * (if i.is_empty() { 0 } else { i.parse::<i128>().ok()? } * UNITA + d.parse::<i128>().ok()?))
}
pub(super) fn scritto(n: i128) -> String { format!("{}{}.{:08}", if n < 0 { "-" } else { "" }, n.abs() / UNITA, n.abs() % UNITA) }
/// Empty if there is nothing to add up, or if something isn't a number.
pub(super) fn somma(l: &[String]) -> String {
    let l: Vec<_> = l.iter().filter(|s| !s.is_empty()).map(|s| decimale(s)).collect();
    if l.is_empty() { return String::new() }
    l.into_iter().sum::<Option<i128>>().map(scritto).unwrap_or_default()
}
/// As the reader's language writes it, with at least `minimo` decimals. What isn't a number stays as it is.
pub(super) fn numero(s: &str, minimo: usize) -> String {
    let Some(n) = decimale(s) else { return s.to_string() };
    let (migliaia, virgola) = if crate::language::adesso() == crate::language::Lingua::En { (',', '.') } else { ('.', ',') };
    let intero = (n.abs() / UNITA).to_string();
    let mut o = String::from(if n < 0 { "-" } else { "" });
    for (i, c) in intero.chars().enumerate() { if i > 0 && (intero.len() - i).is_multiple_of(3) { o.push(migliaia) } o.push(c); }
    let d = format!("{:08}", n.abs() % UNITA);
    let d = &d[..d.trim_end_matches('0').len().max(minimo)];
    if !d.is_empty() { o.push(virgola); o += d }
    o
}
pub(super) fn soldi(s: &str, valuta: &str) -> String { if s.is_empty() { return String::new() } format!("{}\u{a0}{}", numero(s, 2), match valuta { "EUR" => "€", "GBP" => "£", "USD" => "$", v => v }) }
pub(super) fn percento(s: &str) -> String { if decimale(s).is_some() { numero(s, 0) + "%" } else { s.to_string() } }
/// "2026-12-27", "20261227" and what follows them.
pub(super) fn data(s: &str) -> String {
    let c: String = s.chars().take(10).filter(char::is_ascii_digit).take(8).collect();
    if c.len() != 8 { return s.to_string() }
    let (a, m, g) = (&c[..4], &c[4..6], &c[6..]);
    match crate::language::adesso() { crate::language::Lingua::It => format!("{g}/{m}/{a}"), crate::language::Lingua::De => format!("{g}.{m}.{a}"), crate::language::Lingua::En => {
        let mese = m.parse::<usize>().ok().and_then(|m| ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].get(m.wrapping_sub(1)).copied());
        mese.map_or(s.to_string(), |m| format!("{} {m} {a}", g.trim_start_matches('0')))
    } }
}
/// The codes of the UN/ECE list that people wouldn't recognise.
pub(super) fn unita(s: &str) -> String { match s { "C62" | "H87" | "EA" | "NAR" | "PCE" | "XPP" | "1" => String::new(), "HUR" => "h".into(), "DAY" => tr!("giorni"), "MON" => tr!("mesi"), "KGM" => "kg".into(), "GRM" => "g".into(), "TNE" => "t".into(), "MTR" => "m".into(), "MTK" => "m²".into(), "MTQ" => "m³".into(), "LTR" => "l".into(), "KWH" => "kWh".into(), "KMT" => "km".into(), x => x.into() } }
