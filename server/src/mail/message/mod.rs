//! Reading messages: headers, body, attachments, IMAP structure, previews.
use crate::{
    crypto,
    imap::values::V,
    invoices,
    sanitize::{self, Embedded, Sources, escape_text, normal_cid, valid_part},
    types::*,
};
use mail_parser::{HeaderName, Message, MessageParser, MessagePart, PartKind, decoders::html::html_to_text};
use regex::Regex;
use serde::Serialize;
use std::{collections::HashMap, sync::LazyLock};

mod domains;
mod parts;
mod pec;
#[cfg(test)]
mod tests;
mod unsubscribe;

pub use domains::*;
pub use parts::*;
pub use pec::{Pec, on_behalf_of};
pub use unsubscribe::unsubscribe_link;

/// Past this size the message is opened in pieces: text first, attachments only if needed.
pub const LIGHT: u64 = 2 * 1024 * 1024;
pub const MAX_BODY: usize = 8 * 1024 * 1024;
const MAX_EMBEDDED: usize = 5 * 1024 * 1024;

static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^<>\s]+>").unwrap());
static IMAGE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^image/(png|jpe?g|gif|webp|avif|bmp)$").unwrap());

pub fn reader() -> MessageParser {
    MessageParser::default().max_depth(50).max_parts(2000)
}
fn addresses(l: Option<mail_parser::AddressList<'_>>) -> Vec<MailAddress> {
    l.map(|l| {
        l.mailboxes()
            .filter_map(|m| {
                Some(MailAddress {
                    name: m.name().unwrap_or("").into(),
                    address: m.address().filter(|a| !a.is_empty())?.into(),
                })
            })
            .collect()
    })
    .unwrap_or_default()
}
/// Raw value of a header, on a single line. If repeated the first, the newest, wins:
/// the ones below may have been written by the sender.
fn raw_header(m: &Message, name: &str) -> Option<String> {
    let h = m.headers().all(HeaderName::from(name)).next()?;
    Some(String::from_utf8_lossy(h.raw_value()).split_whitespace().collect::<Vec<_>>().join(" "))
}
fn ids(s: Option<String>) -> Vec<String> {
    s.map(|s| ID.find_iter(&s).map(|m| m.as_str().to_string()).collect()).unwrap_or_default()
}
pub fn thread(m: &Message) -> Thread {
    let mut r = ids(raw_header(m, "References"));
    // The root and the closest ancestors are enough to rebuild the conversation.
    if r.len() > 30 {
        r.drain(1..r.len() - 29);
    }
    let id = raw_header(m, "Message-ID");
    Thread {
        message_id: ids(id.clone()).into_iter().next().or(id).filter(|s| !s.is_empty()),
        in_reply_to: ids(raw_header(m, "In-Reply-To")).into_iter().next(),
        references: r,
    }
}
fn date(m: &Message) -> Option<i64> {
    m.date().filter(|d| d.is_valid()).map(|d| d.to_timestamp() * 1000)
}

pub const HEADERS: &str = "BODY.PEEK[HEADER.FIELDS (DATE FROM TO SUBJECT MESSAGE-ID IN-REPLY-TO REFERENCES LIST-ID LIST-UNSUBSCRIBE PRECEDENCE AUTO-SUBMITTED REPLY-TO AUTHENTICATION-RESULTS)]";

/// What is needed to recognise a list and know how to leave it.
pub const LIST_HEADERS: &str = "BODY.PEEK[HEADER.FIELDS (DATE FROM SUBJECT LIST-ID LIST-UNSUBSCRIBE LIST-UNSUBSCRIBE-POST PRECEDENCE AUTO-SUBMITTED AUTHENTICATION-RESULTS)]";

/// Addresses that by their name send newsletters.
static NEWS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(news|newsletter|marketing|promo|promotions?|offers?|offerte|angebote|digest|mailing|campaign)([._+-]|@)|@(news|newsletters?|marketing|promo)\.").unwrap()
});

