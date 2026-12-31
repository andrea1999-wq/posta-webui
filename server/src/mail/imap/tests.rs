use super::*;
#[test]
fn dates_and_states() {
    assert_eq!(internal_date(" 1-Jan-2026 13:30:00 +0130"), Some(1767268800000));
    assert_eq!(internal_date("01-Jan-2026 10:30:00 -0130"), Some(1767268800000));
    assert_eq!(internal_date(&write_date(1767268800000)), Some(1767268800000));
    assert_eq!(internal_date("rotta"), None);
    let b = b"P3 OK [COPYUID 7 1:2 5,9] fatto\r\n";
    let (t, s, _) = headline(b).unwrap();
    let s = s.unwrap();
    assert_eq!((t, s.text.as_str(), s.code[3].text().unwrap().as_str()), (&b"P3"[..], "fatto", "5,9"));
    assert!(headline(b"* 3 EXISTS\r\n").unwrap().1.is_none());
}

/// A connection to a server that gives these answers, one for each block of lines it receives. Returns what it was sent.
fn scripted(capabilities: &[&str], answers: Vec<&'static str>) -> (Imap, tokio::task::JoinHandle<Vec<String>>) {
    let (ours, theirs) = tokio::io::duplex(64 * 1024);
    let server = tokio::spawn(async move {
        let (mut stream, mut received) = (BufReader::new(theirs), vec![]);
        for answer in answers {
            // As many lines as the answer has final ones: each command ends with its own.
            for _ in answer.lines().filter(|l| l.starts_with('P')) {
                let mut line = String::new();
                stream.read_line(&mut line).await.unwrap();
                received.push(line.trim_end().to_string());
            }
            stream.write_all(answer.as_bytes()).await.unwrap();
        }
        received
    });
    let capabilities = capabilities.iter().map(|c| c.to_string()).collect();
    (Imap { me: BufReader::new(Box::new(ours)), n: 0, capabilities, opened: None, half_done: false }, server)
}

#[tokio::test]
async fn folder_counts_in_one_round_trip() {
    // The answers come in a different order than the questions, and one is a refusal.
    let (mut imap, server) = scripted(
        &[],
        vec![
            "* LIST () \"/\" inbox\r\n* LIST (\\Noselect) \"/\" Old\r\n* LIST () \"/\" \"Old/a \\\"b\\\"\"\r\n* LIST () \"/\" Locked\r\nP1 OK done\r\n",
            "* STATUS \"Old/a \\\"b\\\"\" (MESSAGES 9 UNSEEN 0)\r\nP3 OK done\r\n* STATUS INBOX (MESSAGES 5 UNSEEN 2)\r\nP2 OK done\r\nP4 NO not yours\r\n",
        ],
    );
    let folders = imap.listing().await.unwrap();
    let seen: Vec<_> = folders.iter().map(|f| (f.path.as_str(), f.total, f.unread_count, f.mark)).collect();
    assert_eq!(
        seen,
        [
            ("INBOX", Some(5), Some(2), None),
            ("Old", None, None, None),
            ("Old/a \"b\"", Some(9), Some(0), None),
            ("Locked", None, None, None)
        ]
    );
    assert!(imap.is_usable(), "a refused count doesn't spoil the connection");
    assert_eq!(
        server.await.unwrap()[1..],
        [
            "P2 STATUS \"INBOX\" (MESSAGES UNSEEN)",
            "P3 STATUS \"Old/a \\\"b\\\"\" (MESSAGES UNSEEN)",
            "P4 STATUS \"Locked\" (MESSAGES UNSEEN)"
        ]
    );
}
#[tokio::test]
async fn folder_marks() {
    let (mut imap, server) = scripted(
        &["LIST-STATUS", "CONDSTORE"],
        vec![
            "* LIST () \"/\" INBOX\r\n* STATUS INBOX (MESSAGES 5 UNSEEN 2 UIDVALIDITY 7 HIGHESTMODSEQ 90)\r\n* LIST () \"/\" New\r\n* STATUS New (MESSAGES 0 UNSEEN 0 UIDVALIDITY 8 HIGHESTMODSEQ 1)\r\nP1 OK done\r\n",
        ],
    );
    let folders = imap.listing().await.unwrap();
    assert_eq!(folders[0].mark, Some(FolderMark { validity: 7, changes: 90, total: 5, unread: 2 }));
    assert_eq!(folders[1].mark, None, "a server that says 1 isn't really counting");
    assert_eq!(
        server.await.unwrap(),
        ["P1 LIST \"\" \"*\" RETURN (STATUS (MESSAGES UNSEEN UIDVALIDITY HIGHESTMODSEQ))"]
    );
    // A server that refuses to tell is asked the simple way.
    let (mut imap, _server) = scripted(
        &["LIST-STATUS", "CONDSTORE"],
        vec!["P1 BAD what?\r\n", "* LIST () \"/\" INBOX\r\n* STATUS INBOX (MESSAGES 5 UNSEEN 2)\r\nP2 OK done\r\n"],
    );
    let folders = imap.listing().await.unwrap();
    assert_eq!((folders[0].total, folders[0].mark), (Some(5), None));
}
