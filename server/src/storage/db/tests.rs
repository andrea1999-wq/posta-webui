use super::*;
fn new() -> Database {
    Database::open(Path::new(":memory:"), Arc::new(Keys::new("0123456789012345678901234567890123"))).unwrap()
}
/// A cookie in continuous use still expires, and failed attempts don't erase the rest.
#[test]
fn expiring_sessions_and_event_log() {
    let a = new();
    let u = a.create_user("anna", None).unwrap().unwrap();
    let g = a.open_session(&u, "x", "192.0.2.1").unwrap();
    for (born, is_valid) in [(MAX_LIFETIME - 60_000, true), (MAX_LIFETIME + 60_000, false)] {
        a.execute("UPDATE sessions SET created_at = ?, last_used = ?", [right_now() - born, right_now()]).unwrap();
        assert_eq!(a.session(&g, "192.0.2.1").unwrap().is_some(), is_valid);
    }
    assert!(a.sessions(&u).unwrap().is_empty());
    a.mark(&u, "login", false, "192.0.2.1", "x", "").unwrap();
    for _ in 0..MAX_SECURITY_EVENTS + 20 {
        a.mark(&u, "wrong-password", true, "192.0.2.9", "x", "").unwrap()
    }
    let n = |f: bool| {
        a.db().query_row("SELECT count(*) FROM security_events WHERE failed = ?", [f], |r| r.get::<_, i64>(0)).unwrap()
    };
    assert_eq!((n(false), n(true)), (1, MAX_SECURITY_EVENTS));
}
#[test]
fn event_log_of_assistants() {
    let a = new();
    let (u, v) = (a.create_user("anna", None).unwrap().unwrap(), a.create_user("bruno", None).unwrap().unwrap());
    for _ in 0..3 {
        a.mark_assistant(&u, "g", "Claude", "read_message", "Casa", "", false).unwrap()
    }
    for _ in 0..2 {
        a.mark_assistant(&u, "g", "Claude", "send_message", "Casa", "b@x.it", false).unwrap()
    }
    let l = a.marked_assistants(&u).unwrap();
    assert_eq!(
        l.iter().map(|x| (x["tool"].as_str().unwrap(), x["times"].as_i64().unwrap())).collect::<Vec<_>>(),
        [("send_message", 1), ("send_message", 1), ("read_message", 3)]
    );
    assert!(a.marked_assistants(&v).unwrap().is_empty());
    for i in 0..MAX_ASSISTANT_EVENTS + 5 {
        a.mark_assistant(&u, "g", "Claude", "read_message", &i.to_string(), "", false).unwrap()
    }
    assert_eq!(
        a.db().query_row("SELECT count(*) FROM assistant_events", [], |r| r.get::<_, i64>(0)).unwrap(),
        MAX_ASSISTANT_EVENTS
    );
}
#[test]
fn aperture() {
    let a = new();
    let (u, v) = (a.create_user("anna", None).unwrap().unwrap(), a.create_user("bruno", None).unwrap().unwrap());
    a.db().execute("INSERT INTO accounts (id, user_id, name, display_name, email, color, imap, imap_password, smtp, smtp_password, append_sent, position, created_at) VALUES ('c', ?1, '', '', 'a@x.it', '', '', x'', '', x'', 1, 0, 1)", [&u]).unwrap();
    a.track(&u, "c", "segno", "<1@x>", right_now() - 5000).unwrap();
    let l = |a: &Database| a.openings_of(&u, "c", "<1@x>").unwrap().unwrap();
    assert_eq!(l(&a), serde_json::json!({"opens": 0, "first": null, "last": null, "auto": false}));
    assert!(
        a.mark_opening("altro", |_| false).unwrap().is_none()
            && a.openings_of(&v, "c", "<1@x>").unwrap().is_none()
            && a.openings_of(&u, "d", "<1@x>").unwrap().is_none()
    );
    a.mark_opening("segno", |t| (5000..60_000).contains(&t)).unwrap().unwrap();
    assert!(l(&a)["opens"] == 0 && l(&a)["auto"] == true && l(&a)["first"].is_null());
    for _ in 0..3 {
        assert_eq!(a.mark_opening("segno", |_| false).unwrap().unwrap(), (u.clone(), "c".into(), "<1@x>".into()))
    }
    assert_eq!(l(&a)["opens"], 1, "richieste di fila: un'apertura sola");
    a.execute("UPDATE tracked SET first_open = 1000, last_open = 1000", []).unwrap();
    a.mark_opening("segno", |_| false).unwrap();
    assert!(l(&a)["opens"] == 2 && l(&a)["first"] == iso(1000) && l(&a)["last"] != iso(1000));
    // The bait takes back the opening just counted, and only that; what comes right after doesn't count either.
    a.mark_bait("segno").unwrap().unwrap();
    assert!(l(&a)["opens"] == 1 && l(&a)["first"] == iso(1000) && l(&a)["last"] == iso(1000));
    a.mark_bait("segno").unwrap();
    a.mark_opening("segno", |_| false).unwrap();
    assert!(l(&a)["opens"] == 1 && a.mark_bait("altro").unwrap().is_none());
    a.execute("UPDATE tracked SET trap_at = 1, opens = 0, first_open = NULL, last_open = NULL", []).unwrap();
    a.mark_opening("segno", |_| false).unwrap();
    assert_eq!(l(&a)["opens"], 1);
    a.mark_bait("segno").unwrap();
    assert!(l(&a)["opens"] == 0 && l(&a)["first"].is_null() && l(&a)["last"].is_null() && l(&a)["auto"] == true);
    a.mark_left(&u, "c", "<1@x>").unwrap();
    a.mark_opening("segno", |t| {
        assert!((0..5000).contains(&t));
        true
    })
    .unwrap();
    a.execute("UPDATE tracked SET opens = 2", []).unwrap();
    // In the list with subject and recipients, unreadable in the database; gone if it never left.
    assert!(matches!(&a.tracked(&u).unwrap()[..], [(c, m, _, None, l)] if c == "c" && m == "<1@x>" && l["opens"] == 2));
    a.describe_trace(&u, "c", "<1@x>", &serde_json::json!({"subject": "Riservato"})).unwrap();
    assert_eq!(a.tracked(&u).unwrap()[0].3.as_ref().unwrap()["subject"], "Riservato");
    let encrypted: Vec<u8> = a.db().query_row("SELECT detail FROM tracked", [], |r| r.get(0)).unwrap();
    assert!(!encrypted.windows(9).any(|w| w == b"Riservato") && a.tracked(&v).unwrap().is_empty());
    a.withdraw_trace(&u, "c", "<1@x>").unwrap();
    assert!(a.tracked(&u).unwrap().is_empty() && a.openings_of(&u, "c", "<1@x>").unwrap().is_some());
    a.execute("UPDATE tracked SET created_at = 1", []).unwrap();
    a.track(&u, "c", "nuovo", "<2@x>", right_now()).unwrap();
    assert!(a.openings_of(&u, "c", "<1@x>").unwrap().is_none() && a.openings_of(&u, "c", "<2@x>").unwrap().is_some());
}
#[test]
fn copy_while_running() {
    let d = std::env::temp_dir().join(format!("posta-copia-{}", crypto::new_id()));
    let a = Database::open(&d.join("posta.db"), Arc::new(Keys::new("0123456789012345678901234567890123"))).unwrap();
    a.create_user("anna", None).unwrap();
    copy(&d.join("posta.db"), &d.join("c.db")).unwrap();
    assert_eq!(
        Connection::open(d.join("c.db"))
            .unwrap()
            .query_row("SELECT username FROM users", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "anna"
    );
    assert!(copy(&d.join("posta.db"), &d.join("c.db")).is_err(), "non sovrascrive");
    assert!(copy(&d.join("nessuno.db"), &d.join("e.db")).is_err() && !d.join("e.db").exists());
    #[cfg(unix)]
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(d.join("c.db")).unwrap().permissions()) & 0o777,
        0o600
    );
    std::fs::remove_dir_all(d).unwrap();
}
/// A 0.2.0 database opens with the new version without losing mailboxes or passwords.
#[test]
fn from_the_previous_version() {
    let d = std::env::temp_dir().join(format!("posta-migrazione-{}", crypto::new_id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("posta.db");
    {
        let c = Connection::open(&f).unwrap();
        for m in &MIGRATIONS[..2] {
            c.execute_batch(m).unwrap()
        }
        c.execute_batch("PRAGMA user_version = 2;
                INSERT INTO users (id, username, created_at) VALUES ('u', 'anna', 1);
                INSERT INTO google_clients VALUES ('u', 'x', x'00');
                INSERT INTO accounts (id, user_id, name, display_name, email, color, imap, imap_password, smtp, smtp_password, append_sent, position, created_at)
                VALUES ('c', 'u', 'Casa', 'Anna', 'a@x.it', '#112233', '{\"host\":\"i.x.it\",\"port\":993,\"tls\":\"tls\",\"user\":\"a\"}', x'01', '{\"host\":\"s.x.it\",\"port\":465,\"tls\":\"tls\",\"user\":\"a\"}', x'02', 1, 0, 1);").unwrap();
    }
    for _ in 0..2 {
        let a = Database::open(&f, Arc::new(Keys::new("0123456789012345678901234567890123"))).unwrap();
        let l: (String, Vec<u8>, i64) = a
            .db()
            .query_row("SELECT email, imap_password, oauth IS NULL FROM accounts", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .unwrap();
        assert_eq!(l, ("a@x.it".into(), vec![1], 1));
        assert_eq!(
            a.db()
                .query_row("SELECT count(*) FROM sqlite_master WHERE name = 'google_clients'", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert!(
            a.calendars("u").unwrap().is_empty()
                && a.tokens("u").unwrap().is_empty()
                && a.passkey("u").unwrap().is_empty()
        );
    }
    std::fs::remove_dir_all(d).unwrap();
}
/// Sign-ins set from the settings survive a restart, encrypted, and can't be removed from under a connected mailbox.
#[test]
fn sign_ins_from_settings() {
    let d = std::env::temp_dir().join(format!("posta-accessi-{}", crypto::new_id()));
    let open =
        || Database::open(&d.join("posta.db"), Arc::new(Keys::new("0123456789012345678901234567890123"))).unwrap();
    let a = open();
    assert_eq!(a.server_owner().unwrap(), None);
    let anna = a.create_user("anna", None).unwrap().unwrap();
    a.create_user("bruno", None).unwrap();
    assert_eq!(a.server_owner().unwrap().as_ref(), Some(&anna));
    let g = "1-a.apps.googleusercontent.com";
    a.set_sign_in(Provider::Google, Some((g, "segretissimo"))).unwrap();
    assert!(
        !a.db()
            .query_row("SELECT secret FROM server_oauth", [], |r| r.get::<_, Vec<u8>>(0))
            .unwrap()
            .windows(12)
            .any(|w| w == b"segretissimo")
    );
    drop(a);
    let a = open();
    a.enable(HashMap::from([(Provider::Microsoft, Client::new(Provider::Microsoft, "m".into(), String::new()))]))
        .unwrap();
    assert_eq!(a.client(Provider::Google).unwrap().secret, "segretissimo");
    assert_eq!(
        a.enabled(),
        HashMap::from([(Provider::Google, (g.into(), false)), (Provider::Microsoft, ("m".into(), true))])
    );
    // What is in the server configuration isn't touched from here.
    assert!(a.set_sign_in(Provider::Microsoft, None).is_err());
    a.db().execute("INSERT INTO calendar_sources (id, user_id, kind, name, url, username, password, created_at) VALUES ('f', ?1, 'google', '', x'', '', x'', 1)", [&anna]).unwrap();
    assert!(
        a.set_sign_in(Provider::Google, None).is_err()
            && a.set_sign_in(Provider::Google, Some(("2-b.apps.googleusercontent.com", "x"))).is_err()
    );
    a.set_sign_in(Provider::Google, Some((g, "nuovo"))).unwrap();
    a.db().execute("DELETE FROM calendar_sources", []).unwrap();
    a.set_sign_in(Provider::Google, None).unwrap();
    assert!(a.client(Provider::Google).is_err());
    drop(a);
    std::fs::remove_dir_all(d).unwrap();
}
/// A copy with mailboxes signed in on Google's or Microsoft's site is checked and restored even if nobody turned that sign-in on here.
#[test]
fn copies_with_mailboxes_without_password() {
    let d = std::env::temp_dir().join(format!("posta-copia-oauth-{}", crypto::new_id()));
    let keys = || Arc::new(Keys::new("0123456789012345678901234567890123"));
    let (current, c) = (d.join("posta.db"), d.join("c.db"));
    let a = Database::open(&current, keys()).unwrap();
    let u = a.create_user("anna", None).unwrap().unwrap();
    a.set_sign_in(Provider::Microsoft, Some(("m", ""))).unwrap();
    a.set_sign_in(Provider::Google, Some(("g", "segreto"))).unwrap();
    for who in [Provider::Microsoft, Provider::Google] {
        let s = Server {
            host: "x".into(),
            port: 1,
            tls: Tls::Tls,
            user: "anna".into(),
            password: "rinnovo".into(),
            oauth: None,
        };
        a.save_mailbox(
            &u,
            &Account {
                id: String::new(),
                name: "x".into(),
                display_name: String::new(),
                email: "anna@x.it".into(),
                color: "#112233".into(),
                imap: s.clone(),
                smtp: s,
                append_sent: true,
                oauth: Some(who),
            },
        )
        .unwrap();
    }
    copy(&current, &c).unwrap();
    drop(a);
    assert_eq!(verify(&d, &c, keys()).unwrap().mailboxes, 2);
    assert!(verify(&d, &c, Arc::new(Keys::new("un'altra chiave, lunga quanto basta"))).is_err());
    assert_eq!(restore(&d, &c, keys()).unwrap().0.mailboxes, 2);
    // Back in place, they connect as before.
    let a = Database::open(&current, keys()).unwrap();
    let id = a.mailboxes(&u).unwrap()[0].id.clone();
    assert!(a.mailbox(&u, &id).is_err());
    a.enable(HashMap::new()).unwrap();
    assert!(a.mailbox(&u, &id).unwrap().imap.oauth.is_some());
    // An unreadable app secret is noticed too, even with no mailbox left.
    a.db().execute_batch("DELETE FROM accounts; UPDATE server_oauth SET secret = x'00';").unwrap();
    copy(&current, &d.join("rotta.db")).unwrap();
    assert!(verify(&d, &d.join("rotta.db"), keys()).is_err());
    drop(a);
    std::fs::remove_dir_all(d).unwrap();
}
/// Whoever already has a Microsoft mailbox from 0.9.0 finds it connected; the server now provides the app.
#[test]
fn microsoft_since_0_9() {
    let d = std::env::temp_dir().join(format!("posta-migrazione-{}", crypto::new_id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("posta.db");
    let n = MIGRATIONS.iter().position(|m| m.contains("CREATE TABLE oauth_clients")).unwrap();
    {
        let c = Connection::open(&f).unwrap();
        for m in &MIGRATIONS[..n] {
            c.execute_batch(m).unwrap()
        }
        c.execute_batch(&format!(
            "PRAGMA user_version = {n};
                INSERT INTO users (id, username, created_at) VALUES ('u', 'anna', 1);
                INSERT INTO microsoft_clients VALUES ('u', 'app');"
        ))
        .unwrap();
        for (id, ms) in [("m", 1), ("p", 0)] {
            c.execute("INSERT INTO accounts (id, user_id, name, display_name, email, color, imap, imap_password, smtp, smtp_password, append_sent, position, created_at, microsoft)
                    VALUES (?1, 'u', '', '', 'a@x.it', '#112233', '{\"host\":\"i.x.it\",\"port\":993,\"tls\":\"tls\",\"user\":\"a\"}', x'01', '{\"host\":\"s.x.it\",\"port\":465,\"tls\":\"tls\",\"user\":\"a\"}', x'02', 1, 0, 1, ?2)", params![id, ms]).unwrap();
        }
    }
    let a = Database::open(&f, Arc::new(Keys::new("0123456789012345678901234567890123"))).unwrap();
    assert_eq!(
        a.mailboxes("u").unwrap().iter().map(|c| (c.id.as_str(), c.oauth)).collect::<HashMap<_, _>>(),
        HashMap::from([("m", Some(Provider::Microsoft)), ("p", None)])
    );
    assert_eq!(
        a.db()
            .query_row("SELECT count(*) FROM sqlite_master WHERE name LIKE '%\\_clients' ESCAPE '\\'", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert!(
        a.client(Provider::Microsoft).is_err()
            && a.same_sign_in("altra", Provider::Microsoft, "A@x.it").unwrap()
            && !a.same_sign_in("m", Provider::Microsoft, "a@x.it").unwrap()
    );
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn latest_searches() {
    let db = Database::open(Path::new(":memory:"), Arc::new(Keys::new(&"k".repeat(40)))).unwrap();
    let (u, other) = (db.create_user("anna", None).unwrap().unwrap(), db.create_user("bruno", None).unwrap().unwrap());
    for q in ["fattura", "  treno   roma ", "Fattura", "   "] {
        db.remember_search(&u, q).unwrap();
    }
    assert_eq!(db.searches(&u).unwrap(), ["Fattura", "treno roma"]);
    assert!(db.searches(&other).unwrap().is_empty());
    let raw_item: Vec<u8> =
        db.db().query_row("SELECT data FROM searches WHERE user_id = ?", [&u], |r| r.get(0)).unwrap();
    assert!(!raw_item.windows(5).any(|w| w == b"treno"));
    assert_eq!(db.remove_search(&u, Some("treno roma")).unwrap(), ["Fattura"]);
    for i in 0..60 {
        db.remember_search(&u, &format!("n{i}")).unwrap();
    }
    let l = db.searches(&u).unwrap();
    assert!(l.len() == MAX_SEARCHES && l[0] == "n59");
    assert!(db.remove_search(&u, None).unwrap().is_empty());
}
#[test]
fn signatures_found() {
    use crate::signatures::from_text;
    let a = new();
    let (u, v) = (a.create_user("anna", None).unwrap().unwrap(), a.create_user("bruno", None).unwrap().unwrap());
    a.db().execute("INSERT INTO accounts (id, user_id, name, display_name, email, color, imap, imap_password, smtp, smtp_password, append_sent, position, created_at) VALUES ('c', ?1, '', '', 'a@x.it', '', '', x'', '', x'', 1, 0, 1)", [&u]).unwrap();
    a.save_signature(&u, &from_text("1".into(), "Casa".into(), "Anna", None)).unwrap();
    a.save_signature(&u, &from_text("2".into(), "Lavoro".into(), "Ufficio", Some("c".into()))).unwrap();
    assert!(a.save_signature(&v, &from_text("3".into(), "x".into(), "x", Some("c".into()))).is_err());
    // Somebody else's id changes nothing.
    a.save_signature(&v, &from_text("1".into(), "x".into(), "x", None)).unwrap();
    assert!(!a.remove_signature(&v, "1").unwrap() && a.signatures(&v).unwrap().is_empty());
    a.save_signature(&u, &from_text("1".into(), "Casa mia".into(), "Anna R.", None)).unwrap();
    let l = |a: &Database| {
        a.signatures(&u).unwrap().into_iter().map(|s| (s.name, s.text, s.account_id)).collect::<Vec<_>>()
    };
    assert_eq!(
        l(&a),
        [("Casa mia".into(), "Anna R.".into(), None), ("Lavoro".into(), "Ufficio".into(), Some("c".into()))]
    );
    // Disconnected its mailbox, a signature stays for the others.
    a.db().execute("DELETE FROM accounts WHERE id = 'c'", []).unwrap();
    assert_eq!(l(&a)[1].2, None);
    assert!(a.remove_signature(&u, "2").unwrap() && l(&a).len() == 1);
}
#[test]
fn updates_from_0_23() {
    let d = std::env::temp_dir().join(format!("posta-migrazione-{}", crypto::new_id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("posta.db");
    let n = MIGRATIONS.iter().position(|m| m.contains("CREATE TABLE pixel_allowed")).unwrap();
    {
        let c = Connection::open(&f).unwrap();
        for m in &MIGRATIONS[..n] {
            c.execute_batch(m).unwrap()
        }
        c.execute_batch(&format!("PRAGMA user_version = {n};")).unwrap();
        c.execute(
            "INSERT INTO users (id, username, preferences, created_at) VALUES ('u', 'anna', ?1, 1)",
            [r#"{"theme":"nord","alwaysShowImages":false}"#],
        )
        .unwrap();
        c.execute("INSERT INTO users (id, username, created_at) VALUES ('v', 'bruno', 1)", []).unwrap();
        c.execute(
            "INSERT INTO users (id, username, preferences, created_at) VALUES ('w', 'carla', ?1, 1)",
            [r#"{"eventReminders":false}"#],
        )
        .unwrap();
    }
    let open = || Database::open(&f, Arc::new(Keys::new("0123456789012345678901234567890123"))).unwrap();
    let preferences = |a: &Database, id: &str| {
        serde_json::from_str::<Preferences>(
            &a.db().query_row("SELECT preferences FROM users WHERE id = ?", [id], |r| r.get::<_, String>(0)).unwrap(),
        )
        .unwrap()
    };
    let a = open();
    let p = preferences(&a, "u");
    // Whoever had turned off the reminders of the calendar finds them off.
    assert!(!preferences(&a, "w").calendar_alerts.unwrap().enabled && preferences(&a, "v").calendar_alerts.is_none());
    assert!(!p.always_show_images && p.theme == "nord" && !preferences(&a, "v").always_show_images);
    a.db()
        .execute(
            "UPDATE users SET preferences = ?1 WHERE id = 'u'",
            [serde_json::to_string(&Preferences { always_show_images: false, ..p }).unwrap()],
        )
        .unwrap();
    drop(a);
    assert!(!preferences(&open(), "u").always_show_images);
    std::fs::remove_dir_all(d).unwrap();
}
/// A database written by a newer Posta is left as it is, and one says why.
#[test]
fn newer_schema() {
    let d = std::env::temp_dir().join(format!("posta-migrazione-{}", crypto::new_id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("posta.db");
    let k = || Arc::new(Keys::new("0123456789012345678901234567890123"));
    Database::open(&f, k()).unwrap().execute("PRAGMA user_version = 999", []).unwrap();
    let e = Database::open(&f, k()).err().unwrap();
    assert!(matches!(&e, AppError::Internal(s) if s.contains("più nuova") && s.contains("999")), "{e}");
    assert_eq!(
        Connection::open(&f).unwrap().query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(),
        999
    );
    std::fs::remove_dir_all(d).unwrap();
}
/// The recent people of before, in clear, end up encrypted; the address book is read again from the mailboxes. Nothing of them stays in the file.
#[test]
fn address_book_from_plain_to_encrypted() {
    let d = std::env::temp_dir().join(format!("posta-migrazione-{}", crypto::new_id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("posta.db");
    let n = MIGRATIONS.iter().position(|m| m.contains("contacts_plain")).unwrap();
    {
        let c = Connection::open(&f).unwrap();
        for m in &MIGRATIONS[..n] {
            c.execute_batch(m).unwrap()
        }
        c.execute_batch(&format!("PRAGMA user_version = {n}; PRAGMA foreign_keys = OFF;")).unwrap();
        c.execute("INSERT INTO users (id, username, created_at) VALUES ('u', 'anna', 1)", []).unwrap();
        c.execute("INSERT INTO accounts (id, user_id, name, display_name, email, color, imap, imap_password, smtp, smtp_password, append_sent, position, created_at)
            VALUES ('c', 'u', '', '', 'a@example.com', '#112233', '{\"host\":\"i.example.com\",\"port\":993,\"tls\":\"tls\",\"user\":\"a\"}', x'01', '{\"host\":\"s.example.com\",\"port\":465,\"tls\":\"tls\",\"user\":\"a\"}', x'02', 1, 0, 1)", []).unwrap();
        c.execute("INSERT INTO contacts (account_id, address, name, written, received, last_seen) VALUES ('c', 'grossista@example.com', 'Grossista Verdi', 3, 1, ?1)", [right_now()]).unwrap();
        c.execute("INSERT INTO recent_recipients (user_id, address, name, last_used, uses) VALUES ('u', 'carla@example.com', 'Carla Bianchi', ?1, 2)", [right_now()]).unwrap();
    }
    let a = Database::open(&f, Arc::new(Keys::new("0123456789012345678901234567890123"))).unwrap();
    assert_eq!(
        a.search_recipients("u", "bianchi").unwrap().first().map(|x| x.address.clone()).as_deref(),
        Some("carla@example.com")
    );
    drop(a);
    for x in std::fs::read_dir(&d).unwrap() {
        let b = std::fs::read(x.unwrap().path()).unwrap();
        for t in ["grossista@", "Grossista", "carla@", "Bianchi"] {
            assert!(!b.windows(t.len()).any(|w| w == t.as_bytes()), "{t}")
        }
    }
    std::fs::remove_dir_all(d).unwrap();
}
