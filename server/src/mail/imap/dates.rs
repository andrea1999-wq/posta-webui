//! Dates as IMAP writes them.

pub(super) const MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
/// " 1-Jan-2026 12:00:00 +0100" -> ms
pub(super) fn internal_date(s: &str) -> Option<i64> {
    let mut p = s.split_whitespace();
    let (g, o, z) = (p.next()?, p.next()?, p.next().unwrap_or("+0000"));
    let mut g = g.split('-');
    let (gg, mm, aa) = (g.next()?.parse().ok()?, g.next()?, g.next()?.parse().ok()?);
    let mm = MONTHS.iter().position(|m| m.eq_ignore_ascii_case(mm))? as u8 + 1;
    let mut o = o.split(':').map(|x| x.parse::<u8>().ok());
    let t = time::Date::from_calendar_date(aa, time::Month::try_from(mm).ok()?, gg)
        .ok()?
        .with_hms(o.next()??, o.next()??, o.next()??)
        .ok()?
        .assume_utc();
    let v: i64 = z.parse().ok()?;
    Some((t.unix_timestamp() - (v / 100 * 3600 + v % 100 * 60)) * 1000)
}
pub(super) fn write_date(ms: i64) -> String {
    let t = time::OffsetDateTime::from_unix_timestamp(ms / 1000).unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    format!(
        "{:02}-{}-{:04} {:02}:{:02}:{:02} +0000",
        t.day(),
        MONTHS[t.month() as usize - 1],
        t.year(),
        t.hour(),
        t.minute(),
        t.second()
    )
}
