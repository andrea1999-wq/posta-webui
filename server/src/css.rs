//! Sanitizing of message style sheets. Only appearance rules remain: no @import, no
//! expressions, no network addresses. `url()` always goes through `cambia`, which returns a
//! `data:` or nothing (and then the declaration disappears).
use cssparser::{ParseError, Parser, Token};
use regex::Regex;
use std::sync::LazyLock;

type Cambia<'a> = dyn FnMut(&str) -> Option<String> + 'a;
macro_rules! re { ($n:ident, $r:expr) => { static $n: LazyLock<Regex> = LazyLock::new(|| Regex::new($r).unwrap()); } }
re!(VIETATO, r"(?i)expression\s*\(|javascript:|vbscript:|-moz-binding|behaviou?r\s*:|@import|<|image-set\(|image\(|cross-fade\(|element\(|src\(");
re!(PROPRIETA, r"^(--)?[a-zA-Z-][a-zA-Z0-9_-]*$");
// `position` only serves to put something on top of the rest: in a quote it would cover what is being written.
re!(PROPRIETA_VIETATA, r"(?i)^(behaviou?r|-moz-binding|-ms-behavior|position)$");
re!(URL, r#"(?i)url\(\s*(?:"([^"]*)"|'([^']*)'|([^"'()\s]*))\s*\)"#);
re!(DATI, r"^data:image/[a-z0-9.+-]+;base64,[A-Za-z0-9+/=]+$");

/// Removes comments outside strings. None if something is left open.
fn senza_commenti(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut i = s.char_indices().peekable();
    let mut virgolette = None;
    while let Some((p, c)) = i.next() {
        match virgolette {
            Some(q) => {
                out.push(c);
                if c == '\\' { if let Some((_, d)) = i.next() { out.push(d) } }
                else if c == q { virgolette = None }
                else if c == '\n' { return None }
            }
            None if c == '/' && s[p..].starts_with("/*") => {
                let f = p + 2 + s[p + 2..].find("*/")? + 2;
                while i.peek().is_some_and(|(q, _)| *q < f) { i.next(); }
            }
            None => {
                out.push(c);
                if c == '\\' { if let Some((_, d)) = i.next() { out.push(d) } }
                else if c == '"' || c == '\'' { virgolette = Some(c) }
            }
        }
    }
    virgolette.is_none().then_some(out)
}
/// First character among `fine` outside strings and parentheses, starting at `da`.
fn cerca(s: &str, da: usize, fine: &[char]) -> Option<(usize, char)> {
    let (mut tonde, mut q, mut salta) = (0i32, None, false);
    for (p, c) in s[da..].char_indices() {
        if std::mem::take(&mut salta) { continue }
        if c == '\\' { salta = true; continue }
        if let Some(v) = q { if c == v { q = None } continue }
        match c {
            '"' | '\'' => q = Some(c),
            '(' | '[' => tonde += 1,
            ')' | ']' => tonde -= 1,
            _ if tonde <= 0 && fine.contains(&c) => return Some((da + p, c)),
            // A brace inside parentheses never closed: the sheet is broken.
            '{' | '}' => return None,
            _ => {}
        }
    }
    None
}

fn dichiarazione(d: &str, cambia: &mut Cambia) -> Option<String> {
    let (p, v) = d.split_once(':')?;
    let (p, v) = (p.trim(), v.trim());
    if !PROPRIETA.is_match(p) || PROPRIETA_VIETATA.is_match(p) || v.is_empty() || v.contains(['\\', '{', '}']) || VIETATO.is_match(v) { return None }
    if !v.to_lowercase().contains("url") { return Some(format!("{p}: {v}")) }
    let mut perso = false;
    let nuovo = URL.replace_all(v, |c: &regex::Captures| {
        let u = c.get(1).or(c.get(2)).or(c.get(3)).map_or("", |m| m.as_str());
        match cambia(u.trim()).filter(|r| DATI.is_match(r)) {
            Some(r) => format!("url(\"{r}\")"),
            None => { perso = true; String::new() }
        }
    }).into_owned();
    // Without its picture a background keeps the colour: white text on it would vanish on a white sheet.
    let resto = nuovo.trim();
    if perso && p.eq_ignore_ascii_case("background") && !resto.is_empty() && !resto.to_lowercase().contains("url") { return Some(format!("{p}: {resto}")) }
    // A "url" that survived the replacement was badly written: discard it.
    (!perso && !URL.replace_all(&nuovo, "").to_lowercase().contains("url")).then(|| format!("{p}: {nuovo}"))
}
fn dichiarazioni(corpo: &str, cambia: &mut Cambia) -> String {
    let (mut out, mut da) = (vec![], 0);
    while da < corpo.len() {
        let f = cerca(corpo, da, &[';']).map_or(corpo.len(), |x| x.0);
        out.extend(dichiarazione(&corpo[da..f], cambia));
        da = f + 1;
    }
    out.join("; ")
}

/// End of the block opened at `aperta` (position of the closing brace).
fn chiusura(s: &str, aperta: usize) -> Option<usize> {
    let (mut n, mut da) = (1, aperta + 1);
    loop {
        let (p, c) = cerca(s, da, &['{', '}'])?;
        n += if c == '{' { 1 } else { -1 };
        if n == 0 { return Some(p) }
        da = p + 1;
    }
}
fn regole(s: &str, cambia: &mut Cambia, prof: usize) -> Option<String> {
    if prof > 8 { return None }
    let (mut out, mut da) = (String::new(), 0);
    while !s[da..].trim().is_empty() {
        let (p, c) = cerca(s, da, &['{', ';', '}'])?;
        let testa = s[da..p].trim();
        if c == '}' { return None }
        if c == ';' { da = p + 1; continue } // @import, @charset and the like
        let f = chiusura(s, p)?;
        let corpo = &s[p + 1..f];
        da = f + 1;
        if testa.contains('<') { continue }
        if let Some(a) = testa.strip_prefix('@') {
            let nome = a.split(|c: char| !(c.is_alphanumeric() || c == '-')).next()?.to_lowercase();
            if !["media", "supports", "keyframes", "-webkit-keyframes", "layer", "container"].contains(&nome.as_str()) || VIETATO.is_match(testa) || testa.to_lowercase().contains("url") || testa.contains('\\') { continue }
            out.push_str(&format!("{testa} {{ {} }}\n", regole(corpo, cambia, prof + 1)?));
        } else {
            let d = dichiarazioni(corpo, cambia);
            if !d.is_empty() && !testa.is_empty() { out.push_str(&format!("{testa} {{ {d} }}\n")) }
        }
    }
    Some(out)
}

/// Second barrier, with Firefox's CSS parser: no address that isn't an embedded image.
fn innocuo(css: &str) -> bool {
    fn giro(p: &mut Parser<'_>, prof: usize) -> bool {
        if prof > 60 { return false }
        while let Ok(t) = p.next_including_whitespace_and_comments().cloned() {
            let entra = match &t {
                Token::UnquotedUrl(_) | Token::BadUrl(_) | Token::BadString(_) | Token::CDO | Token::CDC => return false,
                Token::AtKeyword(k) if k.eq_ignore_ascii_case("import") || k.eq_ignore_ascii_case("font-face") || k.eq_ignore_ascii_case("namespace") => return false,
                Token::Function(f) if f.eq_ignore_ascii_case("url") || f.eq_ignore_ascii_case("src") => {
                    let ok = p.parse_nested_block(|q| Ok::<_, ParseError<()>>(q.expect_string().is_ok_and(|s| DATI.is_match(s)) && q.is_exhausted())).unwrap_or(false);
                    if !ok { return false }
                    continue;
                }
                Token::Function(f) if ["expression", "image", "image-set", "-webkit-image-set", "element", "cross-fade"].iter().any(|v| f.eq_ignore_ascii_case(v)) => return false,
                Token::Function(_) | Token::ParenthesisBlock | Token::SquareBracketBlock | Token::CurlyBracketBlock => true,
                _ => false,
            };
            if entra && !p.parse_nested_block(|q| Ok::<_, ParseError<()>>(giro(q, prof + 1))).unwrap_or(false) { return false }
        }
        true
    }
    giro(&mut Parser::new(css), 0)
}

pub fn foglio(css: &str, cambia: &mut Cambia) -> String {
    let css = css.replace("<!--", "").replace("-->", "");
    senza_commenti(&css).and_then(|s| regole(&s, cambia, 0)).filter(|s| innocuo(s) && !s.contains('<')).unwrap_or_default()
}
pub fn in_linea(css: &str, cambia: &mut Cambia) -> String {
    // Comments and braces have no reason to be in a style attribute.
    if css.contains("/*") || css.contains(['{', '}']) { return String::new() }
    Some(dichiarazioni(css, cambia)).filter(|s| innocuo(s)).unwrap_or_default()
}
pub fn quante_regole(css: &str) -> usize { css.matches('{').count() }

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn trucchi_noti() {
        let mut no = |_: &str| None;
        for s in ["background: u\\72l(https://x.example.com)", "width: expr/**/ession(alert(1))", "color: red; } body { color: blue", "width: expression(alert(1))", "background:url(https://x.example.com/a", "behavior: url(x)", "background: url(//x.example.com)", "background-image: image-set('https://x.example.com/a.png' 1x)", "background: URL ( https://x.example.com )", "list-style: src('https://x')"] {
            let r = in_linea(s, &mut no);
            assert!(!r.contains("example.com") && !r.contains("expression") && !r.contains("url") && !r.contains("blue") && !r.contains("src"), "{s} -> {r}");
        }
        assert_eq!(in_linea("position:fixed; POSITION : absolute; color: red", &mut no), "color: red");
        assert_eq!(in_linea("color: red; padding : 4px", &mut no), "color: red; padding: 4px");
        assert_eq!(in_linea("background-image: url(cid:a)", &mut |_| Some("data:image/png;base64,AAAA".into())), "background-image: url(\"data:image/png;base64,AAAA\")");
        assert_eq!(in_linea("background: #0a1b2c url(https://x.example.com/a.png)", &mut no), "background: #0a1b2c");
        assert_eq!(in_linea("background-image: url(cid:a)", &mut |_| Some("https://x.example.com".into())), "");
    }
    #[test]
    fn fogli() {
        let mut no = |_: &str| None;
        let o = foglio("@import 'x.css'; /* } */ @media (max-width: 600px) { .a > b { color: red } } @font-face { src: url(x) } .c{color:blue;background:url(http://x)}", &mut no);
        assert!(o.contains("@media (max-width: 600px)") && o.contains(".a > b { color: red }") && o.contains(".c { color: blue }"), "{o}");
        assert!(!o.contains("import") && !o.contains("font-face") && !o.contains("url"));
        for rotto in [".a { color: red", ".a { content: \"</style>", "}", "a{b:c}}", "@media x { a{", "</style><script>"] { assert_eq!(foglio(rotto, &mut no), "", "{rotto}") }
        foglio(&"@media x{".repeat(5000), &mut no);
        foglio(&"(".repeat(100_000), &mut no);
    }
}
