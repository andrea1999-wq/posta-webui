//! Tracking pixels: images whose only purpose is telling the sender whether, when and how many times a message
//! is opened. Before downloading they're recognised by address, for the most used services, and by not being visible:
//! by size, because hidden (themselves or the enclosing block, with inline style or the style sheet) or off
//! the page. Those that say nothing about themselves are only found out later, by their real size: then we say so.
//! A visible image from an unknown service can track just the same: from outside it's indistinguishable from a photo.
use crate::crypto;
use html5ever::{
    Attribute,
    buffer_queue::BufferQueue,
    tendril::StrTendril,
    tokenizer::{Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, states::RawKind},
};
use regex::Regex;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    sync::LazyLock,
};
use url::Url;

/// Domain (its subdomains count too; `name.*` = with any suffix), piece of the address telling it apart from
/// a normal image (empty = that domain does only this), name to show.
const KNOWN: &[(&str, &str, &str)] = &[
    ("awstrack.me", "", "Amazon"),
    ("amazon-adsystem.com", "", "Amazon"),
    ("amazon.*", "/gp/r.html", "Amazon"),
    ("amazon.*", "/gp/forum/email/tracking", "Amazon"),
    ("amazon.*", "/1/batch/1/op/", "Amazon"),
    ("google-analytics.com", "", "Google"),
    ("analytics.google.com", "", "Google"),
    ("googletagmanager.com", "", "Google"),
    ("doubleclick.net", "", "Google"),
    ("googleadservices.com", "", "Google"),
    ("googlesyndication.com", "", "Google"),
    ("google.*", "/ads/", "Google"),
    ("google.*", "/pagead/", "Google"),
    ("google.com", "/appserve/mkt/img/", "Google"),
    ("notifications.google.com", "/g/img/", "Google"),
    ("notifications.googleapis.com", "/email/t/", "Google"),
    ("facebook.com", "/tr?", "Meta"),
    ("facebook.com", "/tr/", "Meta"),
    ("facebook.com", "/email_open_log_pic.php", "Meta"),
    ("linkedin.com", "/emimp/", "LinkedIn"),
    ("ads.linkedin.com", "", "LinkedIn"),
    ("twitter.com", "/scribe/ibis", "X"),
    ("analytics.twitter.com", "", "X"),
    ("ads-twitter.com", "", "X"),
    ("ebay.*", "/roveropen/", "eBay"),
    ("t.paypal.com", "", "PayPal"),
    ("bat.bing.com", "", "Microsoft"),
    ("clarity.ms", "", "Microsoft"),
    ("list-manage.com", "/track/open", "Mailchimp"),
    ("mandrillapp.com", "/track/open", "Mailchimp"),
    ("klaviyomail.com", "/o/", "Klaviyo"),
    ("sendgrid.net", "/wf/open", "SendGrid"),
    ("mjt.lu", "/oo/", "Mailjet"),
    ("track.hubspot.com", "", "HubSpot"),
    ("hubspotemail.net", "/e2t/to/", "HubSpot"),
    ("hubspotlinks.com", "", "HubSpot"),
    ("pstmrk.it", "/open", "Postmark"),
    ("mailgun.org", "/o/", "Mailgun"),
    ("exct.net", "/open.aspx", "Salesforce"),
    ("exacttarget.com", "/open.aspx", "Salesforce"),
    ("pardot.com", "/r/", "Salesforce"),
    ("customeriomail.com", "/e/o/", "Customer.io"),
    ("sendibt1.com", "", "Brevo"),
    ("sendibt2.com", "", "Brevo"),
    ("sendibt3.com", "", "Brevo"),
    ("sparkpostmail.com", "/q/", "SparkPost"),
    ("getresponse.com", "/open.html", "GetResponse"),
    ("mailtrack.io", "", "Mailtrack"),
    ("mailtrackpixel.com", "", "Mailtrack"),
    ("yesware.com", "/t/", "Yesware"),
    ("mailfoogae.appspot.com", "", "Streak"),
    ("r.superhuman.com", "", "Superhuman"),
    ("emltrk.com", "", "Litmus"),
    ("returnpath.net", "/pixel.gif", "Validity"),
    ("demdex.net", "", "Adobe"),
    ("omtrdc.net", "", "Adobe"),
    ("2o7.net", "", "Adobe"),
    ("scorecardresearch.com", "", "Comscore"),
    ("criteo.com", "", "Criteo"),
    ("tr.snapchat.com", "", "Snapchat"),
    ("ct.pinterest.com", "", "Pinterest"),
    ("analytics.tiktok.com", "", "TikTok"),
    ("pixel.wp.com", "", "WordPress"),
    ("stats.wp.com", "", "WordPress"),
    ("quantserve.com", "", "Quantcast"),
    ("mc.yandex.ru", "", "Yandex"),
    ("adnxs.com", "", "Microsoft"),
    ("hotjar.com", "", "Hotjar"),
    // A visible logo, but with an address made for each recipient.
    ("am-track.pl", "/logo.php", "am-track.pl"),
];
/// Only the name to show: from these domains normal images come too, so the address alone isn't enough to call one a pixel.
const NAMES: &[(&str, &str)] = &[
    ("amazonmusic.com", "Amazon"),
    ("primevideo.com", "Amazon"),
    ("audible.*", "Amazon"),
    ("amazonses.com", "Amazon"),
    ("gstatic.com", "Google"),
    ("licdn.com", "LinkedIn"),
    ("ebayadservices.com", "eBay"),
    ("ebaystatic.com", "eBay"),
    ("sendibm1.com", "Brevo"),
    ("sendibm2.com", "Brevo"),
    ("sendibm3.com", "Brevo"),
    ("brevo.net", "Brevo"),
    ("mailinblue.com", "Brevo"),
    ("klclick.com", "Klaviyo"),
    ("klclick1.com", "Klaviyo"),
    ("mailersend.net", "MailerSend"),
    ("spmailtechnol.com", "SparkPost"),
    ("crsend.com", "CleverReach"),
    ("musvc2.net", "MailUp"),
    ("wizrocketmail.net", "CleverTap"),
    ("maileon.de", "Maileon"),
    ("inxshare.de", "Inxmail"),
    ("eoapxl.com", "Email on Acid"),
    ("vialoops.com", "Loops"),
];
/// Paths newsletter programs only use to count openings, even on the sender's domain.
const PATHS: &[&str] = &[
    "/wf/open?",
    "/track/open.php",
    "/e2t/to/",
    "/open.aspx?",
    "/trk/open",
    "/email/open.gif",
    "/email_open_log_pic.php",
];

