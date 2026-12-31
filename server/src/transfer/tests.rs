use super::{mbox::*, names::*, *};
use crate::imap::ListedFolder;
use std::collections::HashSet;
use tokio::sync::mpsc;
fn flag(l: &[&str]) -> HashSet<String> {
    l.iter().map(|s| s.to_string()).collect()
}
fn read(b: &[u8], eml: bool) -> Vec<Option<Match>> {
    let l = Job::new("x".into(), "u", "c", false, "f".into(), 0);
    let (tx, mut rx) = mpsc::channel(1000);
    content(b, vec!["Lavoro".into()], eml, &l, &tx).unwrap();
    drop(tx);
    std::iter::from_fn(|| rx.blocking_recv()).collect()
}
#[test]
fn round_trip_is_identical() {
    let messages: [(&[u8], &[&str]); 5] = [
        (b"From: a@example.com\r\nMessage-ID: <1@x>\r\n\r\nCiao\r\nFrom qui in poi\r\n>From citato\r\n>>From due\r\n\r\n", &["\\seen", "\\flagged"]),
        (b"From: b@example.com\r\nSubject: x\r\n\r\nuno\r\n\r\nFrom Marco Mon 10:30 2024 niente\r\n", &[]),
        (b"From: c@example.com\r\n\r\n", &["\\answered", "\\draft"]),
        (b"From: d@example.com\r\n\r\n\xff\xfe\x00 byte\r\n\r\n\r\n", &["\\seen"]),
        (b"From: e@example.com\r\n\r\nsenza fine\r\n", &["\\seen"]),
    ];
    let t = 1_700_000_000_000;
    let file: Vec<u8> = messages.iter().flat_map(|(m, f)| into_mbox(m, &flag(f), Some(t))).collect();
    let l = read(&file, false);
    assert_eq!(l.len(), 5);
    for (x, (m, f)) in l.into_iter().zip(messages) {
        let x = x.unwrap();
        assert_eq!(String::from_utf8_lossy(&x.raw), String::from_utf8_lossy(m));
        assert_eq!(
            (x.when, flag(&x.flag.to_lowercase().split(' ').filter(|s| !s.is_empty()).collect::<Vec<_>>())),
            (Some(t), flag(f))
        );
    }
}
#[test]
fn files_of_other_programs() {
    // Thunderbird: bare or dated separator, its own flags, plain newlines.
    let l = read(b"From - Tue Jan 02 10:20:30 2024\nX-Mozilla-Status: 0005\nX-Mozilla-Status2: 00000000\nX-Mozilla-Keys:   \nFrom: a@example.com\n\nCiao\n\nFrom \nX-Mozilla-Status: 0000\nDate: Tue, 2 Jan 2024 11:00:00 +0100\nFrom: b@example.com\n\nDue\n", false);
    let [Some(a), Some(b)] = &l[..] else { panic!("{l:?}") };
    assert_eq!(
        (a.raw.as_slice(), a.flag.as_str(), a.when),
        (&b"From: a@example.com\r\n\r\nCiao\r\n"[..], "\\Seen \\Flagged", Some(1_704_190_830_000))
    );
    assert_eq!((b.flag.as_str(), b.when, b.folder[0].as_str()), ("", Some(1_704_189_600_000), "Lavoro"));
    // Google: labels in the user's language, the time zone before the year.
    let l = read("From 17@xxx Tue Jan 02 10:20:30 +0100 2024\r\nX-GM-THRID: 1\r\nX-Gmail-Labels: =?UTF-8?Q?Posta_inviata,Importanti,Speciali?=\r\nFrom: a@example.com\r\n\r\nCiao\r\n\r\nFrom 18@xxx Tue Jan 02 10:20:30 +0000 2024\r\nX-Gmail-Labels: Inbox,Unread\r\nFrom: b@example.com\r\n\r\nx\r\n".as_bytes(), false);
    let [Some(a), Some(b)] = &l[..] else { panic!("{l:?}") };
    assert_eq!((a.folder[0].as_str(), a.flag.as_str(), a.when), ("Sent", "\\Seen \\Flagged", Some(1_704_187_230_000)));
    assert_eq!((b.folder[0].as_str(), b.flag.as_str()), ("Inbox", ""));
    assert!(a.raw.starts_with(b"X-GM-THRID"));
    // A single message, and something that isn't one.
    assert_eq!(read(b"From: a@example.com\n\nx", true)[0].as_ref().unwrap().raw, b"From: a@example.com\r\n\r\nx");
    assert_eq!(read(b"\x89PNG niente", true), [None]);
    assert!(read(b"", true).is_empty());
}
#[test]
fn very_long_lines() {
    let long = "From x".repeat(40_000);
    let m = format!("From: a@example.com\r\n\r\n{long}\r\n");
    assert_eq!(read(&into_mbox(m.as_bytes(), &flag(&[]), None), false)[0].as_ref().unwrap().raw, m.as_bytes());
}
#[test]
fn folder_names() {
    for (f, c) in [
        ("Inbox.mbox", "Inbox"),
        ("Lavoro/Clienti.part2.mbox", "Lavoro|Clienti"),
        ("Inbox.sbd/Vecchi", "Inbox|Vecchi"),
        ("Casa.mbox/mbox", "Casa"),
        ("Takeout/Posta/Tutti i messaggi.mbox", "Tutti i messaggi"),
        ("a/b.eml", "a"),
        ("b.eml", ""),
        ("../../etc/x.mbox", "etc|x"),
        ("È.mbox", "È"),
    ] {
        assert_eq!(folder_of_file(f).join("|"), c, "{f}");
    }
    assert_eq!((file_name("a/b:c. "), file_name(".."), file_name("..x")), ("a_b_c".into(), "_".into(), "x".into()));
    let v = |p: &str, a: &[&str]| ListedFolder {
        path: p.into(),
        delim: ".".into(),
        attr: flag(a),
        unread_count: None,
        total: None,
        mark: None,
    };
    let l = [v("INBOX", &[]), v("INBOX.Cestino", &["\\trash"]), v("INBOX.Lavoro", &[]), v("INBOX.Lavoro.A:B", &[])];
    let t = |p: &[&str]| find(&l, "INBOX.", &p.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(t(&["Posteingang"]).as_deref(), Some("INBOX"));
    assert_eq!(t(&["Trash"]).as_deref(), Some("INBOX.Cestino"));
    assert_eq!(t(&["Lavoro"]).as_deref(), Some("INBOX.Lavoro"));
    assert_eq!(t(&["INBOX", "Lavoro", "A_B"]).as_deref(), Some("INBOX.Lavoro.A:B"));
    assert_eq!(t(&["Altro"]), None);
}