/// Account and support addresses, like `help@acct.example.com`. Many services put List-Unsubscribe on everything they
/// send, account mail included: that alone doesn't make it a newsletter, and leaving could mean losing important notices.
/// Real discussion lists say so with List-Id and `Precedence: list`.
fn of_service(m: &Message, from: &str) -> bool {
    static SERVICE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(help|help-?desk|support|supporto|assistenza|kundenservice|kundendienst|customer-?(service|care)|servizio-?clienti|accounts?|acct|verify|verification|login|sign-?in)([._+-][^@]*)?@|@(accounts?|acct)\.[^.@]+\.").unwrap()
    });
    let discussion = m.headers().contains(HeaderName::from("List-Id"))
        && raw_header(m, "Precedence").is_some_and(|p| p.eq_ignore_ascii_case("list"));
    SERVICE.is_match(from) && !NEWS.is_match(from) && !discussion
}

/// Subjects about something the reader did or owns: orders, payments, renewals, access. Sent with a List-Unsubscribe or
/// not, they aren't a newsletter; unless they are selling something.
fn of_account(subject: &str) -> bool {
    static ACCOUNT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\b(fattur\w+|ricevut[ae]|invoice|receipt|rechnung|quittung|ordine|(your|tuo) order|order (confirm\w*|#?\d+|n)|bestellung|spedi(to|zione)|shipped|shipment|deliver(y|ed)|consegna(to)?|versand\w*|pagament[oi]|payment|zahlung|rinnov\w+|renew(al|ed|s)?|verlänger\w+|scad(e|enza|uto|rà)|expir\w+|läuft ab|password|passwort|verif\w+|bestätig\w+|avviso di sicurezza|security alert|new (login|sign-?in)|nuovo accesso|prenotazione|booking|reservation|buchung|codice|otp|(neue|new|nuovo) (nachricht|message|messaggio)|terminerinnerung|terminbestätigung|(ihr|dein) termin|appuntament[oi]|appointment|kontoauszug|monatsauszug|estratto conto|statement|identifizier\w+|identificazione)\b").unwrap()
    });
    static SALE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\d ?%|\b(scont[oi]|offert[ae]|saldi|sale|gratis|deals?|save|rabatt\w*|angebote?|coupon|promo\w*|newsletter|black friday)\b").unwrap()
    });
    ACCOUNT.is_match(subject) && !SALE.is_match(subject)
}

/// Addresses of a program that say what they send: notices, alerts, bills. With the headers of a list or without, it's
/// never a newsletter.
static FUNCTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(^|[._+-])(notifications?|notify|notifiche|alerts?|mailer-daemon|postmaster|bounces?|automated|system|security|billing|account-?update|updates?)([._+-]|@|$)|@(notifications?|notify|alerts?)\.").unwrap()
});
/// Addresses nobody reads (`no-reply@`, `service@`). They say nothing about what they send: shops write their
/// newsletters from there as much as banks their notices, so the headers and the subject decide.
static SILENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(^|[._+-])(no-?_?reply|do-?_?not-?_?reply|non-?rispondere|nicht-?antworten|service|info-?noreply)([._+-]|@|$)").unwrap()
});
/// An answer or a forward: what is quoted in it isn't what the sender writes.
static ANSWER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*(re|r|fwd?|fw|i|wg|aw|tr|rif)\s*:").unwrap());

struct Signs {
    list: bool,
    discussion: bool,
    auto: bool,
    bulk: bool,
}
fn signs(m: &Message) -> Signs {
    let has = |n: &str| m.headers().contains(HeaderName::from(n));
    let precedence = raw_header(m, "Precedence").unwrap_or_default().to_lowercase();
    Signs {
        list: has("List-Unsubscribe") || ["bulk", "list"].contains(&precedence.as_str()) && has("List-Id"),
        discussion: precedence == "list" && has("List-Id"),
        auto: raw_header(m, "Auto-Submitted").is_some_and(|v| !v.to_lowercase().starts_with("no")),
        bulk: has("List-Unsubscribe") || ["bulk", "junk", "auto_reply"].contains(&precedence.as_str()),
    }
}

