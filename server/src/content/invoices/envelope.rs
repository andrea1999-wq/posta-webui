//! What is around the XML: a signature, a PDF.
use super::*;

/// One element of a signed envelope: tag, start and end of the content, where the next one starts. Italian invoices are
/// often written in pieces without a length (BER), which the usual certificate readers refuse.
pub(super) fn elemento(b: &[u8], i: usize, livello: u8) -> Option<(u8, usize, usize, usize)> {
    if livello > 16 { return None }
    let (tag, l) = (*b.get(i)?, *b.get(i + 1)?);
    if tag & 0x1f == 0x1f { return None }
    let da = i + 2;
    if l < 0x80 { let a = da + l as usize; return (a <= b.len()).then_some((tag, da, a, a)) }
    if l == 0x80 {
        let mut p = da;
        while b.get(p..p + 2)? != [0, 0] { p = elemento(b, p, livello + 1)?.3; }
        return Some((tag, da, p, p + 2));
    }
    let n = (l & 0x7f) as usize;
    if n > 4 { return None }
    let lungo = b.get(da..da + n)?.iter().fold(0usize, |a, x| a << 8 | *x as usize);
    let (da, a) = (da + n, (da + n).checked_add(lungo)?);
    (a <= b.len()).then_some((tag, da, a, a))
}
pub(super) fn figli(b: &[u8], da: usize, a: usize) -> Vec<(u8, usize, usize)> {
    let (mut l, mut i) = (vec![], da);
    while i < a && l.len() < 100_000 { let Some((t, x, y, dopo)) = elemento(b, i, 0) else { break }; l.push((t, x, y)); i = dopo; }
    l
}
pub(super) fn ottetti(b: &[u8], tag: u8, da: usize, a: usize, livello: u8, out: &mut Vec<u8>) {
    if tag & 0x20 == 0 { out.extend_from_slice(&b[da..a]) } else if livello < 8 { for (t, x, y) in figli(b, da, a) { ottetti(b, t, x, y, livello + 1, out) } }
}
/// The content of a .p7m, which is binary or in base64. The signature isn't verified.
pub(super) fn sbusta(b: &[u8]) -> Option<Vec<u8>> {
    const FIRMATO: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02];
    let testo;
    let b = if b.first() == Some(&0x30) { b } else {
        let s = std::str::from_utf8(b).ok()?;
        let s: String = s.lines().filter(|r| !r.starts_with("-----")).flat_map(str::chars).filter(|c| !c.is_whitespace()).collect();
        testo = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, s).ok()?;
        &testo[..]
    };
    let (_, da, a, _) = elemento(b, 0, 0)?;
    let l = figli(b, da, a);
    let (&(t1, x1, y1), &(t2, x2, y2)) = (l.first()?, l.get(1)?);
    if t1 != 6 || &b[x1..y1] != FIRMATO || t2 != 0xa0 { return None }
    let (_, x, y) = *figli(b, x2, y2).first()?;
    let (_, x, y) = *figli(b, x, y).iter().find(|e| e.0 == 0x30)?;
    let (_, x, y) = *figli(b, x, y).iter().find(|e| e.0 == 0xa0)?;
    let (t, x, y) = *figli(b, x, y).first()?;
    let mut out = vec![];
    ottetti(b, t, x, y, 0, &mut out);
    (!out.is_empty()).then_some(out)
}
/// The files inside a PDF. An attached file is always a stream of its own with its description in clear, so there is no
/// need to read the rest of the document; the formats that carry an invoice don't allow encryption.
pub(super) fn dal_pdf(b: &[u8]) -> Vec<Vec<u8>> {
    static FLUSSO: LazyLock<Byte> = LazyLock::new(|| Byte::new(r"(?-u)>>\s*stream(?:\r\n|\n|\r)").unwrap());
    static XML: LazyLock<Byte> = LazyLock::new(|| Byte::new(r"(?i-u)/EmbeddedFile\b|/text(?:#2F|/)xml").unwrap());
    static CHIUSO: LazyLock<Byte> = LazyLock::new(|| Byte::new(r"(?-u)endstream").unwrap());
    static OGGETTO: LazyLock<Byte> = LazyLock::new(|| Byte::new(r"(?-u)\bobj\b").unwrap());
    let mut out = vec![];
    for m in FLUSSO.find_iter(b) {
        let prima = &b[m.start().saturating_sub(4096)..m.start()];
        let dizionario = &prima[OGGETTO.find_iter(prima).last().map_or(0, |x| x.end())..];
        if !XML.is_match(dizionario) { continue }
        let resto = &b[m.end()..];
        let mut v = vec![];
        if dizionario.windows(11).any(|w| w == b"FlateDecode") {
            // What was read before an error is good all the same: the end of the stream is often written badly.
            let _ = flate2::read::ZlibDecoder::new(resto).take(MAX_XML as u64).read_to_end(&mut v);
        } else { v.extend_from_slice(&resto[..CHIUSO.find(resto).map_or(resto.len(), |x| x.start())]) }
        out.push(v);
        if out.len() >= 20 { break }
    }
    out
}
pub(super) fn testo(b: &[u8]) -> Cow<'_, str> {
    let sedici = |f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b[2..].as_chunks::<2>().0.iter().map(|c| f(*c)).collect::<Vec<_>>()).into();
    if b.starts_with(&[0xff, 0xfe]) { return sedici(u16::from_le_bytes) }
    if b.starts_with(&[0xfe, 0xff]) { return sedici(u16::from_be_bytes) }
    // Those that aren't UTF-8 are old Western European files, where each byte is a letter.
    std::str::from_utf8(b).map_or_else(|_| b.iter().map(|c| *c as char).collect::<String>().into(), Cow::Borrowed)
}
