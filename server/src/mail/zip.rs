//! Several attachments in a single .zip, inside a folder named after the message: a page can't create folders by itself.
//! Nothing is compressed: attachments nearly always already are, and the server has little to spare.
use crate::compose::File;

/// A name good for every system that may unpack it: the sender chose it, and it must not lead elsewhere.
pub fn nome_sicuro(n: &str, di_riserva: &str, massimo: usize) -> String {
    let s: String = n.chars().map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}') { '_' } else { c }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let base = s.split('.').next().unwrap_or("").trim_end().to_uppercase();
    // Windows keeps these names for devices.
    let dispositivo = ["CON", "PRN", "AUX", "NUL"].contains(&&*base) || base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")) && base.as_bytes()[3].is_ascii_digit();
    let s = if dispositivo { format!("_{s}") } else { s };
    let (testa, coda) = match s.rsplit_once('.') { Some((t, c)) if !t.is_empty() && c.chars().count() <= 10 && !c.contains(' ') => (t, format!(".{c}")), _ => (&*s, String::new()) };
    let testa: String = testa.trim_start_matches(['.', ' ']).chars().take(massimo.saturating_sub(coda.chars().count())).collect();
    // Windows drops dots and spaces at the end, and then can't find the file any more.
    let s = (testa + &coda).trim_end_matches(['.', ' ']).to_string();
    if s.trim_matches(['_', '.', ' ']).is_empty() { di_riserva.into() } else { s }
}

pub fn archivio(cartella: &str, file: &[File]) -> Vec<u8> {
    let cartella = nome_sicuro(cartella, "Posta", 80);
    let (mut out, mut indice, mut usati) = (Vec::with_capacity(file.iter().map(|f| f.dati.len() + 400).sum()), vec![], std::collections::HashSet::new());
    let due = |v: &mut Vec<u8>, l: &[u16]| for n in l { v.extend(n.to_le_bytes()) };
    let quattro = |v: &mut Vec<u8>, l: &[u32]| for n in l { v.extend(n.to_le_bytes()) };
    for f in file {
        let nome = nome_sicuro(&f.nome, "allegato", 120);
        let (testa, coda) = match nome.rsplit_once('.') { Some((t, c)) if !t.is_empty() => (t, format!(".{c}")), _ => (&*nome, String::new()) };
        // Some systems don't tell upper from lower case.
        let nome = (1..).map(|n| if n == 1 { nome.clone() } else { format!("{testa} ({n}){coda}") }).find(|n| usati.insert(n.to_lowercase())).unwrap_or_default();
        let nome = format!("{cartella}/{nome}");
        let mut crc = flate2::Crc::new();
        crc.update(&f.dati);
        let (dove, misura) = (out.len() as u32, f.dati.len() as u32);
        // Version 2.0, names in UTF-8, not compressed, date 1/1/1980.
        let mut comune = vec![];
        due(&mut comune, &[20, 1 << 11, 0, 0, 0x21]);
        quattro(&mut comune, &[crc.sum(), misura, misura]);
        due(&mut comune, &[nome.len() as u16, 0]);
        out.extend(b"PK\x03\x04");
        out.extend(&comune);
        out.extend(nome.as_bytes());
        out.extend(&f.dati);
        indice.extend(b"PK\x01\x02");
        due(&mut indice, &[20]);
        indice.extend(&comune);
        due(&mut indice, &[0, 0, 0]);
        quattro(&mut indice, &[0, dove]);
        indice.extend(nome.as_bytes());
    }
    let (dove, n) = (out.len() as u32, file.len() as u16);
    out.extend(&indice);
    out.extend(b"PK\x05\x06");
    due(&mut out, &[0, 0, n, n]);
    quattro(&mut out, &[indice.len() as u32, dove]);
    due(&mut out, &[0]);
    out
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn nomi() {
        for (a, b) in [("Re: conto 12/2026?", "Re_ conto 12_2026_"), ("  Ciao   a tutti... ", "Ciao a tutti"), ("CON.txt", "_CON.txt"), ("lpt1", "_lpt1"), ("../../etc", "_.._etc"), ("", "x"), ("???", "x"), ("...", "x"), ("Perché no 🎉", "Perché no 🎉"), ("a\u{202e}fdp.exe", "a_fdp.exe"), ("riga\nsotto", "riga_sotto")] { assert_eq!(nome_sicuro(a, "x", 80), b, "{a:?}") }
        assert_eq!(nome_sicuro(&("a".repeat(300) + ".pdf"), "x", 120), "a".repeat(116) + ".pdf");
        assert_eq!(nome_sicuro(&"è ".repeat(100), "x", 80).chars().count(), 79);
    }
    #[test]
    fn un_archivio() {
        let f = |nome: &str, dati: &[u8]| File { nome: nome.into(), tipo: String::new(), dati: dati.to_vec() };
        let z = archivio("Foto: gita", &[f("a.txt", b"123456789"), f("A.txt", b""), f("a.txt", b"x")]);
        let c = |x: &str| z.windows(x.len()).filter(|w| *w == x.as_bytes()).count();
        // Each name is there twice: next to its content and in the final list.
        assert_eq!((c("Foto_ gita/a.txt"), c("Foto_ gita/A (2).txt"), c("Foto_ gita/a (3).txt"), c("PK\u{1}\u{2}")), (2, 2, 2, 3));
        // The known check value of "123456789".
        assert!(z.windows(4).any(|w| w == 0xcbf4_3926u32.to_le_bytes()));
        let fine = &z[z.len() - 22..];
        let n = |i: usize| u32::from_le_bytes(fine[i..i + 4].try_into().unwrap()) as usize;
        assert!(fine.starts_with(b"PK\x05\x06") && fine[8] == 3 && z[n(16)..].starts_with(b"PK\x01\x02") && n(16) + n(12) == z.len() - 22);
    }
}