/// People, notifications or newsletters: decided from the headers automatic senders must add, from the
/// address and from the subject. An address that says it sends notices (`updates@`, `alerts@`) is never a newsletter
/// just for its headers; one that only says nobody reads it (`no-reply@`) is, unless the subject is about an account.
fn category(m: &Message, from: Option<&MailAddress>) -> Category {
    let s = signs(m);
    let from = from.map_or("", |a| a.address.as_str());
    if NEWS.is_match(from)
        || s.list
            && !s.auto
            && !FUNCTION.is_match(from)
            && !of_service(m, from)
            && (s.discussion || !of_account(m.subject().unwrap_or("")))
    {
        Category::Newsletter
    } else if s.auto || FUNCTION.is_match(from) || SILENT.is_match(from) || s.bulk {
        Category::Notification
    } else {
        Category::Person
    }
}

/// True if a way out written in the text would make it a newsletter: the headers don't say it is one, but nothing says
/// it's an answer, a notice or account mail either.
fn undecided(m: &Message, from: Option<&MailAddress>) -> bool {
    let from = from.map_or("", |a| a.address.as_str());
    let t = thread(m);
    !signs(m).auto
        && !FUNCTION.is_match(from)
        && !of_service(m, from)
        && !of_account(m.subject().unwrap_or(""))
        && !ANSWER.is_match(m.subject().unwrap_or(""))
        && t.in_reply_to.is_none()
        && t.references.is_empty()
}

/// List entry from the headers alone (without flags or preview).
pub fn summary(headers: &[u8], arrival: Option<i64>, size: u64, structure: Option<&V>) -> Summary {
    let empty: &[u8] = b"\r\n";
    let m = reader().parse_headers(headers).or_else(|| reader().parse_headers(empty));
    let mut r = Summary {
        account_id: String::new(),
        folder: String::new(),
        uid: 0,
        uid_validity: String::new(),
        thread: Thread::default(),
        subject: String::new(),
        from: vec![],
        to: vec![],
        date: String::new(),
        snippet: String::new(),
        seen: false,
        flagged: false,
        answered: false,
        draft: false,
        has_attachments: structure.is_some_and(|s| parts(s).iter().any(Part::true_attachment)),
        size,
        category: Category::Person,
        snoozed_until: None,
        spam: None,
        topic: None,
        reply_to: None,
        forged: false,
        arrival: arrival.unwrap_or(0),
    };
    if let Some(m) = &m {
        r.thread = thread(m);
        r.subject = m.subject().unwrap_or("").to_string();
        r.from = addresses(m.from());
        r.to = addresses(m.to());
        r.category = category(m, r.from.first());
        r.reply_to = addresses(m.reply_to()).into_iter().next();
        r.forged = !m.headers().contains(HeaderName::from("List-Id"))
            && r.from.first().and_then(|a| normal_domain(&a.address)).is_some_and(|d| {
                raw_header(m, "Authentication-Results").and_then(|v| written_outcome(&v, "dmarc", &d)).as_deref()
                    == Some("fail")
            });
        let d = date(m).or(arrival).unwrap_or(0);
        r.date = iso(d);
        r.arrival = arrival.unwrap_or(d);
    }
    r
}

// ---- whole message ----------------------------------------------------------------------------

#[derive(Clone)]
pub struct Attachment {
    pub name: Option<String>,
    pub kind: String,
    pub data: Vec<u8>,
    pub cid: Option<String>,
    pub online: bool,
}

pub struct Read {
    pub thread: Thread,
    pub subject: String,
    pub from: Vec<MailAddress>,
    pub a: Vec<MailAddress>,
    pub cc: Vec<MailAddress>,
    pub bcc: Vec<MailAddress>,
    pub reply_to: Vec<MailAddress>,
    pub date: Option<i64>,
    pub html: Option<String>,
    pub text: Option<String>,
    pub attachments: Vec<Attachment>,
    /// First Authentication-Results: the only one written by the server that delivered the message to us.
    pub verify: Option<String>,
    pub unsubscription: Option<Unsubscribe>,
    pub pec: Option<Pec>,
    pub category: Category,
    /// The text may still say it's a newsletter (see `undecided`).
    pub undecided: bool,
}

