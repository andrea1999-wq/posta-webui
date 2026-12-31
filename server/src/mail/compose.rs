//! Composing outgoing messages and SMTP sending.
use crate::{
    crypto,
    error::{AppError, Outcome},
    network,
    types::*,
};
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Tokio1Executor,
    address::Envelope,
    transport::smtp::{
        authentication::{Credentials, Mechanism},
        client::{Tls as LTls, TlsParameters},
    },
};
use mail_builder::{
    MessageBuilder,
    headers::{address::Address, content_type::ContentType, message_id::MessageId},
    mime::MimePart,
};
use mail_parser::{DateTime, MessageParser};
use regex::Regex;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

pub struct File {
    pub name: String,
    pub kind: String,
    pub data: Vec<u8>,
}

static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^<[^<>\s@]+@[^<>\s@]+>$").unwrap());

pub fn valid_address(a: &str) -> bool {
    static R: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"^[^\s@<>()",;:]+@[^\s@<>()",;:]+\.[^\s@<>()",;:]+$"#).unwrap());
    R.is_match(a)
}
/// "Anna <a@x.it>, b@y.it" -> addresses. An error tells which one is wrong.
pub fn recipients(field: &str) -> Outcome<Vec<MailAddress>> {
    let flat_text: String = field.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let mut pieces = vec![String::new()];
    let (mut q, mut corner) = (false, false);
    // After a complete address also a space separates; not before "<", because an address can be the name of itself.
    let entire = |p: &str| {
        let p = p.trim();
        valid_address(p) || p.ends_with('>')
    };
    for (i, c) in flat_text.char_indices() {
        if c == ' '
            && !q
            && !corner
            && !flat_text[i..].trim_start().starts_with('<')
            && pieces.last().is_some_and(|p| entire(p))
        {
            pieces.push(String::new());
            continue;
        }
        match c {
            '"' => q = !q,
            '<' if !q => corner = true,
            '>' if !q => corner = false,
            ',' | ';' if !q && !corner => {
                pieces.push(String::new());
                continue;
            }
            _ => {}
        }
        pieces.last_mut().expect("mai vuoto").push(c);
    }
    let mut out = vec![];
    for p in pieces.iter().map(|p| p.trim()).filter(|p| !p.is_empty()) {
        let (name, ind) = match (p.rfind('<'), p.ends_with('>')) {
            (Some(i), true) => {
                (p[..i].trim().trim_matches('"').replace("\\\"", "\"").trim().to_string(), p[i + 1..p.len() - 1].trim())
            }
            _ => (String::new(), p),
        };
        if !valid_address(ind) {
            return Err(AppError::Data(tr!("Indirizzo non valido: {0}", ind)));
        }
        out.push(MailAddress { name, address: ind.into() });
    }
    Ok(out)
}

pub struct Ready {
    pub raw: Vec<u8>,
    pub id: String,
}

