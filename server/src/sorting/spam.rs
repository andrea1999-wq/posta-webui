//! "Looks like spam": a warning on incoming messages, never a move. Three things count: what the user has already said
//! about that sender, signs of a forged sender and a Bayesian filter learning from their clicks. It only looks at what
//! the list shows (sender, subject, preview). The store holds keyed fingerprints, never words.
use crate::{crypto::Chiavi, check::{self, Livello}, db::Archivio, error::Esito, message as msg, types::{Categoria, Riepilogo}};
use hmac::{Hmac, KeyInit, Mac};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Below these numbers, on both sides, words don't say anything yet.
const ABBASTANZA: i64 = 10;
/// From here up we warn.
const SOGLIA: f64 = 3.0;
/// The most telling words of a message: the others only dilute.
const DECISIVE: usize = 15;

pub type Impronta = Vec<u8>;
/// Eight bytes are enough to tell words apart; without the server's key there's no going back.
pub(crate) fn impronta(k: &Chiavi, utente: &str, cosa: &str) -> Impronta {
    let mut m = Hmac::<sha2::Sha256>::new_from_slice(&k.spam).expect("una chiave di 32 byte va bene");
    m.update(utente.as_bytes());
    m.update(&[0]);
    m.update(cosa.as_bytes());
    m.finalize().into_bytes()[..8].to_vec()
}
/// Which message it is, even after it changed folder.
pub fn quale(k: &Chiavi, u: &str, r: &Riepilogo) -> Impronta {
    let da = r.from.first().map_or("", |a| a.address.as_str());
    impronta(k, u, &match &r.filo.message_id { Some(i) => format!("id:{i}"), None => format!("id:{da}\0{}\0{}", r.subject, r.date) })
}
pub fn mittente(k: &Chiavi, u: &str, r: &Riepilogo) -> Option<Impronta> { r.from.first().filter(|a| a.address.contains('@')).map(|a| impronta(k, u, &format!("da:{}", a.address.to_lowercase()))) }

pub(crate) fn indizi(r: &Riepilogo) -> BTreeSet<String> {
    let mut o = BTreeSet::new();
    let parole = |s: &str| -> Vec<String> { s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|p| (3..=24).contains(&p.chars().count()) && !p.chars().all(|c| c.is_ascii_digit())).map(str::to_string).collect() };
    for p in parole(&r.subject) { o.insert(format!("o:{p}")); o.insert(p); }
    // As much text as it has always learned from, however long the preview in the list is: what it already knows must keep matching.
    let testo: String = r.snippet.chars().take(180).collect();
    o.extend(parole(&testo));
    if let Some(a) = r.from.first() {
        for p in parole(&a.name) { o.insert(format!("n:{p}")); }
        o.insert(format!("a:{}", a.address.to_lowercase()));
        if let Some(d) = msg::norma_dominio(&a.address) { o.insert(format!("t:{}", d.rsplit('.').next().unwrap_or(""))); o.insert(format!("d:{d}")); }
        if a.address.split('@').next().unwrap_or("").chars().filter(char::is_ascii_digit).count() >= 4 { o.insert("s:cifre".into()); }
    }
    o.insert(match r.category { Categoria::Person => "c:persona", Categoria::Notification => "c:notifica", Categoria::Newsletter => "c:lista" }.into());
    if r.has_attachments { o.insert("s:allegati".into()); }
    let (alte, lettere) = (r.subject.chars().filter(|c| c.is_uppercase()).count(), r.subject.chars().filter(|c| c.is_alphabetic()).count());
    if lettere >= 8 && alte * 10 >= lettere * 7 { o.insert("s:maiuscole".into()); }
    if [&r.subject, &testo].iter().any(|t| t.contains(['€', '$', '£', '₿'])) { o.insert("s:soldi".into()); }
    if r.subject.contains('!') { o.insert("s:esclamativo".into()); }
    o
}
pub fn parole(k: &Chiavi, u: &str, r: &Riepilogo) -> Vec<Impronta> { indizi(r).iter().map(|p| impronta(k, u, p)).collect() }