/// Amazon's mail service on the sender's own domain: `/I0/<message>/<signature>=<number>`.
static AMAZON_SES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^/i0/[0-9a-f]{16}-[0-9a-f-]{36,}/[^/]+=\d+$").unwrap());

fn hosts(host: &str, rule: &str) -> bool {
    match rule.strip_suffix(".*") {
        // "amazon.de", "www.amazon.co.uk", but not "amazon.shop.example.com".
        Some(n) => {
            let p: Vec<&str> = host.split('.').collect();
            p.iter().rposition(|x| *x == n).is_some_and(|i| match &p[i + 1..] {
                [_] => true,
                [a, b] => a.len() <= 3 && b.len() == 2,
                _ => false,
            })
        }
        None => host == rule || host.strip_suffix(rule).is_some_and(|x| x.ends_with('.')),
    }
}
/// Who is behind an address that only serves to track.
pub fn known_tracker(u: &Url) -> Option<String> {
    let host = u.host_str()?.trim_end_matches('.').to_lowercase();
    let path = format!("{}{}", u.path(), u.query().map(|q| format!("?{q}")).unwrap_or_default()).to_lowercase();
    if let Some(r) = KNOWN.iter().find(|r| hosts(&host, r.0) && path.contains(r.1)) {
        return Some(r.2.into());
    }
    if AMAZON_SES.is_match(&u.path().to_lowercase()) {
        return Some("Amazon".into());
    }
    PATHS.iter().any(|p| path.contains(p)).then(|| name(u))
}
/// For services without a name we show the server that would have received the request.
pub fn name(u: &Url) -> String {
    let host = u.host_str().unwrap_or("").to_lowercase();
    KNOWN
        .iter()
        .map(|r| (r.0, r.2))
        .chain(NAMES.iter().copied())
        .find(|r| hosts(&host, r.0))
        .map_or_else(|| host.trim_start_matches("www.").chars().take(80).collect(), |r| r.1.into())
}

