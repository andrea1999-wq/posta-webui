//! Numbers and dates, as they are written in the reader's language.

pub(super) const UNIT: i128 = 100_000_000;
/// In hundred-millionths: no rounding surprises in the sums.
pub(super) fn decimal(s: &str) -> Option<i128> {
    let s = s.trim();
    let (sign, s) = match s.strip_prefix('-') {
        Some(x) => (-1, x),
        None => (1, s.strip_prefix('+').unwrap_or(s)),
    };
    let (i, d) = s.split_once(['.', ',']).unwrap_or((s, ""));
    if i.is_empty() && d.is_empty() || i.len() > 18 || !i.bytes().chain(d.bytes()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    let d: String = d.chars().chain("00000000".chars()).take(8).collect();
    Some(sign * (if i.is_empty() { 0 } else { i.parse::<i128>().ok()? } * UNIT + d.parse::<i128>().ok()?))
}
pub(super) fn format_units(n: i128) -> String {
    format!("{}{}.{:08}", if n < 0 { "-" } else { "" }, n.abs() / UNIT, n.abs() % UNIT)
}
/// Empty if there is nothing to add up, or if something isn't a number.
pub(super) fn sum(l: &[String]) -> String {
    let l: Vec<_> = l.iter().filter(|s| !s.is_empty()).map(|s| decimal(s)).collect();
    if l.is_empty() {
        return String::new();
    }
    l.into_iter().sum::<Option<i128>>().map(format_units).unwrap_or_default()
}
/// As the reader's language writes it, with at least `minimum` decimals. What isn't a number stays as it is.
pub(super) fn number(s: &str, minimum: usize) -> String {
    let Some(n) = decimal(s) else { return s.to_string() };
    let (thousands, comma) =
        if crate::language::current() == crate::language::Language::En { (',', '.') } else { ('.', ',') };
    let entire = (n.abs() / UNIT).to_string();
    let mut o = String::from(if n < 0 { "-" } else { "" });
    for (i, c) in entire.chars().enumerate() {
        if i > 0 && (entire.len() - i).is_multiple_of(3) {
            o.push(thousands)
        }
        o.push(c);
    }
    let d = format!("{:08}", n.abs() % UNIT);
    let d = &d[..d.trim_end_matches('0').len().max(minimum)];
    if !d.is_empty() {
        o.push(comma);
        o += d
    }
    o
}
pub(super) fn money(s: &str, currency: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    format!(
        "{}\u{a0}{}",
        number(s, 2),
        match currency {
            "EUR" => "€",
            "GBP" => "£",
            "USD" => "$",
            v => v,
        }
    )
}
pub(super) fn percent(s: &str) -> String {
    if decimal(s).is_some() { number(s, 0) + "%" } else { s.to_string() }
}
/// "2026-12-27", "20261227" and what follows them.
pub(super) fn date(s: &str) -> String {
    let c: String = s.chars().take(10).filter(char::is_ascii_digit).take(8).collect();
    if c.len() != 8 {
        return s.to_string();
    }
    let (a, m, g) = (&c[..4], &c[4..6], &c[6..]);
    match crate::language::current() {
        crate::language::Language::It => format!("{g}/{m}/{a}"),
        crate::language::Language::De => format!("{g}.{m}.{a}"),
        crate::language::Language::En => {
            let month = m.parse::<usize>().ok().and_then(|m| {
                ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
                    .get(m.wrapping_sub(1))
                    .copied()
            });
            month.map_or(s.to_string(), |m| format!("{} {m} {a}", g.trim_start_matches('0')))
        }
    }
}
/// The codes of the UN/ECE list that people wouldn't recognise.
pub(super) fn unit(s: &str) -> String {
    match s {
        "C62" | "H87" | "EA" | "NAR" | "PCE" | "XPP" | "1" => String::new(),
        "HUR" => "h".into(),
        "DAY" => tr!("giorni"),
        "MON" => tr!("mesi"),
        "KGM" => "kg".into(),
        "GRM" => "g".into(),
        "TNE" => "t".into(),
        "MTR" => "m".into(),
        "MTK" => "m²".into(),
        "MTQ" => "m³".into(),
        "LTR" => "l".into(),
        "KWH" => "kWh".into(),
        "KMT" => "km".into(),
        x => x.into(),
    }
}
