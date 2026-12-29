use super::{*, requests::*};
use crate::{crypto::Chiavi, message::riepilogo, rules::{Condizione, Dove}};
use std::path::Path;

fn riga(n: u32, da: &str, oggetto: &str, testo: &str) -> Riepilogo {
    let mut r = riepilogo(format!("From: {da}\r\nSubject: {oggetto}\r\nMessage-ID: <{n}@x>\r\n\r\n").as_bytes(), Some(1000 + n as i64), 100, None);
    (r.account_id, r.folder, r.uid, r.uid_validity, r.snippet) = ("c".into(), "INBOX".into(), n, "1".into(), testo.into());
    r
}
fn stato(s: Scelte) -> Stato { Stato::nuovo(s, HashSet::from(["io@example.org".into()]), Appreso::default()) }
fn archivio() -> (Archivio, String) {
    let db = Archivio::apri(Path::new(":memory:"), Arc::new(Chiavi::nuove(&"k".repeat(40)))).unwrap();
    let u = db.crea_utente("anna", None).unwrap().unwrap();
    (db, u)
}

#[test]
fn riconosce_i_casi_comuni() {
    let (db, u) = archivio();
    let s = stato(Scelte::default());
    for (da, oggetto, t) in [
        ("luce@energia.example", "La tua bolletta di marzo", "bills"), ("hr@ditta.example", "Busta paga di novembre", "payslip"), ("hr@ditta.example", "Cedolino disponibile", "payslip"),
        ("no-reply@portale.example", "Nuove offerte di lavoro per te", "work"), ("shop@negozio.example", "Il tuo ordine 123 è in consegna", "orders"),
        ("a@mercatino.example", "Nuovo messaggio per bici da corsa", "market"), ("info@banca.example", "Bonifico europeo eseguito", "bank"), ("a@servizio.example", "Il tuo codice di verifica", "security"),
        ("a@rete.example", "Anna ha commentato la tua foto", "social"), ("x@negozio.example", "Black Friday: 50% di sconto", "promo"), ("volo@aerei.example", "La tua carta d'imbarco", "travel"),
        ("a@agenda.example", "Promemoria appuntamento di lunedì", "events"), ("a@ente.example", "Conciliazione: convocazione udienza", "paperwork"), ("ci@codice.example", "Run failed: main", "tech"),
    ] { assert_eq!(s.classifica(&db, &u, &riga(1, da, oggetto, "")).as_deref(), Some(t), "{oggetto}"); }
    assert_eq!(s.classifica(&db, &u, &riga(1, "marta@example.com", "Cena di sabato", "Ci vediamo alle otto?")), None);
    // One's own messages have no category.
    assert_eq!(s.classifica(&db, &u, &riga(1, "io@example.org", "La tua bolletta", "")), None);
}
#[test]
fn comanda_chi_legge() {
    let (db, u) = archivio();
    let k = db.chiavi();
    let r = riga(1, "luce@energia.example", "La tua bolletta di marzo", "");
    let mut s = Scelte::default();
    s.topics.push(Argomento { id: "casa".into(), name: "Casa".into(), rules: vec![Regola { id: String::new(), all: true, conditions: vec![Condizione { dove: Dove::From, words: "@energia.example".into() }] }], hidden: false });
    // A rule wins over the clues, what was said about the message over the rule.
    assert_eq!(stato(s.clone()).classifica(&db, &u, &r).as_deref(), Some("casa"));
    s.dice(esa(&spam::quale(k, &u, &r)), "");
    assert_eq!(stato(s.clone()).classifica(&db, &u, &r), None);
    assert_eq!(stato(s.clone()).classifica(&db, &u, &riga(2, "luce@energia.example", "Altro", "")).as_deref(), Some("casa"));
    // The sender, and a category deleted afterwards.
    let mut s = Scelte::default();
    s.dice(esa(&spam::mittente(k, &u, &r).unwrap()), "bank");
    assert_eq!(stato(s.clone()).classifica(&db, &u, &riga(3, "luce@energia.example", "Ciao", "")).as_deref(), Some("bank"));
    s.topics.retain(|t| t.id != "bank");
    assert_eq!(stato(s.clone()).classifica(&db, &u, &r).as_deref(), Some("bills"));
    // Deleting a built-in one doesn't push its messages elsewhere; it can come back.
    s.topics.retain(|t| t.id != "bills");
    assert_eq!(stato(s.clone()).classifica(&db, &u, &r), None);
    s.topics.push(Argomento { id: "mia".into(), name: "Palestra".into(), rules: vec![], hidden: false });
    s.rimetti();
    assert_eq!((s.topics.len(), s.topics.last().unwrap().id.as_str()), (SERIE.len() + 1, "mia"));
    assert_eq!(stato(s).classifica(&db, &u, &riga(4, "a@b.example", "Palestra: nuovi orari", "")).as_deref(), Some("mia"));
}
#[test]
fn il_modello_impara_dai_casi_sicuri() {
    let (db, u) = archivio();
    let mut s = stato(Scelte::default());
    for n in 0..12 {
        s.appreso.modello.impara("work", &Modello::parole_di(&riga(n, "Portale <avvisi@portale.example>", "Nuova offerta di lavoro", "Leggi la proposta per te")), 1.0);
        s.appreso.modello.impara("bank", &Modello::parole_di(&riga(50 + n, "Cassa <info@cassa.example>", "Bonifico eseguito", "Il movimento")), 1.0);
        s.appreso.modello.impara("", &Modello::parole_di(&riga(100 + n, "Marta <marta@example.com>", "Ciao", "Ci vediamo domani")), 0.4);
    }
    // No clue in the words, but the sender always writes about the same thing.
    assert_eq!(s.classifica(&db, &u, &riga(200, "Portale <avvisi@portale.example>", "Leggi la proposta", "")).as_deref(), Some("work"));
    assert_eq!(s.classifica(&db, &u, &riga(201, "Marta <marta@example.com>", "Ciao", "Ci vediamo sabato")), None);
    assert_eq!(s.classifica(&db, &u, &riga(202, "Ugo <ugo@example.net>", "Domanda", "Hai tempo?")), None);
}
#[test]
fn poche_mail_non_ne_attirano_altre() {
    let (db, u) = archivio();
    let mut s = stato(Scelte::default());
    for n in 0..300 { s.lega(&db, &u, &riga(n, &format!("Ditta{n} <a{n}@ditta{n}.example>"), &format!("Avviso numero{n}"), "Gentile cliente, la informiamo che"), None); }
    let l: Vec<Nuovo> = (300..306).filter_map(|n| s.lega(&db, &u, &riga(n, "Luce <info@luce.example>", "La tua bolletta", "Gentile cliente, importo da pagare"), None)).collect();
    assert!(l.len() == 6 && l.iter().all(|x| x.topic == numero(db.chiavi(), &u, "bills") && x.come == links::INDIZI));
    assert_eq!(s.classifica(&db, &u, &riga(400, "Altra <x@altra.example>", "Gentile cliente", "La informiamo che cambia tutto")), None);
}
#[test]
fn ogni_messaggio_insegna_una_volta_sola() {
    let (db, u) = archivio();
    let mut s = stato(Scelte::default());
    let r = riga(1, "Luce <info@luce.example>", "La tua bolletta di marzo", "");
    let x = s.lega(&db, &u, &r, None).unwrap();
    let quanti = |s: &Stato| s.appreso.modello.quanti.iter().sum::<f32>();
    let (prima, noto) = (quanti(&s), Noto { topic: x.topic, come: x.come, letto: false, ancora: false });
    assert!(s.lega(&db, &u, &r, Some(noto)).is_none());
    assert_eq!(s.lega(&db, &u, &r, Some(Noto { ancora: true, ..noto })).unwrap().topic, x.topic);
    assert_eq!(quanti(&s), prima);
    // Forgetting undoes exactly what was learned.
    let v = s.voce(&db, &u, &r);
    s.impara(&v, -1.0);
    assert_eq!(quanti(&s), 0.0);
    // A deleted built-in category keeps its messages to itself, and nobody sees them.
    s.scelte.topics.retain(|t| t.id != "bills");
    assert_eq!((s.lega(&db, &u, &r, None).unwrap().topic, s.classifica(&db, &u, &r)), (x.topic, None));
}
#[test]
fn una_regola_tolta_non_lascia_traccia() {
    let (db, u) = archivio();
    let mut s = stato(Scelte::default());
    let r = riga(1, "Marta <marta@circolo.example>", "Cena di sabato", "Alle otto da me");
    s.scelte.topics.push(Argomento { id: "mia".into(), name: "Amici".into(), rules: vec![Regola { id: String::new(), all: true, conditions: vec![Condizione { dove: Dove::From, words: "marta@".into() }] }], hidden: false });
    let x = s.lega(&db, &u, &r, None).unwrap();
    assert_eq!((x.topic, x.come), (numero(db.chiavi(), &u, "mia"), links::REGOLA));
    s.scelte.topics.last_mut().unwrap().rules.clear();
    let y = s.lega(&db, &u, &r, Some(Noto { topic: x.topic, come: x.come, letto: false, ancora: true })).unwrap();
    assert_eq!((y.topic, y.come), (0, links::NIENTE));
}
#[test]
fn la_memoria_ha_un_limite_e_si_rilegge_uguale() {
    let mut m = Modello::default();
    let comuni = [1, 2, 3];
    for n in 0..5000u32 { let mut p = comuni.to_vec(); p.extend((0..10).map(|i| 1000 + n * 10 + i)); m.impara("bank", &p, 1.0); }
    assert!(m.parole.len() <= MAX_PAROLE + MAX_PAROLE / 4 && comuni.iter().all(|p| m.parole.contains_key(p)));
    m.impara("mia", &comuni, 1.0);
    let b: Modello = serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
    assert!(b.parole == m.parole && b.quanti == m.quanti && b.classi == ["bank", "mia"]);
    m.dimentica("mia");
    assert!(m.parole[&1].len() == 1 && m.quanti == [5000.0, 0.0]);
    // Written on disk: it can never change.
    assert_eq!(conta("bolletta"), conta("bolletta"));
    assert_eq!(conta(""), 0xcbf2_9ce4 ^ 0x8422_2325);
}
#[test]
fn propone_chi_scrive_spesso() {
    let (db, u) = archivio();
    let mut s = stato(Scelte::default());
    for n in 0..9 { s.lega(&db, &u, &riga(n, "a@circolo.example", "Ciao", "Una cosa"), None); s.lega(&db, &u, &riga(100 + n, "ugo@gmail.com", "Ciao", "Una cosa"), None); }
    assert_eq!(s.proposte(), [json!({"name": "Circolo", "words": "circolo.example", "count": 9})]);
    s.scelte.topics.push(Argomento { id: "c".into(), name: "Circolo".into(), rules: vec![Regola { id: String::new(), all: true, conditions: vec![Condizione { dove: Dove::From, words: "circolo.example".into() }] }], hidden: false });
    assert!(s.proposte().is_empty());
    for n in 0..MAX_SOLI * 3 { s.solo(&format!("d{n}.example"), true) }
    assert!(s.appreso.soli.len() <= MAX_SOLI * 2 && s.appreso.soli["circolo.example"] == 9);
}
#[test]
fn il_segno_della_pagina() {
    let l = Legame { luogo: 3, casella: String::new(), cartella: String::new(), validita: String::new(), uid: 4, arrivo: 5 };
    assert_eq!(leggi_cursore(&cursore_di(&l)), Some((5, 3, 4)));
    assert!(["x", "1:2", "1:2:3:4", "1:2:-3", ""].iter().all(|c| leggi_cursore(c).is_none()));
}
#[test]
fn i_domini_si_confrontano_a_pezzi() {
    for (d, p, si) in [("webank.it", "bank", true), ("mail.ing.com", "ing.com", true), ("booking.com", "ing.com", false), ("xbox.com", "x.com", false), ("news.shop.example", "news.", true), ("gruppohera.it", "hera", true), ("cherasco.example", "hera", false), ("accounts.google.com", "accounts.google", true)] {
        assert_eq!(nel_dominio(d, p), si, "{d} {p}");
    }
    assert!(SERIE.iter().all(|s| s.forti.split('|').chain(s.deboli.split('|')).all(|p| p.len() >= 3 && piana(p) == p)));
}
#[test]
fn il_mittente_vero_dietro_l_inoltro() {
    assert_eq!(dominio(&riga(1, "news_at_mail.negozio.example_uno-due-tre@duck.com", "x", "")), "mail.negozio.example");
    assert_eq!(dominio(&riga(1, "a_b@example.com", "x", "")), "example.com");
}
#[test]
fn si_salvano_cifrate_e_si_puliscono() {
    let (db, u) = archivio();
    assert!(db.argomenti(&u).unwrap().is_none());
    let mut s = Scelte::default();
    s.on = false;
    for n in 0..MAX_DETTI + 5 { s.dice(n.to_string(), "bank") }
    assert_eq!((s.said.len(), s.said[0].0.as_str()), (MAX_DETTI, "5"));
    db.imposta_argomenti(&u, &s).unwrap();
    assert_eq!(db.argomenti(&u).unwrap(), Some(s));
    assert_eq!(nome_pulito("  Casa   mia ").unwrap(), "Casa mia");
    assert!(nome_pulito(" ").is_err() && nome_pulito(&"a".repeat(41)).is_err());
    assert!(SERIE.iter().all(|x| nome_di(x.id).is_some()));
}
