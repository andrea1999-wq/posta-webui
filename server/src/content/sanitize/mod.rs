//! Every message is considered hostile. Everything that isn't plain formatting is removed here;
//! the browser then shows the result in an isolated frame, without scripts and without network.
use crate::{
    crypto, css,
    error::{AppError, Outcome},
    trackers,
};
use regex::Regex;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    borrow::Cow,
    cell::RefCell,
    collections::{BTreeSet, HashMap, HashSet},
    sync::{Arc, LazyLock, Mutex},
};

macro_rules! re {
    ($n:ident, $r:expr) => {
        static $n: LazyLock<Regex> = LazyLock::new(|| Regex::new($r).unwrap());
    };
}
re!(SAFE_DATA, r"(?i)^data:image/(png|jpe?g|gif|webp|avif|bmp|x-icon|vnd\.microsoft\.icon);base64,[a-z0-9+/=]+$");
re!(LINK, r"(?i)^(https?://|mailto:|tel:)");
re!(PART, r"^[1-9]\d{0,4}(\.[1-9]\d{0,4}){0,9}$");

const TAG: &[&str] = &[
    "a",
    "abbr",
    "address",
    "article",
    "aside",
    "b",
    "bdi",
    "bdo",
    "big",
    "blockquote",
    "br",
    "caption",
    "center",
    "cite",
    "code",
    "col",
    "colgroup",
    "dd",
    "del",
    "details",
    "dfn",
    "div",
    "dl",
    "dt",
    "em",
    "figcaption",
    "figure",
    "font",
    "footer",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "i",
    "img",
    "ins",
    "kbd",
    "li",
    "main",
    "mark",
    "nav",
    "ol",
    "p",
    "pre",
    "q",
    "s",
    "samp",
    "section",
    "small",
    "span",
    "strike",
    "strong",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "time",
    "tr",
    "tt",
    "u",
    "ul",
    "var",
    "wbr",
];
const REMOVED_WITH_CONTENT: &[&str] = &[
    "script", "style", "textarea", "option", "noscript", "title", "template", "xmp", "noembed", "noframes", "iframe",
    "object", "svg", "math", "select", "button", "audio", "video",
];

pub fn valid_part(s: &str) -> bool {
    PART.is_match(s)
}
pub fn normal_cid(c: &str) -> String {
    c.trim().trim_start_matches('<').trim_end_matches('>').to_lowercase()
}

