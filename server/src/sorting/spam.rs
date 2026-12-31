//! "Looks like spam": a warning on incoming messages, never a move. Three things count: what the user has already said
//! about that sender, signs of a forged sender and a Bayesian filter learning from their clicks. It only looks at what
//! the list shows (sender, subject, preview). The store holds keyed fingerprints, never words.
use crate::{
    check::{self, Level},
    crypto::Keys,
    db::Database,
    error::Outcome,
    message as msg,
    types::{Category, Row, Summary},
};
use hmac::{Hmac, KeyInit, Mac};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Below these numbers, on both sides, words don't say anything yet.
const ENOUGH: i64 = 10;
/// From here up we warn.
const THRESHOLD: f64 = 3.0;
/// The most telling words of a message: the others only dilute.
const DECISIVE: usize = 15;

pub type Fingerprint = Vec<u8>;
/// Eight bytes are enough to tell words apart; without the server's key there's no going back.
pub(crate) fn fingerprint(k: &Keys, user: &str, what: &str) -> Fingerprint {
    let mut m = Hmac::<sha2::Sha256>::new_from_slice(&k.spam).expect("una chiave di 32 byte va bene");
    m.update(user.as_bytes());
    m.update(&[0]);
    m.update(what.as_bytes());
    m.finalize().into_bytes()[..8].to_vec()
}
/// Which message it is, even after it changed folder.
pub fn message_fingerprint(k: &Keys, u: &str, r: &Summary) -> Fingerprint {
    let from = r.from.first().map_or("", |a| a.address.as_str());
    fingerprint(
        k,
        u,
        &match &r.thread.message_id {
            Some(i) => format!("id:{i}"),
            None => format!("id:{from}\0{}\0{}", r.subject, r.date),
        },
    )
}
pub fn sender(k: &Keys, u: &str, r: &Summary) -> Option<Fingerprint> {
    r.from
        .first()
        .filter(|a| a.address.contains('@'))
        .map(|a| fingerprint(k, u, &format!("da:{}", a.address.to_lowercase())))
}

pub(crate) fn hints(r: &Summary) -> BTreeSet<String> {
    let mut o = BTreeSet::new();
    let words = |s: &str| -> Vec<String> {
        s.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|p| (3..=24).contains(&p.chars().count()) && !p.chars().all(|c| c.is_ascii_digit()))
            .map(str::to_string)
            .collect()
    };
    for p in words(&r.subject) {
        o.insert(format!("o:{p}"));
        o.insert(p);
    }
    // As much text as it has always learned from, however long the preview in the list is: what it already knows must keep matching.
    let text: String = r.snippet.chars().take(180).collect();
    o.extend(words(&text));
    if let Some(a) = r.from.first() {
        for p in words(&a.name) {
            o.insert(format!("n:{p}"));
        }
        o.insert(format!("a:{}", a.address.to_lowercase()));
        if let Some(d) = msg::normal_domain(&a.address) {
            o.insert(format!("t:{}", d.rsplit('.').next().unwrap_or("")));
            o.insert(format!("d:{d}"));
        }
        if a.address.split('@').next().unwrap_or("").chars().filter(char::is_ascii_digit).count() >= 4 {
            o.insert("s:cifre".into());
        }
    }
    o.insert(
        match r.category {
            Category::Person => "c:persona",
            Category::Notification => "c:notifica",
            Category::Newsletter => "c:lista",
        }
        .into(),
    );
    if r.has_attachments {
        o.insert("s:allegati".into());
    }
    let (tall, letters) = (
        r.subject.chars().filter(|c| c.is_uppercase()).count(),
        r.subject.chars().filter(|c| c.is_alphabetic()).count(),
    );
    if letters >= 8 && tall * 10 >= letters * 7 {
        o.insert("s:maiuscole".into());
    }
    if [&r.subject, &text].iter().any(|t| t.contains(['€', '$', '£', '₿'])) {
        o.insert("s:soldi".into());
    }
    if r.subject.contains('!') {
        o.insert("s:esclamativo".into());
    }
    o
}
pub fn words(k: &Keys, u: &str, r: &Summary) -> Vec<Fingerprint> {
    hints(r).iter().map(|p| fingerprint(k, u, p)).collect()
}

