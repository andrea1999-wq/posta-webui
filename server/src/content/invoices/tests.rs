use super::*;
fn esempio(n: &str) -> Vec<u8> { std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/invoices").join(n)).unwrap() }
fn der(tag: u8, d: &[u8]) -> Vec<u8> { let mut o = vec![tag, 0x84]; o.extend((d.len() as u32).to_be_bytes()); o.extend(d); o }
fn ber(tag: u8, d: &[u8]) -> Vec<u8> { let mut o = vec![tag, 0x80]; o.extend(d); o.extend([0, 0]); o }
/// A signed envelope without the signature, with `e` to wrap each level.
fn firmato(xml: &[u8], e: fn(u8, &[u8]) -> Vec<u8>, a_pezzi: bool) -> Vec<u8> {
    let dati = if a_pezzi { ber(0x24, &xml.chunks(700).flat_map(|c| der(4, c)).collect::<Vec<_>>()) } else { der(4, xml) };
    let oid = |x: u8| vec![6, 9, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 7, x];
    let contenuto = e(0x30, &[oid(1), e(0xa0, &dati)].concat());
    e(0x30, &[oid(2), e(0xa0, &e(0x30, &[vec![2, 1, 1], der(0x31, &[]), contenuto, der(0x31, &[])].concat()))].concat())
}
#[test]
fn ogni_formato() {
    for (file, formato, tipo, numero, chi, a_chi, righe, totale, scade, conto) in [
        ("fatturapa.xml", "FatturaPA", Tipo::Fattura, "12/A", "Bottega Verdi S.r.l.", "Ida Neri", 2, "134.20", "2027-01-31", "IT60X0542811101000000123456"),
        ("fatturapa-semplificata.xml", "FatturaPA", Tipo::Fattura, "S-7", "Bar Esempio", "Trasporti Rapidi", 1, "12.20", "", ""),
        ("ubl-peppol.xml", "Peppol (UBL)", Tipo::Fattura, "INV-55", "Example Supplies Ltd", "Buyer Example NV", 1, "121.00", "2027-01-15", "BE71096123456769"),
        ("ubl-credit.xml", "XRechnung (UBL)", Tipo::Credito, "GS-3", "Muster GmbH", "Kunde Beispiel", 1, "119.00", "", ""),
        ("cii-facturx.xml", "Factur-X / ZUGFeRD", Tipo::Fattura, "FX-2026-9", "Exemple SARL", "Client Exemple", 1, "120.00", "20270110", "FR7630006000011234567890189"),
        ("facturae.xml", "Facturae", Tipo::Fattura, "A/21", "Ejemplo S.L.", "Ana García López", 1, "121.00", "2027-01-20", "ES9121000418450200051332"),
        ("ksef.xml", "KSeF", Tipo::Fattura, "FV/12/2026", "Przykład Sp. z o.o.", "Klient Testowy", 1, "123.00", "2027-01-10", "61109010140000071219812874"),
        ("ebinterface.xml", "ebInterface", Tipo::Fattura, "RE-81", "Beispiel GmbH", "Kunde GmbH", 1, "120.00", "2027-01-12", "AT611904300234573201"),
        ("finvoice.xml", "Finvoice", Tipo::Fattura, "6684", "Esimerkki Oy", "Asiakas Oy", 1, "1240,00", "20270115", "FI2112345600000785"),
        ("isdoc.xml", "ISDOC", Tipo::Fattura, "FV-2026-1", "Dodavatel s.r.o.", "Odběratel a.s.", 1, "1210.00", "2027-01-29", "CZ6508000000192000145399"),
        ("nav.xml", "NAV", Tipo::Fattura, "2026/00345", "Példa Kft", "Vevő Kft", 1, "1270.00", "2027-01-30", "11773016-11111018-00000000"),
        ("e-arve.xml", "e-arve", Tipo::Fattura, "A-20", "Näidis OÜ", "Klient AS", 1, "122.00", "2027-01-08", "EE382200221020145685"),
    ] {
        let l = leggi(&esempio(file));
        assert_eq!(l.len(), 1, "{file}");
        let f = &l[0];
        let r = f.rate.first().map(|r| (r.scade.as_str(), r.conto.as_str())).unwrap_or_default();
        assert_eq!((&*f.formato, f.tipo, &*f.numero, &*f.venditore.nome, &*f.cliente.nome, f.righe.len(), decimale(&f.totale), r), (formato, tipo, numero, chi, a_chi, righe, decimale(totale), (scade, conto)), "{file}");
        assert!(f.righe.iter().all(|r| !r.testo.is_empty() && decimale(&r.importo).is_some() && decimale(&r.aliquota).is_some()), "{file}: {:?}", f.righe);
        assert!(!f.venditore.iva.is_empty() && !f.venditore.indirizzo.is_empty() && !f.data.is_empty() && !f.firmata, "{file}: {f:?}");
        assert!(file.contains("semplificata") || !f.aliquote.is_empty() && f.aliquote.iter().all(|a| decimale(&a.imposta).is_some() && decimale(&a.imponibile).is_some()) && decimale(&f.netto).is_some(), "{file}: {f:?}");
        assert!(sembra(file, "application/octet-stream", Some(&esempio(file))) && sembra(file, "x", None), "{file}");
    }
}
#[test]
fn firmate_e_dentro_un_pdf() {
    let xml = esempio("fatturapa.xml");
    for b in [firmato(&xml, der, false), firmato(&xml, ber, true), firmato(&firmato(&xml, ber, true), der, false)] {
        let testo = crate::crypto::b64(&b).into_bytes();
        let pem = [b"-----BEGIN PKCS7-----\n".to_vec(), testo.chunks(64).collect::<Vec<_>>().join(&b'\n'), b"\n-----END PKCS7-----\n".to_vec()].concat();
        for x in [&b, &testo, &pem] { let l = leggi(x); assert!(l.len() == 1 && l[0].numero == "12/A" && l[0].firmata) }
        // Cut anywhere, it gives up without crashing.
        for n in (0..b.len()).step_by(97) { leggi(&b[..n]); }
    }
    assert!(sembra("IT01_00001.xml.p7m", "application/pkcs7-mime", None) && !sembra("smime.p7m", "application/pkcs7-mime", None));
    let cii = esempio("cii-facturx.xml");
    let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
    std::io::Write::write_all(&mut z, &cii).unwrap();
    let z = z.finish().unwrap();
    for (filtro, dati) in [("/Filter /FlateDecode", &z), ("", &cii)] {
        let p = [b"%PDF-1.7\n4 0 obj\n<< /Length 9 >>\nstream\nxx endobj\nendstream\nendobj\n5 0 obj\n<< /Type /EmbeddedFile /Subtype /text#2Fxml ".to_vec(), filtro.into(), b" /Params << /Size 12 >> >>\nstream\r\n".to_vec(), dati.clone(), b"\nendstream\nendobj\n%%EOF".to_vec()].concat();
        let l = leggi(&p);
        assert!(l.len() == 1 && l[0].numero == "FX-2026-9", "{filtro}");
        assert!(sembra("conto.pdf", "application/pdf", Some(&p)));
    }
    assert!(!sembra("conto.pdf", "application/pdf", Some(b"%PDF-1.4 niente")) && !sembra("conto.pdf", "application/pdf", None));
}
#[test]
fn quello_che_non_e_una_fattura() {
    for b in ["", "ciao", "<a/>", "<Invoice/>", "<html><body/></html>", "%PDF-1.4", "0\u{80}", "<?xml version=\"1.0\"?><!DOCTYPE a [<!ENTITY b \"c\">]><Finvoice>&b;</Finvoice>"] { assert!(leggi(b.as_bytes()).is_empty(), "{b}") }
    assert!(!sembra("rapporto.xml", "text/xml", Some(b"<feedback/>")) && !sembra("foto.jpg", "image/jpeg", Some(b"FatturaElettronica")));
    // An empty one is shown empty, and hundreds of nested elements don't break anything.
    assert_eq!(vista(&leggi(b"<Finvoice/>"))["invoices"][0]["total"], "");
    assert!(leggi(("<Finvoice>".to_string() + &"<a>".repeat(200) + &"</a>".repeat(200) + "</Finvoice>").as_bytes()).len() == 1);
    // Old files in Latin-1 and those in UTF-16.
    let f = "<Finvoice><SellerPartyDetails><SellerOrganisationName>Pökö</SellerOrganisationName></SellerPartyDetails></Finvoice>";
    let latino: Vec<u8> = f.chars().map(|c| c as u8).collect();
    let sedici: Vec<u8> = [0xff, 0xfe].into_iter().chain(f.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    for b in [latino, sedici] { assert_eq!(leggi(&b)[0].venditore.nome, "Pökö") }
}
#[test]
fn numeri_e_date() {
    assert_eq!((soldi("1234567.5", "EUR"), soldi("-0.123456", "PLN"), numero("2.000", 0), numero("abc", 2), percento("22.00"), percento("zw")), ("1.234.567,50\u{a0}€".into(), "-0,123456\u{a0}PLN".into(), "2".into(), "abc".into(), "22%".into(), "zw".into()));
    assert_eq!((data("2026-12-07"), data("20261207"), data("2026-12-07T10:00:00"), data("domani")), ("07/12/2026".into(), "07/12/2026".into(), "07/12/2026".into(), "domani".into()));
    crate::language::qui(crate::language::Lingua::En, || assert_eq!((soldi("1234.5", "EUR"), data("2026-12-07")), ("1,234.50\u{a0}€".into(), "7 Dec 2026".into())));
    assert_eq!((somma(&["0.10".into(), "0.20".into()]), somma(&["1".into(), "x".into()]), somma(&[])), ("0.30000000".into(), String::new(), String::new()));
}
#[test]
fn come_si_vede() {
    let v = vista(&leggi(&esempio("fatturapa.xml")));
    let f = &v["invoices"][0];
    assert_eq!((&f["title"], &f["date"], &f["total"], &f["signed"]), (&json!("Fattura 12/A"), &json!("27/12/2026"), &json!("134,20\u{a0}€"), &json!(false)));
    let titoli: Vec<_> = f["sections"].as_array().unwrap().iter().map(|s| s["title"].as_str().unwrap()).collect();
    assert_eq!(titoli, ["Chi vende", "Chi compra", "Voci", "Imposte", "Totali", "Pagamento", "Altro"]);
    assert_eq!(f["sections"][2]["rows"][0], json!({ "label": "Tavolo di legno", "note": "2 pz × 50,00\u{a0}€ · IVA 22%", "value": "100,00\u{a0}€" }));
    assert!(f["sections"][5]["rows"].to_string().contains("31/01/2027"));
}
