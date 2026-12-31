//! Parsing of IMAP responses: a small, tolerant grammar (atoms, strings, literals, lists).

#[derive(Clone, Debug, PartialEq)]
pub enum V {
    Nil,
    Atom(Vec<u8>),
    Text(Vec<u8>),
    List(Vec<V>),
}

impl V {
    pub fn bytes(&self) -> Option<&[u8]> {
        match self {
            V::Atom(b) | V::Text(b) => Some(b),
            _ => None,
        }
    }
    pub fn text(&self) -> Option<String> {
        self.bytes().map(|b| String::from_utf8_lossy(b).into_owned())
    }
    pub fn number(&self) -> Option<u64> {
        std::str::from_utf8(self.bytes()?).ok()?.parse().ok()
    }
    pub fn list(&self) -> Option<&[V]> {
        match self {
            V::List(l) => Some(l),
            _ => None,
        }
    }
    pub fn is(&self, s: &str) -> bool {
        matches!(self, V::Atom(b) if b.eq_ignore_ascii_case(s.as_bytes()))
    }
}

/// Maximum nesting: a hostile response must not exhaust the stack.
const DEPTH: usize = 60;

pub struct Reader<'a> {
    pub b: &'a [u8],
    pub i: usize,
}
impl<'a> Reader<'a> {
    pub fn parse_all(b: &'a [u8]) -> Vec<V> {
        Reader { b, i: 0 }.sequence(0)
    }
    fn sequence(&mut self, prof: usize) -> Vec<V> {
        let mut out = vec![];
        while let Some(&c) = self.b.get(self.i) {
            match c {
                b' ' | b'\r' | b'\n' => self.i += 1,
                b')' => {
                    if prof > 0 {
                        return out;
                    }
                    self.i += 1;
                }
                _ => out.push(self.value(prof)),
            }
        }
        out
    }
    fn value(&mut self, prof: usize) -> V {
        match self.b[self.i] {
            b'(' => {
                self.i += 1;
                if prof >= DEPTH {
                    self.i = self.b.len();
                    return V::Nil;
                }
                let l = self.sequence(prof + 1);
                self.i += 1; // the closing parenthesis
                V::List(l)
            }
            b'"' => {
                self.i += 1;
                let mut s = vec![];
                while let Some(&c) = self.b.get(self.i) {
                    self.i += 1;
                    match c {
                        b'"' => break,
                        b'\\' => {
                            if let Some(&d) = self.b.get(self.i) {
                                s.push(d);
                                self.i += 1;
                            }
                        }
                        _ => s.push(c),
                    }
                }
                V::Text(s)
            }
            b'{' => {
                let end = self.b[self.i..].iter().position(|c| *c == b'\n').map_or(self.b.len(), |p| self.i + p + 1);
                let n: usize = self.b[self.i + 1..end]
                    .iter()
                    .take_while(|c| c.is_ascii_digit())
                    .fold(0usize, |a, c| a.saturating_mul(10).saturating_add((c - b'0') as usize));
                let stop = end.saturating_add(n).min(self.b.len());
                self.i = stop;
                V::Text(self.b[end..stop].to_vec())
            }
            _ => {
                let from = self.i;
                let mut square_brackets = 0;
                while let Some(&c) = self.b.get(self.i) {
                    match c {
                        b'[' => square_brackets += 1,
                        b']' if square_brackets > 0 => square_brackets -= 1,
                        b' ' | b'(' | b')' | b'\r' | b'\n' if square_brackets == 0 => break,
                        b'\r' | b'\n' => break,
                        // Some servers glue the literal to the name: BODY[1]<0>{18}
                        b'{' if square_brackets == 0 && self.i > from => break,
                        _ => {}
                    }
                    self.i += 1;
                }
                if self.i == from {
                    self.i += 1;
                }
                let a = &self.b[from..self.i];
                if a.eq_ignore_ascii_case(b"NIL") { V::Nil } else { V::Atom(a.to_vec()) }
            }
        }
    }
}

/// If the line ends announcing a literal (`{123}`), its length.
pub fn tail_block(row: &[u8]) -> Option<usize> {
    let r = row.strip_suffix(b"\r\n").or_else(|| row.strip_suffix(b"\n"))?.strip_suffix(b"}")?;
    let r = r.strip_suffix(b"+").unwrap_or(r);
    let from = r.iter().rposition(|c| *c == b'{')?;
    std::str::from_utf8(&r[from + 1..])
        .ok()
        .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))?
        .parse()
        .ok()
}

/// "1:3,7" -> [1, 2, 3, 7], at most `max` values.
pub fn expand_set(s: &str, max: usize) -> Vec<u32> {
    let mut out = vec![];
    for p in s.split(',') {
        let (a, b) = p.split_once(':').unwrap_or((p, p));
        let (Ok(a), Ok(b)) = (a.parse::<u32>(), b.parse::<u32>()) else { continue };
        for u in a.min(b)..=a.max(b) {
            if out.len() >= max {
                return out;
            }
            out.push(u);
        }
    }
    out
}
/// [1, 2, 3, 7] -> "1:3,7"
pub fn compact_set(uids: &[u32]) -> String {
    let mut v = uids.to_vec();
    v.sort_unstable();
    v.dedup();
    let mut out: Vec<String> = vec![];
    let mut i = 0;
    while i < v.len() {
        let mut j = i;
        while j + 1 < v.len() && v[j + 1] == v[j] + 1 {
            j += 1;
        }
        out.push(if j > i { format!("{}:{}", v[i], v[j]) } else { v[i].to_string() });
        i = j + 1;
    }
    out.join(",")
}