/// Builds the message only once: the same bytes go to the recipient and to Sent.
/// `html` and `text` arrive already cleaned by `outgoing_apart`. The Bcc stays in the local copy and is removed by `for_sending`.
pub fn compose(
    a: &Account,
    b: &Draft,
    (mut html, text): (String, String),
    file: &[File],
) -> Outcome<(Ready, Vec<MailAddress>)> {
    let (to, cc, bcc) = (recipients(&b.to)?, recipients(&b.cc)?, recipients(&b.bcc)?);
    let list = |l: &[MailAddress]| {
        Address::new_list(
            l.iter()
                .map(|i| Address::new_address((!i.name.is_empty()).then(|| i.name.clone()), i.address.clone()))
                .collect(),
        )
    };

    // Images pasted in the text become real attachments: many programs don't show `data:`.
    static PASTED: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"src="data:(image/[a-z0-9.+-]+);base64,([A-Za-z0-9+/=]+)""#).unwrap());
    let domain = a.email.rsplit('@').next().filter(|d| !d.is_empty()).unwrap_or("localhost").to_string();
    let mut pasted = vec![];
    html = PASTED
        .replace_all(&html, |c: &regex::Captures| {
            use base64::Engine;
            let Ok(d) = base64::engine::general_purpose::STANDARD.decode(&c[2]) else { return String::new() };
            let cid = format!("{}@{domain}", crypto::b64u(&crypto::random::<12>()));
            let est = c[1].trim_start_matches("image/").to_string();
            pasted.push(
                MimePart::new(c[1].to_string(), d).inline().cid(cid.clone()).header(
                    "Content-Disposition",
                    mail_builder::headers::content_type::ContentType::new("inline")
                        .attribute("filename", format!("immagine-{}.{est}", pasted.len() + 1)),
                ),
            );
            format!("src=\"cid:{cid}\"")
        })
        .into_owned();

    let html_body = MimePart::new(
        "text/html; charset=utf-8".to_string().split(';').next().unwrap_or("text/html").to_string(),
        html,
    );
    let html_body = if pasted.is_empty() {
        html_body
    } else {
        let mut p = vec![html_body];
        p.extend(pasted);
        MimePart::new("multipart/related", p)
    };
    let mut modes = vec![MimePart::new("text/plain", text), html_body];
    // An invitation is another way to read the same message: that's how the other programs show its buttons.
    modes.extend(file.iter().filter_map(|f| {
        let kind = ContentType::new("text/calendar")
            .attribute("method", f.kind.strip_prefix("text/calendar; method=")?.to_string())
            .attribute("charset", "utf-8");
        Some(MimePart::new(kind, String::from_utf8_lossy(&f.data).into_owned()))
    }));
    let mut body = MimePart::new("multipart/alternative", modes);
    if !file.is_empty() {
        let mut p = vec![body];
        p.extend(file.iter().map(|f| {
            let t = f.kind.split(';').next().unwrap_or("").trim().to_lowercase();
            let ok = t.split_once('/').is_some_and(|(a, b)| {
                [a, b]
                    .iter()
                    .all(|x| !x.is_empty() && x.bytes().all(|c| c.is_ascii_alphanumeric() || b"!#$&-^_.+".contains(&c)))
            }) && !t.starts_with("multipart/")
                && !t.starts_with("message/");
            MimePart::new(if ok { t } else { "application/octet-stream".into() }, f.data.clone())
                .attachment(f.name.chars().map(|c| if c.is_control() { '_' } else { c }).collect::<String>())
        }));
        body = MimePart::new("multipart/mixed", p);
    }
    let id = format!("{}@{domain}", crypto::new_id());
    let bare = |s: &str| s.trim_matches(['<', '>']).to_string();
    let response = b.in_reply_to.as_ref().filter(|r| ID.is_match(r)).map(|r| bare(r));
    let mut reference: Vec<String> = b.references.iter().filter(|r| ID.is_match(r)).map(|r| bare(r)).collect();
    if reference.len() > 30 {
        reference.drain(1..reference.len() - 29);
    }
    if let Some(r) = &response
        && !reference.contains(r)
    {
        reference.push(r.clone())
    }

    let mut m = MessageBuilder::new()
        .from(list(&[MailAddress { name: a.display_name.clone(), address: a.email.clone() }]).unwrap_unico())
        .message_id(id.clone())
        .subject(b.subject.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>())
        .date(right_now() / 1000);
    if !to.is_empty() {
        m = m.to(list(&to))
    }
    if !cc.is_empty() {
        m = m.cc(list(&cc))
    }
    if !bcc.is_empty() {
        m = m.bcc(list(&bcc))
    }
    if let Some(r) = response {
        m = m.in_reply_to(r)
    }
    if !reference.is_empty() {
        m = m.references(MessageId::from(reference))
    }
    let raw = m.body(body).write_to_vec().map_err(|e| AppError::Internal(e.to_string()))?;
    Ok((Ready { raw, id: format!("<{id}>") }, [to, cc, bcc].concat()))
}
trait Unique {
    fn unwrap_unico(self) -> Self;
}
impl Unique for Address<'_> {
    fn unwrap_unico(self) -> Self {
        match self {
            Address::List(mut l) if l.len() == 1 => l.remove(0),
            a => a,
        }
    }
}

