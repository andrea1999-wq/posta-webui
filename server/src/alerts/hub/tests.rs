use super::*;
fn casella() -> Account { let s = Server { host: "x".into(), port: 1, tls: Tls::None, user: String::new(), password: String::new(), oauth: None }; Account { id: "c".into(), name: "Lavoro".into(), display_name: String::new(), email: "a@b.it".into(), color: String::new(), imap: s.clone(), smtp: s, append_sent: true, oauth: None } }
fn n(uid: u32) -> Novita { Novita { uid: Some(uid), validita: "7".into(), da: Some(Indirizzo { name: "Anna".into(), address: "anna@x.it".into() }), oggetto: "Segreto".into(), anteprima: String::new(), codice: None } }
#[test]
fn la_notifica_minima_non_rivela_nulla() {
    let v = notifica(&casella(), &[n(3)], false, false).to_string();
    assert!(!v.contains("Anna") && !v.contains("Segreto") && v.contains("/?open=c.7.3"), "{v}");
    assert!(!notifica(&casella(), &[n(3), n(2)], false, false).to_string().contains("Anna"));
    assert!(!notifica(&casella(), &[n(3)], false, true).to_string().contains("Segreto"));
    assert_eq!(notifica(&casella(), &[n(3)], true, false)["title"], "Anna");
    let con = || Novita { anteprima: "Ci vediamo alle otto".into(), ..n(3) };
    assert!(!notifica(&casella(), &[con()], false, false).to_string().contains("otto"));
    assert_eq!(notifica(&casella(), &[con()], true, false)["body"], "Segreto\nCi vediamo alle otto");
    // Several together, as computers show them: the beginning of each, but never with minimal content.
    assert_eq!(notifica(&casella(), &[con(), n(2)], true, false)["body"], "Anna: Segreto – Ci vediamo alle otto\nAnna: Segreto");
    assert!(!notifica(&casella(), &[con(), con()], false, false).to_string().contains("otto"));
    // The code to copy follows the same choice.
    let con = || Novita { codice: Some("482913".into()), ..n(3) };
    assert!(!notifica(&casella(), &[con()], false, false).to_string().contains("482913"));
    assert_eq!(notifica(&casella(), &[con()], true, false)["code"], "482913");
}
#[test]
fn alle_app_una_per_messaggio() {
    let l = [n(4), n(3)];
    let v = una_per_una(&casella(), &l, true, false);
    assert_eq!(v.iter().map(|x| x["tag"].as_str().unwrap()).collect::<Vec<_>>(), ["c:4", "c:3"]);
    assert_eq!((&v[0]["title"], &v[0]["body"], &v[0]["url"]), (&json!("Anna"), &json!("Segreto"), &json!("/?open=c.7.4")));
    // Never with minimal content, nor for one alone, messages coming back or too many.
    assert!(una_per_una(&casella(), &l, false, false).is_empty() && una_per_una(&casella(), &l, true, true).is_empty() && una_per_una(&casella(), &l[..1], true, false).is_empty());
    assert!(una_per_una(&casella(), &(1..40).map(n).collect::<Vec<_>>(), true, false).is_empty());
}
#[test]
fn ore() {
    assert!(ora_futura("ieri").is_err() && ora_futura("2001-01-01T00:00:00Z").is_err() && ora_futura("2999-01-01T00:00:00Z").is_err());
    assert!(ora_futura(&iso(adesso() + 60_000)).is_ok());
}
