//! Signatures decided by whoever manages the server, for everybody who writes from the addresses they are for. They go in while a message
//! leaves, not while it's written: so they are the same from the page, from the apps and from an assistant, and nobody can forget them.
//! In the text `{{role}}` and the others take the details of who writes; a line whose details are all missing disappears.
use crate::{
    error::{AppError, Outcome},
    sanitize::escape_text,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, sync::LazyLock};

pub const MAX_OFFICE: usize = 50;
pub const MAX_PEOPLE: usize = 2000;
const MAX_VALUE: usize = 300;
/// What can be told of a person, and how it's called in the text: the key, then Italian and German.
pub const FIELDS: [[&str; 3]; 9] = [
    ["name", "nome", "name"],
    ["role", "ruolo", "position"],
    ["department", "reparto", "abteilung"],
    ["company", "azienda", "firma"],
    ["phone", "telefono", "telefon"],
    ["mobile", "cellulare", "mobil"],
    ["email", "email", "email"],
    ["website", "sito", "webseite"],
    ["address", "indirizzo", "adresse"],
];
/// Only in a ready-made reply: who it goes to, its subject and the day.
pub const REPLY_FIELDS: [[&str; 3]; 3] =
    [["recipient", "destinatario", "empfänger"], ["subject", "oggetto", "betreff"], ["today", "oggi", "heute"]];

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /** In place of the writer's own. */
    #[default]
    Instead,
    /** Under it: notices and campaigns. */
    Below,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Towards {
    #[default]
    All,
    /** Only people of the writer's own domain. */
    Inside,
    Outside,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    All,
    Fresh,
    /** Forwards too. */
    Reply,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OfficeSignature {
    pub id: String,
    pub name: String,
    pub on: bool,
    pub html: String,
    /// What it was made with, as for the others.
    pub design: Value,
    pub place: Place,
    /// Addresses and `@domains` it's for. Never everybody without saying so: on this server there may be private mailboxes too.
    pub senders: Vec<String>,
    pub except: Vec<String>,
    pub towards: Towards,
    pub kind: Kind,
    /// First and last day, `2026-12-31`, where the writer is.
    pub from: Option<String>,
    pub until: Option<String>,
    /// Its links go through this server, which counts how many times they are followed (clicks.rs).
    pub clicks: bool,
}
/// By address, lowercase; then by the keys of `FIELDS`.
pub type People = BTreeMap<String, BTreeMap<String, String>>;

pub fn listed(who: &str, list: &[String]) -> bool {
    list.iter().any(|x| if x.starts_with('@') { who.ends_with(x.as_str()) } else { who == x })
}
fn domain(a: &str) -> &str {
    a.rsplit('@').next().unwrap_or_default()
}
impl OfficeSignature {
    /// Whether it may ever go under what this address writes, today.
    pub fn may_apply(&self, sender: &str, day: &str) -> bool {
        let s = sender.to_lowercase();
        self.on
            && listed(&s, &self.senders)
            && !listed(&s, &self.except)
            && self.from.as_deref().is_none_or(|d| d <= day)
            && self.until.as_deref().is_none_or(|d| day <= d)
    }
    fn fits(&self, sender: &str, to: &[String], reply: bool, day: &str) -> bool {
        let inside = to.iter().all(|a| domain(a).eq_ignore_ascii_case(domain(sender)));
        self.may_apply(sender, day)
            && match self.towards {
                Towards::All => true,
                Towards::Inside => inside,
                Towards::Outside => !inside,
            }
            && match self.kind {
                Kind::All => true,
                Kind::Fresh => !reply,
                Kind::Reply => reply,
            }
    }
    pub fn check(&mut self) -> Outcome<()> {
        self.name = self.name.split_whitespace().collect::<Vec<_>>().join(" ");
        if self.name.is_empty() || self.name.chars().count() > 60 {
            return Err(AppError::Data(tr!("Il nome della firma va da 1 a 60 caratteri")));
        }
        for l in [&mut self.senders, &mut self.except] {
            addresses(l)?
        }
        if self.senders.is_empty() {
            return Err(AppError::Data(tr!("Scrivi per quali indirizzi vale, per esempio @example.com")));
        }
        days(&mut self.from, &mut self.until)?;
        known(&self.html, false)
    }
}
/// Addresses and `@domains`, tidy.
pub fn addresses(l: &mut Vec<String>) -> Outcome<()> {
    for x in l.iter_mut() {
        *x = x.trim().to_lowercase()
    }
    l.retain(|x| !x.is_empty());
    l.dedup();
    if l.len() > 200 {
        return Err(AppError::Data(tr!("Troppi indirizzi: usa il dominio, per esempio @example.com")));
    }
    if let Some(x) = l.iter().find(|x| !valid(x)) {
        return Err(AppError::Data(tr!("“{0}” non è un indirizzo né un dominio come @example.com", x)));
    }
    Ok(())
}
/// First and last day of something, both optional.
pub fn days(from: &mut Option<String>, until: &mut Option<String>) -> Outcome<()> {
    static DAY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{4}-\d{2}-\d{2}$").unwrap());
    for d in [&mut *from, &mut *until] {
        if d.as_deref() == Some("") {
            *d = None
        }
        if d.as_deref().is_some_and(|d| !DAY.is_match(d)) {
            return Err(AppError::Data(tr!("Data non valida")));
        }
    }
    if let (Some(a), Some(b)) = (from, until)
        && a > b
    {
        return Err(AppError::Data(tr!("L'ultimo giorno viene prima del primo")));
    }
    Ok(())
}
/// Whether every `{{…}}` means something. `reply`: the fields of the ready-made replies too.
pub fn known(html: &str, reply: bool) -> Outcome<()> {
    match unknown(html, reply) {
        Some(x) => Err(AppError::Data(tr!("Non conosco il campo {0}", x))),
        None => Ok(()),
    }
}
pub fn valid(x: &str) -> bool {
    x.len() <= 254
        && !x.chars().any(|c| c.is_whitespace() || c.is_control() || "<>,;\"".contains(c))
        && x.split_once('@').is_some_and(|(_, d)| d.contains('.') && !d.contains('@'))
}
/// Only what is known, tidy, and without the empty ones.
pub fn tidy(people: People) -> Outcome<People> {
    if people.len() > MAX_PEOPLE {
        return Err(AppError::Data(tr!("Al massimo {0} persone", MAX_PEOPLE)));
    }
    people
        .into_iter()
        .map(|(who, d)| {
            let who = who.trim().to_lowercase();
            if who.starts_with('@') || !valid(&who) {
                return Err(AppError::Data(tr!("“{0}” non è un indirizzo", who)));
            }
            let d = d
                .into_iter()
                .filter(|(k, _)| k != "email" && FIELDS.iter().any(|f| f[0] == k))
                .map(|(k, v)| {
                    (k, v.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_VALUE).collect::<String>())
                })
                .filter(|(_, v)| !v.is_empty())
                .collect();
            Ok((who, d))
        })
        .collect()
}