/// How much the words lean towards spam (above zero) or good mail.
pub fn resemblance(words: &[Fingerprint], weights: &HashMap<Fingerprint, (i64, i64)>, (spam, good): (i64, i64)) -> f64 {
    if spam < ENOUGH || good < ENOUGH {
        return 0.0;
    }
    let mut l: Vec<f64> = words
        .iter()
        .filter_map(|p| weights.get(p))
        .filter(|(s, b)| s + b > 0)
        .map(|&(s, b)| {
            let (x, y) = (s as f64 / spam as f64, b as f64 / good as f64);
            let n = (s + b) as f64;
            // A word seen only once can't weigh as much as one seen a hundred times.
            let p = (0.5 + n * (x / (x + y))) / (1.0 + n);
            (p / (1.0 - p)).ln()
        })
        .filter(|p| p.abs() > 0.4)
        .collect();
    l.sort_by(|a, b| b.abs().total_cmp(&a.abs()));
    l.truncate(DECISIVE);
    // The words of a message go together: counting them in full would always give certainties.
    (l.iter().sum::<f64>() * 0.5).clamp(-4.0, 4.0)
}
/// Why a message looks like spam, told to the user. Empty: it doesn't.
fn reasons(r: &Summary, resembles: f64) -> Vec<String> {
    let mut l: Vec<(f64, String)> = vec![];
    if let Some(a) = r.from.first()
        && let Some(d) = msg::normal_domain(&a.address)
    {
        if r.forged {
            l.push((
                3.0,
                tr!(
                    "Il controllo del mittente è fallito: probabilmente non arriva da {0}.",
                    idna::domain_to_unicode(&d).0
                ),
            ))
        }
        for (serious, t) in check::deceptions(a, &d, r.reply_to.as_ref()) {
            l.push((if serious == Level::Danger { 3.0 } else { 1.5 }, t))
        }
    }
    // Many genuine messages say it too: it only adds to another sign.
    if !l.is_empty() && check::puts_in_a_hurry(&format!("{}\n{}", r.subject, r.snippet)) {
        l.push((1.5, tr!("Mette fretta su un account, un pagamento o un pacco.")))
    }
    if resembles >= 1.0 {
        l.push((0.0, tr!("Somiglia ai messaggi che hai segnato come spam.")))
    }
    if l.iter().map(|x| x.0).sum::<f64>() + resembles < THRESHOLD {
        return vec![];
    }
    l.into_iter().map(|x| x.1).collect()
}

