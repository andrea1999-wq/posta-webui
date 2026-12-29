//! The MBOX format: writing it, and reading what Posta and other programs wrote.
use super::{Lavoro, MAX_MESSAGGIO, names::uso_detto};
use crate::types::Uso;
use std::{collections::{HashMap, HashSet}, io::{BufRead, Read}, sync::{LazyLock, atomic::Ordering::Relaxed}};
use tokio::sync::mpsc;

pub(super) const GIORNI: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
pub(super) const MESI: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
/// A message in the "mboxrd" variant, which can be read back exactly as it was. Read, answered and starred are in the
/// headers Thunderbird, Apple Mail and mutt also know.
pub(super) fn in_mbox(crudo: &[u8], flag: &HashSet<String>, arrivo: Option<i64>) -> Vec<u8> {
    let t = time::OffsetDateTime::from_unix_timestamp(arrivo.unwrap_or(0) / 1000).unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    let ha = |f: &str| flag.contains(f);
    let mut o = format!("From - {} {} {:2} {:02}:{:02}:{:02} {:04}\r\nStatus: {}O\r\nX-Status: {}{}{}\r\n", GIORNI[t.weekday().number_days_from_monday() as usize], MESI[t.month() as usize - 1], t.day(), t.hour(), t.minute(), t.second(), t.year(),
        if ha("\\seen") { "R" } else { "" }, if ha("\\answered") { "A" } else { "" }, if ha("\\flagged") { "F" } else { "" }, if ha("\\draft") { "T" } else { "" }).into_bytes();
    o.reserve(crudo.len() + 64);
    for r in crudo.split_inclusive(|c| *c == b'\n') {
        if r[r.iter().take_while(|c| **c == b'>').count()..].starts_with(b"From ") { o.push(b'>') }
        o.extend_from_slice(r);
    }
    if !o.ends_with(b"\n") { o.extend_from_slice(b"\r\n") }
    o.extend_from_slice(b"\r\n");
    o
}

// ---- reading -------------------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
pub(super) struct Trovato { pub cartella: Vec<String>, pub flag: String, pub quando: Option<i64>, pub crudo: Vec<u8> }
pub(super) type Coda = mpsc::Sender<Option<Trovato>>;