/// The first that takes the place of the writer's own, and all those that go below.
pub fn chosen<'a>(
    all: &'a [OfficeSignature],
    sender: &str,
    to: &[String],
    reply: bool,
    day: &str,
) -> (Option<&'a OfficeSignature>, Vec<&'a OfficeSignature>) {
    let fit = || all.iter().filter(|s| s.fits(sender, to, reply, day));
    (fit().find(|s| s.place == Place::Instead), fit().filter(|s| s.place == Place::Below).collect())
}

fn key(name: &str) -> Option<&'static str> {
    let n = name.trim().to_lowercase();
    FIELDS.iter().chain(&REPLY_FIELDS).find(|f| f.contains(&n.as_str())).map(|f| f[0])
}
/// Every `{{…}}`: before it, its name, and what is left after.
fn next(s: &str) -> Option<(&str, &str, &str)> {
    let i = s.find("{{")?;
    let n = s[i + 2..].find("}}")?;
    Some((&s[..i], &s[i + 2..i + 2 + n], &s[i + n + 4..]))
}
fn unknown(html: &str, reply: bool) -> Option<String> {
    let mut rest = html;
    while let Some((_, n, after)) = next(rest) {
        if key(n).is_none_or(|k| !reply && REPLY_FIELDS.iter().any(|f| f[0] == k)) {
            return Some(format!("{{{{{}}}}}", n.chars().take(40).collect::<String>()));
        }
        rest = after
    }
    None
}
/// The text, how many details it asked for and how many there were.
fn put(s: &str, who: &BTreeMap<String, String>) -> (String, usize, usize) {
    let (mut o, mut asked, mut had, mut rest) = (String::with_capacity(s.len()), 0, 0, s);
    while let Some((before, n, after)) = next(rest) {
        o += before;
        match key(n) {
            Some(k) => {
                asked += 1;
                if let Some(v) = who.get(k).filter(|v| !v.is_empty()) {
                    had += 1;
                    o += &escape_text(v)
                }
            }
            None => {
                o += "{{";
                o += n;
                o += "}}"
            }
        }
        rest = after;
    }
    (o + rest, asked, had)
}
/// Where the tag ends that starts here: a ">" between quotes doesn't close it.
fn tag_end(s: &str) -> usize {
    let mut q = false;
    for (i, c) in s.char_indices() {
        match c {
            '"' => q = !q,
            '>' if !q => return i + 1,
            _ => {}
        }
    }
    s.len()
}
fn is_line_break(tag: &str) -> bool {
    let n = tag.trim_start_matches(['<', '/']).split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or_default();
    [
        "br",
        "div",
        "p",
        "li",
        "ul",
        "ol",
        "table",
        "tbody",
        "thead",
        "tr",
        "td",
        "th",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "blockquote",
        "hr",
        "center",
    ]
    .contains(&n)
}
/// `html` has already been cleaned: its tags are regular, and what goes in is escaped.
pub fn fill(html: &str, who: &BTreeMap<String, String>) -> String {
    let (mut out, mut line, mut rest) = (String::with_capacity(html.len()), vec![], html);
    // True: the line had nothing to say any more.
    let close = |line: &mut Vec<(bool, &str)>, out: &mut String| {
        let done: Vec<_> = line.drain(..).map(|(tag, s)| (tag, put(s, who))).collect();
        let text =
            |f: fn(&(String, usize, usize)) -> usize| done.iter().filter(|x| !x.0).map(|x| f(&x.1)).sum::<usize>();
        let empty = text(|x| x.1) > 0 && text(|x| x.2) == 0;
        for (tag, (s, ..)) in done {
            if tag || !empty {
                *out += &s
            }
        }
        empty
    };
    while !rest.is_empty() {
        let tag = rest.starts_with('<');
        let n = if tag { tag_end(rest) } else { rest.find('<').unwrap_or(rest.len()) };
        let (now, after) = rest.split_at(n);
        rest = after;
        if !(tag && is_line_break(now)) {
            line.push((tag, now));
            continue;
        }
        let empty = close(&mut line, &mut out);
        if !(empty && now.starts_with("<br")) {
            out += &put(now, who).0
        }
    }
    close(&mut line, &mut out);
    out
}