/// Removes the Bcc and updates the date, leaving everything else intact.
pub fn for_sending(raw: &[u8], when: i64) -> Vec<u8> {
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n").map_or(raw.len(), |p| p + 2);
    let (mut out, mut skip) = (Vec::with_capacity(raw.len()), false);
    for r in raw[..end].split_inclusive(|c| *c == b'\n') {
        if !matches!(r.first(), Some(b' ' | b'\t')) {
            let n = r.split(|c| *c == b':').next().unwrap_or_default().to_ascii_lowercase();
            skip = n == b"bcc";
            if n == b"date" {
                skip = true;
                out.extend(format!("Date: {}\r\n", DateTime::from_timestamp(when / 1000).to_rfc822()).as_bytes());
            }
        }
        if !skip {
            out.extend(r)
        }
    }
    out.extend(&raw[end..]);
    out
}
/// All the recipients of a message we composed, Bcc included.
pub fn recipients_of(raw: &[u8]) -> Vec<String> {
    let Some(m) = MessageParser::default().parse_headers(raw) else { return vec![] };
    let mut l: Vec<String> = [m.to(), m.cc(), m.bcc()]
        .into_iter()
        .flatten()
        .flat_map(|l| l.mailboxes().filter_map(|m| m.address().map(String::from)).collect::<Vec<_>>())
        .collect();
    l.sort();
    l.dedup();
    l
}