/// Sets `spam` on the incoming rows that look like it.
pub fn mark(db: &Database, u: &str, l: &mut [Row]) -> Outcome<()> {
    let k = db.keys();
    let mut l: Vec<&mut Row> = l.iter_mut().filter(|r| r.folder == "INBOX" && !r.answered && !r.draft).collect();
    if l.is_empty() || !db.user(u)?.is_some_and(|x| x.preferences.spam_filter) {
        return Ok(());
    }
    let (words, fingerprints, who): (Vec<_>, Vec<_>, Vec<_>) =
        l.iter().map(|r| (words(k, u, r), message_fingerprint(k, u, r), sender(k, u, r))).collect();
    let all: HashSet<&Fingerprint> = words.iter().flatten().collect();
    let (weights, totals) = db.spam_weights(u, all.into_iter())?;
    let told = db.spam_told(u, fingerprints.iter())?;
    let marked = db.spam_senders(u, who.iter().flatten())?;
    let known = db.already_written(u)?;
    for (i, r) in l.iter_mut().enumerate() {
        let is_known = r.from.first().is_some_and(|a| known.contains(&a.address.to_lowercase()));
        let m = match (told.get(&fingerprints[i]), who[i].as_ref().and_then(|c| marked.get(c))) {
            // The user already answered about this message.
            (Some(false), _) => vec![],
            // A forged sender poses precisely as someone you know: trust doesn't apply there.
            _ if is_known && !r.forged => vec![],
            (_, Some(false)) if !r.forged => vec![],
            (_, Some(true)) => vec![tr!("Hai già segnato come spam messaggi di questo mittente.")],
            _ => reasons(r, resemblance(&words[i], &weights, totals)),
        };
        if !m.is_empty() {
            std::sync::Arc::make_mut(r).spam = Some(m)
        }
    }
    Ok(())
}
/// `by_hand`: the user said it about this message, and it applies to the sender too. Otherwise it's just an example, which
/// doesn't change what they said.
pub fn learn<'a>(
    db: &Database,
    u: &str,
    l: impl IntoIterator<Item = &'a Row>,
    spam: bool,
    by_hand: bool,
) -> Outcome<usize> {
    let k = db.keys();
    let mut n = 0;
    for r in l {
        n += usize::from(db.spam_learn(
            u,
            &message_fingerprint(k, u, r),
            &words(k, u, r),
            sender(k, u, r).filter(|_| by_hand).as_ref(),
            spam,
            by_hand,
        )?)
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{crypto::Keys, message::summary};
    use std::{path::Path, sync::Arc};

    fn row(from: &str, subject: &str, preview: &str, other: &str) -> Row {
        let id = crate::crypto::new_id();
        let mut r = summary(
            format!("From: {from}\r\nSubject: {subject}\r\nMessage-ID: <{id}@x>\r\n{other}\r\n").as_bytes(),
            Some(1),
            1,
            None,
        );
        (r.folder, r.snippet) = ("INBOX".into(), preview.into());
        Arc::new(r)
    }
    fn archive() -> (Database, String) {
        let db = Database::open(Path::new(":memory:"), Arc::new(Keys::new(&"k".repeat(40)))).unwrap();
        let u = db.create_user("anna", None).unwrap().unwrap();
        (db, u)
    }
    fn looks_like(db: &Database, u: &str, r: &Row) -> bool {
        let mut l = [r.clone()];
        Arc::make_mut(&mut l[0]).spam = None;
        mark(db, u, &mut l).unwrap();
        l[0].spam.is_some()
    }
    fn train(db: &Database, u: &str) {
        for i in 0..20 {
            learn(
                db,
                u,
                &[row(
                    &format!("Casino <win{i}@premi{i}.example>"),
                    "Hai vinto un bonus esclusivo!",
                    "Ritira subito il tuo premio gratis al casino online",
                    "",
                )],
                true,
                true,
            )
            .unwrap();
            learn(
                db,
                u,
                &[row(
                    &format!("Marta <marta{i}@ditta{i}.example>"),
                    "Riunione di progetto",
                    "Ti mando il verbale della riunione e le date della prossima settimana",
                    "",
                )],
                false,
                false,
            )
            .unwrap();
        }
    }

    #[test]
    fn a_long_preview_does_not_change_the_hints() {
        let r = |t: String| row("Anna <a@example.com>", "Ciao", &t, "");
        let short = "parola ".repeat(25) + "fine!";
        assert_eq!(short.chars().count(), 180);
        assert_eq!(hints(&r(short.clone())), hints(&r(short + " altro denaro 5€")));
    }
    #[test]
    fn learns_and_tells_apart() {
        let (db, u) = archive();
        let (badly, all_good) = (
            row(
                "Bonus <x@nuovo.example>",
                "Il tuo bonus esclusivo ti aspetta",
                "Premio gratis: ritira subito al casino",
                "",
            ),
            row(
                "Luca <l@studio.example>",
                "Verbale della riunione",
                "Ecco le date della prossima settimana per il progetto",
                "",
            ),
        );
        assert!(!looks_like(&db, &u, &badly), "senza esempi non si sa niente");
        train(&db, &u);
        assert!(looks_like(&db, &u, &badly));
        assert!(!looks_like(&db, &u, &all_good));
        assert!(!looks_like(&db, &u, &row("Zoe <z@altro.example>", "Ciao", "Come stai?", "")), "parole mai viste");
        // What one user teaches doesn't apply to another.
        let other = db.create_user("bruno", None).unwrap().unwrap();
        assert!(!looks_like(&db, &other, &badly));
        // Turned off, it keeps quiet.
        let mut p = db.user(&u).unwrap().unwrap().preferences;
        p.spam_filter = false;
        db.save_preferences(&u, &p).unwrap();
        assert!(!looks_like(&db, &u, &badly));
    }
    #[test]
    fn the_last_word_counts() {
        let (db, u) = archive();
        let r = row("Negozio <offerte@negozio.example>", "Sconti", "Tutto a metà prezzo", "");
        let after = row("Negozio <offerte@negozio.example>", "Altri sconti", "Solo oggi", "");
        learn(&db, &u, &[r.clone()], true, true).unwrap();
        assert!(looks_like(&db, &u, &after) && looks_like(&db, &u, &r));
        // An example picked up automatically doesn't contradict the user.
        assert_eq!(learn(&db, &u, &[r.clone()], false, false).unwrap(), 0);
        assert!(looks_like(&db, &u, &after));
        learn(&db, &u, &[r.clone()], false, true).unwrap();
        assert!(!looks_like(&db, &u, &after) && !looks_like(&db, &u, &r));
        assert_eq!(db.spam_counts(&u).unwrap(), (0, 1), "ha cambiato parte, non si conta due volte");
        learn(&db, &u, &[r], false, true).unwrap();
        assert_eq!(db.spam_counts(&u).unwrap(), (0, 1));
        db.spam_forget(&u).unwrap();
        assert_eq!(db.spam_counts(&u).unwrap(), (0, 0));
    }
    #[test]
    fn false_senders() {
        let (db, u) = archive();
        let forged = "Authentication-Results: mx.x.it; dmarc=fail header.from=banca.example\r\n";
        let r = row("Banca <info@banca.example>", "Avviso", "Leggi", forged);
        assert!(looks_like(&db, &u, &r), "basta il controllo fallito");
        assert!(!looks_like(
            &db,
            &u,
            &row(
                "Banca <info@banca.example>",
                "Avviso",
                "Leggi",
                "Authentication-Results: mx.x.it; dmarc=pass header.from=banca.example\r\n"
            )
        ));
        assert!(
            !looks_like(
                &db,
                &u,
                &row("Banca <info@banca.example>", "Avviso", "Leggi", &format!("{forged}List-Id: <l.example>\r\n"))
            ),
            "le liste falliscono senza colpa"
        );
        assert!(looks_like(&db, &u, &row("\"info@banca.it\" <x@offerte.example>", "Avviso", "Leggi", "")));
        assert!(
            !looks_like(&db, &u, &row("PayPal Servizio <x@offerte.example>", "Avviso", "Leggi", "")),
            "un indizio debole da solo non basta"
        );
        assert!(
            looks_like(
                &db,
                &u,
                &row(
                    "PayPal Servizio <x@offerte.example>",
                    "Il tuo account è stato sospeso",
                    "Verifica i tuoi dati",
                    ""
                )
            ),
            "nome finto e fretta insieme"
        );
        assert!(
            !looks_like(
                &db,
                &u,
                &row("Servizio <x@offerte.example>", "Il tuo account è stato sospeso", "Verifica i tuoi dati", "")
            ),
            "la fretta da sola non basta"
        );
        // "Not spam" applies to that message, not to the next forged one.
        learn(&db, &u, &[r.clone()], false, true).unwrap();
        assert!(!looks_like(&db, &u, &r));
        assert!(looks_like(&db, &u, &row("Banca <info@banca.example>", "Altro avviso", "Leggi", forged)));
    }
    #[test]
    fn who_you_know_and_the_other_folders() {
        let (db, u) = archive();
        train(&db, &u);
        let mut r = row("Amico <amico@posta.example>", "Bonus esclusivo", "Premio gratis: ritira subito al casino", "");
        assert!(looks_like(&db, &u, &r));
        db.remember_recipients(&u, &r.from).unwrap();
        assert!(!looks_like(&db, &u, &r));
        r = row("X <x@posta.example>", "Bonus esclusivo", "Premio gratis: ritira subito al casino", "");
        for f in ["Junk", "Archivio"] {
            Arc::make_mut(&mut r).folder = f.into();
            assert!(!looks_like(&db, &u, &r))
        }
    }
}
