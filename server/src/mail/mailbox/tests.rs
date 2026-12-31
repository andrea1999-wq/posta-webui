use super::*;
fn p(s: usize, l: &[(u32, i64)], exhausted: bool) -> Page {
    Page {
        s,
        validity: "1".into(),
        items: l.iter().map(|&(uid, arrival)| Entry { s, uid, arrival, flag: HashSet::new() }).collect(),
        exhausted,
        reset: false,
        by_date: false,
    }
}
#[test]
fn two_archives_only_one_is_special() {
    let v = |p: &str, a: &[&str]| ListedFolder {
        path: p.into(),
        delim: "/".into(),
        attr: a.iter().map(|x| x.to_string()).collect(),
        unread_count: None,
        total: None,
        mark: None,
    };
    let l = [v("INBOX", &[]), v("Archivio", &[]), v("Archive", &["\\archive"]), v("Bozze", &[]), v("Drafts", &[])];
    assert_eq!(
        l.iter().map(|x| use_of(&l, x)).collect::<Vec<_>>(),
        [Some(FolderUse::Inbox), None, Some(FolderUse::Archive), Some(FolderUse::Drafts), None]
    );
}
#[test]
fn spam_and_trash() {
    let v = |p: &str, a: &[&str]| ListedFolder {
        path: p.into(),
        delim: "/".into(),
        attr: a.iter().map(|x| x.to_string()).collect(),
        unread_count: None,
        total: None,
        mark: None,
    };
    let l = [
        v("INBOX", &[]),
        v("Roba", &["\\junk"]),
        v("INBOX/Spam", &[]),
        v("Trash", &[]),
        v("Trash/Vecchi", &[]),
        v("Trashy", &[]),
        v("Lavoro", &[]),
    ];
    for p in ["Roba", "INBOX/Spam", "Trash", "Trash/Vecchi"] {
        assert_eq!(suspicious(&l, p), Some(true), "{p}")
    }
    for p in ["INBOX", "Trashy", "Lavoro"] {
        assert_eq!(suspicious(&l, p), Some(false), "{p}")
    }
    assert_eq!(suspicious(&l, "Ignota"), None);
}
#[test]
fn where_to_look_for_stars() {
    let v = |p: &str, a: &[&str]| ListedFolder {
        path: p.into(),
        delim: "/".into(),
        attr: a.iter().map(|x| x.to_string()).collect(),
        unread_count: None,
        total: None,
        mark: None,
    };
    let l = [
        v("INBOX", &[]),
        v("Lavoro", &[]),
        v("Trash", &[]),
        v("Trash/Vecchi", &[]),
        v("Junk", &["\\junk"]),
        v("Drafts", &[]),
        v("Sent", &[]),
    ];
    assert_eq!(with_stars(&l), ["INBOX", "Sent", "Lavoro"]);
    // Gmail: labels would repeat the same messages.
    let g = [
        v("INBOX", &[]),
        v("Viaggi", &[]),
        v("[Gmail]/Tutti i messaggi", &["\\all"]),
        v("[Gmail]/Speciali", &["\\flagged"]),
        v("[Gmail]/Cestino", &["\\trash"]),
    ];
    assert_eq!(with_stars(&g), ["INBOX", "[Gmail]/Tutti i messaggi"]);
}
#[test]
fn union() {
    let s = [ListSource::new("a", "INBOX"), ListSource::new("b", "INBOX")];
    let (v, c, other) =
        merge_into(vec![p(0, &[(9, 90), (8, 50)], true), p(1, &[(5, 70), (4, 60)], false)], &s, 3, &Cursor::new());
    assert_eq!(v.iter().map(|v| (v.s, v.uid)).collect::<Vec<_>>(), [(0, 9), (1, 5), (1, 4)]);
    assert_eq!((c["a\0INBOX"].before_uid, c["b\0INBOX"].before_uid, other), (9, 4, true));
    let (_, c, other) = merge_into(vec![p(0, &[(8, 50)], true), p(1, &[], true)], &s, 3, &c);
    assert!(!other && c["a\0INBOX"].done && c["b\0INBOX"].before_uid == 4);
    assert_eq!(read_cursor(Some(&write_cursor(&c)))["a\0INBOX"].before_uid, 8);
    assert!(read_cursor(Some("!!")).is_empty());
}
#[test]
fn threads_of_mail() {
    let f = Thread {
        message_id: Some("<c@x>".into()),
        in_reply_to: Some("<b@x>".into()),
        references: vec!["<a@x>".into(), "<b@x>".into()],
    };
    assert_eq!(
        terms(&f),
        [
            (Field::References, "<a@x>".into()),
            (Field::Id, "<a@x>".into()),
            (Field::InReplyTo, "<c@x>".into()),
            (Field::Id, "<b@x>".into())
        ]
    );
    assert!(terms(&Thread { message_id: Some("<a b>".into()), ..Default::default() }).is_empty());
}
#[test]
fn the_mark_of_an_import_has_the_date() {
    // The old message has the highest UID, yet it comes after.
    let mixed = Page { by_date: true, ..p(0, &[(3, 30), (9, 20), (1, 10)], true) };
    let (l, c, other) = merge_into(vec![mixed], &[ListSource::new("a", "INBOX")], 2, &Cursor::new());
    assert_eq!(l.iter().map(|v| v.uid).collect::<Vec<_>>(), [3, 9]);
    assert_eq!((c["a\0INBOX"].before_uid, c["a\0INBOX"].before_arrived, other), (9, Some(20), true));
}