/// What to do when we don't know whether a message left. `copy`: Posta saves the copy in Sent, and only after
/// confirmation, so the message wouldn't be found there anyway.
pub fn uncertain_text(copy: bool) -> String {
    if copy {
        tr!(
            "Potrebbe essere partito lo stesso, e in Inviati non lo vedresti: chiedi al destinatario prima di rispedirlo."
        )
    } else {
        tr!("Potrebbe essere partito lo stesso: guarda in Inviati prima di rispedirlo.")
    }
}
fn of_smtp(e: lettre::transport::smtp::Error, host: &str, copy: bool) -> AppError {
    let text = {
        let mut s = e.to_string();
        let mut c = std::error::Error::source(&e);
        while let Some(x) = c {
            s = format!("{s}: {x}");
            c = x.source();
        }
        s
    };
    if let Some(c) = e.status() {
        let c = c.to_string();
        if text.contains("5.7.139") || text.contains("SmtpClientAuthentication") {
            return AppError::Server(tr!(
                "L'amministratore ha spento l'invio dai programmi di posta per questa casella: in Exchange va acceso \"Authenticated SMTP\""
            ));
        }
        if ["530", "534", "535", "538"].contains(&c.as_str()) {
            return AppError::Server(tr!("SMTP {0}: accesso rifiutato, controlla nome utente e password", host));
        }
        let m = format!("SMTP {host}: {text}");
        return if e.is_transient() { AppError::Network(m) } else { AppError::Server(m) };
    }
    if e.is_tls() || text.contains("certificate") {
        return AppError::Server(tr!("SMTP {0}: connessione cifrata non riuscita: {1}", host, text));
    }
    if e.is_client() {
        return AppError::Server(format!("SMTP {host}: {text}"));
    }
    if text.starts_with("Connection error") {
        return AppError::Network(tr!("SMTP {0}: impossibile collegarsi ({1})", host, text));
    }
    // The connection dropped halfway: the message may have left, so no automatic retry.
    AppError::Server(tr!("SMTP {0}: il server non ha confermato l'invio ({1}). {2}", host, text, uncertain_text(copy)))
}
/// Like `of_smtp`, for a mailbox: when signing in on Google's or Microsoft's site the password is irrelevant.
fn refused(e: lettre::transport::smtp::Error, s: &Server, copy: bool) -> AppError {
    crate::oauth::forget_token(s);
    let no = e.status().is_some_and(|c| ["530", "534", "535", "538"].contains(&c.to_string().as_str()));
    match (of_smtp(e, &s.host, copy), &s.oauth) {
        (AppError::Server(m), Some(c)) if no && !m.contains("Authenticated SMTP") => AppError::Server(tr!(
            "SMTP {0}: {1} ha rifiutato l'accesso, ricollega la casella con \"Continua con {1}\"",
            s.host,
            c.who.name()
        )),
        (e, _) => e,
    }
}
async fn transport(s: &Server, internal: bool) -> Outcome<AsyncSmtpTransport<Tokio1Executor>> {
    let s = &crate::oauth::ready(s).await?;
    // We connect to the very address that was checked; the name is needed to verify the certificate.
    let ind = network::resolve(&s.host, s.port, internal).await.map_err(|e| match e {
        AppError::Network(m) => AppError::Network(format!("SMTP {}: {m}", s.host)),
        AppError::Server(m) => AppError::Server(format!("SMTP {}: {m}", s.host)),
        e => e,
    })?;
    let ip = ind.iter().find(|a| a.is_ipv4()).or(ind.first()).expect("almeno uno").ip().to_string();
    let par = || TlsParameters::new(s.host.clone()).map_err(|e| of_smtp(e, &s.host, false));
    let mut b = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(ip)
        .port(s.port)
        .timeout(Some(Duration::from_secs(60)))
        .hello_name(lettre::transport::smtp::extension::ClientId::Domain("localhost".into()))
        .tls(match s.tls {
            Tls::Tls => LTls::Wrapper(par()?),
            Tls::Starttls => LTls::Required(par()?),
            Tls::None => LTls::None,
        });
    if !s.user.is_empty() {
        b = b.credentials(Credentials::new(s.user.clone(), s.password.clone()))
    }
    if s.oauth.is_some() {
        b = b.authentication(vec![Mechanism::Xoauth2])
    }
    Ok(b.build())
}
pub async fn try_smtp(s: &Server, internal: bool) -> Outcome<()> {
    let ok = transport(s, internal).await?.test_connection().await.map_err(|e| refused(e, s, false))?;
    ok.then_some(()).ok_or_else(|| AppError::Network(tr!("SMTP {0}: il server non risponde", s.host)))
}
/// Attachments grow by about a third inside a message (57 bytes become a line of 78), and the text needs some room.
const TEXT: usize = 128 * 1024;
const NO_STATED_LIMIT: usize = 18 * 1024 * 1024;
const OUTLOOK_LIMIT: usize = 20 * 1024 * 1024;
/// How many bytes of files fit in a message, given what the mail server declares.
fn space(host: &str, declared: Option<usize>, our_limit: usize) -> usize {
    let h = host.to_lowercase();
    // Outlook declares much more than what it then lets through.
    let provider_limit =
        if h.ends_with("outlook.com") || h.ends_with("office365.com") { OUTLOOK_LIMIT } else { usize::MAX };
    declared.map_or(NO_STATED_LIMIT, |d| d.saturating_sub(TEXT) / 78 * 57).min(provider_limit).min(our_limit)
}
fn read_size<'a>(mut rows: impl Iterator<Item = &'a str>) -> Option<usize> {
    rows.find_map(|r| {
        let mut p = r.split_whitespace();
        p.next().filter(|x| x.eq_ignore_ascii_case("SIZE")).and_then(|_| p.next()?.parse().ok())
    })
    .filter(|n| *n > 0)
}
/// The maximum size the server declares when greeting (RFC 1870), without signing in.
async fn declared_max_size(s: &Server, internal: bool) -> Outcome<Option<usize>> {
    use lettre::transport::smtp::{client::AsyncSmtpConnection, commands::Ehlo, extension::ClientId};
    let ind = network::resolve(&s.host, s.port, internal).await?;
    let ip = *ind.iter().find(|a| a.is_ipv4()).or(ind.first()).expect("almeno uno");
    let e = |e| of_smtp(e, &s.host, false);
    let par = || TlsParameters::new(s.host.clone()).map_err(e);
    let me = ClientId::Domain("localhost".into());
    let mut c = AsyncSmtpConnection::connect_tokio1(
        ip,
        Some(Duration::from_secs(5)),
        &me,
        if s.tls == Tls::Tls { Some(par()?) } else { None },
        None,
    )
    .await
    .map_err(e)?;
    if s.tls == Tls::Starttls {
        c.starttls(par()?, &me).await.map_err(e)?;
    }
    let r = c.command(Ehlo::new(me)).await.map_err(e)?;
    let n = read_size(r.message());
    c.abort().await;
    Ok(n)
}
static LIMITS: LazyLock<Mutex<HashMap<String, (Instant, Option<usize>)>>> = LazyLock::new(Default::default);
/// How much all the attachments of a message can weigh with this mailbox. Asked once a day per server; if it doesn't answer, a cautious value.
pub async fn attachment_limit(s: &Server, our_limit: usize, internal: bool) -> usize {
    let k = format!("{}:{}", s.host, s.port);
    let known = LIMITS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&k)
        .filter(|(t, _)| t.elapsed() < Duration::from_secs(24 * 3600))
        .map(|x| x.1);
    let d = match known {
        Some(d) => d,
        None => match tokio::time::timeout(Duration::from_secs(8), declared_max_size(s, internal)).await {
            Ok(Ok(d)) => {
                LIMITS.lock().unwrap_or_else(|e| e.into_inner()).insert(k, (Instant::now(), d));
                d
            }
            _ => None,
        },
    };
    space(&s.host, d, our_limit)
}
/// AppError::Network = can be retried: the message wasn't accepted.
pub async fn dispatch(a: &Account, raw: &[u8], when: i64, internal: bool) -> Outcome<Vec<u8>> {
    let ind = |s: &str| s.parse::<lettre::Address>().map_err(|_| AppError::Data(tr!("Indirizzo non valido: {0}", s)));
    let dest = recipients_of(raw).iter().map(|d| ind(d)).collect::<Outcome<Vec<_>>>()?;
    let envelope = Envelope::new(Some(ind(&a.email)?), dest)
        .map_err(|_| AppError::Data(tr!("Aggiungi almeno un destinatario")))?;
    let outgoing = for_sending(raw, when);
    transport(&a.smtp, internal)
        .await?
        .send_raw(&envelope, &outgoing)
        .await
        .map_err(|e| refused(e, &a.smtp, a.append_sent))?;
    Ok(outgoing)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mailbox() -> Account {
        let s = Server {
            host: "x".into(),
            port: 1,
            tls: Tls::None,
            user: String::new(),
            password: String::new(),
            oauth: None,
        };
        Account {
            id: "1".into(),
            name: "A".into(),
            display_name: "Anna Bì".into(),
            email: "anna@x.it".into(),
            color: String::new(),
            imap: s.clone(),
            smtp: s,
            append_sent: true,
            oauth: None,
        }
    }
    fn draft() -> Draft {
        Draft {
            account_id: "1".into(),
            to: "Bruno \"B\" <b@y.it>, c@z.it".into(),
            cc: String::new(),
            bcc: "nascosto@w.it".into(),
            subject: "Città\r\nBcc: x@y.it".into(),
            html: "<p>Ciao</p><img src=\"data:image/png;base64,AAAA\">".into(),
            in_reply_to: Some("<1@x>".into()),
            references: vec!["<0@x>".into(), "rotto".into()],
            forward_from: None,
            replace_draft: None,
            answering: None,
            send_at: None,
            undo_seconds: 0,
            autosave: None,
            track: false,
            track_notice: false,
            await_until: None,
        }
    }
    #[test]
    fn weight_of_attachments() {
        const MB: usize = 1024 * 1024;
        assert_eq!(
            read_size(["smtp.example.com at your service", "size 35882577", "8BITMIME"].into_iter()),
            Some(35_882_577)
        );
        // "SIZE" alone or 0: no limit declared.
        assert_eq!((read_size(["SIZE"].into_iter()), read_size(["SIZE 0"].into_iter())), (None, None));
        // What Gmail declares is its 25 MB of files.
        assert_eq!(space("smtp.gmail.com", Some(35_882_577), 100 * MB) / MB, 24);
        assert_eq!(
            (
                space("x.example.com", None, 25 * MB),
                space("smtp-mail.outlook.com", Some(150 * MB), 25 * MB),
                space("x.example.com", Some(150 * MB), 25 * MB)
            ),
            (18 * MB, 20 * MB, 25 * MB)
        );
        assert_eq!(space("x.example.com", Some(1000), 25 * MB), 0);
        // A message as big as allowed really stays below what was declared.
        let n = space("x.example.com", Some(3 * MB), 25 * MB);
        let (p, _) = compose(
            &mailbox(),
            &draft(),
            (String::new(), String::new()),
            &[File { name: "a.bin".into(), kind: "application/octet-stream".into(), data: vec![7; n] }],
        )
        .unwrap();
        assert!(p.raw.len() <= 3 * MB && p.raw.len() > 2 * MB, "{}", p.raw.len());
    }
    #[test]
    fn composition() {
        let (p, d) = compose(
            &mailbox(),
            &draft(),
            {
                let h = crate::sanitize::clean_outgoing(&draft().html);
                let t = crate::sanitize::text_from_html(&h);
                (h, t)
            },
            &[File { name: "è.txt".into(), kind: "text/plain".into(), data: b"dati".to_vec() }],
        )
        .unwrap();
        assert_eq!(d.len(), 3);
        let l = crate::message::read(&p.raw);
        assert_eq!(l.subject.split_whitespace().collect::<Vec<_>>().join(" "), "Città Bcc: x@y.it");
        assert_eq!((l.from[0].name.as_str(), l.a.len(), l.bcc.len(), l.thread.references.len()), ("Anna Bì", 2, 1, 2));
        assert_eq!(l.thread.message_id.as_ref(), Some(&p.id));
        assert!(l.html.as_ref().unwrap().contains("cid:") && l.text.as_ref().unwrap().contains("Ciao"));
        assert_eq!(l.attachments.len(), 2);
        assert!(
            l.attachments.iter().any(|a| a.name.as_deref() == Some("è.txt") && a.data == b"dati"),
            "{:?}",
            l.attachments.iter().map(|a| &a.name).collect::<Vec<_>>()
        );
        assert_eq!(recipients_of(&p.raw), ["b@y.it", "c@z.it", "nascosto@w.it"]);
        let v = for_sending(&p.raw, 1767268800000);
        let t = String::from_utf8_lossy(&v);
        assert!(
            !t.contains("nascosto@w.it") && t.contains("1 Jan 2026 12:00:00") && t.matches("\nDate:").count() <= 1,
            "{}",
            &t[..600]
        );
        assert_eq!(crate::message::read(&v).attachments.len(), 2);
    }
    #[test]
    fn written_addresses() {
        assert_eq!(
            recipients("\"Rossi, Mario\" <m@x.it>; a@b.it,").unwrap(),
            [
                MailAddress { name: "Rossi, Mario".into(), address: "m@x.it".into() },
                MailAddress { name: String::new(), address: "a@b.it".into() }
            ]
        );
        for s in ["non un indirizzo", "a@b", "a@b.it\r\nBcc: c@d.it", "<>"] {
            assert!(recipients(s).is_err(), "{s}")
        }
        assert!(recipients("  ").unwrap().is_empty());
    }
}
