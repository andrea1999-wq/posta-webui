//! The unsubscribe link newsletters write at the bottom of their text, for those that don't give one in their headers.
use super::*;

/// Only the end is looked at, in bytes: the link is always among the last lines.
const MAX_HTML: usize = 400_000;
/// How long the text of a link can be, in letters: a whole paragraph made into a link is something else.
const MAX_LABEL: usize = 120;
/// How far around a link that only says "here" the sentence is read, in letters.
const AROUND: usize = 200;

static LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?is)<a\b[^>]*?\shref="(https?:[^"]*)"[^>]*>(.*?)</a>"#).unwrap());
/// Leaving a list, in our three languages. Not ending a paid subscription, which is another matter.
static LEAVING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bdisiscri|\b(cancell|annull|revoc|disdi|rimuov)\p{L}*\s+((la|tua|dalla|dalle|alla|nostra|nostre)\s+|(l|dall)['’]\s?){0,3}(iscrizion[ei]|newsletter|mailing)|\bnon\s+\p{L}+\s+(più\s+)?ricevere\b|\bunsubscri|\bopt(ing)?[ -]?out\b|\bstop receiving\b|\b(no longer|don['’]t|not)\s+(want |wish |like )?to receive\b|\b(newsletter|e-?mails?)\s+(hier\s+)?ab(zu)?(melden|bestellen)|\babmeld(e|en|ung|elink)\b|\babzumelden\b|\bab(zu)?bestell|\bnicht\s+mehr\s+(erhalten|empfangen|bekommen)\b|\bkeine\s+(weiteren\s+)?(newsletter|e-?mails?|nachrichten)\b").unwrap()
});
/// Links that say nothing by themselves: what they do is in the sentence around them.
static HERE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^((clicca|fai clic|premi|tocca|click|klicken sie|klicke?)\s+)?(su\s+|on\s+|auf\s+)?(qui|here|hier|(questo |this |diesen )?link)[.!]?$").unwrap()
});
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<[^>]*>").unwrap());
/// Where a sentence stops: a block that closes, or its full stop.
static BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)</?(p|div|t[dhr]|table|li|ul|ol|h[1-6]|hr)\b[^>]*>").unwrap());
static STOP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[.!?]\s").unwrap());

fn words(html: &str) -> String {
    let t = TAG.replace_all(html, " ").replace("&nbsp;", " ").replace("&amp;", "&");
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// The sentence that ends where `html` ends.
fn sentence_before(html: &str) -> String {
    // A link alone on its line belongs to the words right above it.
    let t = BLOCK.split(html).map(words).filter(|t| !t.is_empty()).last().unwrap_or_default();
    let t = STOP.split(&t).last().unwrap_or("");
    t.chars().skip(t.chars().count().saturating_sub(AROUND)).collect()
}
/// The rest of the sentence `html` begins with.
fn sentence_after(html: &str) -> String {
    let t = BLOCK.split(html).map(words).find(|t| !t.is_empty()).unwrap_or_default();
    STOP.split(&t).next().unwrap_or("").chars().take(AROUND).collect()
}
fn page(href: &str) -> Option<Unsubscribe> {
    let u = url::Url::parse(&href.replace("&amp;", "&")).ok()?;
    let host = match u.host() {
        Some(url::Host::Domain(h)) if u.username().is_empty() && u.password().is_none() => idna::domain_to_unicode(h).0,
        _ => return None,
    };
    Some(Unsubscribe::Page { url: u.into(), host })
}

/// The page to leave the newsletter from, as written in its text. `html` comes from the sanitizer: attributes are always
/// between double quotes. It is only offered to the reader: nobody opens it on their behalf.
pub fn unsubscribe_link(html: &str) -> Option<Unsubscribe> {
    let mut from = html.len().saturating_sub(MAX_HTML);
    while !html.is_char_boundary(from) {
        from += 1
    }
    let html = &html[from..];
    let links: Vec<_> = LINK
        .captures_iter(html)
        .filter_map(|c| {
            let (whole, label) = (c.get(0)?, words(&c[2]));
            Some((whole.start(), whole.end(), c.get(1)?.as_str(), label))
        })
        .collect();
    // The last one counts: the same words higher up may be part of an article.
    let clear = links.iter().rev().filter(|l| l.3.chars().count() <= MAX_LABEL && LEAVING.is_match(&l.3));
    let vague = links.iter().enumerate().rev().filter(|(i, l)| {
        let before = if *i > 0 { links[i - 1].1 } else { 0 };
        let after = links.get(i + 1).map_or(html.len(), |x| x.0);
        HERE.is_match(&l.3)
            && (LEAVING.is_match(&sentence_before(&html[before..l.0]))
                || LEAVING.is_match(&sentence_after(&html[l.1..after])))
    });
    clear.chain(vague.map(|(_, l)| l)).find_map(|l| page(l.2))
}
