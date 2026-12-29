//! Searching, with a way out for servers that refuse a criterion.
use super::*;

pub(super) async fn cerca_con_ripieghi(i: &mut Imap, f: &Filtro, stella: &str, sotto: Option<u32>) -> Esito<Vec<u32>> {
    let mut a = String::new();
    if let Some(b) = sotto { a += &format!("UID 1:{} ", b - 1) }
    if f.non_letti { a += "UNSEEN " }
    a += stella;
    if f.testo.is_empty() { return i.cerca(&[P::C(a.trim_end())], true).await }
    let d = crate::query::leggi(&f.testo);
    let gmail = i.sa("X-GM-EXT-1");
    if d.testo.is_empty() {
        let mut c = con_filtri(&a, &d, gmail, vec![]);
        c.pop();
        return i.cerca(&c, true).await;
    }
    let q = || P::S(&d.testo);
    let mut rifiuto = None;
    for c in [
        con_filtri(&a, &d, gmail, vec![P::C("OR OR SUBJECT "), q(), P::C(" FROM "), q(), P::C(" OR TO "), q(), P::C(" BODY "), q()]),
        con_filtri(&a, &d, gmail, vec![P::C("TEXT "), q()]),
        con_filtri(&a, &d, gmail, vec![P::C("SUBJECT "), q()]),
    ] {
        match i.cerca(&c, true).await { Err(e @ Errore::Server(_)) => rifiuto = Some(e), r => return r }
    }
    // All refused: saying "no results" would suggest the message doesn't exist.
    Err(rifiuto.unwrap_or_else(|| Errore::Server(tr!("ricerca rifiutata"))))
}
/// Filters first, then the free words, if any.
pub(super) fn con_filtri<'a>(a: &'a str, d: &'a crate::query::Domanda, gmail: bool, poi: Vec<P<'a>>) -> Vec<P<'a>> { let mut c = vec![P::C(a)]; c.extend(d.criteri(gmail)); c.extend(poi); c }