/// How to stop receiving a newsletter, according to the headers its sender added.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Unsubscribe {
    /// The server asks by itself, after the user says yes.
    #[serde(rename = "clic")]
    Click {
        #[serde(skip)]
        url: url::Url,
        host: String,
    },
    /// A message to send.
    Mail { mailto: String },
    /// A page to open.
    #[serde(rename = "pagina")]
    Page { url: String, host: String },
}
fn unsubscription(listing: &str, one_click: bool) -> Option<Unsubscribe> {
    static ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<\s*([^<>]{1,4000}?)\s*>").unwrap());
    // A long address may be split over several lines: inside the brackets spaces don't count.
    let items: Vec<url::Url> = ITEM
        .captures_iter(listing)
        .take(10)
        .filter_map(|c| url::Url::parse(&c[1].split_whitespace().collect::<String>()).ok())
        .collect();
    let web = items.iter().find(|u| {
        u.scheme() == "https"
            && matches!(u.host(), Some(url::Host::Domain(_)))
            && u.username().is_empty()
            && u.password().is_none()
    });
    let host = |u: &url::Url| u.host_str().map(|h| idna::domain_to_unicode(h).0).unwrap_or_default();
    if one_click && let Some(u) = web {
        return Some(Unsubscribe::Click { url: u.clone(), host: host(u) });
    }
    if let Some(m) = items.iter().find(|u| u.scheme() == "mailto" && u.path().contains('@')) {
        return Some(Unsubscribe::Mail { mailto: m.to_string() });
    }
    web.map(|u| Unsubscribe::Page { url: u.to_string(), host: host(u) })
}

