//! Which messages the user is likely to open, so they can be downloaded before the click. A small Bayesian classifier
//! learns from two things: what was opened, and what stayed unread in the list for a day. It looks at the same clues as
//! the spam filter (sender, subject, preview) and keeps keyed fingerprints, never words. The messages stay in memory only.
use crate::{db::Archivio, error::Esito, spam, types::{Categoria, Riepilogo}};
use std::collections::{HashMap, HashSet, VecDeque};

const GIORNO: f64 = 86_400_000.0;
/// Unread for this long, it counts as "not interested". Opening it later corrects that.
pub const IGNORATO: i64 = 86_400_000;
/// How many messages are downloaded ahead, and how large at most.
pub const QUANTI: usize = 15;
pub const MASSIMO: u64 = 400 * 1024;
/// All of them together, for all users: the server may be a small one.
const MEMORIA: usize = 24 * 1024 * 1024;
/// Below this it isn't worth the download.
const SOGLIA: f64 = -2.0;

/// The user opened it, or left it there. False if it was already known.
pub fn impara(db: &Archivio, u: &str, r: &Riepilogo, aperto: bool) -> Esito<bool> {
    let k = db.chiavi();
    let quale = spam::quale(k, u, r);
    // Nearly always already known: no need to work out all the clues.
    if db.abitudine(u, &quale)?.is_some_and(|prima| prima || !aperto) { return Ok(false) }
    db.impara_abitudine(u, &quale, &spam::parole(k, u, r), aperto)
}
/// What stayed unread in the list for a day.
pub fn impara_ignorati(db: &Archivio, u: &str, l: &[Riepilogo], ora: i64) -> Esito<()> {
    for r in l.iter().filter(|r| !r.seen && r.arrivo > 0 && ora - r.arrivo > IGNORATO) { impara(db, u, r, false)?; }
    Ok(())
}
/// Before there is anything to learn from: unread, recent and written by a person.
fn di_partenza(r: &Riepilogo, ora: i64) -> f64 {
    let giorni = ((ora - r.arrivo) as f64 / GIORNO).clamp(0.0, 10.0);
    let chi = match r.category { Categoria::Person => 1.0, Categoria::Notification => 0.0, Categoria::Newsletter => -1.0 };
    chi + if r.seen { -1.5 } else { 1.5 } - giorni * 0.3
}
/// The messages worth downloading ahead, the most likely first.
pub fn scegli<'a>(db: &Archivio, u: &str, l: &'a [Riepilogo], ora: i64) -> Esito<Vec<&'a Riepilogo>> {
    let k = db.chiavi();
    let l: Vec<&Riepilogo> = l.iter().filter(|r| !r.draft && r.size <= MASSIMO).collect();
    let parole: Vec<_> = l.iter().map(|r| spam::parole(k, u, r)).collect();
    let tutte: HashSet<&Vec<u8>> = parole.iter().flatten().collect();
    let (pesi, totali) = db.abitudini(u, tutte.into_iter())?;
    let mut o: Vec<(f64, &Riepilogo)> = l.into_iter().zip(&parole).map(|(r, p)| (di_partenza(r, ora) + spam::somiglianza(p, &pesi, totali), r)).filter(|x| x.0 > SOGLIA).collect();
    o.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.arrivo.cmp(&a.1.arrivo)));
    Ok(o.into_iter().take(QUANTI).map(|x| x.1).collect())
}

