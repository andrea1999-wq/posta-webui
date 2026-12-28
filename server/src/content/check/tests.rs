use super::*;
fn note(crudo: &str) -> Vec<Nota> {
    let c = crudo.replace('\n', "\r\n");
    let m = msg::leggi(c.as_bytes());
    // The real sanitizing runs in a separate process: here the HTML as is will do.
    let p = m.html.as_ref().map(|h| Pulito { html: h.clone(), css: String::new(), bloccate: 0, elaborato: false, cid: Default::default(), remote: vec![], pixel: 0, traccia: vec![], passati: vec![] });
    let mut l = vec![];
    let verificato = mittente(c.as_bytes(), &m, &mut l);
    richieste(&m, p.as_ref(), verificato, &mut l);
    collegamenti(&m, p.as_ref(), None, &mut l);
    allegati(&m, &mut l);
    l
}
fn html(da: &str, verifica: &str, corpo: &str) -> Vec<Nota> { note(&format!("Authentication-Results: mx.x.it; {verifica}\nFrom: {da}\nSubject: x\nContent-Type: text/html; charset=utf-8\n\n{corpo}")) }
fn ha(l: &[Nota], livello: Livello, t: &str) -> bool { l.iter().any(|x| x.level == livello && x.text.contains(t)) }

#[test]
fn domini() {
    for (d, p) in [("a.b.example.com", "example.com"), ("mail.bbc.co.uk", "bbc.co.uk"), ("example.de", "example.de"), ("co.uk", "co.uk"), ("x.y.it", "y.it")] { assert_eq!(proprietario(d), p) }
    for d in ["paypa1.com", "paypal-sicurezza.com", "paypal.com.accesso.ru", "arnazon.de", "login.microsoft-365.net", "xn--pypal-4ve.com", "g00gle.it"] { assert!(travestito(d).is_some(), "{d}") }
    for d in ["paypal.support", "secure.amazon.shop", "microsoft.tk"] { assert!(travestito(d).is_some_and(|t| t.contains("imita")), "{d}") }
    for d in ["amazon.co.uk", "google.dev", "apple.example", "paypal.com", "mail.paypal.it", "email.amazon.de", "accounts.google.com", "pineapple.com", "müller.de", "xn--mller-kva.de", "sparkasse-berlin.de", "email.apple.com", "facebookmail.com", "example.org", "meta.stackexchange.com", "hotel-booking.com"] { assert!(travestito(d).is_none(), "{d}: {:?}", travestito(d)) }
}
#[test]
fn mittenti() {
    let l = html("Google <no-reply@accounts.google.com>", "dmarc=pass header.from=accounts.google.com", "<a href=\"https://myaccount.google.com/x\">Controlla</a>");
    assert!(l.iter().all(|x| x.level == Bene), "{l:?}");
    assert!(ha(&html("Banca <a@banca.it>", "dmarc=fail header.from=banca.it", ""), Danger, "fallito"));
    assert!(ha(&html("PayPal Servizio <x@offerte.example>", "dmarc=pass header.from=offerte.example", ""), Warning, "Si presenta come PayPal"));
    assert!(ha(&html("\"info@banca.it\" <x@offerte.example>", "dmarc=none", ""), Danger, "Il nome mostra"));
    assert!(!html("Mela Rossi <m@applicando.it>", "dmarc=pass", "").iter().any(|x| x.level > Info));
    assert!(ha(&note("From: Ditta <a@ditta.it>\nReply-To: b@gmail.com\n\nx"), Warning, "casella gratuita"));
    // A certified envelope: two addresses by design, but only from a known provider, and calm only if verified.
    let busta = |da: &str, esito: &str| html(&format!("\"Per conto di: anna@studio.example\" <posta-certificata@{da}>"), &format!("dmarc={esito} header.from={da}"), "");
    let vera = busta("pec.aruba.it", "pass");
    assert!(ha(&vera, Info, "per conto di anna@studio.example") && vera.iter().all(|x| x.level < Warning), "{vera:?}");
    assert!(ha(&busta("pec.aruba.it", "none"), Warning, "busta PEC") && ha(&busta("pec.aruba.it", "fail"), Danger, "fallito"));
    for finto in ["offerte.example", "falsaaruba.it", "aruba.it.offerte.example"] { assert!(ha(&busta(finto, "pass"), Danger, "Il nome mostra"), "{finto}") }
    // Google Calendar: replies go to the organiser. Only if it's really Google.
    let evento = |esito: &str| note(&format!("Authentication-Results: mx.x.it; dmarc={esito} header.from=google.com\nFrom: Google Calendar <calendar-notification@google.com>\nReply-To: anna@gmail.com\n\nx"));
    assert!(!evento("pass").iter().any(|x| x.level > Info) && ha(&evento("pass"), Info, "anna@gmail.com") && ha(&evento("none"), Warning, "casella gratuita"));
    // A genuine signature from another domain doesn't vouch for this sender.
    assert!(!ha(&html("A <a@banca.it>", "dmarc=pass header.from=altro.it", ""), Bene, "verificato"));
}
#[test]
fn verifica_inventata() {
    let v = |sopra: &str| note(&format!("{sopra}\nFrom: Banca <a@banca.it>\n\nx"));
    let buona = |l: Vec<Nota>| ha(&l, Bene, "è verificato");
    let esiti = "dkim=pass header.d=banca.it; dmarc=pass header.from=banca.it";
    assert!(buona(v(&format!("Received: from x (x [192.0.2.1])\n\tby mx.casella.it with ESMTPS id 1; Tue, 1 Dec 2026\nAuthentication-Results: mx.casella.it; {esiti}"))));
    assert!(buona(v(&format!("Received: from x by AM1.eurprd01.prod.outlook.com; x\nAuthentication-Results: spf=pass smtp.mailfrom=banca.it; {esiti}"))));
    assert!(buona(v(&format!("Authentication-Results: casella; {esiti}\nReceived: from x by mx.casella.it; x"))));
    // The mailbox does no checks and the line was written by the sender.
    for falso in ["mx.ladro.example", "spf=pass", ""] {
        let l = v(&format!("Received: from x by mx.casella.it; x\nAuthentication-Results: {falso}; {esiti}"));
        assert!(!buona(l.clone()) && ha(&l, Info, "non è una prova"), "{falso}: {l:?}");
    }
}
#[test]
fn messaggi_costruiti_per_bloccare() {
    let t = std::time::Instant::now();
    let mut corpo = "<a href=\"https://a.example/\">".repeat(60_000);
    corpo += &"<a href=\"https://a.example/\">https://b.example</a>".repeat(20_000);
    corpo += &format!("<a href=\"https://{}@x.example/\">{}</a>", "a".repeat(500_000), "<".repeat(500_000));
    html("A <a@ditta.it>", &format!("dmarc=pass {}", "(".repeat(200_000)), &corpo);
    let mut m = String::from("From: a@b.it\nContent-Type: multipart/mixed; boundary=B\n\n");
    for i in 0..5000 { m += &format!("--B\nContent-Disposition: attachment; filename=\"{i}.exe\"\n\nMZ\n") }
    let r = referto(note(&(m + "--B--\n")));
    assert!(r.verdict == Danger && r.notes.len() <= 40);
    let mut z = b"PK\x01\x02".repeat(2_000_000);
    z.extend(b"PK\x05\x06"); z.extend([0; 18]);
    dentro_zip(&z);
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
}
#[test]
fn collegamenti_ingannevoli() {
    let c = |h: &str| html("A <a@ditta.it>", "dmarc=pass header.from=ditta.it", h);
    assert!(ha(&c("<a href=\"https://evil.example/x\"><b>www.banca.it</b></a>"), Warning, "mostra banca.it ma porta a evil.example"));
    assert!(ha(&c("<a href=\"http://192.0.2.7/login\">Entra</a>"), Danger, "numerico"));
    assert!(ha(&c("<a href=\"https://banca.it@evil.example/\">Entra</a>"), Danger, "ingannare"));
    assert!(ha(&c("<a href=\"https://x.example/fattura.exe?a=1\">Fattura</a>"), Warning, "scarica un programma"));
    for buono in ["<a href=\"https://clic.ditta.it/1\">www.ditta.com</a>", "<a href=\"https://nodejs.org/x\">Node.js</a>", "<a href=\"https://shop.example.com/\">https://example.com/a</a>"] { assert!(!c(buono).iter().any(|x| x.level > Info), "{buono}") }
}
#[test]
fn nomi_quasi_uguali() {
    for d in ["microsfot.com", "mcrosoft.com", "instagramm.com", "faceboook.com", "nexi-sicurezza.com", "inps-rimborsi.com", "dhl-consegna.top"] { assert!(travestito(d).is_some(), "{d}") }
    for d in ["paypay.ne.jp", "inps.it", "servizi.inps.gov.it", "aruba.it", "hotel-aruba.com", "nexi.it", "dhl.com", "unicredit.it", "post.ch", "n26.com"] { assert!(travestito(d).is_none(), "{d}: {:?}", travestito(d)) }
    assert!(!quasi("microsoft", "microsoft") && !quasi("micro", "microsoft") && !quasi("", "microsoft"));
}
#[test]
fn che_cosa_chiede() {
    let (no, si) = ("dmarc=none", "dmarc=pass header.from=ditta.it");
    let c = |da: &str, v: &str, h: &str| html(da, v, h);
    let blocco = "Il tuo account è stato sospeso, <a href=\"https://accedi.example/x\">verifica i tuoi dati</a>";
    assert!(ha(&c("Nexi <x@ditta.it>", si, blocco), Danger, "Entra dal sito o dall'app di Nexi"));
    assert!(ha(&c("Ufficio <x@ditta.it>", no, blocco), Warning, "Mette fretta"));
    // Verified, or with links to its own site: every service writes like this.
    for (v, h) in [(si, blocco), (no, "Conferma il tuo account: <a href=\"https://www.ditta.it/x\">apri</a>"), (no, "Ci vediamo <a href=\"https://altro.example/\">qui</a>")] { assert!(!c("Ufficio <x@ditta.it>", v, h).iter().any(|x| x.level > Info), "{h}") }
    assert!(ha(&c("Corriere <x@ditta.it>", no, "Il tuo pacco è in giacenza: <a href=\"https://paga.pages.dev/\">paga</a>"), Danger, "paga.pages.dev"));
    assert!(ha(&c("X <x@ditta.it>", no, "Ti ho ripreso con la webcam. Paga a bc1qxy2kgdygjrsqtzq2n0yrf2493p83kkfjhx0wlh"), Danger, "ricatto"));
    assert!(!c("X <x@ditta.it>", no, "Vendo una webcam usata").iter().any(|x| x.level > Info));
    assert!(ha(&c("X <x@ditta.it>", si, "Vi comunichiamo che il nostro IBAN è cambiato"), Warning, "IBAN nuovo"));
    assert!(!c("X <x@ditta.it>", si, "Il nostro IBAN è IT00X").iter().any(|x| x.level > Info));
    for t in ["Your account has been suspended", "Ihr Konto wurde gesperrt", "Please verify your identity", "Aggiorna il metodo di pagamento"] { assert!(mette_fretta(t), "{t}") }
    for t in ["Verbale della riunione", "Il conto della cena", "Your order has shipped", ""] { assert!(!mette_fretta(t), "{t}") }
}
#[test]
fn allegati_pericolosi() {
    let a = |nome: &str, dati: &[u8]| { use base64::Engine; note(&format!("From: a@b.it\nContent-Type: multipart/mixed; boundary=B\n\n--B\nContent-Type: text/plain\n\nx\n--B\nContent-Type: application/octet-stream\nContent-Disposition: attachment; filename*=utf-8''{}\nContent-Transfer-Encoding: base64\n\n{}\n--B--\n", percent_encoding::utf8_percent_encode(nome, percent_encoding::NON_ALPHANUMERIC), base64::engine::general_purpose::STANDARD.encode(dati))) };
    assert!(ha(&a("fattura.pdf.exe", b"x"), Danger, "travestito"));
    assert!(ha(&a("foto.jpg", b"MZ\x90"), Danger, "anche se il nome"));
    assert!(ha(&a("fattura\u{202e}fdp.js", b"x"), Danger, "nascondono"));
    assert!(ha(&a("ordine.html", b"<x>"), Warning, "pagina web"));
    assert!(ha(&a("accesso.html", b"<input name=p type='password'>"), Danger, "accesso finto"));
    assert!(ha(&a("listino.xlsm", b"x"), Warning, "macro"));
    assert!(ha(&a("contratto.pdf", b"%PDF-1.7"), Bene, "tipo pericoloso"));
    let mut z = b"PK\x03\x04".to_vec();
    let da = z.len() as u32;
    z.extend(b"PK\x01\x02"); z.extend([0; 4]); z.extend([1, 0]); z.extend([0; 18]); z.extend([5, 0]); z.extend([0; 16]); z.extend(b"a.exe");
    z.extend(b"PK\x05\x06"); z.extend([0; 12]); z.extend(da.to_le_bytes()); z.extend([0; 2]);
    let l = a("foto.zip", &z);
    assert!(ha(&l, Danger, "c'è un programma: a.exe") && ha(&l, Warning, "protetto da password"), "{l:?}");
    for i in 0..z.len() { dentro_zip(&z[..i]); }
}
#[test]
fn risposte_di_clamd() {
    assert_eq!(risposta("stream: OK"), Virus::Pulito);
    assert_eq!(risposta("stream: Eicar-Signature FOUND"), Virus::Trovato("Eicar-Signature".into()));
    for r in ["", "INSTREAM size limit exceeded. ERROR", "stream: x ERROR"] { assert_eq!(risposta(r), Virus::Guasto) }
    assert_eq!(nota_virus("Heuristics.Encrypted.Zip", "x").level, Warning);
    assert_eq!(nota_virus("Win.Trojan.A", "x").level, Danger);
    let t = 1_798_000_000_000;
    assert_eq!(eta_firme("ClamAV 1.4.6/27500/Tue Dec  1 10:21:03 2026", t).map(|g| g > 7), Some(true));
    assert_eq!(eta_firme("ClamAV 1.4.6", t), None);
}
