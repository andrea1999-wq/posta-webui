use super::*;
use crate::imap::values::Reader;
#[test]
fn unsubscription_of() {
    let d = |l: &str, p: &str| {
        read(format!("From: a@x.it\r\nList-Unsubscribe: {l}\r\n{p}\r\nciao").as_bytes()).unsubscription
    };
    const ONE_CLICK: &str = "List-Unsubscribe-Post: List-Unsubscribe=One-Click\r\n";
    assert!(
        matches!(d("<mailto:via@x.it?subject=x>, <https://x.it/via?\r\n id=1>", ONE_CLICK), Some(Unsubscribe::Click { url, host }) if url.as_str() == "https://x.it/via?id=1" && host == "x.it")
    );
    assert_eq!(
        d("<https://x.it/via>, <mailto:via@x.it?subject=x>", ""),
        Some(Unsubscribe::Mail { mailto: "mailto:via@x.it?subject=x".into() })
    );
    assert!(matches!(d("<https://x.it/via>", ""), Some(Unsubscribe::Page { .. })));
    for l in [
        "<http://x.it/via>",
        "<https://127.0.0.1/via>",
        "<https://a:b@x.it/>",
        "<javascript:alert(1)>",
        "https://x.it/senza-parentesi",
        "<>",
    ] {
        assert_eq!(d(l, ONE_CLICK), None, "{l}")
    }
}
#[test]
fn structures() {
    let s = Reader::parse_all(b"(((\"TEXT\" \"PLAIN\" (\"CHARSET\" \"utf-8\") NIL NIL \"7BIT\" 10 1 NIL NIL NIL)(\"TEXT\" \"HTML\" NIL NIL NIL \"BASE64\" 104 2) \"ALTERNATIVE\" (\"BOUNDARY\" \"x\"))(\"IMAGE\" \"PNG\" (\"NAME\" \"a.png\") \"<Foto@X>\" NIL \"BASE64\" 78000 NIL (\"INLINE\" NIL) NIL)(\"APPLICATION\" \"PDF\" NIL NIL NIL \"BASE64\" 4 NIL (\"ATTACHMENT\" (\"FILENAME*0*\" \"utf-8''Fatt%C3%BCra\" \"FILENAME*1*\" \"%20x.pdf\")))(\"MESSAGE\" \"RFC822\" NIL NIL NIL \"7BIT\" 50 (NIL NIL) (\"TEXT\" \"PLAIN\" NIL NIL NIL \"7BIT\" 1 1) 3) \"MIXED\")");
    let p = parts(&s[0]);
    assert_eq!(p.iter().map(|x| x.number.as_str()).collect::<Vec<_>>(), ["1.1", "1.2", "2", "3", "4"]);
    assert_eq!(
        (p[2].cid.as_deref(), p[2].name.as_deref(), p[2].size, p[2].true_attachment()),
        (Some("foto@x"), Some("a.png"), 57000, false)
    );
    assert_eq!((p[3].name.as_deref(), p[3].true_attachment()), (Some("Fattüra x.pdf"), true));
    assert!(p[4].true_attachment() && p[4].kind == "message/rfc822");
    let pi = plan(&s[0]);
    assert_eq!((pi.html.len(), pi.text.len(), pi.attachments.len()), (1, 1, 3));
    let only = Reader::parse_all(b"(\"TEXT\" \"PLAIN\" NIL NIL NIL NIL 5 1)");
    assert_eq!(preview_part(&only[0]).unwrap().number, "1");
}
#[test]
fn placeholders_arent_previews() {
    let number = |s: &str| preview_part(&Reader::parse_all(s.as_bytes())[0]).unwrap().number;
    let text = |size: u32| format!("(\"TEXT\" \"PLAIN\" NIL NIL NIL \"7BIT\" {size} 1)");
    const HTML: &str = "(\"TEXT\" \"HTML\" NIL NIL NIL \"7BIT\" 57000 900)";
    // "TEXT_FORMAT_BODY" as the whole plain text, seen in a newsletter: the words are in the HTML.
    assert_eq!(number(&format!("({}{HTML} \"ALTERNATIVE\")", text(16))), "2");
    assert_eq!(number(&format!("(({}{HTML} \"ALTERNATIVE\"){} \"MIXED\")", text(16), text(9))), "1.2");
    assert_eq!(number(&format!("({}({HTML} \"RELATED\") \"ALTERNATIVE\")", text(16))), "2.1");
    // A true text stays, and so does a short one followed by something else.
    assert_eq!(number(&format!("({}{HTML} \"ALTERNATIVE\")", text(900))), "1");
    assert_eq!(number(&format!("({}{HTML} \"MIXED\")", text(16))), "1");
}
#[test]
fn truncated_decodings() {
    assert_eq!(decode(b"Y2lhbyBtb25kbw", "base64"), b"ciao mondo");
    assert_eq!(decode(b"Y2lh\r\nb", "base64"), b"cia");
    assert_eq!(
        decode(b"citt=C3=A0 =\r\nx=C", "quoted-printable"),
        "città x".as_bytes().iter().copied().chain(*b"C").collect::<Vec<_>>()
    );
    let p = |t: &str| Part {
        number: "1".into(),
        kind: t.into(),
        name: None,
        size: 0,
        cid: None,
        disposition: None,
        encode: "7bit".into(),
        charset: "utf-8".into(),
    };
    assert_eq!(preview(b"<style>a{}</style><p>Ciao <b>Anna</b></p><img src=\"x", &p("text/html")), "Ciao Anna");
    assert_eq!(preview("è ".repeat(900).as_bytes(), &p("text/plain")).chars().count(), 320);
    assert_eq!(preview(b"<p>Ciao</p><style>a{color:red", &p("text/html")), "Ciao");
    // Fillers written out, in the plain text or encoded twice, and one cut in half at the end.
    assert_eq!(
        preview("BBVA &zwnj; &zwnj;&nbsp;&#847; Buone feste &amp; auguri a te &zw".as_bytes(), &p("text/plain")),
        "BBVA Buone feste & auguri a te"
    );
    assert_eq!(preview(b"<p>BBVA &amp;zwnj; &zwnj; &#8204; Ciao</p>", &p("text/html")), "BBVA Ciao");
    assert_eq!(preview(b"Tom & Zoe, R&D; 5 < 6", &p("text/plain")), "Tom & Zoe, R&D; 5 < 6");
    assert_eq!(preview("Ok\u{200b}\u{200b} va\n> citato\nbene".as_bytes(), &p("text/plain")), "Ok va bene");
}
#[test]
fn previews_of_words_only() {
    for (t, expected) in [
        (r#"Scopri le offerte (https://x.it/a?b=1&c=(2)) di Natale"#, r#"Scopri le offerte di Natale"#),
        (r#"Ciao <https://x.it/a> Anna <mailto:a@b.it>, come va"#, r#"Ciao Anna, come va"#),
        (r#"[image: Logo] Il tuo ordine [https://t.co/aa] è partito"#, r#"Il tuo ordine è partito"#),
        (r#"[Vedi ordine](https://x.it/o/1) entro oggi"#, r#"Vedi ordine entro oggi"#),
        (r#"<div style="a">Ciao <b>An</b>na<br/>bene</div> <a href="https://x.it"#, r#"Ciao Anna bene"#),
        (r#"Guarda https://www.youtube.com/watch?v=1, è bello"#, r#"Guarda youtube.com, è bello"#),
        (r#"Vai su https://example.com."#, r#"Vai su example.com."#),
        (r#"5 < 6 e 7 > 3, ti voglio bene <3"#, r#"5 < 6 e 7 > 3, ti voglio bene <3"#),
        (r#"Tom & Zoe, R&D; 5 < 6"#, r#"Tom & Zoe, R&D; 5 < 6"#),
        (r#"*Novità* ---- ******** 3*4*5 (vedi sotto) :)"#, r#"Novità 3*4*5 (vedi sotto) :)"#),
        (r#"<!DOCTYPE html><html><head><title>x</title><style>a{}</style></head><body>Ciao"#, r#"Ciao"#),
        (r#"<!--[if mso]><p>no</p><![endif]-->Sì"#, r#"Sì"#),
        (r#"Offerta (https://x.it/lungo-tagl"#, r#"Offerta"#),
        (r#"Mario <mario@x.it> ha scritto"#, r#"Mario <mario@x.it> ha scritto"#),
        (r#"Ciao (www.x.it) e chiama (tel:+39055)"#, r#"Ciao e chiama"#),
        (r#"a <b"#, r#"a <b"#),
        (r#"Leggi [1] e (nota)"#, r#"Leggi [1] e (nota)"#),
        (r#"Scrivi x<y"#, r#"Scrivi x<y"#),
    ] {
        assert_eq!(words_only(t), expected, "{t}")
    }
    let p = |t: &str| Part {
        number: "1".into(),
        kind: t.into(),
        name: None,
        size: 0,
        cid: None,
        disposition: None,
        encode: "7bit".into(),
        charset: "utf-8".into(),
    };
    assert_eq!(
        preview(b"Ciao Anna,\r\nleggi qui (\r\nhttps://example.com/a?b=c ) e dimmi", &p("text/plain")),
        "Ciao Anna, leggi qui e dimmi"
    );
    assert_eq!(
        preview(b"<p>Ciao &lt;b&gt;Anna&lt;/b&gt; <a href=\"https://example.com/x\">apri</a></p>", &p("text/html")),
        "Ciao Anna apri"
    );
    // Rules and codes still see everything.
    assert!(text_of(b"Vai (https://example.com/a)", &p("text/plain")).contains("https://example.com/a"));
}
#[test]
fn whole_messages() {
    let m = read(b"From: =?utf-8?q?Ren=C3=A9?= <r@x.it>\r\nSubject: =?iso-8859-1?q?Citt=E0?=\r\nMessage-ID: <a@b>\r\nReferences: <1@x>\r\n <2@x>\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: multipart/alternative; boundary=c\r\n\r\n--c\r\nContent-Type: text/plain\r\n\r\ntesto\r\n--c\r\nContent-Type: text/html\r\n\r\n<p>html</p>\r\n--c--\r\n--b\r\nContent-Type: text/plain\r\n\r\npie<di>pagina\r\n--b\r\nContent-Type: text/plain; name=\"../a.txt\"\r\n\r\nallegato\r\n--b--\r\n");
    assert_eq!(
        (m.subject.as_str(), m.from[0].name.as_str(), m.thread.references.len(), m.thread.message_id.as_deref()),
        ("Città", "René", 2, Some("<a@b>"))
    );
    let h = m.html.as_ref().unwrap();
    assert!(h.contains("<p>html</p>") && h.contains("pie&lt;di&gt;pagina") && !h.contains("testo"), "{h}");
    assert!(m.text.as_ref().unwrap().starts_with("testo"));
    let l = attachments(&m, None, None);
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].filename, "_a.txt".to_string().replace("_a", "_a"), "{}", l[0].filename);
    for damaged in [&b""[..], b"\xff\xfe", b"Content-Type: multipart/mixed; boundary=\r\n\r\n--"] {
        read(damaged);
    }
    assert!(
        read(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/mime/latin1.eml")).unwrap()).text.is_some()
    );
}
/// Messages made to block or crash the server. The stack is that of the threads serving requests.
#[test]
fn bomb_messages() {
    let count = |name: String, f: Box<dyn FnOnce() + Send>| {
        let t = std::time::Instant::now();
        std::thread::Builder::new().stack_size(2 * 1024 * 1024).spawn(f).unwrap().join().unwrap();
        println!("{:>7} ms  {name}", t.elapsed().as_millis());
        assert!(t.elapsed().as_secs() < 20, "{name}");
    };
    let mime: Vec<(&str, String)> = vec![
        (
            "multipart annidati",
            (0..20_000).map(|i| format!("Content-Type: multipart/mixed; boundary=b{i}\r\n\r\n--b{i}\r\n")).collect(),
        ),
        ("rfc822 annidati", "Content-Type: message/rfc822\r\n\r\n".repeat(100_000)),
        (
            "molte parti",
            format!("Content-Type: multipart/mixed; boundary=b\r\n\r\n{}", "--b\r\n\r\nx\r\n".repeat(200_000)),
        ),
        ("molte intestazioni", format!("{}\r\nx", "X-A: b\r\n".repeat(300_000))),
        ("destinatari", format!("To: {}\r\n\r\nx", "a <a@b.it>, ".repeat(200_000))),
        ("gruppi", format!("To: {}\r\n\r\nx", "g: (".repeat(200_000))),
        ("riferimenti", format!("References: {}\r\n\r\nx", "<a@b> ".repeat(400_000))),
        (
            "dmarc",
            format!(
                "From: a@x.it\r\nAuthentication-Results: m; {}{}\r\n\r\nx",
                "(".repeat(300_000),
                ")".repeat(300_000)
            ),
        ),
        ("oggetto", format!("Subject: {}\r\n\r\nx", "=?utf-8?q?".repeat(200_000))),
    ];
    for (name, m) in mime {
        count(
            name.into(),
            Box::new(move || {
                let l = read(m.as_bytes());
                attachments(&l, None, None);
                dmarc_failed(&l, "x.it");
                summary(m.as_bytes(), None, 0, None);
            }),
        )
    }
}
#[test]
fn categories() {
    let c = |h: &str| summary(format!("{h}\r\n\r\n").as_bytes(), Some(1), 0, None).category;
    assert_eq!(c("From: Anna <anna@x.it>"), Category::Person);
    assert_eq!(c("From: Negozio <ciao@negozio.it>\r\nList-Unsubscribe: <https://x>"), Category::Newsletter);
    assert_eq!(
        c("From: GitHub <notifications@github.com>\r\nList-Unsubscribe: <https://x>\r\nPrecedence: list"),
        Category::Notification
    );
    assert_eq!(c("From: Banca <no-reply@banca.it>"), Category::Notification);
    assert_eq!(c("From: x <x@y.it>\r\nAuto-Submitted: auto-generated"), Category::Notification);
    assert_eq!(c("From: newsletter@y.it"), Category::Newsletter);
    // An address that sends updates about what one bought, with all the headers of a list.
    let headers = "List-Unsubscribe: <https://x>\r\nList-Id: <1.x.example>\r\nPrecedence: bulk";
    assert_eq!(c(&format!("From: updates@m.domini.example\r\n{headers}")), Category::Notification);
    assert_eq!(c(&format!("From: updates@news.domini.example\r\n{headers}")), Category::Newsletter);
    for (subject, wait) in [
        ("Your domain expires in 5 days", Category::Notification),
        ("La tua fattura di marzo", Category::Notification),
        ("Rinnova ora: 50% di sconto", Category::Newsletter),
        ("Le novità di marzo", Category::Newsletter),
    ] {
        assert_eq!(
            c(&format!("From: Domini <ciao@domini.example>\r\nSubject: {subject}\r\n{headers}")),
            wait,
            "{subject}"
        );
    }
    assert_eq!(c("Subject: senza mittente"), Category::Person);
    // An address nobody reads says nothing about what it sends: shops write their newsletters from there too.
    for from in ["noreply@negozio.example", "Negozio <no-reply@mail.negozio.example>", "service@mailer.banca.example"] {
        assert_eq!(c(&format!("From: {from}\r\n{headers}")), Category::Newsletter, "{from}");
        assert_eq!(c(&format!("From: {from}\r\nList-Unsubscribe: <https://x>")), Category::Newsletter, "{from}");
        assert_eq!(c(&format!("From: {from}")), Category::Notification, "{from}");
        for subject in ["La tua fattura di marzo", "Neue Nachricht von Anna", "Ihr Kontoauszug", "Terminerinnerung"] {
            assert_eq!(
                c(&format!("From: {from}\r\nSubject: {subject}\r\n{headers}")),
                Category::Notification,
                "{from} {subject}"
            );
        }
    }
    // One that says it sends notices stays what it says.
    for from in ["alerts@banca.example", "no-reply@notification.banca.example", "billing@negozio.example"] {
        assert_eq!(c(&format!("From: {from}\r\n{headers}")), Category::Notification, "{from}");
    }
}
/// What the text may still turn into a newsletter, when it offers a way out.
#[test]
fn undecided_mail() {
    let u = |h: &str| read(format!("{h}\r\n\r\nciao").as_bytes()).undecided;
    for h in [
        "From: noreply@negozio.example\r\nSubject: Le novità",
        "From: Negozio <ciao@negozio.example>\r\nSubject: Le novità",
        "From: service@mailer.banca.example\r\nSubject: Das neue Depot ist da\r\nPrecedence: bulk",
    ] {
        assert!(u(h), "{h}")
    }
    for h in [
        "From: anna@x.example\r\nSubject: Re: Le novità",
        "From: anna@x.example\r\nSubject: I: Le novità",
        "From: anna@x.example\r\nSubject: Le novità\r\nIn-Reply-To: <a@x.example>",
        "From: anna@x.example\r\nSubject: Le novità\r\nReferences: <a@x.example>",
        "From: notifications@github.example\r\nSubject: Le novità",
        "From: support@negozio.example\r\nSubject: Le novità",
        "From: kundenservice@banca.example\r\nSubject: Le novità",
        "From: noreply@negozio.example\r\nSubject: La tua fattura di marzo",
        "From: x@y.example\r\nSubject: Le novità\r\nAuto-Submitted: auto-generated",
    ] {
        assert!(!u(h), "{h}")
    }
}
/// Account mail isn't a newsletter even with List-Unsubscribe, and doesn't offer to leave; shops and real lists stay as they were.
#[test]
fn service_mail() {
    let e = |h: String| {
        let t = format!("{h}\r\n\r\n");
        (summary(t.as_bytes(), Some(1), 0, None).category, read(t.as_bytes()).unsubscription.is_some())
    };
    let header = "List-Unsubscribe: <https://x.example/via>";
    for from in [
        "Epic Games <help@acct.epicgames.com>",
        "support@negozio.example",
        "Help.IT@negozio.example",
        "ciao@accounts.negozio.example",
        "kundenservice@banca.example",
        "Customer-Service@negozio.example",
    ] {
        assert_eq!(e(format!("From: {from}\r\n{header}")), (Category::Notification, false), "{from}");
        assert_eq!(
            e(format!("From: {from}\r\n{header}\r\nList-Id: <1.x.example>\r\nPrecedence: bulk")),
            (Category::Notification, false),
            "{from}"
        );
    }
    for from in [
        "ciao@negozio.example",
        "helpful@negozio.example",
        "ciao@supporters.example",
        "ciao@account.example",
        "news@acct.negozio.example",
    ] {
        assert_eq!(e(format!("From: {from}\r\n{header}")), (Category::Newsletter, true), "{from}");
    }
    assert_eq!(
        e(format!("From: help@liste.example\r\n{header}\r\nList-Id: <help.liste.example>\r\nPrecedence: list")),
        (Category::Newsletter, true)
    );
    // A person answering from the support address is still a person.
    assert_eq!(e("From: Anna <support@negozio.example>".into()), (Category::Person, false));
}
/// The link written at the bottom, when the headers don't give one.
#[test]
fn unsubscribe_link_in_the_text() {
    let l = |h: &str| match unsubscribe_link(h) {
        Some(Unsubscribe::Page { url, .. }) => url,
        None => String::new(),
        other => panic!("{other:?}"),
    };
    let a = |path: &str, label: &str| format!(r#"<a href="http://x.example/{path}" target="_blank">{label}</a>"#);
    for (html, expected) in [
        (format!("<p>{} {}</p>", a("shop", "Compra qui"), a("via", "<b>Disiscriviti</b>")), "via"),
        (
            format!(
                "<p>{}</p><p>Puoi annullare l'iscrizione alla newsletter {}.</p>",
                a("p", "Privacy"),
                a("via", "qui")
            ),
            "via",
        ),
        (format!("<td>Se non desideri più ricevere le nostre email<br>{}</td>", a("via", "clicca qui")), "via"),
        (
            format!("<p>{} per disiscriverti. Per la privacy {}</p>", a("via", "Clicca qui"), a("p", "clicca qui")),
            "via",
        ),
        (format!("<p>If you no longer wish to receive these emails, {}.</p>", a("via", "click here")), "via"),
        (format!("<p>{} | {}</p>", a("via?a=1&amp;b=2", "Unsubscribe"), a("p", "Privacy")), "via?a=1&b=2"),
        (format!("<p>{}</p>", a("via", "Newsletter abbestellen")), "via"),
        (format!("<p>Wenn Sie sich abmelden möchten, klicken Sie {}.</p>", a("via", "hier")), "via"),
        // As real ones write it.
        (
            format!(
                "<p>Ricevi questa email perché ti sei iscritto alla nostra newsletter. Se i nostri contenuti non ti \
                 interessano più, puoi annullare l'iscrizione in qualsiasi momento</p><p>{}</p>",
                a("via", "clicca qui ")
            ),
            "via",
        ),
        (
            format!(
                "<p>Se non desideri più ricevere la nostra newsletter, {} per annullare l'iscrizione.</p>",
                a("via", "clicca qui")
            ),
            "via",
        ),
        (
            format!("<p>Se non vuoi più ricevere email di questo tipo, annulla l'iscrizione {}.</p>", a("via", "qui")),
            "via",
        ),
        (format!("<td>{}</td>", a("via", "Klick hier um abzubestellen ")), "via"),
        (format!("<td>{} | {}</td>", a("via", "Nicht mehr erhalten"), a("p", "Einstellungen verwalten")), "via"),
        (format!("<td>{}</td>", a("via", "Abmelden oder Einstellungen ändern")), "via"),
        (
            format!(
                "{} | {}",
                a("avvisi", "Einzelne Alarme löschen"),
                a("via", "Alarm-E-Mails abbestellen")
            ),
            "via",
        ),
        (
            format!(
                "<p>If you do not wish to receive such emails, please click here to {}</p>",
                a("via", "unsubscribe.")
            ),
            "via",
        ),
        (format!("<p>You can {} at any time.</p>", a("via", "opt out")), "via"),
        // The last one counts: an article may speak of it too.
        (format!("<p>{}</p><p>{}</p>", a("articolo", "Come disiscriversi da tutto"), a("via", "Disiscriviti")), "via"),
        // Something else.
        (format!("<p>Scopri l'offerta {}</p>", a("shop", "qui")), ""),
        (format!("<p>Disiscriviti dalle app.</p><p>Leggi {}</p>", a("blog", "qui")), ""),
        (format!("<p>{}</p>", a("conto", "Annulla il tuo abbonamento")), ""),
        (format!("<p>{}</p>", a("iscrizione", "Iscriviti alla newsletter")), ""),
        (format!("<p>Non vuoi ricevere queste e-mail?</p><p>{}</p>", a("p", "Gestisci le preferenze di notifica")), ""),
        (format!("<p>{} {}</p>", a("alias", "Deactivate"), a("p", "Manage your notifications")), ""),
        (format!("<p>{} {}</p>", a("sposta", "Verschieben"), a("disdici", "Absagen")), ""),
        (r#"<a href="https://192.168.1.1/via">Disiscriviti</a>"#.into(), ""),
        (r#"<a href="https://io@x.example/via">Disiscriviti</a>"#.into(), ""),
        ("Disiscriviti".into(), ""),
    ] {
        let expected = if expected.is_empty() { String::new() } else { format!("http://x.example/{expected}") };
        assert_eq!(l(&html), expected, "{html}");
    }
    // Long messages are cut inside a letter without harm.
    assert_eq!(l(&format!("{}{}", "è".repeat(300_001), a("via", "Disiscriviti"))), "http://x.example/via");
}
#[test]
fn allowed_senders() {
    assert_eq!(normal_sender(" Ada@Example.COM ").as_deref(), Some("ada@example.com"));
    for x in ["@example.com", "a b@example.com", "ada@", "ada@localhost", ""] {
        assert_eq!(normal_sender(x), None, "{x}")
    }
    let l = ["ada@example.com".to_string(), "shop.it".to_string()];
    assert_eq!(allowed_sender("Ada@example.com", &l).as_deref(), Some("ada@example.com"));
    assert_eq!(allowed_sender("info@news.shop.it", &l).as_deref(), Some("shop.it"));
    for x in ["bob@example.com", "x@falsoshop.it", "example.com"] {
        assert_eq!(allowed_sender(x, &l), None, "{x}")
    }
}
#[test]
fn domains() {
    assert_eq!(normal_domain("news@News.Example.COM."), Some("news.example.com".into()));
    assert_eq!(normal_domain("Bücher.example"), Some("xn--bcher-kva.example".into()));
    for d in ["com", "non un dominio", "127.0.0.1", "a..b.it", "", "not_a_domain", "a_b.it"] {
        assert_eq!(normal_domain(d), None, "{d}")
    }
    let l = ["example.com".to_string()];
    assert!(allowed_domain("news.example.com", &l).is_some() && allowed_domain("badexample.com", &l).is_none());
    let m = |a: &str| {
        read(
            format!(
                "Authentication-Results: mx; {a}\r\nAuthentication-Results: mx; dmarc=pass\r\nFrom: a@x.it\r\n\r\n"
            )
            .as_bytes(),
        )
    };
    assert!(dmarc_failed(&m("spf=pass; dmarc=fail (p=reject) header.from=x.it"), "x.it"));
    assert_eq!(
        check_outcome(&m("dkim=fail header.d=x.it; dkim=pass header.i=@x.it"), "dkim", "news.x.it").as_deref(),
        Some("pass")
    );
    assert!(check_outcome(&m("dkim=pass header.d=altro.it; spf=pass"), "dkim", "x.it").is_none());
    assert!(
        !dmarc_failed(&m("dmarc=pass header.from=x.it"), "x.it")
            && !dmarc_failed(&m("dmarc=fail header.from=altro.it"), "x.it")
    );
}
#[test]
fn certified_mails() {
    let with = |t: &str| read(format!("{t}\r\nFrom: a@pec.example.com\r\n\r\nx").as_bytes()).pec;
    assert_eq!(
        [
            with("X-Trasporto: posta-certificata"),
            with("X-Trasporto: errore"),
            with("X-Ricevuta: Avvenuta-Consegna"),
            with("X-Ricevuta: <b>"),
            with("X-A: b")
        ],
        [
            Some(Pec::Message),
            Some(Pec::Anomaly),
            Some(Pec::Receipt { receipt: "avvenuta-consegna".into() }),
            None,
            None
        ]
    );
    let from = |name: &str, address: &str| {
        on_behalf_of(&MailAddress { name: name.into(), address: address.into() }).map(str::to_string)
    };
    assert_eq!(
        from("Per conto di: anna@studio.example", "posta-certificata@pec.aruba.it").as_deref(),
        Some("anna@studio.example")
    );
    for (n, a) in [
        ("Per conto di: x@y.it", "posta-certificata@pec.finto.example"),
        ("Per conto di: x@y.it", "altro@pec.aruba.it"),
        ("Però x@y.it", "posta-certificata@legalmail.it"),
        ("", "posta-certificata"),
    ] {
        assert_eq!(from(n, a), None, "{n} {a}")
    }
}
#[test]
fn notices_without_the_quoted_mail() {
    for (t, own_text) in [
        ("Ok Il lun 28 dic 2026, 19:19 Ida Neri <ida@example.org> ha scritto:", "Ok"),
        (
            "Va bene, ci sentiamo.\nIl giorno mer 3 gen 2026 alle ore 10:02 Ida Neri\n<ida@example.org> ha scritto:\n> Ci sei?",
            "Va bene, ci sentiamo.",
        ),
        ("Sure! On Mon, Dec 28, 2026 at 7:19 PM Ida <ida@example.org> wrote: > hi", "Sure!"),
        ("Ja. Am Mo., 28. Dez. 2026 um 19:19 Uhr schrieb Ida <ida@example.org>:", "Ja."),
        // As Posta itself writes it, with the day first.
        ("Perfetto\nlunedì 28 dicembre 2026 alle ore 19:19, Ida Neri ha scritto:\nCi sei?", "Perfetto"),
        ("Passo da Marco domenica, ti ha scritto: aspettalo", "Passo da Marco domenica, ti ha scritto: aspettalo"),
        ("Ricevuto\n-----Messaggio originale-----\nDa: Ida Neri\nInviato: lunedì 28 dicembre 2026 19:19", "Ricevuto"),
        ("Grazie Da: Ida Neri <ida@example.org> Inviato: lunedì 28 dicembre 2026 19:19 A: me", "Grazie"),
        // Nothing quoted, or nothing else: as it is.
        (
            "Il pacco è in consegna oggi tra le 14:00 e le 18:00.",
            "Il pacco è in consegna oggi tra le 14:00 e le 18:00.",
        ),
        ("Il 5 ho letto quello che Luca ha scritto: bello", "Il 5 ho letto quello che Luca ha scritto: bello"),
        ("On Mon, Dec 28, 2026 Ida wrote: hi", "On Mon, Dec 28, 2026 Ida wrote: hi"),
    ] {
        assert_eq!(without_quote(&words_only(t)), own_text, "{t}")
    }
}