// ---- folder names (modified UTF-7, RFC 3501 5.1.3) ---------------------------------------------

pub fn from_utf7(b: &[u8]) -> String {
    use base64::{
        Engine, alphabet,
        engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
    };
    let engine = GeneralPurpose::new(
        &alphabet::IMAP_MUTF7,
        GeneralPurposeConfig::new()
            .with_decode_padding_mode(DecodePaddingMode::RequireNone)
            .with_decode_allow_trailing_bits(true),
    );
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'&' {
            let from = i;
            while i < b.len() && b[i] != b'&' {
                i += 1;
            }
            out.push_str(&String::from_utf8_lossy(&b[from..i]));
            continue;
        }
        let Some(f) = b[i..].iter().position(|c| *c == b'-').map(|p| i + p) else {
            out.push_str(&String::from_utf8_lossy(&b[i..]));
            break;
        };
        if f == i + 1 {
            out.push('&');
        } else if let Ok(d) = engine.decode(&b[i + 1..f]) {
            let u: Vec<u16> = d.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            out.push_str(&String::from_utf16_lossy(&u));
        } else {
            out.push_str(&String::from_utf8_lossy(&b[i..=f]));
        }
        i = f + 1;
    }
    out
}
pub fn to_utf7(s: &str) -> String {
    use base64::{
        Engine, alphabet,
        engine::{GeneralPurpose, GeneralPurposeConfig},
    };
    let engine = GeneralPurpose::new(&alphabet::IMAP_MUTF7, GeneralPurposeConfig::new().with_encode_padding(false));
    let mut out = String::new();
    let mut outside: Vec<u8> = vec![];
    let empty_out = |outside: &mut Vec<u8>, out: &mut String| {
        if !outside.is_empty() {
            out.push('&');
            out.push_str(&engine.encode(&outside));
            out.push('-');
            outside.clear();
        }
    };
    for c in s.chars() {
        if (' '..='~').contains(&c) {
            empty_out(&mut outside, &mut out);
            if c == '&' { out.push_str("&-") } else { out.push(c) }
        } else {
            let mut u = [0u16; 2];
            for x in c.encode_utf16(&mut u) {
                outside.extend(x.to_be_bytes());
            }
        }
    }
    empty_out(&mut outside, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn block_without_a_space() {
        let v = Reader::parse_all(b"1 FETCH (UID 1 BODY[1]<0>{6}\r\na b)c\n)");
        assert_eq!(v[2].list().unwrap()[2].text().as_deref(), Some("BODY[1]<0>"));
        assert_eq!(v[2].list().unwrap()[3].bytes(), Some(&b"a b)c\n"[..]));
    }
    #[test]
    fn values() {
        let v = Reader::parse_all(
            b"1 FETCH (FLAGS (\\Seen) BODY[HEADER.FIELDS (DATE)]<0> {5}\r\na(b\"c X \"q\\\"z\" NIL)\r\n",
        );
        assert_eq!(v[0].number(), Some(1));
        let l = v[2].list().unwrap();
        assert_eq!(l[1], V::List(vec![V::Atom(b"\\Seen".to_vec())]));
        assert_eq!(l[2], V::Atom(b"BODY[HEADER.FIELDS (DATE)]<0>".to_vec()));
        assert_eq!(l[3], V::Text(b"a(b\"c".to_vec()));
        assert_eq!(l[5], V::Text(b"q\"z".to_vec()));
        assert_eq!(l[6], V::Nil);
    }
    #[test]
    fn broken_input_does_not_block() {
        for s in [
            &b"((((("[..],
            b")))",
            b"\"aperta",
            b"{99999999999999999999}\r\nab",
            b"{",
            b"[",
            b"a[b",
            b"\\",
            b"(a \"",
            b"",
        ] {
            Reader::parse_all(s);
        }
        Reader::parse_all(&[b'('; 100_000]);
    }
    #[test]
    fn sets() {
        assert_eq!(expand_set("1:3,7", 10), [1, 2, 3, 7]);
        assert_eq!(expand_set("1:4000000000", 5).len(), 5);
        assert_eq!(compact_set(&[7, 1, 3, 2, 2]), "1:3,7");
        assert_eq!(tail_block(b"* 1 FETCH (BODY[] {42}\r\n"), Some(42));
        assert_eq!(tail_block(b"* OK ciao}\r\n"), None);
    }
    #[test]
    fn utf7() {
        for (a, b) in [("Entw&APw-rfe", "Entwürfe"), ("A&-B", "A&B"), ("&ZeVnLIqe-", "日本語")] {
            assert_eq!(from_utf7(a.as_bytes()), b);
            assert_eq!(to_utf7(b), a);
        }
    }
}
