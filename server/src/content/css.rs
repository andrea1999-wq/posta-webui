//! Sanitizing of message style sheets. Only appearance rules remain: no @import, no
//! expressions, no network addresses. `url()` always goes through `change`, which returns a
//! `data:` or nothing (and then the declaration disappears).
use cssparser::{ParseError, Parser, Token};
use regex::Regex;
use std::sync::LazyLock;

type Change<'a> = dyn FnMut(&str) -> Option<String> + 'a;
macro_rules! re {
    ($n:ident, $r:expr) => {
        static $n: LazyLock<Regex> = LazyLock::new(|| Regex::new($r).unwrap());
    };
}
re!(
    FORBIDDEN,
    r"(?i)expression\s*\(|javascript:|vbscript:|-moz-binding|behaviou?r\s*:|@import|<|image-set\(|image\(|cross-fade\(|element\(|src\("
);
re!(PROPERTY, r"^(--)?[a-zA-Z-][a-zA-Z0-9_-]*$");
// `position` only serves to put something on top of the rest: in a quote it would cover what is being written.
re!(FORBIDDEN_PROPERTY, r"(?i)^(behaviou?r|-moz-binding|-ms-behavior|position)$");
re!(URL, r#"(?i)url\(\s*(?:"([^"]*)"|'([^']*)'|([^"'()\s]*))\s*\)"#);
re!(DATA, r"^data:image/[a-z0-9.+-]+;base64,[A-Za-z0-9+/=]+$");

/// Removes comments outside strings. None if something is left open.
fn without_comments(s: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut i = s.char_indices().peekable();
    let mut quote = None;
    while let Some((p, c)) = i.next() {
        match quote {
            Some(q) => {
                out.push(c);
                if c == '\\' {
                    if let Some((_, d)) = i.next() {
                        out.push(d)
                    }
                } else if c == q {
                    quote = None
                } else if c == '\n' {
                    return None;
                }
            }
            None if c == '/' && s[p..].starts_with("/*") => {
                let f = p + 2 + s[p + 2..].find("*/")? + 2;
                while i.peek().is_some_and(|(q, _)| *q < f) {
                    i.next();
                }
            }
            None => {
                out.push(c);
                if c == '\\' {
                    if let Some((_, d)) = i.next() {
                        out.push(d)
                    }
                } else if c == '"' || c == '\'' {
                    quote = Some(c)
                }
            }
        }
    }
    quote.is_none().then_some(out)
}
/// First character among `end` outside strings and parentheses, starting at `from`.
fn search(s: &str, from: usize, end: &[char]) -> Option<(usize, char)> {
    let (mut round_brackets, mut q, mut skip) = (0i32, None, false);
    for (p, c) in s[from..].char_indices() {
        if std::mem::take(&mut skip) {
            continue;
        }
        if c == '\\' {
            skip = true;
            continue;
        }
        if let Some(v) = q {
            if c == v {
                q = None
            }
            continue;
        }
        match c {
            '"' | '\'' => q = Some(c),
            '(' | '[' => round_brackets += 1,
            ')' | ']' => round_brackets -= 1,
            _ if round_brackets <= 0 && end.contains(&c) => return Some((from + p, c)),
            // A brace inside parentheses never closed: the sheet is broken.
            '{' | '}' => return None,
            _ => {}
        }
    }
    None
}

fn declaration(d: &str, change: &mut Change) -> Option<String> {
    let (p, v) = d.split_once(':')?;
    let (p, v) = (p.trim(), v.trim());
    if !PROPERTY.is_match(p)
        || FORBIDDEN_PROPERTY.is_match(p)
        || v.is_empty()
        || v.contains(['\\', '{', '}'])
        || FORBIDDEN.is_match(v)
    {
        return None;
    }
    if !v.to_lowercase().contains("url") {
        return Some(format!("{p}: {v}"));
    }
    let mut lost = false;
    let new = URL
        .replace_all(v, |c: &regex::Captures| {
            let u = c.get(1).or(c.get(2)).or(c.get(3)).map_or("", |m| m.as_str());
            match change(u.trim()).filter(|r| DATA.is_match(r)) {
                Some(r) => format!("url(\"{r}\")"),
                None => {
                    lost = true;
                    String::new()
                }
            }
        })
        .into_owned();
    // Without its picture a background keeps the colour: white text on it would vanish on a white sheet.
    let rest = new.trim();
    if lost && p.eq_ignore_ascii_case("background") && !rest.is_empty() && !rest.to_lowercase().contains("url") {
        return Some(format!("{p}: {rest}"));
    }
    // A "url" that survived the replacement was badly written: discard it.
    (!lost && !URL.replace_all(&new, "").to_lowercase().contains("url")).then(|| format!("{p}: {new}"))
}
fn declarations(body: &str, change: &mut Change) -> String {
    let (mut out, mut from) = (vec![], 0);
    while from < body.len() {
        let f = search(body, from, &[';']).map_or(body.len(), |x| x.0);
        out.extend(declaration(&body[from..f], change));
        from = f + 1;
    }
    out.join("; ")
}

/// End of the block opened at `opened` (position of the closing brace).
fn closing_brace(s: &str, opened: usize) -> Option<usize> {
    let (mut n, mut from) = (1, opened + 1);
    loop {
        let (p, c) = search(s, from, &['{', '}'])?;
        n += if c == '{' { 1 } else { -1 };
        if n == 0 {
            return Some(p);
        }
        from = p + 1;
    }
}
fn rules(s: &str, change: &mut Change, prof: usize) -> Option<String> {
    if prof > 8 {
        return None;
    }
    let (mut out, mut from) = (String::new(), 0);
    while !s[from..].trim().is_empty() {
        let (p, c) = search(s, from, &['{', ';', '}'])?;
        let head = s[from..p].trim();
        if c == '}' {
            return None;
        }
        if c == ';' {
            from = p + 1;
            continue;
        } // @import, @charset and the like
        let f = closing_brace(s, p)?;
        let body = &s[p + 1..f];
        from = f + 1;
        if head.contains('<') {
            continue;
        }
        if let Some(a) = head.strip_prefix('@') {
            let name = a.split(|c: char| !(c.is_alphanumeric() || c == '-')).next()?.to_lowercase();
            if !["media", "supports", "keyframes", "-webkit-keyframes", "layer", "container"].contains(&name.as_str())
                || FORBIDDEN.is_match(head)
                || head.to_lowercase().contains("url")
                || head.contains('\\')
            {
                continue;
            }
            out.push_str(&format!("{head} {{ {} }}\n", rules(body, change, prof + 1)?));
        } else {
            let d = declarations(body, change);
            if !d.is_empty() && !head.is_empty() {
                out.push_str(&format!("{head} {{ {d} }}\n"))
            }
        }
    }
    Some(out)
}

/// Second barrier, with Firefox's CSS parser: no address that isn't an embedded image.
fn harmless(css: &str) -> bool {
    fn walk(p: &mut Parser<'_>, prof: usize) -> bool {
        if prof > 60 {
            return false;
        }
        while let Ok(t) = p.next_including_whitespace_and_comments().cloned() {
            let enter = match &t {
                Token::UnquotedUrl(_) | Token::BadUrl(_) | Token::BadString(_) | Token::CDO | Token::CDC => {
                    return false;
                }
                Token::AtKeyword(k)
                    if k.eq_ignore_ascii_case("import")
                        || k.eq_ignore_ascii_case("font-face")
                        || k.eq_ignore_ascii_case("namespace") =>
                {
                    return false;
                }
                Token::Function(f) if f.eq_ignore_ascii_case("url") || f.eq_ignore_ascii_case("src") => {
                    let ok = p
                        .parse_nested_block(|q| {
                            Ok::<_, ParseError<()>>(
                                q.expect_string().is_ok_and(|s| DATA.is_match(s)) && q.is_exhausted(),
                            )
                        })
                        .unwrap_or(false);
                    if !ok {
                        return false;
                    }
                    continue;
                }
                Token::Function(f)
                    if ["expression", "image", "image-set", "-webkit-image-set", "element", "cross-fade"]
                        .iter()
                        .any(|v| f.eq_ignore_ascii_case(v)) =>
                {
                    return false;
                }
                Token::Function(_) | Token::ParenthesisBlock | Token::SquareBracketBlock | Token::CurlyBracketBlock => {
                    true
                }
                _ => false,
            };
            if enter && !p.parse_nested_block(|q| Ok::<_, ParseError<()>>(walk(q, prof + 1))).unwrap_or(false) {
                return false;
            }
        }
        true
    }
    walk(&mut Parser::new(css), 0)
}

pub fn sheet(css: &str, change: &mut Change) -> String {
    let css = css.replace("<!--", "").replace("-->", "");
    without_comments(&css)
        .and_then(|s| rules(&s, change, 0))
        .filter(|s| harmless(s) && !s.contains('<'))
        .unwrap_or_default()
}
pub fn inline_style(css: &str, change: &mut Change) -> String {
    // Comments and braces have no reason to be in a style attribute.
    if css.contains("/*") || css.contains(['{', '}']) {
        return String::new();
    }
    Some(declarations(css, change)).filter(|s| harmless(s)).unwrap_or_default()
}
pub fn how_many_rules(css: &str) -> usize {
    css.matches('{').count()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_tricks() {
        let mut no = |_: &str| None;
        for s in [
            "background: u\\72l(https://x.example.com)",
            "width: expr/**/ession(alert(1))",
            "color: red; } body { color: blue",
            "width: expression(alert(1))",
            "background:url(https://x.example.com/a",
            "behavior: url(x)",
            "background: url(//x.example.com)",
            "background-image: image-set('https://x.example.com/a.png' 1x)",
            "background: URL ( https://x.example.com )",
            "list-style: src('https://x')",
        ] {
            let r = inline_style(s, &mut no);
            assert!(
                !r.contains("example.com")
                    && !r.contains("expression")
                    && !r.contains("url")
                    && !r.contains("blue")
                    && !r.contains("src"),
                "{s} -> {r}"
            );
        }
        assert_eq!(inline_style("position:fixed; POSITION : absolute; color: red", &mut no), "color: red");
        assert_eq!(inline_style("color: red; padding : 4px", &mut no), "color: red; padding: 4px");
        assert_eq!(
            inline_style("background-image: url(cid:a)", &mut |_| Some("data:image/png;base64,AAAA".into())),
            "background-image: url(\"data:image/png;base64,AAAA\")"
        );
        assert_eq!(
            inline_style("background: #0a1b2c url(https://x.example.com/a.png)", &mut no),
            "background: #0a1b2c"
        );
        assert_eq!(inline_style("background-image: url(cid:a)", &mut |_| Some("https://x.example.com".into())), "");
    }
    #[test]
    fn sheets() {
        let mut no = |_: &str| None;
        let o = sheet(
            "@import 'x.css'; /* } */ @media (max-width: 600px) { .a > b { color: red } } @font-face { src: url(x) } .c{color:blue;background:url(http://x)}",
            &mut no,
        );
        assert!(
            o.contains("@media (max-width: 600px)")
                && o.contains(".a > b { color: red }")
                && o.contains(".c { color: blue }"),
            "{o}"
        );
        assert!(!o.contains("import") && !o.contains("font-face") && !o.contains("url"));
        for damaged in
            [".a { color: red", ".a { content: \"</style>", "}", "a{b:c}}", "@media x { a{", "</style><script>"]
        {
            assert_eq!(sheet(damaged, &mut no), "", "{damaged}")
        }
        sheet(&"@media x{".repeat(5000), &mut no);
        sheet(&"(".repeat(100_000), &mut no);
    }
}
