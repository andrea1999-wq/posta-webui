use super::*;
fn zip(f: &[(&str, &[u8])]) -> Vec<u8> {
    crate::zip::archive(
        "x",
        &f.iter()
            .map(|(n, d)| crate::compose::File { name: (*n).into(), kind: String::new(), data: d.to_vec() })
            .collect::<Vec<_>>(),
    )
}
fn without(b: &[u8]) -> Vec<What> {
    examine(&[("a".into(), b.to_vec())], None, vec![]).into_iter().map(|t| t.what).collect()
}
#[test]
fn rules_look_inside_archives_too() {
    let (r, routes) = compile(
        "rule VERO { meta: score = 80 strings: $a = \"finto-virus\" condition: $a }\nrule ROTTA { condition: boh }\nrule SUSP_FORSE { strings: $a = \"finto-forse\" condition: $a }\n",
    );
    assert_eq!((r.iter().count(), routes), (2, 1), "una regola sbagliata non toglie le altre");
    // What is written on disk works the same.
    let r = yara_x::Rules::deserialize(r.serialize().unwrap()).unwrap();
    let file = [
        ("pulito.txt".to_string(), b"ciao".to_vec()),
        ("a.zip".into(), zip(&[("dentro.zip", &zip(&[("b.bin", b"un finto-virus qui")])), ("c.txt", b"finto-forse")])),
    ];
    let l = examine(&file, Some(yara_x::Scanner::new(&r)), vec![]);
    assert_eq!(
        l.iter().map(|t| (t.file, &t.what)).collect::<Vec<_>>(),
        [(1, &What::Virus("VERO".into())), (1, &What::Suspicion("SUSP_FORSE".into()))]
    );
    assert!(l[0].inside.as_deref().is_some_and(|d| d.ends_with("dentro.zip")));
}
#[test]
fn known_fingerprints() {
    let l = fingerprints(rows(
        format!(
            "# sha256\n\"2026-12-27\", \"{}\", \"d41d8cd98f00b204e9800998ecf8427e\"\n",
            crypto::sha256_hex(b"cattivo")
        )
        .as_bytes(),
    ));
    let d = std::env::temp_dir().join(format!("posta-virus-{}", crypto::new_id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("impronte");
    merge(&f, l, 1000).unwrap();
    merge(&f, vec![item("altro")], 1001).unwrap();
    let b = std::fs::read(&f).unwrap();
    assert_eq!(b.len(), 40);
    assert_eq!(
        examine(&[("a".into(), b"cattivo".to_vec()), ("b".into(), b"buono".to_vec())], None, b),
        [Match { file: 0, inside: None, what: What::Virus("MalwareBazaar".into()) }]
    );
    merge(&f, vec![], 1000 + REMEMBERS).unwrap();
    assert_eq!(std::fs::read(&f).unwrap().len(), 20, "le vecchie si dimenticano");
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn known_sites() {
    let d = std::env::temp_dir().join(format!("posta-siti-{}", crypto::new_id()));
    let e = Lists::fresh(&d, None, None);
    std::fs::create_dir_all(&e.dir).unwrap();
    // Compressed, as it comes from the service.
    let gz = {
        use std::io::Write;
        let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::default());
        z.write_all("# id,url\n\"1\",\"2026-12-27\",\"http://cattivo.example/a.exe\",\"online\",\"https://urlhaus.abuse.ch/url/1/\"\n\"2\",\"2026-12-27\",\"https://github.com/x/y/z.zip\",\"online\"\n".as_bytes()).unwrap();
        z.finish().unwrap()
    };
    merge(&e.dir.join("siti"), sites(rows(&gz)), 1).unwrap();
    let u = |s: &str| url::Url::parse(s).unwrap();
    let l = e.dangerous(&[
        u("https://cattivo.example/a.exe#x"),
        u("https://cattivo.example/altro"),
        u("https://github.com/x/y/z.zip"),
        u("https://github.com/anna"),
        u("https://urlhaus.abuse.ch/url/1/"),
    ]);
    assert_eq!(l.iter().map(|x| x.1).collect::<Vec<_>>(), [true, false, true]);
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn pdf() {
    assert_eq!(
        without(b"%PDF-1.7\n1 0 obj <</OpenAction 2 0 R>> 2 0 obj <</S /JavaScript /JS (app.alert(1))>>"),
        [What::SelfStartingPdf]
    );
    assert_eq!(without(b"%PDF-1.7\n<</OpenAction <</S /Launch /F (cmd.exe)>>>>"), [What::PdfLaunches]);
    assert_eq!(without(b"%PDF-1.7\n<</JS (calcola())>> un modulo da riempire"), []);
    let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
    z.write_all(b"<</AA 3 0 R>> <</S/JavaScript/JS(x)>>").unwrap();
    let b = [&b"%PDF-1.7\n<</Type /ObjStm /N 2>>\nstream\n"[..], &z.finish().unwrap(), b"\nendstream"].concat();
    assert_eq!(without(&b), [What::SelfStartingPdf], "anche nella parte compressa");
}
/// The example of the specification (MS-OVBA 3.2.2).
#[test]
fn compressed_macros() {
    let b = [
        0x01, 0x2F, 0xB0, 0x00, 0x23, 0x61, 0x61, 0x61, 0x62, 0x63, 0x64, 0x65, 0x82, 0x66, 0x00, 0x70, 0x61, 0x67,
        0x68, 0x69, 0x6A, 0x01, 0x38, 0x08, 0x61, 0x6B, 0x6C, 0x00, 0x30, 0x6D, 0x6E, 0x6F, 0x70, 0x06, 0x71, 0x02,
        0x70, 0x04, 0x10, 0x72, 0x73, 0x74, 0x75, 0x76, 0x10, 0x77, 0x78, 0x79, 0x7A, 0x00, 0x3C,
    ];
    assert_eq!(String::from_utf8_lossy(&unroll(&b)), "#aaabcdefaaaaghijaaaaaklaaamnopqaaaaaaaaaaaarstuvwxyzaaa");
    for i in 0..b.len() {
        unroll(&b[..i]);
    }
}
#[test]
fn macros_in_documents() {
    // Uncompressed block of literals: eight letters after every zero.
    let doc = |code: &str| {
        let mut d = vec![];
        for p in code.as_bytes().chunks(8) {
            d.push(0);
            d.extend(p)
        }
        let t = (0xb000 | (d.len() - 1)) as u16;
        let mut c = cfb::CompoundFile::create(Cursor::new(vec![])).unwrap();
        c.create_storage("/VBA").unwrap();
        c.create_stream("/VBA/Module1")
            .unwrap()
            .write_all(&[&[7, 7, 7, 1][..], &t.to_le_bytes(), &d].concat())
            .unwrap();
        c.into_inner().into_inner()
    };
    let bad = doc(
        "Attribute VB_Name = \"Module1\"\r\nSub AutoOpen()\r\nCreateObject(\"WScript.Shell\").Run \"x\"\r\nEnd Sub\r\n",
    );
    assert_eq!(without(&bad), [What::SelfStartingMacro]);
    assert_eq!(
        without(&zip(&[("vbaProject.bin", &bad)])),
        [What::SelfStartingMacro],
        "nei documenti nuovi sta in un archivio"
    );
    assert_eq!(without(&doc("Attribute VB_Name = \"Module1\"\r\nSub Somma()\r\nEnd Sub\r\n")), [What::Macro]);
    assert_eq!(without(&doc("Attribute VB_Name = \"Foglio1\"\r\n")), []);
}
#[test]
fn badly_built_archives() {
    let b = zip(&[("a.txt", &[0; 5000])]);
    assert_eq!(unpack(&b, 1000)[0].1.len(), 1000, "non oltre il limite");
    for i in 0..b.len() {
        let mut x = b.clone();
        x[i] ^= 0xff;
        unpack(&x, 10_000);
        unpack(&b[..i], 10_000);
    }
    assert_eq!(without(&zip(&[("a.txt", b"MZ programma")])), [What::Program]);
}