/// `None` in the queue: a message that can't be imported.
pub(super) fn contenuto(mut r: impl BufRead, cartella: Vec<String>, eml: bool, l: &Lavoro, tx: &Coda) -> std::io::Result<()> {
    let ferma = || std::io::Error::from(std::io::ErrorKind::Interrupted);
    let consegna = |riga: &[u8], crudo: &mut Vec<u8>, troppo: bool| -> std::io::Result<()> {
        let c = std::mem::take(crudo);
        if l.basta.load(Relaxed) { return Err(ferma()) }
        let m = if troppo { None } else { messaggio(riga, c, &cartella) };
        tx.blocking_send(m).map_err(|_| ferma())
    };
    // One line at a time, but a line can be longer than any limit: it is read in pieces.
    let (mut crudo, mut separa, mut riga) = (vec![], vec![], vec![]);
    let (mut vuota, mut troppo, mut capo, mut dentro) = (true, false, true, eml);
    loop {
        riga.clear();
        if r.by_ref().take(64 * 1024).read_until(b'\n', &mut riga)? == 0 { break }
        if !eml && capo && vuota && separatore(&riga) {
            if dentro {
                // The empty line before the separator isn't part of the message.
                if crudo.ends_with(b"\r\n\r\n") { crudo.truncate(crudo.len() - 2) }
                consegna(&separa, &mut crudo, troppo)?;
            }
            (separa, troppo, vuota, dentro) = (riga.clone(), false, false, true);
            continue
        }
        let intera = riga.ends_with(b"\n");
        vuota = capo && matches!(&riga[..], b"\n" | b"\r\n");
        if !eml && capo && riga.starts_with(b">") && riga[riga.iter().take_while(|c| **c == b'>').count()..].starts_with(b"From ") { riga.remove(0); }
        // Mail servers want every line to end in CRLF.
        if intera && !riga.ends_with(b"\r\n") { riga.pop(); riga.extend_from_slice(b"\r\n") }
        capo = intera;
        if crudo.len() + riga.len() > MAX_MESSAGGIO { troppo = true }
        if !troppo { crudo.extend_from_slice(&riga) }
    }
    if !eml && crudo.ends_with(b"\r\n\r\n") { crudo.truncate(crudo.len() - 2) }
    if dentro && (troppo || !crudo.is_empty()) { consegna(&separa, &mut crudo, troppo)? }
    Ok(())
}
/// "From " also begins ordinary sentences, and not every program marks them: the line must end with a date, or be bare as Thunderbird writes it.
pub(super) fn separatore(r: &[u8]) -> bool {
    static DATA: LazyLock<regex::bytes::Regex> = LazyLock::new(|| regex::bytes::Regex::new(r"^From (?:-?\s*$|.*\b(?:Mon|Tue|Wed|Thu|Fri|Sat|Sun),?\s.*\d\d?:\d\d.*\b\d{4}\b)").expect("espressione"));
    r.starts_with(b"From ") && DATA.is_match(r)
}
pub(super) fn data_separatore(r: &[u8]) -> Option<i64> {
    let s = std::str::from_utf8(r).ok()?;
    let p: Vec<&str> = s.split_whitespace().collect();
    let m = p.iter().position(|x| MESI.contains(x))?;
    let ora: Vec<u8> = p.get(m + 2)?.split(':').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let anno = p[m + 3..].iter().find_map(|x| (x.len() == 4).then(|| x.parse::<i32>().ok()).flatten())?;
    let mese = time::Month::try_from(MESI.iter().position(|x| *x == p[m])? as u8 + 1).ok()?;
    let scarto = p[m + 3..].iter().find_map(|x| { let n: i64 = x.strip_prefix(['+', '-']).filter(|n| n.len() == 4)?.parse().ok()?; let s = n / 100 * 3600 + n % 100 * 60; Some(if x.starts_with('-') { -s } else { s }) }).unwrap_or(0);
    let d = time::Date::from_calendar_date(anno, mese, p.get(m + 1)?.parse().ok()?).ok()?.with_hms(*ora.first()?, *ora.get(1)?, ora.get(2).copied().unwrap_or(0)).ok()?.assume_utc().unix_timestamp() - scarto;
    (d > 0).then_some(d * 1000)
}
pub(super) fn messaggio(separa: &[u8], crudo: Vec<u8>, cartella: &[String]) -> Option<Trovato> {
    // Headers other programs keep in the file only: they say if it was read, and aren't part of the message.
    let fine = crudo.windows(4).position(|x| x == b"\r\n\r\n").map_or(crudo.len(), |i| i + 2);
    let (mut via, mut segni) = (vec![], HashMap::<String, String>::new());
    let mut i = 0;
    let mut togli = false;
    let mut nome = String::new();
    let mut intestazioni = false;
    while i < fine {
        let j = crudo[i..fine].iter().position(|c| *c == b'\n').map_or(fine, |n| i + n + 1);
        let r = &crudo[i..j];
        if r.starts_with(b" ") || r.starts_with(b"\t") {
            if let Some(v) = segni.get_mut(&nome) { v.push_str(&String::from_utf8_lossy(r)) }
        } else {
            let due = r.iter().position(|c| *c == b':');
            nome = due.map(|d| String::from_utf8_lossy(&r[..d]).trim().to_lowercase()).unwrap_or_default();
            intestazioni |= due.is_some_and(|d| d > 0 && r[..d].iter().all(|c| c.is_ascii_graphic()));
            togli = matches!(nome.as_str(), "status" | "x-status" | "x-mozilla-status" | "x-mozilla-status2" | "x-mozilla-keys");
            if togli || nome == "x-gmail-labels" { segni.entry(nome.clone()).or_default().push_str(&String::from_utf8_lossy(&r[due.map_or(0, |d| d + 1)..])) }
        }
        if togli { via.push(i..j) }
        i = j;
    }
    if !intestazioni { return None }
    let mut pulito = Vec::with_capacity(crudo.len());
    let mut da = 0;
    for v in via { pulito.extend_from_slice(&crudo[da..v.start]); da = v.end }
    pulito.extend_from_slice(&crudo[da..]);

    let di = |k: &str| segni.get(k).map(|s| s.trim().to_string());
    let (stato, x) = (di("status"), di("x-status").unwrap_or_default());
    let mozilla = di("x-mozilla-status").and_then(|s| u32::from_str_radix(&s, 16).ok());
    // Google writes the labels in the user's language, sometimes encoded.
    let etichette: Vec<String> = di("x-gmail-labels").map(|s| mail_parser::MessageParser::default().parse(format!("Subject: {s}\r\n\r\n").as_bytes()).and_then(|m| m.subject().map(String::from)).unwrap_or(s).split(',').map(|e| e.trim().trim_matches('"').to_lowercase()).collect()).unwrap_or_default();
    let ha = |l: &[&str]| etichette.iter().any(|e| l.contains(&e.as_str()));
    // Without news of it, read: a thousand old messages to read would help nobody.
    let letto = if let Some(s) = &stato { s.contains('R') } else if let Some(m) = mozilla { m & 1 != 0 } else { !ha(&["unread", "non letti", "da leggere", "ungelesen"]) };
    let m = mozilla.unwrap_or(0);
    let mut flag = vec![];
    if letto { flag.push("\\Seen") }
    if x.contains('A') || m & 2 != 0 { flag.push("\\Answered") }
    if x.contains('F') || m & 4 != 0 || ha(&["starred", "speciali", "markiert"]) { flag.push("\\Flagged") }
    if x.contains('T') { flag.push("\\Draft") }
    let quando = data_separatore(separa).or_else(|| mail_parser::MessageParser::default().parse_headers(&pulito[..])?.date().map(|d| d.to_timestamp() * 1000).filter(|t| *t > 0));
    // Google's single file holds every folder: where each message was is in the labels.
    let cartella = [Uso::Trash, Uso::Junk, Uso::Drafts, Uso::Sent, Uso::Inbox].into_iter().find(|u| etichette.iter().any(|e| uso_detto(e) == Some(*u))).map(|u| vec![match u { Uso::Trash => "Trash", Uso::Junk => "Junk", Uso::Drafts => "Drafts", Uso::Sent => "Sent", _ => "Inbox" }.to_string()]).unwrap_or_else(|| cartella.to_vec());
    Some(Trovato { cartella, flag: flag.join(" "), quando, crudo: pulito })
}
/// Tells one message from another: the Message-ID, or who, when and what about.
pub(super) fn impronta(crudo: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    match mail_parser::MessageParser::default().parse_headers(crudo) {
        Some(m) => match m.message_id().filter(|i| !i.is_empty()) {
            Some(i) => i.trim().hash(&mut h),
            None => (m.date().map(|d| d.to_timestamp()), m.subject().map(str::trim), m.from().and_then(|f| f.first()).and_then(|f| f.address()).map(str::to_lowercase)).hash(&mut h),
        },
        None => crudo.hash(&mut h),
    }
    h.finish()
}