/// How much the words lean towards spam (above zero) or good mail.
pub fn somiglianza(parole: &[Impronta], pesi: &HashMap<Impronta, (i64, i64)>, (spam, buoni): (i64, i64)) -> f64 {
    if spam < ABBASTANZA || buoni < ABBASTANZA { return 0.0 }
    let mut l: Vec<f64> = parole.iter().filter_map(|p| pesi.get(p)).filter(|(s, b)| s + b > 0).map(|&(s, b)| {
        let (x, y) = (s as f64 / spam as f64, b as f64 / buoni as f64);
        let n = (s + b) as f64;
        // A word seen only once can't weigh as much as one seen a hundred times.
        let p = (0.5 + n * (x / (x + y))) / (1.0 + n);
        (p / (1.0 - p)).ln()
    }).filter(|p| p.abs() > 0.4).collect();
    l.sort_by(|a, b| b.abs().total_cmp(&a.abs()));
    l.truncate(DECISIVE);
    // The words of a message go together: counting them in full would always give certainties.
    (l.iter().sum::<f64>() * 0.5).clamp(-4.0, 4.0)
}
/// Why a message looks like spam, told to the user. Empty: it doesn't.
fn motivi(r: &Riepilogo, somiglia: f64) -> Vec<String> {
    let mut l: Vec<(f64, String)> = vec![];
    if let Some(a) = r.from.first() && let Some(d) = msg::norma_dominio(&a.address) {
        if r.falso { l.push((3.0, tr!("Il controllo del mittente è fallito: probabilmente non arriva da {0}.", idna::domain_to_unicode(&d).0))) }
        for (grave, t) in check::inganni(a, &d, r.rispondi_a.as_ref()) { l.push((if grave == Livello::Danger { 3.0 } else { 1.5 }, t)) }
    }
    // Many genuine messages say it too: it only adds to another sign.
    if !l.is_empty() && check::mette_fretta(&format!("{}\n{}", r.subject, r.snippet)) { l.push((1.5, tr!("Mette fretta su un account, un pagamento o un pacco."))) }
    if somiglia >= 1.0 { l.push((0.0, tr!("Somiglia ai messaggi che hai segnato come spam."))) }
    if l.iter().map(|x| x.0).sum::<f64>() + somiglia < SOGLIA { return vec![] }
    l.into_iter().map(|x| x.1).collect()
}

