//! Reading messages: headers, body, attachments, IMAP structure, previews.
use crate::{crypto, invoices, imap::values::V, sanitize::{self, Allegata, Fonti, norma_cid, parte_valida, scappa}, types::*};
use mail_parser::{HeaderName, Message, MessageParser, MessagePart, PartKind, decoders::html::html_to_text};
use regex::Regex;
use serde::Serialize;
use std::{collections::HashMap, sync::LazyLock};

mod parts;
mod domains;
mod pec;
#[cfg(test)]
mod tests;

pub use parts::*;
pub use domains::*;
pub use pec::{Pec, per_conto_di};

/// Past this size the message is opened in pieces: text first, attachments only if needed.
pub const LEGGERO: u64 = 2 * 1024 * 1024;
pub const MAX_CORPO: usize = 8 * 1024 * 1024;
const MAX_INCORPORATA: usize = 5 * 1024 * 1024;

static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^<>\s]+>").unwrap());
static IMMAGINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^image/(png|jpe?g|gif|webp|avif|bmp)$").unwrap());

pub fn lettore() -> MessageParser {
    MessageParser::default().max_depth(50).max_parts(2000)
}
fn indirizzi(l: Option<mail_parser::AddressList<'_>>) -> Vec<Indirizzo> {
    l.map(|l| l.mailboxes().filter_map(|m| Some(Indirizzo { name: m.name().unwrap_or("").into(), address: m.address().filter(|a| !a.is_empty())?.into() })).collect()).unwrap_or_default()
}
/// Raw value of a header, on a single line. If repeated the first, the newest, wins:
/// the ones below may have been written by the sender.
fn grezzo(m: &Message, nome: &str) -> Option<String> {
    let h = m.headers().all(HeaderName::from(nome)).next()?;
    Some(String::from_utf8_lossy(h.raw_value()).split_whitespace().collect::<Vec<_>>().join(" "))
}
fn ids(s: Option<String>) -> Vec<String> {
    s.map(|s| ID.find_iter(&s).map(|m| m.as_str().to_string()).collect()).unwrap_or_default()
}
pub fn filo(m: &Message) -> Filo {
    let mut r = ids(grezzo(m, "References"));
    // The root and the closest ancestors are enough to rebuild the conversation.
    if r.len() > 30 { r.drain(1..r.len() - 29); }
    let id = grezzo(m, "Message-ID");
    Filo { message_id: ids(id.clone()).into_iter().next().or(id).filter(|s| !s.is_empty()), in_reply_to: ids(grezzo(m, "In-Reply-To")).into_iter().next(), references: r }
}
fn data(m: &Message) -> Option<i64> {
    m.date().filter(|d| d.is_valid()).map(|d| d.to_timestamp() * 1000)
}

pub const INTESTAZIONI: &str = "BODY.PEEK[HEADER.FIELDS (DATE FROM TO SUBJECT MESSAGE-ID IN-REPLY-TO REFERENCES LIST-ID LIST-UNSUBSCRIBE PRECEDENCE AUTO-SUBMITTED REPLY-TO AUTHENTICATION-RESULTS)]";

/// What is needed to recognise a list and know how to leave it.
pub const INTESTAZIONI_LISTE: &str = "BODY.PEEK[HEADER.FIELDS (DATE FROM SUBJECT LIST-ID LIST-UNSUBSCRIBE LIST-UNSUBSCRIBE-POST PRECEDENCE AUTO-SUBMITTED AUTHENTICATION-RESULTS)]";

/// Addresses that by their name send newsletters.
static NOTIZIE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(news|newsletter|marketing|promo|promotions?|offers?|offerte|angebote|digest|mailing|campaign)([._+-]|@)|@(news|newsletters?|marketing|promo)\.").unwrap());

/// Account and support addresses, like `help@acct.example.com`. Many services put List-Unsubscribe on everything they
/// send, account mail included: that alone doesn't make it a newsletter, and leaving could mean losing important notices.
/// Real discussion lists say so with List-Id and `Precedence: list`.
fn di_servizio(m: &Message, da: &str) -> bool {
    static SERVIZIO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(help|help-?desk|support|supporto|assistenza|accounts?|acct|verify|verification|login|sign-?in)([._+-][^@]*)?@|@(accounts?|acct)\.[^.@]+\.").unwrap());
    let discussione = m.headers().contains(HeaderName::from("List-Id")) && grezzo(m, "Precedence").is_some_and(|p| p.eq_ignore_ascii_case("list"));
    SERVIZIO.is_match(da) && !NOTIZIE.is_match(da) && !discussione
}

