use super::{requests::*, *};
use crate::{
    crypto::Keys,
    message::summary,
    rules::{Condition, Where},
};
use std::path::Path;

fn row(n: u32, from: &str, subject: &str, text: &str) -> Summary {
    let mut r = summary(
        format!("From: {from}\r\nSubject: {subject}\r\nMessage-ID: <{n}@x>\r\n\r\n").as_bytes(),
        Some(1000 + n as i64),
        100,
        None,
    );
    (r.account_id, r.folder, r.uid, r.uid_validity, r.snippet) =
        ("c".into(), "INBOX".into(), n, "1".into(), text.into());
    r
}
fn state(s: Choices) -> Status {
    Status::new(s, HashSet::from(["io@example.org".into()]), Learned::default())
}
fn archive() -> (Database, String) {
    let db = Database::open(Path::new(":memory:"), Arc::new(Keys::new(&"k".repeat(40)))).unwrap();
    let u = db.create_user("anna", None).unwrap().unwrap();
    (db, u)
}

#[test]
fn recognizes_common_cases() {
    let (db, u) = archive();
    let s = state(Choices::default());
    for (from, subject, t) in [
        ("luce@energia.example", "La tua bolletta di marzo", "bills"),
        ("hr@ditta.example", "Busta paga di novembre", "payslip"),
        ("hr@ditta.example", "Cedolino disponibile", "payslip"),
        ("no-reply@portale.example", "Nuove offerte di lavoro per te", "work"),
        ("shop@negozio.example", "Il tuo ordine 123 è in consegna", "orders"),
        ("a@mercatino.example", "Nuovo messaggio per bici da corsa", "market"),
        ("info@banca.example", "Bonifico europeo eseguito", "bank"),
        ("a@servizio.example", "Il tuo codice di verifica", "security"),
        ("a@rete.example", "Anna ha commentato la tua foto", "social"),
        ("x@negozio.example", "Black Friday: 50% di sconto", "promo"),
        ("volo@aerei.example", "La tua carta d'imbarco", "travel"),
        ("a@agenda.example", "Promemoria appuntamento di lunedì", "events"),
        ("a@ente.example", "Conciliazione: convocazione udienza", "paperwork"),
        ("ci@codice.example", "Run failed: main", "tech"),
    ] {
        assert_eq!(s.classify(&db, &u, &row(1, from, subject, "")).as_deref(), Some(t), "{subject}");
    }
    assert_eq!(s.classify(&db, &u, &row(1, "marta@example.com", "Cena di sabato", "Ci vediamo alle otto?")), None);
    // One's own messages have no category.
    assert_eq!(s.classify(&db, &u, &row(1, "io@example.org", "La tua bolletta", "")), None);
}
#[test]
fn the_reader_decides() {
    let (db, u) = archive();
    let k = db.keys();
    let r = row(1, "luce@energia.example", "La tua bolletta di marzo", "");
    let mut s = Choices::default();
    s.topics.push(Topic {
        id: "casa".into(),
        name: "Casa".into(),
        rules: vec![Rule {
            id: String::new(),
            all: true,
            conditions: vec![Condition { target: Where::From, words: "@energia.example".into() }],
        }],
        hidden: false,
    });
    // A rule wins over the clues, what was said about the message over the rule.
    assert_eq!(state(s.clone()).classify(&db, &u, &r).as_deref(), Some("casa"));
    s.says(hex(&spam::message_fingerprint(k, &u, &r)), "");
    assert_eq!(state(s.clone()).classify(&db, &u, &r), None);
    assert_eq!(
        state(s.clone()).classify(&db, &u, &row(2, "luce@energia.example", "Altro", "")).as_deref(),
        Some("casa")
    );
    // The sender, and a category deleted afterwards.
    let mut s = Choices::default();
    s.says(hex(&spam::sender(k, &u, &r).unwrap()), "bank");
    assert_eq!(
        state(s.clone()).classify(&db, &u, &row(3, "luce@energia.example", "Ciao", "")).as_deref(),
        Some("bank")
    );
    s.topics.retain(|t| t.id != "bank");
    assert_eq!(state(s.clone()).classify(&db, &u, &r).as_deref(), Some("bills"));
    // Deleting a built-in one doesn't push its messages elsewhere; it can come back.
    s.topics.retain(|t| t.id != "bills");
    assert_eq!(state(s.clone()).classify(&db, &u, &r), None);
    s.topics.push(Topic { id: "mia".into(), name: "Palestra".into(), rules: vec![], hidden: false });
    s.put_back();
    assert_eq!((s.topics.len(), s.topics.last().unwrap().id.as_str()), (DEFAULTS.len() + 1, "mia"));
    assert_eq!(state(s).classify(&db, &u, &row(4, "a@b.example", "Palestra: nuovi orari", "")).as_deref(), Some("mia"));
}
#[test]
fn the_model_learns_from_sure_cases() {
    let (db, u) = archive();
    let mut s = state(Choices::default());
    for n in 0..12 {
        s.learned.model.learn(
            "work",
            &Model::words_of(&row(
                n,
                "Portale <avvisi@portale.example>",
                "Nuova offerta di lavoro",
                "Leggi la proposta per te",
            )),
            1.0,
        );
        s.learned.model.learn(
            "bank",
            &Model::words_of(&row(50 + n, "Cassa <info@cassa.example>", "Bonifico eseguito", "Il movimento")),
            1.0,
        );
        s.learned.model.learn(
            "",
            &Model::words_of(&row(100 + n, "Marta <marta@example.com>", "Ciao", "Ci vediamo domani")),
            0.4,
        );
    }
    // No clue in the words, but the sender always writes about the same thing.
    assert_eq!(
        s.classify(&db, &u, &row(200, "Portale <avvisi@portale.example>", "Leggi la proposta", "")).as_deref(),
        Some("work")
    );
    assert_eq!(s.classify(&db, &u, &row(201, "Marta <marta@example.com>", "Ciao", "Ci vediamo sabato")), None);
    assert_eq!(s.classify(&db, &u, &row(202, "Ugo <ugo@example.net>", "Domanda", "Hai tempo?")), None);
}
#[test]
fn a_few_mails_do_not_attract_others() {
    let (db, u) = archive();
    let mut s = state(Choices::default());
    for n in 0..300 {
        s.assign(
            &db,
            &u,
            &row(
                n,
                &format!("Ditta{n} <a{n}@ditta{n}.example>"),
                &format!("Avviso numero{n}"),
                "Gentile cliente, la informiamo che",
            ),
            None,
        );
    }
    let l: Vec<New> = (300..306)
        .filter_map(|n| {
            s.assign(
                &db,
                &u,
                &row(n, "Luce <info@luce.example>", "La tua bolletta", "Gentile cliente, importo da pagare"),
                None,
            )
        })
        .collect();
    assert!(l.len() == 6 && l.iter().all(|x| x.topic == number(db.keys(), &u, "bills") && x.how == links::HINTS));
    assert_eq!(
        s.classify(&db, &u, &row(400, "Altra <x@altra.example>", "Gentile cliente", "La informiamo che cambia tutto")),
        None
    );
}
#[test]
fn each_message_teaches_only_once() {
    let (db, u) = archive();
    let mut s = state(Choices::default());
    let r = row(1, "Luce <info@luce.example>", "La tua bolletta di marzo", "");
    let x = s.assign(&db, &u, &r, None).unwrap();
    let how_many = |s: &Status| s.learned.model.how_many.iter().sum::<f32>();
    let (before, known) = (how_many(&s), Known { topic: x.topic, how: x.how, seen: false, again: false });
    assert!(s.assign(&db, &u, &r, Some(known)).is_none());
    assert_eq!(s.assign(&db, &u, &r, Some(Known { again: true, ..known })).unwrap().topic, x.topic);
    assert_eq!(how_many(&s), before);
    // Forgetting undoes exactly what was learned.
    let v = s.item(&db, &u, &r);
    s.learn(&v, -1.0);
    assert_eq!(how_many(&s), 0.0);
    // A deleted built-in category keeps its messages to itself, and nobody sees them.
    s.choices.topics.retain(|t| t.id != "bills");
    assert_eq!((s.assign(&db, &u, &r, None).unwrap().topic, s.classify(&db, &u, &r)), (x.topic, None));
}
#[test]
fn a_removed_rule_leaves_no_trace() {
    let (db, u) = archive();
    let mut s = state(Choices::default());
    let r = row(1, "Marta <marta@circolo.example>", "Cena di sabato", "Alle otto da me");
    s.choices.topics.push(Topic {
        id: "mia".into(),
        name: "Amici".into(),
        rules: vec![Rule {
            id: String::new(),
            all: true,
            conditions: vec![Condition { target: Where::From, words: "marta@".into() }],
        }],
        hidden: false,
    });
    let x = s.assign(&db, &u, &r, None).unwrap();
    assert_eq!((x.topic, x.how), (number(db.keys(), &u, "mia"), links::RULE));
    s.choices.topics.last_mut().unwrap().rules.clear();
    let y = s.assign(&db, &u, &r, Some(Known { topic: x.topic, how: x.how, seen: false, again: true })).unwrap();
    assert_eq!((y.topic, y.how), (0, links::NOTHING));
}
#[test]
fn the_memory_is_limited_and_reads_back_the_same() {
    let mut m = Model::default();
    let common = [1, 2, 3];
    for n in 0..5000u32 {
        let mut p = common.to_vec();
        p.extend((0..10).map(|i| 1000 + n * 10 + i));
        m.learn("bank", &p, 1.0);
    }
    assert!(m.words.len() <= MAX_WORDS + MAX_WORDS / 4 && common.iter().all(|p| m.words.contains_key(p)));
    m.learn("mia", &common, 1.0);
    let b: Model = serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
    assert!(b.words == m.words && b.how_many == m.how_many && b.classes == ["bank", "mia"]);
    m.forget("mia");
    assert!(m.words[&1].len() == 1 && m.how_many == [5000.0, 0.0]);
    // Written on disk: it can never change.
    assert_eq!(hash("bolletta"), hash("bolletta"));
    assert_eq!(hash(""), 0xcbf2_9ce4 ^ 0x8422_2325);
}
#[test]
fn suggests_who_writes_often() {
    let (db, u) = archive();
    let mut s = state(Choices::default());
    for n in 0..9 {
        s.assign(&db, &u, &row(n, "a@circolo.example", "Ciao", "Una cosa"), None);
        s.assign(&db, &u, &row(100 + n, "ugo@gmail.com", "Ciao", "Una cosa"), None);
    }
    assert_eq!(s.suggestions(), [json!({"name": "Circolo", "words": "circolo.example", "count": 9})]);
    s.choices.topics.push(Topic {
        id: "c".into(),
        name: "Circolo".into(),
        rules: vec![Rule {
            id: String::new(),
            all: true,
            conditions: vec![Condition { target: Where::From, words: "circolo.example".into() }],
        }],
        hidden: false,
    });
    assert!(s.suggestions().is_empty());
    for n in 0..MAX_ALONE * 3 {
        s.only(&format!("d{n}.example"), true)
    }
    assert!(s.learned.lone.len() <= MAX_ALONE * 2 && s.learned.lone["circolo.example"] == 9);
}
#[test]
fn the_page_marker() {
    let l =
        Link { place: 3, mailbox: String::new(), folder: String::new(), validity: String::new(), uid: 4, arrival: 5 };
    assert_eq!(read_cursor(&cursor_of(&l)), Some((5, 3, 4)));
    assert!(["x", "1:2", "1:2:3:4", "1:2:-3", ""].iter().all(|c| read_cursor(c).is_none()));
}
#[test]
fn domains_are_compared_by_labels() {
    for (d, p, yes) in [
        ("webank.it", "bank", true),
        ("mail.ing.com", "ing.com", true),
        ("booking.com", "ing.com", false),
        ("xbox.com", "x.com", false),
        ("news.shop.example", "news.", true),
        ("gruppohera.it", "hera", true),
        ("cherasco.example", "hera", false),
        ("accounts.google.com", "accounts.google", true),
    ] {
        assert_eq!(in_domain(d, p), yes, "{d} {p}");
    }
    assert!(
        DEFAULTS.iter().all(|s| s.strong.split('|').chain(s.weak.split('|')).all(|p| p.len() >= 3 && fold(p) == p))
    );
}
#[test]
fn the_true_sender_behind_the_forward() {
    assert_eq!(domain(&row(1, "news_at_mail.negozio.example_uno-due-tre@duck.com", "x", "")), "mail.negozio.example");
    assert_eq!(domain(&row(1, "a_b@example.com", "x", "")), "example.com");
}
#[test]
fn they_are_saved_encrypted_and_cleaned() {
    let (db, u) = archive();
    assert!(db.topics(&u).unwrap().is_none());
    let mut s = Choices::default();
    s.on = false;
    for n in 0..MAX_TOLD + 5 {
        s.says(n.to_string(), "bank")
    }
    assert_eq!((s.said.len(), s.said[0].0.as_str()), (MAX_TOLD, "5"));
    db.set_topics(&u, &s).unwrap();
    assert_eq!(db.topics(&u).unwrap(), Some(s));
    assert_eq!(clean_name("  Casa   mia ").unwrap(), "Casa mia");
    assert!(clean_name(" ").is_err() && clean_name(&"a".repeat(41)).is_err());
    assert!(DEFAULTS.iter().all(|x| name_of(x.id).is_some()));
}
