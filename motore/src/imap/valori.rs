//! Lettura delle risposte IMAP: una grammatica piccola e tollerante (atomi, stringhe, blocchi, liste).

#[derive(Clone, Debug, PartialEq)]
pub enum V { Nil, Atomo(Vec<u8>), Testo(Vec<u8>), Lista(Vec<V>) }

impl V {
    pub fn byte(&self) -> Option<&[u8]> {
        match self { V::Atomo(b) | V::Testo(b) => Some(b), _ => None }
    }
    pub fn testo(&self) -> Option<String> {
        self.byte().map(|b| String::from_utf8_lossy(b).into_owned())
    }
    pub fn numero(&self) -> Option<u64> {
        std::str::from_utf8(self.byte()?).ok()?.parse().ok()
    }
    pub fn lista(&self) -> Option<&[V]> {
        match self { V::Lista(l) => Some(l), _ => None }
    }
    pub fn e(&self, s: &str) -> bool {
        matches!(self, V::Atomo(b) if b.eq_ignore_ascii_case(s.as_bytes()))
    }
}

/// Annidamento massimo: una risposta ostile non deve esaurire lo stack.
const PROFONDITA: usize = 60;

pub struct Lettore<'a> { pub b: &'a [u8], pub i: usize }
impl<'a> Lettore<'a> {
    pub fn tutto(b: &'a [u8]) -> Vec<V> {
        Lettore { b, i: 0 }.sequenza(0)
    }
    fn sequenza(&mut self, prof: usize) -> Vec<V> {
        let mut out = vec![];
        while let Some(&c) = self.b.get(self.i) {
            match c {
                b' ' | b'\r' | b'\n' => self.i += 1,
                b')' => { if prof > 0 { return out; } self.i += 1; }
                _ => out.push(self.valore(prof)),
            }
        }
        out
    }
    fn valore(&mut self, prof: usize) -> V {
        match self.b[self.i] {
            b'(' => {
                self.i += 1;
                if prof >= PROFONDITA { self.i = self.b.len(); return V::Nil; }
                let l = self.sequenza(prof + 1);
                self.i += 1; // la parentesi chiusa
                V::Lista(l)
            }
            b'"' => {
                self.i += 1;
                let mut s = vec![];
                while let Some(&c) = self.b.get(self.i) {
                    self.i += 1;
                    match c {
                        b'"' => break,
                        b'\\' => if let Some(&d) = self.b.get(self.i) { s.push(d); self.i += 1; },
                        _ => s.push(c),
                    }
                }
                V::Testo(s)
            }
            b'{' => {
                let fine = self.b[self.i..].iter().position(|c| *c == b'\n').map_or(self.b.len(), |p| self.i + p + 1);
                let n: usize = self.b[self.i + 1..fine].iter().take_while(|c| c.is_ascii_digit()).fold(0usize, |a, c| a.saturating_mul(10).saturating_add((c - b'0') as usize));
                let stop = fine.saturating_add(n).min(self.b.len());
                self.i = stop;
                V::Testo(self.b[fine..stop].to_vec())
            }
            _ => {
                let da = self.i;
                let mut quadre = 0;
                while let Some(&c) = self.b.get(self.i) {
                    match c {
                        b'[' => quadre += 1,
                        b']' if quadre > 0 => quadre -= 1,
                        b' ' | b'(' | b')' | b'\r' | b'\n' if quadre == 0 => break,
                        b'\r' | b'\n' => break,
                        // Alcuni server attaccano il blocco al nome: BODY[1]<0>{18}
                        b'{' if quadre == 0 && self.i > da => break,
                        _ => {}
                    }
                    self.i += 1;
                }
                if self.i == da { self.i += 1; }
                let a = &self.b[da..self.i];
                if a.eq_ignore_ascii_case(b"NIL") { V::Nil } else { V::Atomo(a.to_vec()) }
            }
        }
    }
}

/// Se la riga finisce annunciando un blocco (`{123}`), la sua lunghezza.
pub fn blocco_in_coda(riga: &[u8]) -> Option<usize> {
    let r = riga.strip_suffix(b"\r\n").or_else(|| riga.strip_suffix(b"\n"))?.strip_suffix(b"}")?;
    let r = r.strip_suffix(b"+").unwrap_or(r);
    let da = r.iter().rposition(|c| *c == b'{')?;
    std::str::from_utf8(&r[da + 1..]).ok().filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))?.parse().ok()
}

/// "1:3,7" -> [1, 2, 3, 7], al massimo `max` valori.
pub fn insieme(s: &str, max: usize) -> Vec<u32> {
    let mut out = vec![];
    for p in s.split(',') {
        let (a, b) = p.split_once(':').unwrap_or((p, p));
        let (Ok(a), Ok(b)) = (a.parse::<u32>(), b.parse::<u32>()) else { continue };
        for u in a.min(b)..=a.max(b) {
            if out.len() >= max { return out; }
            out.push(u);
        }
    }
    out
}
/// [1, 2, 3, 7] -> "1:3,7"
pub fn compatta(uids: &[u32]) -> String {
    let mut v = uids.to_vec();
    v.sort_unstable();
    v.dedup();
    let mut out: Vec<String> = vec![];
    let mut i = 0;
    while i < v.len() {
        let mut j = i;
        while j + 1 < v.len() && v[j + 1] == v[j] + 1 { j += 1; }
        out.push(if j > i { format!("{}:{}", v[i], v[j]) } else { v[i].to_string() });
        i = j + 1;
    }
    out.join(",")
}

