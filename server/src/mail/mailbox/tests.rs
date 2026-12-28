use super::*;
fn p(s: usize, l: &[(u32, i64)], esaurita: bool) -> Pagina { Pagina { s, validita: "1".into(), voci: l.iter().map(|&(uid, arrivo)| Voce { s, uid, arrivo, flag: HashSet::new() }).collect(), esaurita, azzerata: false } }
#[test]
fn due_archivi_uno_solo_e_speciale() {
    let v = |p: &str, a: &[&str]| VoceLista { path: p.into(), delim: "/".into(), attr: a.iter().map(|x| x.to_string()).collect(), non_letti: None, totale: None };
    let l = [v("INBOX", &[]), v("Archivio", &[]), v("Archive", &["\\archive"]), v("Bozze", &[]), v("Drafts", &[])];
    assert_eq!(l.iter().map(|x| uso_di(&l, x)).collect::<Vec<_>>(), [Some(Uso::Inbox), None, Some(Uso::Archive), Some(Uso::Drafts), None]);
}
#[test]
fn spam_e_cestino() {
    let v = |p: &str, a: &[&str]| VoceLista { path: p.into(), delim: "/".into(), attr: a.iter().map(|x| x.to_string()).collect(), non_letti: None, totale: None };
    let l = [v("INBOX", &[]), v("Roba", &["\\junk"]), v("INBOX/Spam", &[]), v("Trash", &[]), v("Trash/Vecchi", &[]), v("Trashy", &[]), v("Lavoro", &[])];
    for p in ["Roba", "INBOX/Spam", "Trash", "Trash/Vecchi"] { assert_eq!(sospetta(&l, p), Some(true), "{p}") }
    for p in ["INBOX", "Trashy", "Lavoro"] { assert_eq!(sospetta(&l, p), Some(false), "{p}") }
    assert_eq!(sospetta(&l, "Ignota"), None);
}
#[test]
fn dove_cercare_le_stelle() {
    let v = |p: &str, a: &[&str]| VoceLista { path: p.into(), delim: "/".into(), attr: a.iter().map(|x| x.to_string()).collect(), non_letti: None, totale: None };
    let l = [v("INBOX", &[]), v("Lavoro", &[]), v("Trash", &[]), v("Trash/Vecchi", &[]), v("Junk", &["\\junk"]), v("Drafts", &[]), v("Sent", &[])];
    assert_eq!(con_stelle(&l), ["INBOX", "Sent", "Lavoro"]);
    // Gmail: labels would repeat the same messages.
    let g = [v("INBOX", &[]), v("Viaggi", &[]), v("[Gmail]/Tutti i messaggi", &["\\all"]), v("[Gmail]/Speciali", &["\\flagged"]), v("[Gmail]/Cestino", &["\\trash"])];
    assert_eq!(con_stelle(&g), ["INBOX", "[Gmail]/Tutti i messaggi"]);
}
#[test]
fn unione() {
    let s = [Sorgente::nuova("a", "INBOX"), Sorgente::nuova("b", "INBOX")];
    let (v, c, altro) = fondi(vec![p(0, &[(9, 90), (8, 50)], true), p(1, &[(5, 70), (4, 60)], false)], &s, 3, &Cursore::new());
    assert_eq!(v.iter().map(|v| (v.s, v.uid)).collect::<Vec<_>>(), [(0, 9), (1, 5), (1, 4)]);
    assert_eq!((c["a\0INBOX"].before_uid, c["b\0INBOX"].before_uid, altro), (9, 4, true));
    let (_, c, altro) = fondi(vec![p(0, &[(8, 50)], true), p(1, &[], true)], &s, 3, &c);
    assert!(!altro && c["a\0INBOX"].done && c["b\0INBOX"].before_uid == 4);
    assert_eq!(leggi_cursore(Some(&scrivi_cursore(&c)))["a\0INBOX"].before_uid, 8);
    assert!(leggi_cursore(Some("!!")).is_empty());
}
#[test]
fn fili() {
    let f = Filo { message_id: Some("<c@x>".into()), in_reply_to: Some("<b@x>".into()), references: vec!["<a@x>".into(), "<b@x>".into()] };
    assert_eq!(termini(&f), [(Campo::Riferimenti, "<a@x>".into()), (Campo::Id, "<a@x>".into()), (Campo::Risposta, "<c@x>".into()), (Campo::Id, "<b@x>".into())]);
    assert!(termini(&Filo { message_id: Some("<a b>".into()), ..Default::default() }).is_empty());
}
