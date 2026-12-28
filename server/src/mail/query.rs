//! What is written in the search field: free words and filters, "da:anna@example.com oggetto:ciao". The filters are
//! understood in Italian, English and German together, whatever the language of the interface: people type what they know.
//! The page and the app have the same words (webui/web/src/list/filters.ts, Filtri.kt) to show them as buttons.
use crate::imap::P;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Campo { Da, A, Cc, Oggetto, Corpo }
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pezzo { In(Campo, String), Allegati, Letti(bool), Stella, /** As IMAP writes it: 1-Dec-2026. */ Prima(String), Dopo(String), /** Not for the mail server: it says which ones to ask (`caselle`). */ Casella(String) }
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Domanda { pub filtri: Vec<Pezzo>, /** The words outside the filters. */ pub testo: String }

fn campo(k: &str) -> Option<Campo> {
    Some(match k {
        "da" | "from" | "von" | "mittente" | "sender" | "absender" => Campo::Da,
        "a" | "to" | "an" | "destinatario" | "recipient" | "empfänger" => Campo::A,
        "cc" => Campo::Cc,
        "oggetto" | "subject" | "betreff" => Campo::Oggetto,
        "testo" | "corpo" | "body" | "text" | "inhalt" => Campo::Corpo,
        _ => return None,
    })
}
/// "2026-12-01", "1/12/2026", "1.12.2026": the day always comes before the month, as in Italy and Germany.
fn giorno(v: &str) -> Option<String> {
    let l: Vec<&str> = v.split(['-', '/', '.']).collect();
    let [a, m, z] = l[..] else { return None };
    if l.iter().any(|x| x.is_empty() || x.len() > 4 || !x.bytes().all(|b| b.is_ascii_digit())) { return None }
    let (g, anno) = if a.len() == 4 { (z, a) } else { (a, z) };
    let (g, m, anno): (u32, usize, u32) = (g.parse().ok()?, m.parse().ok()?, anno.parse().ok()?);
    let anno = if anno < 100 { anno + 2000 } else { anno };
    let mesi = [("Jan", 31), ("Feb", if anno % 4 == 0 && (anno % 100 != 0 || anno % 400 == 0) { 29 } else { 28 }), ("Mar", 31), ("Apr", 30), ("May", 31), ("Jun", 30), ("Jul", 31), ("Aug", 31), ("Sep", 30), ("Oct", 31), ("Nov", 30), ("Dec", 31)];
    let (nome, giorni) = *mesi.get(m.checked_sub(1)?)?;
    ((1..=giorni).contains(&g) && (1970..=9999).contains(&anno)).then(|| format!("{g}-{nome}-{anno}"))
}
fn pezzo(k: &str, v: &str) -> Option<Pezzo> {
    if v.is_empty() { return None }
    if let Some(c) = campo(k) { return Some(Pezzo::In(c, v.to_string())) }
    if matches!(k, "casella" | "account" | "mailbox" | "postfach" | "konto") { return Some(Pezzo::Casella(v.to_string())) }
    match k { "prima" | "before" | "vor" => return giorno(v).map(Pezzo::Prima), "dopo" | "after" | "since" | "nach" | "seit" => return giorno(v).map(Pezzo::Dopo), _ => {} }
    let v = v.to_lowercase().replace(['-', '_', ' '], "");
    match k {
        "ha" | "con" | "has" | "with" | "hat" | "mit" => ["allegato", "allegati", "attachment", "attachments", "anhang", "anhänge"].contains(&v.as_str()).then_some(Pezzo::Allegati),
        "è" | "e" | "is" | "ist" => Some(match v.as_str() {
            "nonletto" | "nonletta" | "nonletti" | "nonlette" | "daleggere" | "unread" | "ungelesen" => Pezzo::Letti(false),
            "letto" | "letta" | "letti" | "lette" | "read" | "gelesen" => Pezzo::Letti(true),
            "contrassegnato" | "contrassegnata" | "contrassegnati" | "contrassegnate" | "stella" | "importante" | "starred" | "flagged" | "important" | "markiert" | "wichtig" => Pezzo::Stella,
            _ => return None,
        }),
        _ => None,
    }
}
/// A value: up to the next space, or what is between quotes. Returns it with what comes after.
fn valore(s: &str) -> (&str, &str) {
    if let Some(r) = s.strip_prefix('"') { return match r.find('"') { Some(i) => (r[..i].trim(), &r[i + 1..]), None => (r.trim(), "") } }
    s.split_at(s.find(char::is_whitespace).unwrap_or(s.len()))
}
/// Filters and words in the order they are written, each with its own text.
fn pezzi(q: &str) -> Vec<(Option<Pezzo>, &str)> {
    let (mut o, mut quanti, mut resto) = (vec![], 0, q.trim_start());
    while !resto.is_empty() {
        let fine = resto.find(char::is_whitespace).unwrap_or(resto.len());
        // The colon may stand apart: "da : anna", "da: anna".
        if let Some((k, dopo)) = resto.split_once(':') && !k.trim_end().is_empty() && !k.trim_end().contains(char::is_whitespace) && quanti < 20 {
            let (v, poi) = valore(dopo.trim_start());
            if let Some(x) = pezzo(&k.trim_end().to_lowercase(), v) { if !matches!(x, Pezzo::Casella(_)) { quanti += 1 } o.push((Some(x), resto[..resto.len() - poi.len()].trim_end())); resto = poi.trim_start(); continue }
        }
        o.push((None, &resto[..fine]));
        resto = resto[fine..].trim_start();
    }
    o
}
pub fn leggi(q: &str) -> Domanda {
    let (mut d, mut parole) = (Domanda::default(), vec![]);
    for (x, scritto) in pezzi(q) { match x { Some(x) => d.filtri.push(x), None => parole.push(scritto) } }
    d.testo = parole.join(" ");
    d
}
/// The mailboxes asked for with "casella:", in lower case, and the search without them.
pub fn caselle(q: &str) -> (Vec<String>, String) {
    let (mut nomi, mut resto) = (vec![], vec![]);
    for (x, scritto) in pezzi(q) { match x { Some(Pezzo::Casella(v)) => nomi.push(v.to_lowercase()), _ => resto.push(scritto) } }
    if nomi.is_empty() { (nomi, q.trim().to_string()) } else { (nomi, resto.join(" ")) }
}
/// Which of these mailboxes (id, address, name) are meant: the one called exactly that, otherwise all those that contain it.
pub fn quali(nomi: &[String], l: &[(&str, &str, &str)]) -> std::collections::HashSet<String> {
    let l: Vec<_> = l.iter().map(|(id, m, n)| (*id, m.to_lowercase(), n.trim().to_lowercase())).collect();
    nomi.iter().flat_map(|q| {
        let esatte: Vec<_> = l.iter().filter(|x| x.1 == *q || x.2 == *q).collect();
        if esatte.is_empty() { l.iter().filter(|x| x.1.contains(q.as_str()) || x.2.contains(q.as_str())).collect() } else { esatte }
    }).map(|x| x.0.to_string()).collect()
}
impl Domanda {
    /// The filters as search criteria, each to be followed by a space. `gmail`: it knows about attachments, the others
    /// are asked for messages made of several parts, which is almost the same.
    pub fn criteri(&self, gmail: bool) -> Vec<P<'_>> {
        let mut o = vec![];
        for f in &self.filtri {
            match f {
                Pezzo::In(c, v) => o.extend([P::C(match c { Campo::Da => "FROM ", Campo::A => "TO ", Campo::Cc => "CC ", Campo::Oggetto => "SUBJECT ", Campo::Corpo => "BODY " }), P::S(v)]),
                Pezzo::Allegati => o.push(P::C(if gmail { "X-GM-RAW \"has:attachment\"" } else { "HEADER Content-Type \"multipart/mixed\"" })),
                Pezzo::Letti(si) => o.push(P::C(if *si { "SEEN" } else { "UNSEEN" })),
                Pezzo::Stella => o.push(P::C("FLAGGED")),
                Pezzo::Prima(g) => o.extend([P::C("BEFORE "), P::C(g)]),
                Pezzo::Dopo(g) => o.extend([P::C("SINCE "), P::C(g)]),
                Pezzo::Casella(_) => continue,
            }
            o.push(P::C(" "));
        }
        o
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use Pezzo::*;
    fn solo(q: &str) -> Pezzo { let d = leggi(q); assert!(d.testo.is_empty() && d.filtri.len() == 1, "{q}: {d:?}"); d.filtri[0].clone() }
    #[test]
    fn tre_lingue_insieme() {
        for q in ["da:anna@example.com", "da: anna@example.com", "FROM: anna@example.com", "von : anna@example.com"] { assert_eq!(solo(q), In(Campo::Da, "anna@example.com".into()), "{q}") }
        for q in ["a:x", "to:x", "an:x"] { assert_eq!(solo(q), In(Campo::A, "x".into())) }
        for q in ["oggetto:\"due parole\"", "subject: \"due parole\"", "betreff:\"due parole"] { assert_eq!(solo(q), In(Campo::Oggetto, "due parole".into())) }
        for q in ["ha:allegato", "has:attachment", "hat:anhang"] { assert_eq!(solo(q), Allegati) }
        for q in ["è:nonletto", "è:non-letto", "is:unread", "ist:ungelesen"] { assert_eq!(solo(q), Letti(false)) }
        for q in ["è:contrassegnata", "is:starred", "ist:markiert"] { assert_eq!(solo(q), Stella) }
        for q in ["dopo:2026-12-01", "after:1/12/2026", "nach:1.12.26"] { assert_eq!(solo(q), Dopo("1-Dec-2026".into()), "{q}") }
        assert_eq!(solo("prima:29/2/2024"), Prima("29-Feb-2024".into()));
    }
    #[test]
    fn insieme_alle_parole() {
        let d = leggi("  fattura da: peppino@example.com luce oggetto:ciao  ");
        assert_eq!(d.testo, "fattura luce");
        assert_eq!(d.filtri, [In(Campo::Da, "peppino@example.com".into()), In(Campo::Oggetto, "ciao".into())]);
        // What isn't a filter stays text, as it was written.
        for q in ["Re: ciao", "https://example.com/a", "da:", "prima:ieri", "prima:31/2/2026", "ha:fame", "ore 10:30", "a b: c", "", ":", "\"", "è:"] { let d = leggi(q); assert!(d.filtri.is_empty(), "{q}: {d:?}"); assert_eq!(d.testo, q) }
        leggi(&"da:x ".repeat(100_000));
    }
    #[test]
    fn una_sola_casella() {
        for q in ["casella:lavoro", "Mailbox: Lavoro", "postfach:\"lavoro\"", "account:LAVORO", "konto : lavoro"] { assert_eq!(caselle(q), (vec!["lavoro".into()], String::new()), "{q}") }
        // The rest stays as it was written, quotes too.
        assert_eq!(caselle("fattura casella:x  oggetto: \"due  parole\" luce"), (vec!["x".into()], "fattura oggetto: \"due  parole\" luce".into()));
        for q in ["fattura da:anna", "casella:", "la mia casella"] { assert_eq!(caselle(q), (vec![], q.into())) }
        assert_eq!(caselle(&"casella:x ".repeat(50)).1, "");
        let l = [("1", "anna@example.com", "Casa"), ("2", "joanna@example.com", "Casa al mare"), ("3", "x@example.org", "")];
        let chi = |q: &str| { let mut v: Vec<_> = quali(&caselle(q).0, &l).into_iter().collect(); v.sort(); v.join("") };
        assert_eq!([chi("casella:anna@example.com"), chi("casella:Casa"), chi("casella:anna"), chi("casella:example.org casella:mare"), chi("casella:altro")], ["1", "1", "12", "23", ""]);
    }
    #[test]
    fn criteri_per_il_server_di_posta() {
        let come = |q: &str, g| leggi(q).criteri(g).iter().map(|p| match p { P::C(s) => s.to_string(), P::S(s) => format!("<{s}>"), P::B(_) => String::new() }).collect::<String>();
        assert_eq!(come("da:anna ha:allegato è:nonletto dopo:1/12/2026", false), "FROM <anna> HEADER Content-Type \"multipart/mixed\" UNSEEN SINCE 1-Dec-2026 ");
        assert_eq!(come("has:attachment", true), "X-GM-RAW \"has:attachment\" ");
    }
}