fn kind_of(p: &MessagePart) -> String {
    p.content_type()
        .map(|c| format!("{}/{}", c.ctype(), c.subtype().unwrap_or("octet-stream")).to_lowercase())
        .unwrap_or_else(|| if p.is_text() { "text/plain".into() } else { "application/octet-stream".into() })
}
/// Body to show: (html, text). If a message alternates HTML and plain text parts (for example
/// a mailing list footer), both go into the HTML version.
fn body(p: &MessagePart, prof: usize, attachments: &mut Vec<Attachment>) -> (Option<String>, Option<String>) {
    if prof > 50 {
        return (None, None);
    }
    let kind = kind_of(p);
    if matches!(p.kind(), PartKind::Multipart) {
        let children: Vec<_> = p.children().map(|c| body(&c, prof + 1, attachments)).collect();
        let merge = |l: Vec<String>| (!l.is_empty()).then(|| l.join("\n"));
        let texts = merge(children.iter().filter_map(|f| f.1.clone()).collect());
        if children.iter().all(|f| f.0.is_none()) {
            return (None, texts);
        }
        let alternative = kind == "multipart/alternative";
        let html = children
            .into_iter()
            .filter_map(|(h, t)| {
                h.or_else(|| {
                    t.filter(|_| !alternative).map(|t| format!("<div>{}</div>", escape_text(&t).replace('\n', "<br>")))
                })
            })
            .collect();
        return (merge(html), texts);
    }
    let name = p.attachment_name().map(String::from).filter(|n| !n.is_empty());
    let disp = p.content_disposition().map(|d| d.ctype().to_lowercase());
    if name.is_none() && disp.as_deref() != Some("attachment") {
        match p.kind() {
            PartKind::Html => return (p.text().map(|t| t.into_owned()), None),
            PartKind::Text if kind == "text/plain" => return (None, p.text().map(|t| t.into_owned())),
            _ => {}
        }
    }
    attachments.push(Attachment {
        name,
        data: p.decoded().into_owned(),
        cid: p.content_id().map(normal_cid).filter(|c| !c.is_empty()),
        online: disp.as_deref() == Some("inline"),
        kind,
    });
    (None, None)
}
pub fn read(raw: &[u8]) -> Read {
    let empty: &[u8] = b"\r\n";
    let m = reader().parse(raw).or_else(|| reader().parse(empty));
    let Some(m) = m else {
        return Read {
            thread: Thread::default(),
            subject: String::new(),
            from: vec![],
            a: vec![],
            cc: vec![],
            bcc: vec![],
            reply_to: vec![],
            date: None,
            html: None,
            text: None,
            attachments: vec![],
            verify: None,
            unsubscription: None,
            pec: None,
            category: Category::Person,
            undecided: false,
        };
    };
    let mut attachments = vec![];
    let (html, text) = body(&m.root_part(), 0, &mut attachments);
    Read {
        category: category(&m, addresses(m.from()).first()),
        undecided: undecided(&m, addresses(m.from()).first()),
        thread: thread(&m),
        subject: m.subject().unwrap_or("").into(),
        from: addresses(m.from()),
        a: addresses(m.to()),
        cc: addresses(m.cc()),
        bcc: addresses(m.bcc()),
        reply_to: addresses(m.reply_to()),
        date: date(&m),
        html,
        text,
        attachments,
        pec: pec::pec(&m),
        verify: raw_header(&m, "Authentication-Results"),
        unsubscription: raw_header(&m, "List-Unsubscribe")
            .filter(|_| !addresses(m.from()).first().is_some_and(|a| of_service(&m, &a.address)))
            .and_then(|l| {
                unsubscription(
                    &l,
                    raw_header(&m, "List-Unsubscribe-Post")
                        .is_some_and(|p| p.eq_ignore_ascii_case("List-Unsubscribe=One-Click")),
                )
            }),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentView {
    pub index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    pub filename: String,
    pub mime_type: String,
    pub size: u64,
    pub inline: bool,
    pub content_id: Option<String>,
    /// Page and apps offer to read it as an invoice.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub invoice: bool,
}
pub fn attachment_name(name: Option<&str>, kind: &str, i: usize) -> String {
    // Never paths or control characters in a file name.
    let n: String = name
        .unwrap_or("")
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '/' | '\\' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let n = n.trim().trim_start_matches('.').to_string();
    if n.is_empty() { format!("allegato-{}{}", i + 1, if kind == "message/rfc822" { ".eml" } else { "" }) } else { n }
}
/// A message saved or forwarded as a file.
pub fn is_message(name: &str, kind: &str) -> bool {
    kind == "message/rfc822" || name.to_lowercase().ends_with(".eml")
}
/// Images the message HTML can use.
pub fn sources(
    m: &Read,
    from_after: Option<&[Part]>,
    remote: bool,
    downloaded: HashMap<String, Option<String>>,
) -> Sources {
    let mut cid = HashMap::new();
    for p in from_after.unwrap_or_default() {
        if let Some(c) = &p.cid
            && IMAGE.is_match(&p.kind)
            && valid_part(&p.number)
        {
            cid.entry(c.clone()).or_insert(Embedded::Part(p.number.clone()));
        }
    }
    for a in &m.attachments {
        if let Some(c) = &a.cid
            && IMAGE.is_match(&a.kind)
            && a.data.len() <= MAX_EMBEDDED
        {
            cid.insert(c.clone(), Embedded::Data(format!("data:{};base64,{}", a.kind, crypto::b64(&a.data))));
        }
    }
    Sources { remote, downloaded, cid, ..Default::default() }
}
/// Attachments to list, without the images already shown in the text.
pub fn attachments(m: &Read, from_after: Option<&[Part]>, p: Option<&sanitize::Cleaned>) -> Vec<AttachmentView> {
    let used = |c: &Option<String>| c.as_ref().is_some_and(|c| p.is_some_and(|p| p.cid.contains(c)));
    match from_after {
        Some(l) => l
            .iter()
            .enumerate()
            .map(|(index, x)| AttachmentView {
                index,
                part: Some(x.number.clone()),
                filename: attachment_name(x.name.as_deref(), &x.kind, index),
                mime_type: x.kind.clone(),
                size: x.size,
                inline: x.disposition.as_deref() == Some("inline") || used(&x.cid),
                content_id: x.cid.clone(),
                invoice: invoices::looks_like(x.name.as_deref().unwrap_or(""), &x.kind, None),
            })
            .collect(),
        None => m
            .attachments
            .iter()
            .enumerate()
            .filter(|(_, a)| !used(&a.cid))
            .map(|(index, a)| AttachmentView {
                index,
                part: None,
                filename: attachment_name(a.name.as_deref(), &a.kind, index),
                mime_type: a.kind.clone(),
                size: a.data.len() as u64,
                inline: a.online,
                content_id: a.cid.clone(),
                invoice: invoices::looks_like(a.name.as_deref().unwrap_or(""), &a.kind, Some(&a.data)),
            })
            .collect(),
    }
}