/// Where an image attached to the message is.
#[derive(Clone, Serialize, Deserialize)]
pub enum Embedded {
    #[serde(rename = "Dati")]
    Data(String),
    /** IMAP part the browser will load later. */
    #[serde(rename = "Parte")]
    Part(String),
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Sources {
    pub remote: bool,
    /// Remote images already downloaded by the server, as `data:`.
    #[serde(rename = "scaricate")]
    pub downloaded: HashMap<String, Option<String>>,
    /// Attached images, by normalised Content-ID.
    pub cid: HashMap<String, Embedded>,
    /// How the images this server uses to know whether a message was opened begin: rereading one's own message, or
    /// a reply quoting it, isn't an opening, and they aren't other people's content to report.
    #[serde(default)]
    #[serde(rename = "nostre")]
    pub ours: String,
    /// Tracking pixels are treated like other images. Off by default: they aren't downloaded even with images on.
    #[serde(default)]
    #[serde(rename = "lascia_pixel")]
    pub leave_pixels: bool,
}
#[derive(Default)]
struct Tally {
    blocked: usize,
    signals: usize,
    images: usize,
    tables: usize,
    views: Vec<String>,
    cid: HashSet<String>,
    found: trackers::Found,
    pixel: HashSet<String>,
    who: BTreeSet<String>,
    passed: BTreeSet<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Cleaned {
    pub html: String,
    pub css: String,
    #[serde(rename = "bloccate")]
    pub blocked: usize,
    #[serde(rename = "elaborato")]
    pub elaborate: bool,
    pub cid: HashSet<String>,
    /** Remote images found. */
    pub remote: Vec<String>,
    /** Tracking pixels and who is behind them: they don't count among the blocked ones. */
    pub pixel: usize,
    #[serde(rename = "traccia")]
    pub trace: Vec<String>,
    /** Pixels discovered only after downloading them: the sender may already know. */
    #[serde(rename = "passati")]
    pub passed: Vec<String>,
}

/// Address the server agrees to fetch.
pub fn remote_image(u: &str) -> Option<url::Url> {
    let u = url::Url::parse(u).ok()?;
    (matches!(u.scheme(), "http" | "https")
        && u.username().is_empty()
        && u.password().is_none()
        && matches!(u.port(), None | Some(80 | 443))
        && u.host_str().is_some())
    .then_some(u)
}

fn resource(u: &str, f: &Sources, c: &mut Tally) -> Option<Embedded> {
    let u = u.trim();
    if u.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("cid:")) {
        let k = normal_cid(&percent_encoding::percent_decode_str(&u[4..]).decode_utf8_lossy());
        let r = f.cid.get(&k)?.clone();
        if let Embedded::Data(d) = &r
            && !SAFE_DATA.is_match(d)
        {
            return None;
        }
        c.cid.insert(k);
        return Some(r);
    }
    if u.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("data:")) {
        let d: String = u.chars().filter(|c| !c.is_whitespace()).collect();
        return SAFE_DATA.is_match(&d).then_some(Embedded::Data(d));
    }
    let entire = trackers::full_address(u);
    let lowercase = entire.to_lowercase();
    if lowercase.starts_with("http://") || lowercase.starts_with("https://") {
        if !f.ours.is_empty() && lowercase.starts_with(&f.ours) {
            return None;
        }
        if let Ok(x) = url::Url::parse(&entire)
            && let Some(who) =
                trackers::known_tracker(&x).or_else(|| c.found.invisible.contains(&entire).then(|| trackers::name(&x)))
        {
            c.pixel.insert(entire.clone());
            c.who.insert(who);
            if !f.leave_pixels {
                return None;
            }
        }
        if remote_image(&entire).is_some() {
            c.views.push(entire.clone());
            if f.remote
                && let Some(Some(d)) = f.downloaded.get(&entire)
                && SAFE_DATA.is_match(d)
            {
                // It didn't tell its size, and it's really a dot: it has already been requested, and the reader must know.
                if c.found.mute.contains(&entire)
                    && trackers::one_dot(d)
                    && let Ok(x) = url::Url::parse(&entire)
                {
                    c.passed.insert(trackers::name(&x));
                }
                return Some(Embedded::Data(d.clone()));
            }
        }
        c.blocked += 1;
    }
    None
}
fn data_only(a: Option<Embedded>) -> Option<String> {
    match a {
        Some(Embedded::Data(d)) => Some(d),
        _ => None,
    }
}

/// Content of the <style> elements, as a browser delimits it.
pub fn sheets(html: &str) -> Vec<&str> {
    let lowercase = html.to_ascii_lowercase();
    let (mut out, mut i) = (vec![], 0);
    while let Some(p) = lowercase[i..].find("<style").map(|p| i + p) {
        i = p + 6;
        if !lowercase[i..].starts_with([' ', '\t', '\r', '\n', '/', '>']) {
            continue;
        }
        let Some(a) = lowercase[i..].find('>').map(|x| i + x + 1) else { break };
        let f = lowercase[a..].find("</style").map_or(html.len(), |x| a + x);
        out.push(&html[a..f]);
        i = f;
    }
    out
}

