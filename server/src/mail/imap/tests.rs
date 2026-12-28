use super::*;
#[test]
fn date_e_stati() {
    assert_eq!(data_interna(" 1-Jan-2026 13:30:00 +0130"), Some(1767268800000));
    assert_eq!(data_interna("01-Jan-2026 10:30:00 -0130"), Some(1767268800000));
    assert_eq!(data_interna(&scrivi_data(1767268800000)), Some(1767268800000));
    assert_eq!(data_interna("rotta"), None);
    let b = b"P3 OK [COPYUID 7 1:2 5,9] fatto\r\n";
    let (t, s, _) = testata(b).unwrap();
    let s = s.unwrap();
    assert_eq!((t, s.testo.as_str(), s.codice[3].testo().unwrap().as_str()), (&b"P3"[..], "fatto", "5,9"));
    assert!(testata(b"* 3 EXISTS\r\n").unwrap().1.is_none());
}
