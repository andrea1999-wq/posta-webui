use super::*;
fn example(n: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/invoices").join(n)).unwrap()
}
fn der(tag: u8, d: &[u8]) -> Vec<u8> {
    let mut o = vec![tag, 0x84];
    o.extend((d.len() as u32).to_be_bytes());
    o.extend(d);
    o
}
fn ber(tag: u8, d: &[u8]) -> Vec<u8> {
    let mut o = vec![tag, 0x80];
    o.extend(d);
    o.extend([0, 0]);
    o
}
/// A signed envelope without the signature, with `e` to wrap each level.
fn signed(xml: &[u8], e: fn(u8, &[u8]) -> Vec<u8>, by_pieces: bool) -> Vec<u8> {
    let data =
        if by_pieces { ber(0x24, &xml.chunks(700).flat_map(|c| der(4, c)).collect::<Vec<_>>()) } else { der(4, xml) };
    let oid = |x: u8| vec![6, 9, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 7, x];
    let content = e(0x30, &[oid(1), e(0xa0, &data)].concat());
    e(0x30, &[oid(2), e(0xa0, &e(0x30, &[vec![2, 1, 1], der(0x31, &[]), content, der(0x31, &[])].concat()))].concat())
}
#[test]
fn every_format() {
    for (file, file_format, kind, number, who, recipient_of, lines, total, due_on, bank_account) in [
        (
            "fatturapa.xml",
            "FatturaPA",
            Kind::Invoice,
            "12/A",
            "Bottega Verdi S.r.l.",
            "Ida Neri",
            2,
            "134.20",
            "2027-01-31",
            "IT60X0542811101000000123456",
        ),
        (
            "fatturapa-semplificata.xml",
            "FatturaPA",
            Kind::Invoice,
            "S-7",
            "Bar Esempio",
            "Trasporti Rapidi",
            1,
            "12.20",
            "",
            "",
        ),
        (
            "ubl-peppol.xml",
            "Peppol (UBL)",
            Kind::Invoice,
            "INV-55",
            "Example Supplies Ltd",
            "Buyer Example NV",
            1,
            "121.00",
            "2027-01-15",
            "BE71096123456769",
        ),
        (
            "ubl-credit.xml",
            "XRechnung (UBL)",
            Kind::Credit,
            "GS-3",
            "Muster GmbH",
            "Kunde Beispiel",
            1,
            "119.00",
            "",
            "",
        ),
        (
            "cii-facturx.xml",
            "Factur-X / ZUGFeRD",
            Kind::Invoice,
            "FX-2026-9",
            "Exemple SARL",
            "Client Exemple",
            1,
            "120.00",
            "20270110",
            "FR7630006000011234567890189",
        ),
        (
            "facturae.xml",
            "Facturae",
            Kind::Invoice,
            "A/21",
            "Ejemplo S.L.",
            "Ana García López",
            1,
            "121.00",
            "2027-01-20",
            "ES9121000418450200051332",
        ),
        (
            "ksef.xml",
            "KSeF",
            Kind::Invoice,
            "FV/12/2026",
            "Przykład Sp. z o.o.",
            "Klient Testowy",
            1,
            "123.00",
            "2027-01-10",
            "61109010140000071219812874",
        ),
        (
            "ebinterface.xml",
            "ebInterface",
            Kind::Invoice,
            "RE-81",
            "Beispiel GmbH",
            "Kunde GmbH",
            1,
            "120.00",
            "2027-01-12",
            "AT611904300234573201",
        ),
        (
            "finvoice.xml",
            "Finvoice",
            Kind::Invoice,
            "6684",
            "Esimerkki Oy",
            "Asiakas Oy",
            1,
            "1240,00",
            "20270115",
            "FI2112345600000785",
        ),
        (
            "isdoc.xml",
            "ISDOC",
            Kind::Invoice,
            "FV-2026-1",
            "Dodavatel s.r.o.",
            "Odběratel a.s.",
            1,
            "1210.00",
            "2027-01-29",
            "CZ6508000000192000145399",
        ),
        (
            "nav.xml",
            "NAV",
            Kind::Invoice,
            "2026/00345",
            "Példa Kft",
            "Vevő Kft",
            1,
            "1270.00",
            "2027-01-30",
            "11773016-11111018-00000000",
        ),
        (
            "e-arve.xml",
            "e-arve",
            Kind::Invoice,
            "A-20",
            "Näidis OÜ",
            "Klient AS",
            1,
            "122.00",
            "2027-01-08",
            "EE382200221020145685",
        ),
    ] {
        let l = read(&example(file));
        assert_eq!(l.len(), 1, "{file}");
        let f = &l[0];
        let r = f.installments.first().map(|r| (r.due_on.as_str(), r.bank_account.as_str())).unwrap_or_default();
        assert_eq!(
            (
                &*f.file_format,
                f.kind,
                &*f.number,
                &*f.vendor.name,
                &*f.customer.name,
                f.lines.len(),
                decimal(&f.total),
                r
            ),
            (file_format, kind, number, who, recipient_of, lines, decimal(total), (due_on, bank_account)),
            "{file}"
        );
        assert!(
            f.lines
                .iter()
                .all(|r| !r.text.is_empty() && decimal(&r.amount).is_some() && decimal(&r.tax_rate).is_some()),
            "{file}: {:?}",
            f.lines
        );
        assert!(
            !f.vendor.vat.is_empty() && !f.vendor.address.is_empty() && !f.date.is_empty() && !f.is_signed,
            "{file}: {f:?}"
        );
        assert!(
            file.contains("semplificata")
                || !f.tax_rates.is_empty()
                    && f.tax_rates.iter().all(|a| decimal(&a.tax).is_some() && decimal(&a.taxable).is_some())
                    && decimal(&f.net).is_some(),
            "{file}: {f:?}"
        );
        assert!(
            looks_like(file, "application/octet-stream", Some(&example(file))) && looks_like(file, "x", None),
            "{file}"
        );
    }
}
#[test]
fn signed_and_inside_a_pdf() {
    let xml = example("fatturapa.xml");
    for b in [signed(&xml, der, false), signed(&xml, ber, true), signed(&signed(&xml, ber, true), der, false)] {
        let text = crate::crypto::b64(&b).into_bytes();
        let pem = [
            b"-----BEGIN PKCS7-----\n".to_vec(),
            text.chunks(64).collect::<Vec<_>>().join(&b'\n'),
            b"\n-----END PKCS7-----\n".to_vec(),
        ]
        .concat();
        for x in [&b, &text, &pem] {
            let l = read(x);
            assert!(l.len() == 1 && l[0].number == "12/A" && l[0].is_signed)
        }
        // Cut anywhere, it gives up without crashing.
        for n in (0..b.len()).step_by(97) {
            read(&b[..n]);
        }
    }
    assert!(
        looks_like("IT01_00001.xml.p7m", "application/pkcs7-mime", None)
            && !looks_like("smime.p7m", "application/pkcs7-mime", None)
    );
    let cii = example("cii-facturx.xml");
    let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
    std::io::Write::write_all(&mut z, &cii).unwrap();
    let z = z.finish().unwrap();
    for (filter, data) in [("/Filter /FlateDecode", &z), ("", &cii)] {
        let p = [
            b"%PDF-1.7\n4 0 obj\n<< /Length 9 >>\nstream\nxx endobj\nendstream\nendobj\n5 0 obj\n<< /Type /EmbeddedFile /Subtype /text#2Fxml ".to_vec(),
            filter.into(),
            b" /Params << /Size 12 >> >>\nstream\r\n".to_vec(),
            data.clone(),
            b"\nendstream\nendobj\n%%EOF".to_vec(),
        ]
        .concat();
        let l = read(&p);
        assert!(l.len() == 1 && l[0].number == "FX-2026-9", "{filter}");
        assert!(looks_like("conto.pdf", "application/pdf", Some(&p)));
    }
    assert!(
        !looks_like("conto.pdf", "application/pdf", Some(b"%PDF-1.4 niente"))
            && !looks_like("conto.pdf", "application/pdf", None)
    );
}
#[test]
fn what_is_not_an_invoice() {
    for b in [
        "",
        "ciao",
        "<a/>",
        "<Invoice/>",
        "<html><body/></html>",
        "%PDF-1.4",
        "0\u{80}",
        "<?xml version=\"1.0\"?><!DOCTYPE a [<!ENTITY b \"c\">]><Finvoice>&b;</Finvoice>",
    ] {
        assert!(read(b.as_bytes()).is_empty(), "{b}")
    }
    assert!(
        !looks_like("rapporto.xml", "text/xml", Some(b"<feedback/>"))
            && !looks_like("foto.jpg", "image/jpeg", Some(b"FatturaElettronica"))
    );
    // An empty one is shown empty, and hundreds of nested elements don't break anything.
    assert_eq!(view(&read(b"<Finvoice/>"))["invoices"][0]["total"], "");
    assert!(
        read(("<Finvoice>".to_string() + &"<a>".repeat(200) + &"</a>".repeat(200) + "</Finvoice>").as_bytes()).len()
            == 1
    );
    // Old files in Latin-1 and those in UTF-16.
    let f = "<Finvoice><SellerPartyDetails><SellerOrganisationName>Pökö</SellerOrganisationName></SellerPartyDetails></Finvoice>";
    let latin: Vec<u8> = f.chars().map(|c| c as u8).collect();
    let sixteen: Vec<u8> = [0xff, 0xfe].into_iter().chain(f.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    for b in [latin, sixteen] {
        assert_eq!(read(&b)[0].vendor.name, "Pökö")
    }
}
#[test]
fn numbers_and_dates() {
    assert_eq!(
        (
            money("1234567.5", "EUR"),
            money("-0.123456", "PLN"),
            number("2.000", 0),
            number("abc", 2),
            percent("22.00"),
            percent("zw")
        ),
        (
            "1.234.567,50\u{a0}€".into(),
            "-0,123456\u{a0}PLN".into(),
            "2".into(),
            "abc".into(),
            "22%".into(),
            "zw".into()
        )
    );
    assert_eq!(
        (date("2026-12-07"), date("20261207"), date("2026-12-07T10:00:00"), date("domani")),
        ("07/12/2026".into(), "07/12/2026".into(), "07/12/2026".into(), "domani".into())
    );
    crate::language::sync_scope(crate::language::Language::En, || {
        assert_eq!((money("1234.5", "EUR"), date("2026-12-07")), ("1,234.50\u{a0}€".into(), "7 Dec 2026".into()))
    });
    assert_eq!(
        (sum(&["0.10".into(), "0.20".into()]), sum(&["1".into(), "x".into()]), sum(&[])),
        ("0.30000000".into(), String::new(), String::new())
    );
}
#[test]
fn how_it_looks() {
    let v = view(&read(&example("fatturapa.xml")));
    let f = &v["invoices"][0];
    assert_eq!(
        (&f["title"], &f["date"], &f["total"], &f["signed"]),
        (&json!("Fattura 12/A"), &json!("27/12/2026"), &json!("134,20\u{a0}€"), &json!(false))
    );
    let titles: Vec<_> = f["sections"].as_array().unwrap().iter().map(|s| s["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["Chi vende", "Chi compra", "Voci", "Imposte", "Totali", "Pagamento", "Altro"]);
    assert_eq!(
        f["sections"][2]["rows"][0],
        json!({ "label": "Tavolo di legno", "note": "2 pz × 50,00\u{a0}€ · IVA 22%", "value": "100,00\u{a0}€" })
    );
    assert!(f["sections"][5]["rows"].to_string().contains("31/01/2027"));
}