/// Address of an image as it's compared and downloaded.
pub fn full_address(u: &str) -> String {
    let u = u.trim();
    if u.starts_with("//") { format!("https:{u}") } else { u.to_string() }
}

/// "1", "1px", " 0 ", "0em" -> number of points; percentages and other units, unless zero, don't tell how big it is.
fn pixels(v: &str) -> Option<f32> {
    let v = v.trim().to_lowercase();
    let v = v.trim_end_matches(';').trim_end_matches("!important").trim();
    let n = v.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))).unwrap_or(v.len());
    let x: f32 = v[..n].parse().ok()?;
    (x == 0. || matches!(v[n..].trim(), "" | "px" | "pt")).then_some(x)
}
type Rule = (String, String);
fn declarations(s: &str) -> impl Iterator<Item = Rule> + '_ {
    s.split(';').filter_map(|d| d.split_once(':')).map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string()))
}

/// From style sheets, the simple rules (`.a`, `img.a`, `#a`, `img`): enough to find an image shrunk by a class.
#[derive(Default)]
struct Sheets {
    rules: HashMap<String, Vec<Rule>>,
    /** What applies only sometimes (dark theme, phone): it can make something reappear. */
    sometimes: String,
}
impl Sheets {
    fn read(sheets: &[&str]) -> Self {
        static SIMPLE: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^(?:[a-zA-Z][a-zA-Z0-9]*)?(?:[.#][\w-]+)?$").unwrap());
        static COMMENTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)/\*.*?\*/|<!--|-->").unwrap());
        let mut f = Sheets::default();
        for s in sheets {
            let s = COMMENTS.replace_all(s, "");
            let mut s = &*s;
            while let Some(i) = s.find(['{', ';', '}']) {
                let head = s[..i].trim();
                if s.as_bytes()[i] != b'{' {
                    s = &s[i + 1..];
                    continue;
                }
                let special = head.starts_with('@');
                let (mut inside, mut end) = (0usize, s.len());
                for (j, c) in s.bytes().enumerate().skip(i) {
                    match c {
                        b'{' => inside += 1,
                        b'}' => {
                            inside -= 1;
                            if inside == 0 || !special {
                                end = j;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                let body = &s[i + 1..end];
                if special {
                    f.sometimes.push_str(body);
                    f.sometimes.push('\n')
                } else {
                    for x in head.split(',').map(str::trim).filter(|x| !x.is_empty() && SIMPLE.is_match(x)) {
                        // Tag names are case-insensitive, classes aren't.
                        let n = x.find(['.', '#']).unwrap_or(x.len());
                        let r = f.rules.entry(format!("{}{}", x[..n].to_lowercase(), &x[n..])).or_default();
                        if r.len() < 100 {
                            r.extend(declarations(body))
                        }
                    }
                }
                s = s.get(end + 1..).unwrap_or("");
            }
        }
        f
    }
}
/// What is known of an element: attributes and style, in the order they count.
struct Element<'a> {
    attr: &'a [Attribute],
    style: Vec<Rule>,
    /** Hidden now, but a rule for the dark theme or the phone mentions it. */
    come_back: bool,
}
impl<'a> Element<'a> {
    fn of(tag: &str, attr: &'a [Attribute], f: &Sheets) -> Self {
        let read = |n: &str| attr.iter().find(|x| &*x.name.local == n).map_or("", |x| &*x.value);
        let names: Vec<String> = read("class")
            .split_whitespace()
            .take(30)
            .map(|c| format!(".{c}"))
            .chain(Some(read("id").trim()).filter(|i| !i.is_empty()).map(|i| format!("#{i}")))
            .collect();
        let mut style: Vec<Rule> = vec![];
        if !f.rules.is_empty() {
            style.extend(f.rules.get(tag).into_iter().flatten().cloned());
            for n in &names {
                for k in [n.clone(), format!("{tag}{n}")] {
                    style.extend(f.rules.get(&k).into_iter().flatten().cloned())
                }
            }
        }
        static COMMENTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)/\*.*?\*/").unwrap());
        style.extend(declarations(&COMMENTS.replace_all(read("style"), "")));
        style.sort_by_key(|r| r.1.to_lowercase().contains("!important"));
        Element { attr, style, come_back: names.iter().any(|n| f.sometimes.contains(&n[1..])) }
    }
    fn attribute(&self, n: &str) -> Option<&str> {
        self.attr.iter().find(|x| &*x.name.local == n).map(|x| &*x.value)
    }
    // The last declaration wins, as in the browser; `max-` counts only if it shrinks.
    fn rule(&self, n: &str) -> Option<&str> {
        self.style.iter().rev().find(|d| d.0 == n).map(|d| &*d.1)
    }
    fn declares(&self, n: &str, v: &str) -> bool {
        self.rule(n)
            .is_some_and(|x| x.to_lowercase().trim_end_matches("!important").split_whitespace().next() == Some(v))
    }
    fn side(&self, n: &str) -> Option<f32> {
        let base = self.rule(n).or_else(|| self.attribute(n)).and_then(pixels);
        match (base, self.rule(&format!("max-{n}")).and_then(pixels)) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }
    /// Hidden with everything it contains.
    fn hidden(&self) -> bool {
        if self.come_back {
            return false;
        }
        let zero = |n: &str| self.rule(n).and_then(pixels).is_some_and(|x| x <= 0.);
        let far = |n: &str| self.rule(n).and_then(pixels).is_some_and(|x| x <= -500.);
        // Zero height but with inner padding is the trick to keep proportions: there the content is visible.
        let closed = self.declares("overflow", "hidden")
            && ["height", "max-height", "width", "max-width"].iter().any(|n| zero(n))
            && !self
                .style
                .iter()
                .any(|d| d.0.starts_with("padding") && !d.1.split_whitespace().all(|x| pixels(x) == Some(0.)));
        self.declares("display", "none")
            || self.declares("visibility", "hidden")
            || self.rule("opacity").and_then(pixels).is_some_and(|o| o <= 0.01)
            || closed
            || (self.declares("position", "absolute") || self.declares("position", "fixed"))
                && (far("left") || far("top") || far("right"))
            || far("margin-left")
            || far("margin-top")
            || self.rule("transform").is_some_and(|t| {
                let t: String = t.to_lowercase().split_whitespace().collect();
                t.contains("scale(0)") || t.contains("scale(0,0)")
            })
    }
    fn lowercase(&self) -> bool {
        match (self.side("width"), self.side("height")) {
            (Some(w), Some(h)) => w <= 0. || h <= 0. || w <= 2. && h <= 2.,
            (Some(x), None) | (None, Some(x)) => x <= 1.,
            _ => false,
        }
    }
    /// Nobody said how big it is or what it is.
    fn muted(&self) -> bool {
        ["width", "height", "class", "id"].iter().all(|n| self.attribute(n).is_none_or(|v| v.trim().is_empty()))
            && self.style.iter().all(|d| !d.0.contains("width") && !d.0.contains("height"))
            && self.attribute("alt").is_none_or(|a| a.trim().is_empty())
    }
    fn backdrops(&self) -> Vec<String> {
        static URL: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#"(?i)url\(\s*(?:"([^"]*)"|'([^']*)'|([^)]*))"#).unwrap());
        let mut v: Vec<String> = self
            .style
            .iter()
            .flat_map(|d| {
                URL.captures_iter(&d.1)
                    .filter_map(|c| c.get(1).or(c.get(2)).or(c.get(3)).map(|x| full_address(x.as_str())))
                    .collect::<Vec<_>>()
            })
            .collect();
        v.extend(self.attribute("background").map(full_address));
        v
    }
}
/// The address says it counts openings. Applies only to images that say nothing else about themselves, and never to photos.
fn looks_like(u: &str) -> bool {
    let Ok(u) = Url::parse(u) else { return false };
    const WORDS: &[&str] = &["open", "opens", "opened", "track", "tracking", "tracker", "trk", "pixel", "beacon"];
    let path = u.path().to_lowercase();
    if [".jpg", ".jpeg", ".png", ".webp", ".avif"].iter().any(|e| path.ends_with(e)) {
        return false;
    }
    path.split(|c: char| !c.is_ascii_alphanumeric())
        .chain(u.host_str().and_then(|h| h.split('.').next()))
        .any(|p| WORDS.contains(&p))
}

#[derive(Default)]
pub struct Found {
    /** Images placed so that they can't be seen. */
    pub invisible: HashSet<String>,
    /** Images whose size the message doesn't tell: the real one is checked, once downloaded. */
    pub mute: HashSet<String>,
}
#[derive(Default)]
struct Search {
    sheets: Sheets,
    found: RefCell<Found>,
    /** Open elements, and how many of them are hidden. */
    opened: RefCell<(Vec<(String, bool)>, usize)>,
}
impl Search {
    fn close(&self, names: &[&str], until: &[&str]) {
        let mut a = self.opened.borrow_mut();
        // A normal message doesn't go further than this: avoids starting over at every tag.
        let Some(i) =
            a.0.iter()
                .rev()
                .take(500)
                .position(|x| names.contains(&&*x.0) || until.contains(&&*x.0))
                .map(|i| a.0.len() - 1 - i)
        else {
            return;
        };
        if !names.contains(&&*a.0[i].0) {
            return;
        }
        a.1 -= a.0[i..].iter().filter(|x| x.1).count();
        a.0.truncate(i);
    }
}
const ENDLESS: &[&str] = &[
    "img", "image", "br", "hr", "meta", "link", "input", "col", "area", "base", "wbr", "embed", "source", "track",
    "param",
];
impl TokenSink for Search {
    type Handle = ();
    fn process_token(&self, t: Token, _: u64) -> TokenSinkResult<()> {
        let Token::TagToken(Tag { kind, name, attrs, .. }) = t else { return TokenSinkResult::Continue };
        let name = &*name;
        if kind == TagKind::EndTag {
            self.close(&[name], &[]);
            return TokenSinkResult::Continue;
        }
        match name {
            // What is in here is text, not images: read as HTML it could hide what follows.
            "script" => return TokenSinkResult::RawData(RawKind::ScriptData),
            "style" | "xmp" | "iframe" | "noembed" | "noframes" => return TokenSinkResult::RawData(RawKind::Rawtext),
            "title" | "textarea" => return TokenSinkResult::RawData(RawKind::Rcdata),
            // These close by themselves when another one starts.
            "p" | "div" | "table" | "ul" | "ol" | "h1" | "h2" | "h3" | "blockquote" => {
                self.close(&["p"], &["table", "td", "th", "div"])
            }
            "td" | "th" => self.close(&["td", "th"], &["table"]),
            "tr" => self.close(&["tr"], &["table"]),
            "tbody" | "tfoot" | "thead" => self.close(&["tbody", "tfoot", "thead"], &["table"]),
            "li" => self.close(&["li"], &["ul", "ol"]),
            _ => {}
        }
        let a = Element::of(name, &attrs, &self.sheets);
        let hidden = a.hidden();
        let covered = hidden || self.opened.borrow().1 > 0;
        let mut t = self.found.borrow_mut();
        // The browser reads "image" as "img".
        if matches!(name, "img" | "image") {
            if let Some(u) = a.attribute("src").map(full_address) {
                if covered || a.lowercase() || a.muted() && looks_like(&u) {
                    t.invisible.insert(u);
                } else if a.muted() {
                    t.mute.insert(u);
                }
            }
        } else if covered || a.side("width").is_some_and(|w| w <= 2.) && a.side("height").is_some_and(|h| h <= 2.) {
            t.invisible.extend(a.backdrops())
        }
        if !ENDLESS.contains(&name) {
            let mut p = self.opened.borrow_mut();
            p.0.push((name.into(), hidden));
            p.1 += usize::from(hidden)
        }
        TokenSinkResult::Continue
    }
}
/// Looks at the message's images without downloading them. `sheets`: the content of its `<style>` elements.
pub fn search(html: &str, sheets: &[&str]) -> Found {
    let t = Tokenizer::new(Search { sheets: Sheets::read(sheets), ..Default::default() }, Default::default());
    let q = BufferQueue::default();
    q.push_back(StrTendril::from_slice(html));
    // At the end of a <script> the reader stops and waits: resume while there's text.
    while !q.is_empty() {
        let _ = t.feed(&q);
    }
    t.end();
    t.sink.found.take()
}
/// An already downloaded image (`data:`) that is really a dot: GIF and PNG, the two formats pixels are made with.
pub fn one_dot(data: &str) -> bool {
    let Some((_, b)) = data.split_once(";base64,") else { return false };
    let b = crypto::from_b64u(&b.get(..32).unwrap_or(b).trim_end_matches('=').replace('+', "-").replace('/', "_"));
    let (w, h) = match b.as_deref() {
        Some([b'G', b'I', b'F', b'8', _, _, a, b, c, d, ..]) => {
            (u32::from(u16::from_le_bytes([*a, *b])), u32::from(u16::from_le_bytes([*c, *d])))
        }
        Some([0x89, b'P', b'N', b'G', _, _, _, _, _, _, _, _, _, _, _, _, a, b, c, d, e, f, g, h, ..]) => {
            (u32::from_be_bytes([*a, *b, *c, *d]), u32::from_be_bytes([*e, *f, *g, *h]))
        }
        _ => return false,
    };
    w <= 2 && h <= 2
}

#[cfg(test)]
mod tests {
    use super::*;
    fn who(u: &str) -> Option<String> {
        known_tracker(&Url::parse(u).unwrap())
    }
    #[test]
    fn servizi_noti() {
        for (u, n) in [
            ("https://abc.r.eu-west-1.awstrack.me/I0/0102/x=1", "Amazon"),
            ("https://www.amazon.de/gp/r.html?C=1&T=O", "Amazon"),
            ("https://www.amazon.co.uk/gp/r.html?C=1", "Amazon"),
            ("https://www.google-analytics.com/collect?v=1", "Google"),
            ("https://notifications.google.com/g/img/AD-x.gif", "Google"),
            ("https://ad.doubleclick.net/ddm/x", "Google"),
            ("https://www.facebook.com/tr?id=1", "Meta"),
            ("https://x.us1.list-manage.com/track/open.php?u=1", "Mailchimp"),
            ("https://u1.ct.sendgrid.net/wf/open?upn=1", "SendGrid"),
            ("https://click.negozio.example/wf/open?upn=1", "click.negozio.example"),
            (
                "https://mail.negozio.example/I0/0102018f1a2b3c4d-1a2b3c4d-1111-2222-3333-444455556666-000000/AbC-dEf_9=412",
                "Amazon",
            ),
            ("https://fls-eu.amazon.de/1/batch/1/OP/A1:1:X$uedata=s", "Amazon"),
            ("https://t1.am-track.pl/logo.php?site=1&md5=2", "am-track.pl"),
        ] {
            assert_eq!(who(u).as_deref(), Some(n), "{u}")
        }
        for u in [
            "https://m.media-amazon.com/images/I/x.jpg",
            "https://www.amazon.de/images/logo.png",
            "https://lh3.googleusercontent.com/a.png",
            "https://www.google.com/images/logo.png",
            "https://amazon.negozio.example.com/gp/r.html",
            "https://notdoubleclick.net/a.png",
            "https://scontent.facebook.com/foto.jpg",
            "https://img.example.com/open.gif",
            "https://img.example.com/I0/foto=1",
            "https://m.media-amazon.com/images/G/01/outbound/etc/pixel.gif",
            "https://static.licdn.com/logo",
        ] {
            assert_eq!(who(u), None, "{u}")
        }
    }
    #[test]
    fn names_to_show() {
        for (u, n) in [
            ("https://click.msg.amazonmusic.com/o/1", "Amazon"),
            ("https://9x.r.ag.d.sendibm3.com/a", "Brevo"),
            ("https://www.negozio.example/a", "negozio.example"),
        ] {
            assert_eq!(name(&Url::parse(u).unwrap()), n, "{u}")
        }
    }
    #[test]
    fn invisible_images() {
        let invisible = |h: &str| search(h, &crate::sanitize::sheets(h)).invisible;
        let yes = |t: &str| {
            invisible(&format!("<style>@media (prefers-color-scheme:dark){{.scuro{{display:block!important}}}}</style><p>x</p><img src='https://a.example/p?a=1&amp;b=2' {t}>"))
                .contains("https://a.example/p?a=1&b=2")
        };
        for t in [
            "width=1 height=1",
            "width='1px' HEIGHT=1",
            "height=0 width=0",
            "width=1",
            "style='width:1px;height:1px'",
            "style='width:1px !important;height:1px!important'",
            "width=600 height=300 style='max-height:0'",
            "style='display:none'",
            "style='display: none !important;'",
            "style='visibility:hidden'",
            "style='opacity:0'",
            "width=600 height=0",
            "style='width:0em'",
            "style='width:/**/1px;height:1px'",
            "class=altro style='display:none'",
            "style='position:absolute;left:-9999px'",
            "style='transform: scale( 0 )'",
        ] {
            assert!(yes(t), "{t}")
        }
        for t in [
            "",
            "width=600",
            "width=600 height=1",
            "width=1 height=20",
            "width='100%'",
            "class=scuro style='display:none'",
            "style='opacity:.9'",
            "width=1 height=1 style='width:40px;height:40px'",
            "style='max-width:100%'",
        ] {
            assert!(!yes(t), "{t}")
        }
        assert!(invisible("<IMG WIDTH=1 HEIGHT=1 SRC=//a.example/x>").contains("https://a.example/x"));
        // A script or comment left open halfway must not hide the pixel that follows.
        for before in [
            "<script>var a = \"<img src='\"</script>",
            "<style>a{content:'<img src=\"'}</style>",
            "<!-- <img src=' -->",
            "<script></script><script>x</script>",
            "<title><img src='</title>",
        ] {
            assert_eq!(
                invisible(&format!("{before}<img src=https://a.example/x width=1 height=1>")).len(),
                1,
                "{before}"
            )
        }

        let cases: &[(&str, bool)] = &[
            // Inside a hidden block, like the preview text.
            ("<div style='display:none;max-height:0;overflow:hidden'>anteprima <b>x</b><img src=U></div>", true),
            ("<div style='display:none'>x</div><img src=U>", false),
            ("<div style='display:none'><p>a<p>b</div><img src=U>", false),
            ("<div style='max-height:0;overflow:hidden'><table><tr><td><img src=U width=600></table></div>", true),
            ("<div style='height:0;overflow:hidden;padding-bottom:50%'><img src=U></div>", false),
            ("<p style='display:none'>a<p><img src=U>", false),
            ("<table><tr><td style='display:none'>a<td><img src=U></table>", false),
            ("<table><tr style='display:none'><td><table><tr><td>a</table><img src=U></table>", true),
            // With a class: forever, or only until needed.
            ("<style>.px, .q { width: 1px; height:1px }</style><img class=px src=U>", true),
            ("<style>/* x */ IMG.px{display:none}</style><img class=px src=U>", true),
            ("<style>.px{width:1px;height:1px}</style><img class=altra src=U>", false),
            (
                "<style>.tel{display:none} @media (max-width:600px){ .tel{display:block!important} }</style><div class=tel><img src=U></div>",
                false,
            ),
            ("<style>@import 'x'; @media print{.a{color:red}} #px{opacity:0}</style><img id=px src=U>", true),
            // As background.
            ("<table><tr><td width=1 height=1 background=U></table>", true),
            ("<div style=\"width:1px;height:1px;background:url('U')\"></div>", true),
            ("<td height=1 background=U>", false),
            ("<div style='background:url(U)'>x</div>", false),
            ("<style>.b{width:1px;height:1px;background-image:url(U)}</style><div class=b></div>", true),
        ];
        for (h, expected) in cases {
            let h = h.replace('U', "https://a.example/x");
            assert_eq!(invisible(&h).contains("https://a.example/x"), *expected, "{h}")
        }
        // Without sizes the address decides, but a photo is never touched.
        for (h, inv, muted) in [
            ("<img src='https://a.example/email/open/9f3'>", 1, 0),
            ("<img alt='' src='https://pixel.a.example/9f3'>", 1, 0),
            ("<img src='https://a.example/track/foto.jpg'>", 0, 1),
            ("<img src='https://a.example/9f3'>", 0, 1),
            ("<img alt='Saldi' src='https://a.example/open/9'>", 0, 0),
            ("<img width=600 src='https://a.example/open/9'>", 0, 0),
        ] {
            let t = search(h, &[]);
            assert_eq!((t.invisible.len(), t.mute.len()), (inv, muted), "{h}");
        }
        // A message built to waste time doesn't succeed.
        let now = std::time::Instant::now();
        search(&"<div style='display:none'><p>".repeat(50_000), &[&".a{".repeat(100_000), &"@media{".repeat(50_000)]);
        assert!(now.elapsed().as_secs() < 8, "{:?}", now.elapsed());
    }
    #[test]
    fn true_measure() {
        assert!(one_dot("data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7"));
        assert!(one_dot(
            "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII="
        ));
        assert!(
            !one_dot("data:image/gif;base64,R0lGODlhyAAyAIAAAAAAAP///w==")
                && !one_dot("data:image/jpeg;base64,/9j/4AAQ")
                && !one_dot("x")
        );
    }
}