/// Subjects about something the reader did or owns: orders, payments, renewals, access. Sent with a List-Unsubscribe or
/// not, they aren't a newsletter; unless they are selling something.
fn di_conto(oggetto: &str) -> bool {
    static CONTO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(fattur\w+|ricevut[ae]|invoice|receipt|rechnung|quittung|ordine|(your|tuo) order|order (confirm\w*|#?\d+|n)|bestellung|spedi(to|zione)|shipped|shipment|deliver(y|ed)|consegna(to)?|versand\w*|pagament[oi]|payment|zahlung|rinnov\w+|renew(al|ed|s)?|verlänger\w+|scad(e|enza|uto|rà)|expir\w+|läuft ab|password|passwort|verif\w+|bestätig\w+|avviso di sicurezza|security alert|new (login|sign-?in)|nuovo accesso|prenotazione|booking|reservation|buchung|codice|otp)\b").unwrap());
    static VENDITA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\d ?%|\b(scont[oi]|offert[ae]|saldi|sale|gratis|deals?|save|rabatt\w*|angebote?|coupon|promo\w*|newsletter|black friday)\b").unwrap());
    CONTO.is_match(oggetto) && !VENDITA.is_match(oggetto)
}

/// People, notifications or newsletters: decided from the headers automatic senders must add, from the
/// address and from the subject. An address of a program (`updates@`, `no-reply@`) is never a newsletter just for its headers.
fn categoria(m: &Message, da: Option<&Indirizzo>) -> Categoria {
    static ROBOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(^|[._+-])(no-?_?reply|do-?_?not-?_?reply|non-?rispondere|nicht-?antworten|notifications?|notify|notifiche|alerts?|mailer-daemon|postmaster|bounces?|automated|system|service|security|billing|account-?update|updates?|info-?noreply)([._+-]|@|$)").unwrap());
    let ha = |n: &str| m.headers().contains(HeaderName::from(n));
    let precedenza = grezzo(m, "Precedence").unwrap_or_default().to_lowercase();
    let auto = grezzo(m, "Auto-Submitted").is_some_and(|v| !v.to_lowercase().starts_with("no"));
    let da = da.map_or("", |a| a.address.as_str());
    let lista = ha("List-Unsubscribe") || ["bulk", "list"].contains(&precedenza.as_str()) && ha("List-Id");
    let discussione = precedenza == "list" && ha("List-Id");
    if NOTIZIE.is_match(da) || lista && !auto && !ROBOT.is_match(da) && !di_servizio(m, da) && (discussione || !di_conto(m.subject().unwrap_or(""))) {
        Categoria::Newsletter
    } else if auto || ROBOT.is_match(da) || ha("List-Unsubscribe") || ["bulk", "junk", "auto_reply"].contains(&precedenza.as_str()) {
        Categoria::Notification
    } else { Categoria::Person }
}

/// List entry from the headers alone (without flags or preview).
pub fn riepilogo(intestazioni: &[u8], arrivo: Option<i64>, misura: u64, struttura: Option<&V>) -> Riepilogo {
    let vuoto: &[u8] = b"\r\n";
    let m = lettore().parse_headers(intestazioni).or_else(|| lettore().parse_headers(vuoto));
    let mut r = Riepilogo { account_id: String::new(), folder: String::new(), uid: 0, uid_validity: String::new(), filo: Filo::default(), subject: String::new(), from: vec![], to: vec![], date: String::new(),
        snippet: String::new(), seen: false, flagged: false, answered: false, draft: false, has_attachments: struttura.is_some_and(|s| parti(s).iter().any(Parte::vero_allegato)), size: misura,
        category: Categoria::Person, snoozed_until: None, spam: None, topic: None, rispondi_a: None, falso: false, arrivo: arrivo.unwrap_or(0) };
    if let Some(m) = &m {
        r.filo = filo(m);
        r.subject = m.subject().unwrap_or("").to_string();
        r.from = indirizzi(m.from());
        r.to = indirizzi(m.to());
        r.category = categoria(m, r.from.first());
        r.rispondi_a = indirizzi(m.reply_to()).into_iter().next();
        r.falso = !m.headers().contains(HeaderName::from("List-Id")) && r.from.first().and_then(|a| norma_dominio(&a.address))
            .is_some_and(|d| grezzo(m, "Authentication-Results").and_then(|v| esito_scritto(&v, "dmarc", &d)).as_deref() == Some("fail"));
        let d = data(m).or(arrivo).unwrap_or(0);
        r.date = iso(d);
        r.arrivo = arrivo.unwrap_or(d);
    }
    r
}

// ---- whole message ----------------------------------------------------------------------------

#[derive(Clone)]
pub struct Allegato { pub nome: Option<String>, pub tipo: String, pub dati: Vec<u8>, pub cid: Option<String>, pub in_linea: bool }

pub struct Letto {
    pub filo: Filo, pub oggetto: String,
    pub da: Vec<Indirizzo>, pub a: Vec<Indirizzo>, pub cc: Vec<Indirizzo>, pub bcc: Vec<Indirizzo>, pub rispondi_a: Vec<Indirizzo>,
    pub data: Option<i64>,
    pub html: Option<String>, pub testo: Option<String>,
    pub allegati: Vec<Allegato>,
    /// First Authentication-Results: the only one written by the server that delivered the message to us.
    pub verifica: Option<String>,
    pub disdetta: Option<Disdetta>,
    pub pec: Option<Pec>,
    pub categoria: Categoria,
}

/// How to stop receiving a newsletter, according to the headers its sender added.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Disdetta {
    /// The server asks by itself, after the user says yes.
    Clic { #[serde(skip)] url: url::Url, host: String },
    /// A message to send.
    Mail { mailto: String },
    /// A page to open.
    Pagina { url: String, host: String },
}
fn disdetta(elenco: &str, un_clic: bool) -> Option<Disdetta> {
    static VOCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<\s*([^<>]{1,4000}?)\s*>").unwrap());
    // A long address may be split over several lines: inside the brackets spaces don't count.
    let voci: Vec<url::Url> = VOCE.captures_iter(elenco).take(10).filter_map(|c| url::Url::parse(&c[1].split_whitespace().collect::<String>()).ok()).collect();
    let web = voci.iter().find(|u| u.scheme() == "https" && matches!(u.host(), Some(url::Host::Domain(_))) && u.username().is_empty() && u.password().is_none());
    let host = |u: &url::Url| u.host_str().map(|h| idna::domain_to_unicode(h).0).unwrap_or_default();
    if un_clic && let Some(u) = web { return Some(Disdetta::Clic { url: u.clone(), host: host(u) }) }
    if let Some(m) = voci.iter().find(|u| u.scheme() == "mailto" && u.path().contains('@')) { return Some(Disdetta::Mail { mailto: m.to_string() }) }
    web.map(|u| Disdetta::Pagina { url: u.to_string(), host: host(u) })
}

fn tipo_di(p: &MessagePart) -> String {
    p.content_type().map(|c| format!("{}/{}", c.ctype(), c.subtype().unwrap_or("octet-stream")).to_lowercase()).unwrap_or_else(|| if p.is_text() { "text/plain".into() } else { "application/octet-stream".into() })
}
/// Body to show: (html, text). If a message alternates HTML and plain text parts (for example
/// a mailing list footer), both go into the HTML version.
fn corpo(p: &MessagePart, prof: usize, allegati: &mut Vec<Allegato>) -> (Option<String>, Option<String>) {
    if prof > 50 { return (None, None) }
    let tipo = tipo_di(p);
    if matches!(p.kind(), PartKind::Multipart) {
        let figli: Vec<_> = p.children().map(|c| corpo(&c, prof + 1, allegati)).collect();
        let unisci = |l: Vec<String>| (!l.is_empty()).then(|| l.join("\n"));
        let testi = unisci(figli.iter().filter_map(|f| f.1.clone()).collect());
        if figli.iter().all(|f| f.0.is_none()) { return (None, testi) }
        let alternative = tipo == "multipart/alternative";
        let html = figli.into_iter().filter_map(|(h, t)| h.or_else(|| t.filter(|_| !alternative).map(|t| format!("<div>{}</div>", scappa(&t).replace('\n', "<br>"))))).collect();
        return (unisci(html), testi);
    }
    let nome = p.attachment_name().map(String::from).filter(|n| !n.is_empty());
    let disp = p.content_disposition().map(|d| d.ctype().to_lowercase());
    if nome.is_none() && disp.as_deref() != Some("attachment") {
        match p.kind() {
            PartKind::Html => return (p.text().map(|t| t.into_owned()), None),
            PartKind::Text if tipo == "text/plain" => return (None, p.text().map(|t| t.into_owned())),
            _ => {}
        }
    }
    allegati.push(Allegato { nome, dati: p.decoded().into_owned(), cid: p.content_id().map(norma_cid).filter(|c| !c.is_empty()), in_linea: disp.as_deref() == Some("inline"), tipo });
    (None, None)
}
pub fn leggi(crudo: &[u8]) -> Letto {
    let vuoto: &[u8] = b"\r\n";
    let m = lettore().parse(crudo).or_else(|| lettore().parse(vuoto));
    let Some(m) = m else { return Letto { filo: Filo::default(), oggetto: String::new(), da: vec![], a: vec![], cc: vec![], bcc: vec![], rispondi_a: vec![], data: None, html: None, testo: None, allegati: vec![], verifica: None, disdetta: None, pec: None, categoria: Categoria::Person } };
    let mut allegati = vec![];
    let (html, testo) = corpo(&m.root_part(), 0, &mut allegati);
    Letto { categoria: categoria(&m, indirizzi(m.from()).first()), filo: filo(&m), oggetto: m.subject().unwrap_or("").into(), da: indirizzi(m.from()), a: indirizzi(m.to()), cc: indirizzi(m.cc()), bcc: indirizzi(m.bcc()), rispondi_a: indirizzi(m.reply_to()),
        data: data(&m), html, testo, allegati, pec: pec::pec(&m), verifica: grezzo(&m, "Authentication-Results"),
        disdetta: grezzo(&m, "List-Unsubscribe").filter(|_| !indirizzi(m.from()).first().is_some_and(|a| di_servizio(&m, &a.address))).and_then(|l| disdetta(&l, grezzo(&m, "List-Unsubscribe-Post").is_some_and(|p| p.eq_ignore_ascii_case("List-Unsubscribe=One-Click")))) }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VistaAllegato {
    pub index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    pub filename: String, pub mime_type: String, pub size: u64, pub inline: bool, pub content_id: Option<String>,
    /// Page and apps offer to read it as an invoice.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub invoice: bool,
}
pub fn nome_allegato(nome: Option<&str>, tipo: &str, i: usize) -> String {
    // Never paths or control characters in a file name.
    let n: String = nome.unwrap_or("").chars().map(|c| if c.is_control() || matches!(c, '/' | '\\' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') { '_' } else { c }).collect();
    let n = n.trim().trim_start_matches('.').to_string();
    if n.is_empty() { format!("allegato-{}{}", i + 1, if tipo == "message/rfc822" { ".eml" } else { "" }) } else { n }
}
/// A message saved or forwarded as a file.
pub fn e_messaggio(nome: &str, tipo: &str) -> bool { tipo == "message/rfc822" || nome.to_lowercase().ends_with(".eml") }
/// Images the message HTML can use.
pub fn fonti(m: &Letto, da_dopo: Option<&[Parte]>, remote: bool, scaricate: HashMap<String, Option<String>>) -> Fonti {
    let mut cid = HashMap::new();
    for p in da_dopo.unwrap_or_default() {
        if let Some(c) = &p.cid && IMMAGINE.is_match(&p.tipo) && parte_valida(&p.numero) { cid.entry(c.clone()).or_insert(Allegata::Parte(p.numero.clone())); }
    }
    for a in &m.allegati {
        if let Some(c) = &a.cid && IMMAGINE.is_match(&a.tipo) && a.dati.len() <= MAX_INCORPORATA { cid.insert(c.clone(), Allegata::Dati(format!("data:{};base64,{}", a.tipo, crypto::b64(&a.dati)))); }
    }
    Fonti { remote, scaricate, cid, ..Default::default() }
}
/// Attachments to list, without the images already shown in the text.
pub fn allegati(m: &Letto, da_dopo: Option<&[Parte]>, p: Option<&sanitize::Pulito>) -> Vec<VistaAllegato> {
    let usato = |c: &Option<String>| c.as_ref().is_some_and(|c| p.is_some_and(|p| p.cid.contains(c)));
    match da_dopo {
        Some(l) => l.iter().enumerate().map(|(index, x)| VistaAllegato { index, part: Some(x.numero.clone()), filename: nome_allegato(x.nome.as_deref(), &x.tipo, index), mime_type: x.tipo.clone(), size: x.misura,
            inline: x.disposizione.as_deref() == Some("inline") || usato(&x.cid), content_id: x.cid.clone(), invoice: invoices::sembra(x.nome.as_deref().unwrap_or(""), &x.tipo, None) }).collect(),
        None => m.allegati.iter().enumerate().filter(|(_, a)| !usato(&a.cid)).map(|(index, a)| VistaAllegato { index, part: None, filename: nome_allegato(a.nome.as_deref(), &a.tipo, index), mime_type: a.tipo.clone(),
            size: a.dati.len() as u64, inline: a.in_linea, content_id: a.cid.clone(), invoice: invoices::sembra(a.nome.as_deref().unwrap_or(""), &a.tipo, Some(&a.dati)) }).collect(),
    }
}
