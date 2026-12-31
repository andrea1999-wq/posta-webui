use super::*;
fn mailbox() -> Account {
    let s =
        Server { host: "x".into(), port: 1, tls: Tls::None, user: String::new(), password: String::new(), oauth: None };
    Account {
        id: "c".into(),
        name: "Lavoro".into(),
        display_name: String::new(),
        email: "a@b.it".into(),
        color: String::new(),
        imap: s.clone(),
        smtp: s,
        append_sent: true,
        oauth: None,
    }
}
fn n(uid: u32) -> News {
    News {
        uid: Some(uid),
        validity: "7".into(),
        from: Some(MailAddress { name: "Anna".into(), address: "anna@x.it".into() }),
        subject: "Segreto".into(),
        preview: String::new(),
        code: None,
    }
}
#[test]
fn the_minimal_notice_reveals_nothing() {
    let v = send_notice(&mailbox(), &[n(3)], false, false).to_string();
    assert!(!v.contains("Anna") && !v.contains("Segreto") && v.contains("/?open=c.7.3"), "{v}");
    assert!(!send_notice(&mailbox(), &[n(3), n(2)], false, false).to_string().contains("Anna"));
    assert!(!send_notice(&mailbox(), &[n(3)], false, true).to_string().contains("Segreto"));
    assert_eq!(send_notice(&mailbox(), &[n(3)], true, false)["title"], "Anna");
    let with = || News { preview: "Ci vediamo alle otto".into(), ..n(3) };
    assert!(!send_notice(&mailbox(), &[with()], false, false).to_string().contains("otto"));
    assert_eq!(send_notice(&mailbox(), &[with()], true, false)["body"], "Segreto\nCi vediamo alle otto");
    // Several together, as computers show them: the beginning of each, but never with minimal content.
    assert_eq!(
        send_notice(&mailbox(), &[with(), n(2)], true, false)["body"],
        "Anna: Segreto – Ci vediamo alle otto\nAnna: Segreto"
    );
    assert!(!send_notice(&mailbox(), &[with(), with()], false, false).to_string().contains("otto"));
    // The code to copy follows the same choice.
    let with = || News { code: Some("482913".into()), ..n(3) };
    assert!(!send_notice(&mailbox(), &[with()], false, false).to_string().contains("482913"));
    assert_eq!(send_notice(&mailbox(), &[with()], true, false)["code"], "482913");
}
#[test]
fn one_per_message_to_the_apps() {
    let l = [n(4), n(3)];
    let v = one_by(&mailbox(), &l, true, false);
    assert_eq!(v.iter().map(|x| x["tag"].as_str().unwrap()).collect::<Vec<_>>(), ["c:4", "c:3"]);
    assert_eq!(
        (&v[0]["title"], &v[0]["body"], &v[0]["url"]),
        (&json!("Anna"), &json!("Segreto"), &json!("/?open=c.7.4"))
    );
    // Never with minimal content, nor for one alone, messages coming back or too many.
    assert!(
        one_by(&mailbox(), &l, false, false).is_empty()
            && one_by(&mailbox(), &l, true, true).is_empty()
            && one_by(&mailbox(), &l[..1], true, false).is_empty()
    );
    assert!(one_by(&mailbox(), &(1..40).map(n).collect::<Vec<_>>(), true, false).is_empty());
}
#[test]
fn hours() {
    assert!(
        future_time("ieri").is_err()
            && future_time("2001-01-01T00:00:00Z").is_err()
            && future_time("2999-01-01T00:00:00Z").is_err()
    );
    assert!(future_time(&iso(right_now() + 60_000)).is_ok());
}