/// `<body>` can't go inside our page: it becomes a block, so its colours still wrap the message.
/// Some services put their pixel before everything else, and newsletters often carry `img + div { display: none }` against a
/// button Gmail adds: right after that picture our block would vanish with the whole message, so something goes in between.
fn body_as_block(html: &str) -> Cow<'_, str> {
    static BODY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)<body\b((?:"[^"]*"|'[^']*'|[^"'>])*)>"#).unwrap());
    static TINT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(?i)(?:^|\s)(bgcolor|text)\s*=\s*["']?\s*(#?[a-z0-9]{3,20})\b"#).unwrap());
    static STYLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)(^|\s)style\s*=\s*(["'])"#).unwrap());
    let first_picture = html.to_ascii_lowercase().find("<img");
    BODY.replace_all(html, |c: &regex::Captures| {
        let after_picture = first_picture.is_some_and(|p| p < c.get(0).map_or(0, |m| m.start()));
        let apart = if after_picture { "<span></span>" } else { "" };
        // On a block these attributes mean nothing: as style they do. What the message's own style says comes after and wins.
        let tints: String = TINT
            .captures_iter(&c[1])
            .map(|t| {
                format!("{}: {}; ", if t[1].eq_ignore_ascii_case("text") { "color" } else { "background-color" }, &t[2])
            })
            .collect();
        let attributes = if tints.is_empty() {
            c[1].to_string()
        } else if STYLE.is_match(&c[1]) {
            STYLE.replace(&c[1], |s: &regex::Captures| format!("{}style={}{tints}", &s[1], &s[2])).into_owned()
        } else {
            format!("{} style=\"{tints}\"", c[1].trim_end_matches('/'))
        };
        format!("{apart}<div{attributes}>")
    })
}

/// The HTML reader compares every attribute with all the previous ones of its tag: with 100,000 it means
/// billions of comparisons. No real message has a thousand, so the ones after that are dropped here.
/// It follows the states of the HTML standard but not comments and raw text: whoever gets around it only
/// finds the limits of the separate process.
const MAX_ATTRIBUTES: usize = 1000;
fn limit_attributes(html: &str) -> Cow<'_, str> {
    #[derive(Clone, Copy)]
    enum TokenState {
        Text,
        Tag,
        Before,
        Name,
        After,
        Equal,
        Quotes(u8),
        Value,
    }
    let b = html.as_bytes();
    let (mut s, mut n, mut taken, mut cut_at, mut out) = (TokenState::Text, 0, 0, None, String::new());
    for (i, &c) in b.iter().enumerate() {
        let empty = matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 12);
        let new = match s {
            TokenState::Text => {
                let j = if b.get(i + 1) == Some(&b'/') { i + 2 } else { i + 1 };
                if c == b'<' && b.get(j).is_some_and(u8::is_ascii_alphabetic) {
                    n = 0;
                    s = TokenState::Tag
                }
                continue;
            }
            TokenState::Quotes(q) => {
                if c == q {
                    s = TokenState::Before
                }
                continue;
            }
            _ if c == b'>' => {
                // Both ends of the cut are next to an ASCII character, so never inside a letter.
                if let Some(t) = cut_at.take() {
                    out.push_str(&html[taken..t]);
                    taken = i
                }
                s = TokenState::Text;
                continue;
            }
            TokenState::Tag => {
                if empty || (c == b'/' && b[i - 1] != b'<') {
                    s = TokenState::Before
                }
                false
            }
            TokenState::Before => !empty && c != b'/',
            TokenState::Name | TokenState::After if c == b'/' => {
                s = TokenState::Before;
                false
            }
            TokenState::Name | TokenState::After if c == b'=' => {
                s = TokenState::Equal;
                false
            }
            TokenState::Name => {
                if empty {
                    s = TokenState::After
                }
                false
            }
            TokenState::After => !empty,
            TokenState::Equal => {
                if !empty {
                    s = if c == b'"' || c == b'\'' { TokenState::Quotes(c) } else { TokenState::Value }
                }
                false
            }
            TokenState::Value => {
                if empty {
                    s = TokenState::Before
                }
                false
            }
        };
        if new {
            n += 1;
            s = TokenState::Name;
            if n > MAX_ATTRIBUTES && cut_at.is_none() {
                cut_at = Some(i)
            }
        }
    }
    if taken == 0 && cut_at.is_none() {
        return html.into();
    }
    out.push_str(&html[taken..cut_at.unwrap_or(html.len())]);
    out.into()
}