// ---- nomi delle cartelle (UTF-7 modificato, RFC 3501 5.1.3) ------------------------------------

pub fn da_utf7(b: &[u8]) -> String {
    use base64::{Engine, alphabet, engine::{GeneralPurpose, GeneralPurposeConfig, DecodePaddingMode}};
    let motore = GeneralPurpose::new(&alphabet::IMAP_MUTF7, GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::RequireNone).with_decode_allow_trailing_bits(true));
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'&' {
            let da = i;
            while i < b.len() && b[i] != b'&' { i += 1; }
            out.push_str(&String::from_utf8_lossy(&b[da..i]));
            continue;
        }
        let Some(f) = b[i..].iter().position(|c| *c == b'-').map(|p| i + p) else { out.push_str(&String::from_utf8_lossy(&b[i..])); break };
        if f == i + 1 { out.push('&'); }
        else if let Ok(d) = motore.decode(&b[i + 1..f]) {
            let u: Vec<u16> = d.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            out.push_str(&String::from_utf16_lossy(&u));
        } else { out.push_str(&String::from_utf8_lossy(&b[i..=f])); }
        i = f + 1;
    }
    out
}
pub fn a_utf7(s: &str) -> String {
    use base64::{Engine, alphabet, engine::{GeneralPurpose, GeneralPurposeConfig}};
    let motore = GeneralPurpose::new(&alphabet::IMAP_MUTF7, GeneralPurposeConfig::new().with_encode_padding(false));
    let mut out = String::new();
    let mut fuori: Vec<u8> = vec![];
    let svuota = |fuori: &mut Vec<u8>, out: &mut String| if !fuori.is_empty() {
        out.push('&'); out.push_str(&motore.encode(&fuori)); out.push('-'); fuori.clear();
    };
    for c in s.chars() {
        if (' '..='~').contains(&c) {
            svuota(&mut fuori, &mut out);
            if c == '&' { out.push_str("&-") } else { out.push(c) }
        } else {
            let mut u = [0u16; 2];
            for x in c.encode_utf16(&mut u) { fuori.extend(x.to_be_bytes()); }
        }
    }
    svuota(&mut fuori, &mut out);
    out
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn blocco_senza_spazio() {
        let v = Lettore::tutto(b"1 FETCH (UID 1 BODY[1]<0>{6}\r\na b)c\n)");
        assert_eq!(v[2].lista().unwrap()[2].testo().as_deref(), Some("BODY[1]<0>"));
        assert_eq!(v[2].lista().unwrap()[3].byte(), Some(&b"a b)c\n"[..]));
    }
    #[test]
    fn valori() {
        let v = Lettore::tutto(b"1 FETCH (FLAGS (\\Seen) BODY[HEADER.FIELDS (DATE)]<0> {5}\r\na(b\"c X \"q\\\"z\" NIL)\r\n");
        assert_eq!(v[0].numero(), Some(1));
        let l = v[2].lista().unwrap();
        assert_eq!(l[1], V::Lista(vec![V::Atomo(b"\\Seen".to_vec())]));
        assert_eq!(l[2], V::Atomo(b"BODY[HEADER.FIELDS (DATE)]<0>".to_vec()));
        assert_eq!(l[3], V::Testo(b"a(b\"c".to_vec()));
        assert_eq!(l[5], V::Testo(b"q\"z".to_vec()));
        assert_eq!(l[6], V::Nil);
    }
    #[test]
    fn input_rotto_non_blocca() {
        for s in [&b"((((("[..], b")))", b"\"aperta", b"{99999999999999999999}\r\nab", b"{", b"[", b"a[b", b"\\", b"(a \"", b""] { Lettore::tutto(s); }
        Lettore::tutto(&[b'('; 100_000]);
    }
    #[test]
    fn insiemi() {
        assert_eq!(insieme("1:3,7", 10), [1, 2, 3, 7]);
        assert_eq!(insieme("1:4000000000", 5).len(), 5);
        assert_eq!(compatta(&[7, 1, 3, 2, 2]), "1:3,7");
        assert_eq!(blocco_in_coda(b"* 1 FETCH (BODY[] {42}\r\n"), Some(42));
        assert_eq!(blocco_in_coda(b"* OK ciao}\r\n"), None);
    }
    #[test]
    fn utf7() {
        for (a, b) in [("Entw&APw-rfe", "Entwürfe"), ("A&-B", "A&B"), ("&ZeVnLIqe-", "日本語")] {
            assert_eq!(da_utf7(a.as_bytes()), b);
            assert_eq!(a_utf7(b), a);
        }
    }
}
