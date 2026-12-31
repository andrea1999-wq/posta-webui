use super::*;
fn note(raw: &str) -> Vec<Note> {
    let c = raw.replace('\n', "\r\n");
    let m = msg::read(c.as_bytes());
    // The real sanitizing runs in a separate process: here the HTML as is will do.
    let p = m.html.as_ref().map(|h| Cleaned {
        html: h.clone(),
        css: String::new(),
        blocked: 0,
        elaborate: false,
        cid: Default::default(),
        remote: vec![],
        pixel: 0,
        trace: vec![],
        passed: vec![],
    });
    let mut l = vec![];
    let verified = sender(c.as_bytes(), &m, &mut l);
    requests(&m, p.as_ref(), verified, &mut l);
    hyperlinks(&m, p.as_ref(), None, &mut l);
    attachments(&m, &mut l);
    l
}
fn html(from: &str, verify: &str, body: &str) -> Vec<Note> {
    note(&format!(
        "Authentication-Results: mx.x.it; {verify}\nFrom: {from}\nSubject: x\nContent-Type: text/html; charset=utf-8\n\n{body}"
    ))
}
fn has(l: &[Note], level: Level, t: &str) -> bool {
    l.iter().any(|x| x.level == level && x.text.contains(t))
}

#[test]
fn domains() {
    for (d, p) in [
        ("a.b.example.com", "example.com"),
        ("mail.bbc.co.uk", "bbc.co.uk"),
        ("example.de", "example.de"),
        ("co.uk", "co.uk"),
        ("x.y.it", "y.it"),
    ] {
        assert_eq!(registrable_domain(d), p)
    }
    for d in [
        "paypa1.com",
        "paypal-sicurezza.com",
        "paypal.com.accesso.ru",
        "arnazon.de",
        "login.microsoft-365.net",
        "xn--pypal-4ve.com",
        "g00gle.it",
    ] {
        assert!(disguised(d).is_some(), "{d}")
    }
    for d in ["paypal.support", "secure.amazon.shop", "microsoft.tk"] {
        assert!(disguised(d).is_some_and(|t| t.contains("imita")), "{d}")
    }
    for d in [
        "amazon.co.uk",
        "google.dev",
        "apple.example",
        "paypal.com",
        "mail.paypal.it",
        "email.amazon.de",
        "accounts.google.com",
        "pineapple.com",
        "müller.de",
        "xn--mller-kva.de",
        "sparkasse-berlin.de",
        "email.apple.com",
        "facebookmail.com",
        "example.org",
        "meta.stackexchange.com",
        "hotel-booking.com",
    ] {
        assert!(disguised(d).is_none(), "{d}: {:?}", disguised(d))
    }
}
#[test]
fn senders() {
    let l = html(
        "Google <no-reply@accounts.google.com>",
        "dmarc=pass header.from=accounts.google.com",
        "<a href=\"https://myaccount.google.com/x\">Controlla</a>",
    );
    assert!(l.iter().all(|x| x.level == Good), "{l:?}");
    assert!(has(&html("Banca <a@banca.it>", "dmarc=fail header.from=banca.it", ""), Danger, "fallito"));
    assert!(has(
        &html("PayPal Servizio <x@offerte.example>", "dmarc=pass header.from=offerte.example", ""),
        Warning,
        "Si presenta come PayPal"
    ));
    assert!(has(&html("\"info@banca.it\" <x@offerte.example>", "dmarc=none", ""), Danger, "Il nome mostra"));
    assert!(!html("Mela Rossi <m@applicando.it>", "dmarc=pass", "").iter().any(|x| x.level > Info));
    assert!(has(&note("From: Ditta <a@ditta.it>\nReply-To: b@gmail.com\n\nx"), Warning, "casella gratuita"));
    // A certified envelope: two addresses by design, but only from a known provider, and calm only if verified.
    let envelope = |from: &str, outcome: &str| {
        html(
            &format!("\"Per conto di: anna@studio.example\" <posta-certificata@{from}>"),
            &format!("dmarc={outcome} header.from={from}"),
            "",
        )
    };
    let real = envelope("pec.aruba.it", "pass");
    assert!(has(&real, Info, "per conto di anna@studio.example") && real.iter().all(|x| x.level < Warning), "{real:?}");
    assert!(
        has(&envelope("pec.aruba.it", "none"), Warning, "busta PEC")
            && has(&envelope("pec.aruba.it", "fail"), Danger, "fallito")
    );
    for fake in ["offerte.example", "falsaaruba.it", "aruba.it.offerte.example"] {
        assert!(has(&envelope(fake, "pass"), Danger, "Il nome mostra"), "{fake}")
    }
    // Google Calendar: replies go to the organiser. Only if it's really Google.
    let event = |outcome: &str| {
        note(&format!(
            "Authentication-Results: mx.x.it; dmarc={outcome} header.from=google.com\nFrom: Google Calendar <calendar-notification@google.com>\nReply-To: anna@gmail.com\n\nx"
        ))
    };
    assert!(
        !event("pass").iter().any(|x| x.level > Info)
            && has(&event("pass"), Info, "anna@gmail.com")
            && has(&event("none"), Warning, "casella gratuita")
    );
    // A genuine signature from another domain doesn't vouch for this sender.
    assert!(!has(&html("A <a@banca.it>", "dmarc=pass header.from=altro.it", ""), Good, "verificato"));
}
#[test]
fn invented_check() {
    let v = |above: &str| note(&format!("{above}\nFrom: Banca <a@banca.it>\n\nx"));
    let good = |l: Vec<Note>| has(&l, Good, "è verificato");
    let outcomes = "dkim=pass header.d=banca.it; dmarc=pass header.from=banca.it";
    assert!(good(v(&format!(
        "Received: from x (x [192.0.2.1])\n\tby mx.casella.it with ESMTPS id 1; Tue, 1 Dec 2026\nAuthentication-Results: mx.casella.it; {outcomes}"
    ))));
    assert!(good(v(&format!(
        "Received: from x by AM1.eurprd01.prod.outlook.com; x\nAuthentication-Results: spf=pass smtp.mailfrom=banca.it; {outcomes}"
    ))));
    assert!(good(v(&format!("Authentication-Results: casella; {outcomes}\nReceived: from x by mx.casella.it; x"))));
    // The mailbox does no checks and the line was written by the sender.
    for forged_text in ["mx.ladro.example", "spf=pass", ""] {
        let l = v(&format!("Received: from x by mx.casella.it; x\nAuthentication-Results: {forged_text}; {outcomes}"));
        assert!(!good(l.clone()) && has(&l, Info, "non è una prova"), "{forged_text}: {l:?}");
    }
}
#[test]
fn messages_built_to_block() {
    let t = std::time::Instant::now();
    let mut body = "<a href=\"https://a.example/\">".repeat(60_000);
    body += &"<a href=\"https://a.example/\">https://b.example</a>".repeat(20_000);
    body += &format!("<a href=\"https://{}@x.example/\">{}</a>", "a".repeat(500_000), "<".repeat(500_000));
    html("A <a@ditta.it>", &format!("dmarc=pass {}", "(".repeat(200_000)), &body);
    let mut m = String::from("From: a@b.it\nContent-Type: multipart/mixed; boundary=B\n\n");
    for i in 0..5000 {
        m += &format!("--B\nContent-Disposition: attachment; filename=\"{i}.exe\"\n\nMZ\n")
    }
    let r = report(note(&(m + "--B--\n")));
    assert!(r.verdict == Danger && r.notes.len() <= 40);
    let mut z = b"PK\x01\x02".repeat(2_000_000);
    z.extend(b"PK\x05\x06");
    z.extend([0; 18]);
    inside_zip(&z);
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
}
#[test]
fn deceptive_links() {
    let c = |h: &str| html("A <a@ditta.it>", "dmarc=pass header.from=ditta.it", h);
    assert!(has(
        &c("<a href=\"https://evil.example/x\"><b>www.banca.it</b></a>"),
        Warning,
        "mostra banca.it ma porta a evil.example"
    ));
    assert!(has(&c("<a href=\"http://192.0.2.7/login\">Entra</a>"), Danger, "numerico"));
    assert!(has(&c("<a href=\"https://banca.it@evil.example/\">Entra</a>"), Danger, "ingannare"));
    assert!(has(&c("<a href=\"https://x.example/fattura.exe?a=1\">Fattura</a>"), Warning, "scarica un programma"));
    for good in [
        "<a href=\"https://clic.ditta.it/1\">www.ditta.com</a>",
        "<a href=\"https://nodejs.org/x\">Node.js</a>",
        "<a href=\"https://shop.example.com/\">https://example.com/a</a>",
    ] {
        assert!(!c(good).iter().any(|x| x.level > Info), "{good}")
    }
}
#[test]
fn nearly_equal_names() {
    for d in [
        "microsfot.com",
        "mcrosoft.com",
        "instagramm.com",
        "faceboook.com",
        "nexi-sicurezza.com",
        "inps-rimborsi.com",
        "dhl-consegna.top",
    ] {
        assert!(disguised(d).is_some(), "{d}")
    }
    for d in [
        "paypay.ne.jp",
        "inps.it",
        "servizi.inps.gov.it",
        "aruba.it",
        "hotel-aruba.com",
        "nexi.it",
        "dhl.com",
        "unicredit.it",
        "post.ch",
        "n26.com",
    ] {
        assert!(disguised(d).is_none(), "{d}: {:?}", disguised(d))
    }
    assert!(
        !one_typo_apart("microsoft", "microsoft")
            && !one_typo_apart("micro", "microsoft")
            && !one_typo_apart("", "microsoft")
    );
}
#[test]
fn what_it_asks() {
    let (no, yes) = ("dmarc=none", "dmarc=pass header.from=ditta.it");
    let c = |from: &str, v: &str, h: &str| html(from, v, h);
    let block = "Il tuo account è stato sospeso, <a href=\"https://accedi.example/x\">verifica i tuoi dati</a>";
    assert!(has(&c("Nexi <x@ditta.it>", yes, block), Danger, "Entra dal sito o dall'app di Nexi"));
    assert!(has(&c("Ufficio <x@ditta.it>", no, block), Warning, "Mette fretta"));
    // Verified, or with links to its own site: every service writes like this.
    for (v, h) in [
        (yes, block),
        (no, "Conferma il tuo account: <a href=\"https://www.ditta.it/x\">apri</a>"),
        (no, "Ci vediamo <a href=\"https://altro.example/\">qui</a>"),
    ] {
        assert!(!c("Ufficio <x@ditta.it>", v, h).iter().any(|x| x.level > Info), "{h}")
    }
    assert!(has(
        &c("Corriere <x@ditta.it>", no, "Il tuo pacco è in giacenza: <a href=\"https://paga.pages.dev/\">paga</a>"),
        Danger,
        "paga.pages.dev"
    ));
    assert!(has(
        &c("X <x@ditta.it>", no, "Ti ho ripreso con la webcam. Paga a bc1qxy2kgdygjrsqtzq2n0yrf2493p83kkfjhx0wlh"),
        Danger,
        "ricatto"
    ));
    assert!(!c("X <x@ditta.it>", no, "Vendo una webcam usata").iter().any(|x| x.level > Info));
    assert!(has(&c("X <x@ditta.it>", yes, "Vi comunichiamo che il nostro IBAN è cambiato"), Warning, "IBAN nuovo"));
    assert!(!c("X <x@ditta.it>", yes, "Il nostro IBAN è IT00X").iter().any(|x| x.level > Info));
    for t in [
        "Your account has been suspended",
        "Ihr Konto wurde gesperrt",
        "Please verify your identity",
        "Aggiorna il metodo di pagamento",
    ] {
        assert!(puts_in_a_hurry(t), "{t}")
    }
    for t in ["Verbale della riunione", "Il conto della cena", "Your order has shipped", ""] {
        assert!(!puts_in_a_hurry(t), "{t}")
    }
}
#[test]
fn dangerous_attachments() {
    let a = |name: &str, data: &[u8]| {
        use base64::Engine;
        note(&format!(
            "From: a@b.it\nContent-Type: multipart/mixed; boundary=B\n\n--B\nContent-Type: text/plain\n\nx\n--B\nContent-Type: application/octet-stream\nContent-Disposition: attachment; filename*=utf-8''{}\nContent-Transfer-Encoding: base64\n\n{}\n--B--\n",
            percent_encoding::utf8_percent_encode(name, percent_encoding::NON_ALPHANUMERIC),
            base64::engine::general_purpose::STANDARD.encode(data)
        ))
    };
    assert!(has(&a("fattura.pdf.exe", b"x"), Danger, "travestito"));
    assert!(has(&a("foto.jpg", b"MZ\x90"), Danger, "anche se il nome"));
    assert!(has(&a("fattura\u{202e}fdp.js", b"x"), Danger, "nascondono"));
    assert!(has(&a("ordine.html", b"<x>"), Warning, "pagina web"));
    assert!(has(&a("accesso.html", b"<input name=p type='password'>"), Danger, "accesso finto"));
    assert!(has(&a("listino.xlsm", b"x"), Warning, "macro"));
    assert!(has(&a("contratto.pdf", b"%PDF-1.7"), Good, "tipo pericoloso"));
    let mut z = b"PK\x03\x04".to_vec();
    let from = z.len() as u32;
    z.extend(b"PK\x01\x02");
    z.extend([0; 4]);
    z.extend([1, 0]);
    z.extend([0; 18]);
    z.extend([5, 0]);
    z.extend([0; 16]);
    z.extend(b"a.exe");
    z.extend(b"PK\x05\x06");
    z.extend([0; 12]);
    z.extend(from.to_le_bytes());
    z.extend([0; 2]);
    let l = a("foto.zip", &z);
    assert!(has(&l, Danger, "c'è un programma: a.exe") && has(&l, Warning, "protetto da password"), "{l:?}");
    for i in 0..z.len() {
        inside_zip(&z[..i]);
    }
}
#[test]
fn clamd_replies() {
    assert_eq!(response("stream: OK"), Virus::Cleaned);
    assert_eq!(response("stream: Eicar-Signature FOUND"), Virus::Match("Eicar-Signature".into()));
    for r in ["", "INSTREAM size limit exceeded. ERROR", "stream: x ERROR"] {
        assert_eq!(response(r), Virus::Broken)
    }
    assert_eq!(virus_note("Heuristics.Encrypted.Zip", "x").level, Warning);
    assert_eq!(virus_note("Win.Trojan.A", "x").level, Danger);
    let t = 1_798_000_000_000;
    assert_eq!(signatures_age("ClamAV 1.4.6/27500/Tue Dec  1 10:21:03 2026", t).map(|g| g > 7), Some(true));
    assert_eq!(signatures_age("ClamAV 1.4.6", t), None);
}