const OWN: &str = "<div class=\"posta-firma\"";
const ADDED: &str = "<div class=\"posta-sotto\"";
/// Where a block of ours is, in a cleaned message: from its first character, to the end of its content, to past its last.
fn block(html: &str, start: &str, end: usize) -> Option<(usize, usize, usize)> {
    static DIV: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<(/?)div\b").unwrap());
    let a = html.find(start).filter(|a| *a < end)?;
    let inside = a + tag_end(&html[a..]);
    let mut deep = 1;
    for x in DIV.captures_iter(&html[inside..]) {
        deep += if x[1].is_empty() { 1 } else { -1 };
        if deep == 0 {
            let i = inside + x.get(0)?.start();
            return Some((a, i, i + "</div>".len()));
        }
    }
    None
}
/// Puts them in a cleaned message: in place of the writer's own or under it, and always above what is quoted.
pub fn put_in(html: &str, instead: Option<&str>, below: &[String]) -> String {
    static QUOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<blockquote\b[^>]*\btype="cite""#).unwrap());
    let quoted = |html: &str| QUOTE.find(html).map(|m| m.start());
    // Stopped while it was leaving and sent again: it already has them.
    let mut html = html.to_string();
    while let Some((a, _, b)) = block(&html, ADDED, quoted(&html).unwrap_or(html.len())) {
        html.replace_range(a..b, "")
    }
    let (html, quote) = (html.as_str(), quoted(&html));
    // The line that introduces the quote stays with it.
    let edge = quote.map_or(html.len(), |q| {
        if html[..q].trim_end().ends_with(":</p>") { html[..q].rfind("<p").unwrap_or(q) } else { q }
    });
    let below: String = below.iter().map(|b| format!("{ADDED}>{b}</div>")).collect();
    match block(html, OWN, edge) {
        Some((a, inside_end, b)) => {
            let mine = &html[a..inside_end];
            let start = tag_end(mine);
            format!("{}{}{}{below}</div>{}", &html[..a], &mine[..start], instead.unwrap_or(&mine[start..]), &html[b..])
        }
        None => format!("{}{OWN}>{}{below}</div>{}", &html[..edge], instead.unwrap_or_default(), &html[edge..]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn who(l: &[(&str, &str)]) -> BTreeMap<String, String> {
        l.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }
    fn rule(id: &str, senders: &[&str]) -> OfficeSignature {
        OfficeSignature {
            id: id.into(),
            name: id.into(),
            on: true,
            senders: senders.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn details_and_lines_without_any() {
        let t = "<div><b>{{Nome}}</b><br>{{ruolo}}<br>Tel. {{telefon}} · {{mobile}}<br><a href=\"mailto:{{email}}\">{{email}}</a></div><p>Sempre</p>";
        assert_eq!(
            fill(t, &who(&[("name", "Anna <3"), ("email", "anna@example.com"), ("mobile", "123")])),
            "<div><b>Anna &lt;3</b><br>Tel.  · 123<br><a href=\"mailto:anna@example.com\">anna@example.com</a></div><p>Sempre</p>"
        );
        assert!(unknown("{{Destinatario}}", false).is_some() && unknown("{{Destinatario}} {{oggi}}", true).is_none());
        // Nothing is known: only what doesn't depend on it stays, and the tags still match.
        assert_eq!(fill(t, &who(&[])), "<div><b></b><a href=\"mailto:\"></a></div><p>Sempre</p>");
        assert_eq!(
            fill("<p title=\"a>b\">x {{role}}</p>", &who(&[("role", "\"y\"")])),
            "<p title=\"a>b\">x &quot;y&quot;</p>"
        );
        assert_eq!(
            (unknown(t, false), unknown("a {{boh}}", true), unknown("{{ {{nome}}", false)),
            (None, Some("{{boh}}".into()), Some("{{ {{nome}}".into()))
        );
    }
    #[test]
    fn which_files_are_documents() {
        let to = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let mut all = vec![
            rule("capo", &["capo@example.com"]),
            rule("tutti", &["@example.com"]),
            rule("avviso", &["@example.com"]),
            rule("fuori", &["@example.com"]),
        ];
        all[1].except = vec!["zitto@example.com".into()];
        all[2].place = Place::Below;
        all[2].towards = Towards::Outside;
        all[3].place = Place::Below;
        all[3].kind = Kind::Fresh;
        all[3].from = Some("2026-12-01".into());
        all[3].until = Some("2026-12-31".into());
        let ids = |s: &str, t: &[&str], reply: bool, day: &str| {
            let (a, b) = chosen(&all, s, &to(t), reply, day);
            (a.map(|x| x.id.clone()), b.iter().map(|x| x.id.clone()).collect::<Vec<_>>().join(","))
        };
        assert_eq!(
            ids("Capo@example.com", &["x@altro.example"], false, "2026-12-31"),
            (Some("capo".into()), "avviso,fuori".into())
        );
        assert_eq!(
            ids("anna@example.com", &["bruno@EXAMPLE.com"], true, "2026-12-15"),
            (Some("tutti".into()), "".into())
        );
        assert_eq!(
            ids("zitto@example.com", &["b@example.com", "x@altro.example"], false, "2027-01-01"),
            (None, "avviso".into())
        );
        // A private mailbox on the same server, and a domain that only looks like the other.
        assert_eq!(ids("anna@casa.example", &["x@altro.example"], false, "2026-12-15"), (None, "".into()));
        assert_eq!(ids("anna@finto-example.com", &["x@altro.example"], false, "2026-12-15"), (None, "".into()));
    }
    #[test]
    fn where_they_go() {
        let mine = "<p>Ciao</p><div class=\"posta-firma\"><div>-- </div><div>Anna</div></div><p>Il 3, Bruno:</p><blockquote type=\"cite\"><div>x</div></blockquote>";
        assert_eq!(
            put_in(mine, Some("<b>U</b>"), &[]),
            "<p>Ciao</p><div class=\"posta-firma\"><b>U</b></div><p>Il 3, Bruno:</p><blockquote type=\"cite\"><div>x</div></blockquote>"
        );
        assert_eq!(
            put_in(mine, None, &["<i>N</i>".into()]),
            "<p>Ciao</p><div class=\"posta-firma\"><div>-- </div><div>Anna</div><div class=\"posta-sotto\"><i>N</i></div></div><p>Il 3, Bruno:</p><blockquote type=\"cite\"><div>x</div></blockquote>"
        );
        // Without a place of its own: above the quote with its first line, or at the end. One inside a quote is someone else's.
        assert_eq!(
            put_in(
                "<p>A</p><p>Il 3:</p><blockquote type=\"cite\"><div class=\"posta-firma\">B</div></blockquote>",
                Some("U"),
                &[]
            ),
            "<p>A</p><div class=\"posta-firma\">U</div><p>Il 3:</p><blockquote type=\"cite\"><div class=\"posta-firma\">B</div></blockquote>"
        );
        assert_eq!(
            put_in("<p>A</p>", Some("U"), &["N".into()]),
            "<p>A</p><div class=\"posta-firma\">U<div class=\"posta-sotto\">N</div></div>"
        );
        // Stopped and sent again: once, not twice.
        let sent = put_in(mine, None, &["<i>N</i>".into()]);
        assert_eq!(put_in(&sent, None, &["<i>N</i>".into()]), sent);
    }
    #[test]
    fn what_is_accepted() {
        let mut r = rule(" Uno  due ", &[" @Example.com ", ""]);
        r.check().unwrap();
        assert_eq!((r.name.as_str(), r.senders.as_slice()), ("Uno due", ["@example.com".to_string()].as_slice()));
        for bad in [
            rule("x", &[]),
            rule("x", &["example.com"]),
            rule("x", &["@example"]),
            rule("", &["@example.com"]),
            OfficeSignature {
                from: Some("2026-12-31".into()),
                until: Some("2026-12-01".into()),
                ..rule("x", &["@example.com"])
            },
            OfficeSignature { html: "{{boh}}".into(), ..rule("x", &["@example.com"]) },
        ] {
            assert!(bad.clone().check().is_err(), "{bad:?}")
        }
        let p = tidy(
            [(
                " Anna@Example.com".to_string(),
                who(&[("role", " A  B "), ("boh", "x"), ("phone", " "), ("email", "x")]),
            )]
            .into(),
        )
        .unwrap();
        assert_eq!(p["anna@example.com"], who(&[("role", "A B")]));
        assert!(tidy([("@example.com".to_string(), who(&[]))].into()).is_err());
    }
}