/// Mailbox, folder, UIDVALIDITY, UID.
pub type Quale = (String, String, String, u32);
/// Messages already downloaded. When there is no more room the oldest go.
#[derive(Default)]
pub struct Scorta { voci: HashMap<Quale, (Vec<u8>, Option<i64>)>, ordine: VecDeque<Quale>, peso: usize }
impl Scorta {
    pub fn metti(&mut self, k: Quale, b: Vec<u8>, arrivo: Option<i64>) {
        if b.is_empty() || b.len() > MEMORIA || self.voci.contains_key(&k) { return }
        self.peso += b.len();
        self.ordine.push_back(k.clone());
        self.voci.insert(k, (b, arrivo));
        while self.peso > MEMORIA && let Some(v) = self.ordine.pop_front() { if let Some((b, _)) = self.voci.remove(&v) { self.peso -= b.len() } }
    }
    pub fn prendi(&self, k: &Quale) -> Option<(Vec<u8>, Option<i64>)> { self.voci.get(k).cloned() }
    pub fn ha(&self, k: &Quale) -> bool { self.voci.contains_key(k) }
    pub fn togli(&mut self, via: impl Fn(&Quale) -> bool) {
        self.voci.retain(|k, _| !via(k));
        self.ordine.retain(|k| !via(k));
        self.peso = self.voci.values().map(|v| v.0.len()).sum();
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::{crypto::Chiavi, message::riepilogo};
    use std::{path::Path, sync::Arc};

    const ORA: i64 = 100 * 86_400_000;
    fn riga(n: u32, da: &str, oggetto: &str) -> Riepilogo {
        let mut r = riepilogo(format!("From: {da}\r\nSubject: {oggetto}\r\nMessage-ID: <{n}-{oggetto}@x>\r\n\r\n").as_bytes(), Some(ORA - 3_600_000), 1000, None);
        (r.folder, r.uid) = ("INBOX".into(), n);
        r
    }
    fn archivio() -> (Archivio, String) {
        let db = Archivio::apri(Path::new(":memory:"), Arc::new(Chiavi::nuove(&"k".repeat(40)))).unwrap();
        let u = db.crea_utente("anna", None).unwrap().unwrap();
        (db, u)
    }

    #[test]
    fn impara_chi_leggo() {
        let (db, u) = archivio();
        let (offerte, scuola) = (riga(900, "Offerte <promo@negozio.example>", "Sconti del giorno"), riga(901, "Scuola <avvisi@scuola.example>", "Circolare"));
        let l = [offerte, scuola];
        for n in 0..15 {
            assert!(impara(&db, &u, &riga(n, "Scuola <avvisi@scuola.example>", "Circolare"), true).unwrap());
            impara(&db, &u, &riga(100 + n, "Offerte <promo@negozio.example>", "Sconti del giorno"), false).unwrap();
        }
        assert_eq!(scegli(&db, &u, &l, ORA).unwrap()[0].uid, 901);
        // What one user reads says nothing about another.
        let b = db.crea_utente("bruno", None).unwrap().unwrap();
        assert_eq!(db.abitudini(&b, [].into_iter()).unwrap().1, (0, 0));
    }
    #[test]
    fn aprire_corregge_e_si_conta_una_volta() {
        let (db, u) = archivio();
        let r = riga(1, "a@b.example", "Ciao");
        assert!(impara(&db, &u, &r, false).unwrap());
        assert!(!impara(&db, &u, &r, false).unwrap());
        assert_eq!(db.abitudini(&u, [].into_iter()).unwrap().1, (0, 1));
        assert!(impara(&db, &u, &r, true).unwrap());
        assert_eq!(db.abitudini(&u, [].into_iter()).unwrap().1, (1, 0));
        // Opened stays opened, even if marked unread again.
        assert!(!impara(&db, &u, &r, false).unwrap() && !impara(&db, &u, &r, true).unwrap());
        // Too recent to say it isn't interesting, or already read elsewhere.
        let (nuova, mut letta, mut vecchia) = (riga(2, "a@b.example", "Due"), riga(3, "a@b.example", "Tre"), riga(4, "a@b.example", "Quattro"));
        (letta.arrivo, letta.seen, vecchia.arrivo) = (1, true, 1);
        impara_ignorati(&db, &u, &[nuova, letta, vecchia], ORA).unwrap();
        assert_eq!(db.abitudini(&u, [].into_iter()).unwrap().1, (1, 1));
    }
    #[test]
    fn all_inizio_le_nuove_e_mai_le_enormi() {
        let (db, u) = archivio();
        let (mut letta, nuova, mut enorme) = (riga(1, "Marta <m@b.example>", "Uno"), riga(2, "Marta <m@b.example>", "Due"), riga(3, "Marta <m@b.example>", "Tre"));
        (letta.seen, enorme.size) = (true, MASSIMO + 1);
        assert_eq!(scegli(&db, &u, &[letta, nuova, enorme], ORA).unwrap().iter().map(|r| r.uid).collect::<Vec<_>>(), [2, 1]);
    }
    #[test]
    fn la_scorta_ha_un_limite() {
        let k = |c: &str, n: u32| -> Quale { (c.into(), "INBOX".into(), "1".into(), n) };
        let mut s = Scorta::default();
        for n in 0..4 { s.metti(k("a", n), vec![1; MEMORIA / 3], None) }
        assert!(!s.ha(&k("a", 0)) && s.ha(&k("a", 3)) && s.peso <= MEMORIA);
        s.metti(k("b", 1), vec![1; 10], Some(5));
        s.togli(|k| k.0 == "a");
        assert_eq!((s.peso, s.ordine.len(), s.prendi(&k("b", 1)).unwrap().1), (10, 1, Some(5)));
    }
}