pub fn clean(html: &str, f: Arc<Sources>) -> Cleaned {
    let html = &*limit_attributes(html);
    let (leave_pixels, ours) = (f.leave_pixels, f.ours.clone());
    let styles = sheets(html);
    let tally = RefCell::new(Tally { found: trackers::search(html, &styles), ..Default::default() });
    let css = styles
        .iter()
        .map(|s| css::sheet(s, &mut |u| data_only(resource(u, &f, &mut tally.borrow_mut()))))
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    if css::how_many_rules(&css) >= 5 {
        tally.borrow_mut().signals += 2
    }

    // ammonia can change an attribute's value but not its name: images to load later
    // come out with a random mark, replaced at the end.
    let marker = format!("parte-{}-", crypto::b64u(&crypto::random::<12>()));
    let tally = Arc::new(Mutex::new(tally.into_inner()));
    let mut p = ammonia::Builder::empty();
    p.tags(TAG.iter().copied().collect())
        .clean_content_tags(REMOVED_WITH_CONTENT.iter().copied().collect())
        .generic_attributes(
            ["style", "class", "dir", "lang", "title", "align", "valign", "width", "height", "bgcolor"].into(),
        )
        .tag_attributes(HashMap::from([
            ("a", ["href", "name"].into()),
            ("img", ["src", "alt", "border", "hspace", "vspace"].into()),
            ("font", ["color", "face", "size"].into()),
            ("table", ["border", "cellpadding", "cellspacing", "background", "frame", "rules", "summary"].into()),
            ("td", ["colspan", "rowspan", "background", "nowrap", "abbr", "headers", "scope"].into()),
            ("th", ["colspan", "rowspan", "background", "nowrap", "abbr", "headers", "scope"].into()),
            ("tr", ["background"].into()),
            ("div", ["background"].into()),
            ("col", ["span"].into()),
            ("colgroup", ["span"].into()),
            ("ol", ["start", "type", "reversed"].into()),
            ("ul", ["type"].into()),
            ("li", ["value", "type"].into()),
            ("time", ["datetime"].into()),
            ("hr", ["size", "noshade", "color"].into()),
            ("details", ["open"].into()),
        ]))
        .set_tag_attribute_value("a", "target", "_blank")
        .link_rel(Some("noopener noreferrer nofollow"))
        .url_schemes(["http", "https", "mailto", "tel", "cid", "data"].into())
        .url_relative(ammonia::UrlRelative::PassThrough);
    let (marker2, tally2) = (marker.clone(), tally.clone());
    p.attribute_filter(move |tag, attr, v| -> Option<Cow<'_, str>> {
        let mut c = tally2.lock().unwrap_or_else(|e| e.into_inner());
        match attr {
            "style" => {
                let s = css::inline_style(v, &mut |u| data_only(resource(u, &f, &mut c)));
                if s.to_lowercase().contains("background") {
                    c.signals += 1
                }
                (!s.is_empty()).then_some(Cow::Owned(s))
            }
            "bgcolor" => {
                c.signals += 1;
                v.chars().all(|x| x.is_ascii_alphanumeric() || "# (),.%".contains(x)).then(|| v.into())
            }
            "background" => {
                c.signals += 1;
                data_only(resource(v, &f, &mut c)).map(Cow::Owned)
            }
            "href" => {
                let h = v.trim();
                // The bait around our own read pixel (openings.rs): whoever rereads or quotes the message must not follow it.
                let our_own = !f.ours.is_empty() && h.to_lowercase().starts_with(&f.ours);
                (tag == "a" && !our_own && LINK.is_match(h)).then(|| h.to_string().into())
            }
            "src" => {
                c.images += 1;
                match resource(v, &f, &mut c)? {
                    Embedded::Data(d) => Some(d.into()),
                    Embedded::Part(p) => valid_part(&p).then(|| format!("{marker2}{p}").into()),
                }
            }
            "width" if tag == "table" => {
                c.tables += 1;
                if v.ends_with('%') || v.trim().trim_end_matches("px").parse::<u32>().is_ok_and(|n| n >= 400) {
                    c.signals += 1
                }
                Some(v.into())
            }
            _ => Some(v.into()),
        }
    });
    let out = p.clean(&body_as_block(html)).to_string();
    drop(p);
    let mut c = std::mem::take(&mut *tally.lock().unwrap_or_else(|e| e.into_inner()));
    // Those inside what is thrown away whole (`<object>`, `<noscript>`…) were never asked for: they are blocked, and whoever put them there is told.
    if !leave_pixels {
        let outside: Vec<String> = c
            .found
            .invisible
            .iter()
            .filter(|u| !c.pixel.contains(*u) && (ours.is_empty() || !u.to_lowercase().starts_with(&ours)))
            .filter(|u| remote_image(u).is_some())
            .cloned()
            .collect();
        for u in outside {
            if let Ok(x) = url::Url::parse(&u) {
                c.who.insert(trackers::known_tracker(&x).unwrap_or_else(|| trackers::name(&x)));
                c.pixel.insert(u);
            }
        }
    }
    if c.images >= 3 {
        c.signals += 1
    }
    if c.tables >= 2 {
        c.signals += 1
    }
    let from_after = Regex::new(&format!(r#" src="{}([0-9.]+)""#, regex::escape(&marker))).expect("espressione valida");
    c.views.sort();
    c.views.dedup();
    Cleaned {
        html: break_long_words(&from_after.replace_all(&out, " data-posta-part=\"$1\"")),
        css,
        blocked: c.blocked,
        elaborate: c.signals >= 3,
        cid: c.cid,
        remote: c.views,
        pixel: c.pixel.len(),
        trace: c.who.into_iter().collect(),
        passed: c.passed.into_iter().collect(),
    }
}

/// Web addresses and codes too long for a phone may break anywhere, and only they: if every word could, a table squeezed into a
/// phone would put one letter per line. `html` comes from the sanitizer: attributes are always between double quotes.
fn break_long_words(html: &str) -> String {
    static PIECE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<(?:[^>"]|"[^"]*")*>|[^<\s]{30,}"#).unwrap());
    PIECE
        .replace_all(html, |c: &regex::Captures| {
            let p = &c[0];
            if p.starts_with('<') || p.split("&nbsp;").all(|x| x.chars().count() < 30) {
                p.to_string()
            } else {
                format!("<span style=\"overflow-wrap:anywhere\">{p}</span>")
            }
        })
        .into_owned()
}

const MARKS: [&str; 3] = ["posta-firma", "posta-sotto", "posta-social"];
/// HTML written by the user in the editor: this is cleaned too before leaving.
pub fn clean_outgoing(html: &str) -> String {
    let html = &*limit_attributes(html);
    let mut p = ammonia::Builder::empty();
    p.tags(
        [
            "a",
            "b",
            "blockquote",
            "br",
            "code",
            "div",
            "em",
            "h1",
            "h2",
            "h3",
            "h4",
            "hr",
            "i",
            "img",
            "li",
            "ol",
            "p",
            "pre",
            "s",
            "span",
            "strike",
            "strong",
            "sub",
            "sup",
            "table",
            "tbody",
            "td",
            "th",
            "thead",
            "tr",
            "u",
            "ul",
            "font",
            "center",
        ]
        .into(),
    )
    .clean_content_tags(REMOVED_WITH_CONTENT.iter().copied().collect())
    .generic_attributes(["style", "dir", "align", "class"].into())
    .tag_attributes(HashMap::from([
        ("a", ["href", "title"].into()),
        ("img", ["src", "alt", "width", "height"].into()),
        ("font", ["color", "face", "size"].into()),
        ("td", ["colspan", "rowspan"].into()),
        ("th", ["colspan", "rowspan"].into()),
        ("blockquote", ["type"].into()),
    ]))
    .url_schemes(["http", "https", "mailto", "tel", "data"].into())
    .url_relative(ammonia::UrlRelative::Deny)
    .link_rel(None)
    .attribute_filter(|tag, attr, v| match attr {
        "href" => LINK.is_match(v.trim()).then(|| v.into()),
        "src" => {
            let d: String = v.chars().filter(|c| !c.is_whitespace()).collect();
            (tag == "img" && (SAFE_DATA.is_match(&d) || remote_image(v).is_some()))
                .then(|| if d.starts_with("data:") { d.into() } else { v.into() })
        }
        "style" => Some(css::inline_style(v, &mut |_| None)).filter(|s| !s.is_empty()).map(Cow::Owned),
        // Only ours: they tell where the signature is, to change it in a message taken up again.
        "class" => MARKS.contains(&v).then(|| v.into()),
        _ => Some(v.into()),
    });
    p.clean(html).to_string()
}
pub fn text_from_html(html: &str) -> String {
    html2text::config::plain_no_decorate()
        .no_table_borders()
        .link_footnotes(false)
        .allow_width_overflow()
        .string_from_read(html.as_bytes(), 76)
        .unwrap_or_else(|_| mail_parser::decoders::html::html_to_text(html))
}
pub fn escape_text(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

mod isolated;
pub use isolated::{Fence, child, clean_apart, invoices_apart, limits, outgoing_apart};

#[cfg(test)]
mod tests;