/// Sets `spam` on the incoming rows that look like it.
pub fn segna(db: &Archivio, u: &str, l: &mut [Riepilogo]) -> Esito<()> {
    let k = db.chiavi();
    let mut l: Vec<&mut Riepilogo> = l.iter_mut().filter(|r| r.folder == "INBOX" && !r.answered && !r.draft).collect();
    if l.is_empty() || !db.utente(u)?.is_some_and(|x| x.preferenze.spam_filter) { return Ok(()) }
    let (parole, quali, chi): (Vec<_>, Vec<_>, Vec<_>) = l.iter().map(|r| (parole(k, u, r), quale(k, u, r), mittente(k, u, r))).collect();
    let tutte: HashSet<&Impronta> = parole.iter().flatten().collect();
    let (pesi, totali) = db.spam_pesi(u, tutte.into_iter())?;
    let detti = db.spam_detti(u, quali.iter())?;
    let segnati = db.spam_mittenti(u, chi.iter().flatten())?;
    let conosciuti = db.gia_scritti(u)?;
    for (i, r) in l.iter_mut().enumerate() {
        let conosciuto = r.from.first().is_some_and(|a| conosciuti.contains(&a.address.to_lowercase()));
        let m = match (detti.get(&quali[i]), chi[i].as_ref().and_then(|c| segnati.get(c))) {
            // The user already answered about this message.
            (Some(false), _) => vec![],
            // A forged sender poses precisely as someone you know: trust doesn't apply there.
            _ if conosciuto && !r.falso => vec![],
            (_, Some(false)) if !r.falso => vec![],
            (_, Some(true)) => vec![tr!("Hai già segnato come spam messaggi di questo mittente.")],
            _ => motivi(r, somiglianza(&parole[i], &pesi, totali)),
        };
        if !m.is_empty() { r.spam = Some(m) }
    }
    Ok(())
}
/// `di_mano`: the user said it about this message, and it applies to the sender too. Otherwise it's just an example, which
/// doesn't change what they said.
pub fn impara<'a>(db: &Archivio, u: &str, l: impl IntoIterator<Item = &'a Riepilogo>, spam: bool, di_mano: bool) -> Esito<usize> {
    let k = db.chiavi();
    let mut n = 0;
    for r in l { n += usize::from(db.spam_impara(u, &quale(k, u, r), &parole(k, u, r), mittente(k, u, r).filter(|_| di_mano).as_ref(), spam, di_mano)?) }
    Ok(n)
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::{crypto::Chiavi, message::riepilogo};
    use std::{path::Path, sync::Arc};

    fn riga(da: &str, oggetto: &str, anteprima: &str, altro: &str) -> Riepilogo {
        let id = crate::crypto::nuovo_id();
        let mut r = riepilogo(format!("From: {da}\r\nSubject: {oggetto}\r\nMessage-ID: <{id}@x>\r\n{altro}\r\n").as_bytes(), Some(1), 1, None);
        (r.folder, r.snippet) = ("INBOX".into(), anteprima.into());
        r
    }
    fn archivio() -> (Archivio, String) {
        let db = Archivio::apri(Path::new(":memory:"), Arc::new(Chiavi::nuove(&"k".repeat(40)))).unwrap();
        let u = db.crea_utente("anna", None).unwrap().unwrap();
        (db, u)
    }
    fn sembra(db: &Archivio, u: &str, r: &Riepilogo) -> bool { let mut l = [r.clone()]; l[0].spam = None; segna(db, u, &mut l).unwrap(); l[0].spam.is_some() }
    fn addestra(db: &Archivio, u: &str) {
        for i in 0..20 {
            impara(db, u, &[riga(&format!("Casino <win{i}@premi{i}.example>"), "Hai vinto un bonus esclusivo!", "Ritira subito il tuo premio gratis al casino online", "")], true, true).unwrap();
            impara(db, u, &[riga(&format!("Marta <marta{i}@ditta{i}.example>"), "Riunione di progetto", "Ti mando il verbale della riunione e le date della prossima settimana", "")], false, false).unwrap();
        }
    }

    #[test]
    fn l_anteprima_lunga_non_cambia_gli_indizi() {
        let r = |t: String| riga("Anna <a@example.com>", "Ciao", &t, "");
        let corta = "parola ".repeat(25) + "fine!";
        assert_eq!(corta.chars().count(), 180);
        assert_eq!(indizi(&r(corta.clone())), indizi(&r(corta + " altro denaro 5€")));
    }
    #[test]
    fn impara_e_distingue() {
        let (db, u) = archivio();
        let (male, bene) = (riga("Bonus <x@nuovo.example>", "Il tuo bonus esclusivo ti aspetta", "Premio gratis: ritira subito al casino", ""), riga("Luca <l@studio.example>", "Verbale della riunione", "Ecco le date della prossima settimana per il progetto", ""));
        assert!(!sembra(&db, &u, &male), "senza esempi non si sa niente");
        addestra(&db, &u);
        assert!(sembra(&db, &u, &male));
        assert!(!sembra(&db, &u, &bene));
        assert!(!sembra(&db, &u, &riga("Zoe <z@altro.example>", "Ciao", "Come stai?", "")), "parole mai viste");
        // What one user teaches doesn't apply to another.
        let altro = db.crea_utente("bruno", None).unwrap().unwrap();
        assert!(!sembra(&db, &altro, &male));
        // Turned off, it keeps quiet.
        let mut p = db.utente(&u).unwrap().unwrap().preferenze;
        p.spam_filter = false;
        db.salva_preferenze(&u, &p).unwrap();
        assert!(!sembra(&db, &u, &male));
    }
    #[test]
    fn vale_l_ultima_parola() {
        let (db, u) = archivio();
        let r = riga("Negozio <offerte@negozio.example>", "Sconti", "Tutto a metà prezzo", "");
        let dopo = riga("Negozio <offerte@negozio.example>", "Altri sconti", "Solo oggi", "");
        impara(&db, &u, &[r.clone()], true, true).unwrap();
        assert!(sembra(&db, &u, &dopo) && sembra(&db, &u, &r));
        // An example picked up automatically doesn't contradict the user.
        assert_eq!(impara(&db, &u, &[r.clone()], false, false).unwrap(), 0);
        assert!(sembra(&db, &u, &dopo));
        impara(&db, &u, &[r.clone()], false, true).unwrap();
        assert!(!sembra(&db, &u, &dopo) && !sembra(&db, &u, &r));
        assert_eq!(db.spam_quanti(&u).unwrap(), (0, 1), "ha cambiato parte, non si conta due volte");
        impara(&db, &u, &[r], false, true).unwrap();
        assert_eq!(db.spam_quanti(&u).unwrap(), (0, 1));
        db.spam_dimentica(&u).unwrap();
        assert_eq!(db.spam_quanti(&u).unwrap(), (0, 0));
    }
    #[test]
    fn mittenti_falsi() {
        let (db, u) = archivio();
        let falso = "Authentication-Results: mx.x.it; dmarc=fail header.from=banca.example\r\n";
        let r = riga("Banca <info@banca.example>", "Avviso", "Leggi", falso);
        assert!(sembra(&db, &u, &r), "basta il controllo fallito");
        assert!(!sembra(&db, &u, &riga("Banca <info@banca.example>", "Avviso", "Leggi", "Authentication-Results: mx.x.it; dmarc=pass header.from=banca.example\r\n")));
        assert!(!sembra(&db, &u, &riga("Banca <info@banca.example>", "Avviso", "Leggi", &format!("{falso}List-Id: <l.example>\r\n"))), "le liste falliscono senza colpa");
        assert!(sembra(&db, &u, &riga("\"info@banca.it\" <x@offerte.example>", "Avviso", "Leggi", "")));
        assert!(!sembra(&db, &u, &riga("PayPal Servizio <x@offerte.example>", "Avviso", "Leggi", "")), "un indizio debole da solo non basta");
        assert!(sembra(&db, &u, &riga("PayPal Servizio <x@offerte.example>", "Il tuo account è stato sospeso", "Verifica i tuoi dati", "")), "nome finto e fretta insieme");
        assert!(!sembra(&db, &u, &riga("Servizio <x@offerte.example>", "Il tuo account è stato sospeso", "Verifica i tuoi dati", "")), "la fretta da sola non basta");
        // "Not spam" applies to that message, not to the next forged one.
        impara(&db, &u, &[r.clone()], false, true).unwrap();
        assert!(!sembra(&db, &u, &r));
        assert!(sembra(&db, &u, &riga("Banca <info@banca.example>", "Altro avviso", "Leggi", falso)));
    }
    #[test]
    fn chi_conosci_e_le_altre_cartelle() {
        let (db, u) = archivio();
        addestra(&db, &u);
        let mut r = riga("Amico <amico@posta.example>", "Bonus esclusivo", "Premio gratis: ritira subito al casino", "");
        assert!(sembra(&db, &u, &r));
        db.ricorda_destinatari(&u, &r.from).unwrap();
        assert!(!sembra(&db, &u, &r));
        r = riga("X <x@posta.example>", "Bonus esclusivo", "Premio gratis: ritira subito al casino", "");
        for f in ["Junk", "Archivio"] { r.folder = f.into(); assert!(!sembra(&db, &u, &r)) }
    }
}
