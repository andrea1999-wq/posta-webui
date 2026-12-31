//! Finds a mailbox's servers by itself starting from the address. No password passes here and only
//! the domain goes outside, never the full address. In order: what the domain itself publishes,
//! Thunderbird's public archive, DNS records, whoever runs the domain's mail, the most common names.
use crate::{
    error::{AppError, Outcome},
    network,
    types::Tls,
};
use futures::{FutureExt, StreamExt, future::BoxFuture, stream};
use hickory_resolver::{TokioResolver, proto::rr::RData};
use serde::Serialize;
use std::time::Duration;
use tokio::{io::AsyncReadExt, time::timeout};
use url::Url;

const MAX_XML: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Match {
    pub host: String,
    pub port: u16,
    pub tls: Tls,
    pub user: String,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Matches {
    pub imap: Match,
    pub smtp: Match,
    /// Where the answer comes from: "domain", "thunderbird", "dns" or "guess".
    pub source: &'static str,
    /// DNS isn't signed: if it points to a server of another domain, the reader must check it.
    pub check: bool,
    /// The service no longer accepts passwords from mail programs.
    pub oauth_only: bool,
}

fn domain(email: &str) -> Option<String> {
    let d = idna::domain_to_ascii(email.trim().rsplit_once('@')?.1).ok()?.to_lowercase();
    // A real name, not a numeric address nor an internal name.
    let ok = d.len() <= 253
        && d.contains('.')
        && d.split('.')
            .all(|p| !p.is_empty() && p.len() <= 63 && p.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'))
        && d.rsplit('.').next()?.bytes().any(|c| c.is_ascii_alphabetic());
    ok.then_some(d)
}
fn host_name(s: &str) -> Option<String> {
    let s = s.trim().trim_end_matches('.');
    domain(&format!("x@{s}"))
}
/// True if `host` belongs to the same domain (or one of its subdomains).
fn of_home(host: &str, dom: &str) -> bool {
    host == dom || host.ends_with(&format!(".{dom}"))
}
/// Microsoft turned off passwords for IMAP and SMTP: signing in on its site is required.
fn oauth_only(host: &str) -> bool {
    ["outlook.com", "office365.com", "office.com", "hotmail.com", "live.com"].iter().any(|d| of_home(host, d))
}

/// Reads Thunderbird's "clientConfig" format. Unencrypted connections are never offered.
fn from_xml(xml: &str, email: &str, source: &'static str) -> Option<Matches> {
    let doc = roxmltree::Document::parse(xml).ok()?; // refuses DTDs: no expanding entities
    let (local, dom) = email.trim().rsplit_once('@')?;
    let fill = |s: &str| {
        s.replace("%EMAILADDRESS%", email.trim()).replace("%EMAILLOCALPART%", local).replace("%EMAILDOMAIN%", dom)
    };
    let mut oauth = false;
    let mut search = |tag: &str, kind: &str| {
        let l: Vec<_> = doc
            .descendants()
            .filter(|n| n.has_tag_name(tag) && n.attribute("type") == Some(kind))
            .filter_map(|n| {
                let t = |k: &str| n.children().find(|c| c.has_tag_name(k)).and_then(|c| c.text()).map(|s| s.trim());
                let tls = match t("socketType")? {
                    "SSL" => Tls::Tls,
                    "STARTTLS" => Tls::Starttls,
                    _ => return None,
                };
                let user = fill(t("username").unwrap_or("%EMAILADDRESS%"));
                if user.is_empty() || user.len() > 320 || user.chars().any(char::is_control) {
                    return None;
                }
                let modes: Vec<&str> = n
                    .children()
                    .filter(|c| c.has_tag_name("authentication"))
                    .filter_map(|c| c.text())
                    .map(str::trim)
                    .collect();
                let password = modes.is_empty()
                    || modes.iter().any(|m| m.starts_with("password") || *m == "plain" || *m == "secure");
                Some((
                    Match {
                        host: host_name(&fill(t("hostname")?))?,
                        port: t("port")?.parse().ok().filter(|p| *p > 0)?,
                        tls,
                        user,
                    },
                    password,
                ))
            })
            .collect();
        // Encryption from the start first, then STARTTLS.
        let (s, password) =
            l.iter().find(|s| s.1 && s.0.tls == Tls::Tls).or(l.iter().find(|s| s.1)).or(l.first())?.clone();
        oauth |= !password || oauth_only(&s.host);
        Some(s)
    };
    Some(Matches {
        imap: search("incomingServer", "imap")?,
        smtp: search("outgoingServer", "smtp")?,
        source,
        check: false,
        oauth_only: oauth,
    })
}

/// Downloads a configuration file: HTTPS only, public addresses only, limited size.
async fn download(http: &reqwest::Client, fake: Option<&Url>, u: String) -> Option<String> {
    let mut u = Url::parse(&u).ok()?;
    for _ in 0..3 {
        if u.scheme() != "https" || !matches!(u.host(), Some(url::Host::Domain(_))) {
            return None;
        }
        let r = match fake {
            Some(f) => {
                let mut x = f.clone();
                x.query_pairs_mut().append_pair("url", u.as_str());
                http.get(x.as_str())
            }
            None => http.get(u.as_str()),
        }
        .timeout(Duration::from_secs(6))
        .header("accept", "application/xml, text/xml")
        .send()
        .await
        .ok()?;
        if r.status().is_redirection() {
            u = u.join(r.headers().get("location")?.to_str().ok()?).ok()?;
            continue;
        }
        if r.status() != 200 {
            return None;
        }
        let (mut r, mut data) = (r, vec![]);
        while let Some(p) = r.chunk().await.ok()? {
            data.extend_from_slice(&p);
            if data.len() > MAX_XML {
                return None;
            }
        }
        return String::from_utf8(data).ok();
    }
    None
}

/// Does the server really answer, with a certificate valid for that name?
async fn replies(host: &str, port: u16, tls: Tls, greeting: &[u8]) -> bool {
    let attempt = async {
        let s = network::connect(host, port, false).await.ok()?;
        let mut b = vec![0; greeting.len()];
        // With STARTTLS only the greeting is seen here: the real connection checks the certificate.
        if tls == Tls::Tls {
            network::tls(host, s).await.ok()?.read_exact(&mut b).await.ok()?
        } else {
            let mut s = s;
            s.read_exact(&mut b).await.ok()?
        };
        (b == greeting).then_some(())
    };
    matches!(timeout(Duration::from_secs(6), attempt).await, Ok(Some(())))
}
/// The first in the list that answers, trying them all together but respecting the order.
async fn first_reachable(l: Vec<(String, u16, Tls)>, greeting: &'static [u8], user: &str) -> Option<Match> {
    let outcomes = stream::iter(l)
        .map(|(h, p, t)| async move { replies(&h, p, t, greeting).await.then_some((h, p, t)) })
        .buffered(12);
    futures::pin_mut!(outcomes);
    while let Some(e) = outcomes.next().await {
        if let Some((host, port, tls)) = e {
            return Some(Match { host, port, tls, user: user.into() });
        }
    }
    None
}

async fn srv(dns: &TokioResolver, name: String) -> Option<(String, u16)> {
    let r = timeout(Duration::from_secs(5), dns.srv_lookup(name)).await.ok()?.ok()?;
    let mut l: Vec<_> = r
        .answers()
        .iter()
        .filter_map(|r| {
            if let RData::SRV(s) = &r.data {
                Some((s.priority, u16::MAX - s.weight, s.target.to_utf8(), s.port))
            } else {
                None
            }
        })
        .collect();
    l.sort();
    // A single dot as name means "this service doesn't exist".
    l.into_iter().find_map(|(_, _, h, p)| Some((host_name(&h)?, p)).filter(|x| x.1 > 0))
}
async fn from_dns(dns: &TokioResolver, dom: &str, email: &str) -> Option<Matches> {
    let c = |s: &str| srv(dns, format!("{s}._tcp.{dom}."));
    let (imaps, imap, subs, sub) = futures::join!(c("_imaps"), c("_imap"), c("_submissions"), c("_submission"));
    let list = |a: Option<(String, u16)>, b: Option<(String, u16)>| {
        a.map(|(h, p)| (h, p, Tls::Tls))
            .into_iter()
            .chain(b.map(|(h, p)| (h, p, if [465, 993].contains(&p) { Tls::Tls } else { Tls::Starttls })))
            .collect::<Vec<_>>()
    };
    let (i, s) = futures::join!(
        first_reachable(list(imaps, imap), b"* OK", email),
        first_reachable(list(subs, sub), b"220", email)
    );
    let (imap, smtp) = (i?, s?);
    Some(Matches {
        check: !of_home(&imap.host, dom) || !of_home(&smtp.host, dom),
        oauth_only: oauth_only(&imap.host),
        imap,
        smtp,
        source: "dns",
    })
}
async fn mx(dns: &TokioResolver, dom: &str) -> Vec<String> {
    let Ok(Ok(r)) = timeout(Duration::from_secs(5), dns.mx_lookup(format!("{dom}."))).await else { return vec![] };
    let mut l: Vec<_> = r
        .answers()
        .iter()
        .filter_map(|r| {
            if let RData::MX(m) = &r.data { Some((m.preference, host_name(&m.exchange.to_utf8())?)) } else { None }
        })
        .collect();
    l.sort();
    l.into_iter().map(|x| x.1).take(2).collect()
}
/// mx1.mail.ovh.net -> mail.ovh.net, ovh.net
fn parents(host: &str) -> Vec<String> {
    let p: Vec<&str> = host.split('.').collect();
    (1..p.len().saturating_sub(1)).map(|i| p[i..].join(".")).take(4).collect()
}

pub async fn search(email: &str, fake: Option<&Url>) -> Outcome<Option<Matches>> {
    let dom = domain(email).ok_or_else(|| AppError::Data(tr!("Indirizzo email non valido")))?;
    let email = email.trim();
    let http = match fake {
        Some(_) => reqwest::Client::builder()
            .no_proxy()
            .tls_backend_preconfigured(network::config_tls())
            .build()
            .map_err(|e| AppError::Internal(e.to_string()))?,
        None => network::client_http(),
    };
    let xml = |u: String, from: &'static str| {
        let http = &http;
        async move { from_xml(&download(http, fake, u).await?, email, from) }
    };
    let archive = |d: &str| xml(format!("https://autoconfig.thunderbird.net/v1.1/{d}"), "thunderbird");
    // In tests only the fake archive is used: no real DNS or network.
    let dns = if fake.is_some() {
        None
    } else {
        TokioResolver::builder_tokio()
            .and_then(|b| b.build())
            .map_err(|e| tracing::warn!(error = %e, "DNS non disponibile per la ricerca"))
            .ok()
    };
    let by_mx = async {
        let Some(dns) = &dns else { return (vec![], None) };
        let m = mx(dns, &dom).await;
        for d in m.first().map(|h| parents(h)).unwrap_or_default() {
            if d != dom
                && let Some(t) = archive(&d).await
            {
                return (m, Some(t));
            }
        }
        (m, None)
    };
    let attempts: Vec<BoxFuture<'_, Option<Matches>>> = vec![
        xml(format!("https://autoconfig.{dom}/mail/config-v1.1.xml"), "domain").boxed(),
        xml(format!("https://{dom}/.well-known/autoconfig/mail/config-v1.1.xml"), "domain").boxed(),
        archive(&dom).boxed(),
        async { from_dns(dns.as_ref()?, &dom, email).await }.boxed(),
    ];
    let find = async {
        // Together but in order of trust: as soon as there's a safe answer we don't wait for the others.
        let firsts = async {
            let s = stream::iter(attempts).buffered(4);
            futures::pin_mut!(s);
            while let Some(t) = s.next().await {
                if t.is_some() {
                    return t;
                }
            }
            None
        };
        futures::pin_mut!(firsts, by_mx);
        let mut m = None;
        let t = loop {
            tokio::select! { t = &mut firsts => break t, x = &mut by_mx, if m.is_none() => m = Some(x) }
        };
        if t.is_some() {
            return t;
        }
        let (server_mx, from_mx) = match m {
            Some(x) => x,
            None => by_mx.await,
        };
        if from_mx.is_some() {
            return from_mx;
        }
        if fake.is_some() {
            return None;
        }
        let names = |first: &[&str]| {
            first
                .iter()
                .map(|p| format!("{p}.{dom}"))
                .chain([dom.clone()])
                .chain(server_mx.iter().cloned())
                .collect::<Vec<_>>()
        };
        let i = names(&["imap", "mail"]).into_iter().map(|h| (h, 993, Tls::Tls)).collect();
        let s = names(&["smtp", "mail"])
            .into_iter()
            .flat_map(|h| [(h.clone(), 465, Tls::Tls), (h, 587, Tls::Starttls)])
            .collect();
        let (i, s) = futures::join!(first_reachable(i, b"* OK", email), first_reachable(s, b"220", email));
        let (imap, smtp) = (i?, s?);
        Some(Matches {
            oauth_only: oauth_only(&imap.host),
            check: !of_home(&imap.host, &dom) || !of_home(&smtp.host, &dom),
            imap,
            smtp,
            source: "guess",
        })
    };
    Ok(timeout(Duration::from_secs(25), find).await.ok().flatten())
}

#[cfg(test)]
mod tests {
    use super::*;
    const XML: &str = r#"<?xml version="1.0"?><clientConfig version="1.1"><emailProvider id="x.it">
      <incomingServer type="pop3"><hostname>pop.x.it</hostname><port>995</port><socketType>SSL</socketType></incomingServer>
      <incomingServer type="imap"><hostname>vecchio.x.it</hostname><port>143</port><socketType>plain</socketType></incomingServer>
      <incomingServer type="imap"><hostname>imap.%EMAILDOMAIN%</hostname><port>143</port><socketType>STARTTLS</socketType><username>%EMAILLOCALPART%</username></incomingServer>
      <incomingServer type="imap"><hostname>imap.x.it</hostname><port>993</port><socketType>SSL</socketType><username>%EMAILADDRESS%</username><authentication>password-cleartext</authentication></incomingServer>
      <outgoingServer type="smtp"><hostname>smtp.x.it</hostname><port>587</port><socketType>STARTTLS</socketType><username>%EMAILLOCALPART%</username></outgoingServer>
    </emailProvider></clientConfig>"#;
    #[test]
    fn reads_the_configuration() {
        let t = from_xml(XML, "anna@x.it", "domain").unwrap();
        assert_eq!(t.imap, Match { host: "imap.x.it".into(), port: 993, tls: Tls::Tls, user: "anna@x.it".into() });
        assert_eq!(t.smtp, Match { host: "smtp.x.it".into(), port: 587, tls: Tls::Starttls, user: "anna".into() });
        assert!(!t.oauth_only && !t.check);
    }
    #[test]
    fn never_unencrypted_nor_odd_names() {
        let only = |s: &str| {
            format!(
                r#"<c><incomingServer type="imap">{s}</incomingServer><outgoingServer type="smtp"><hostname>smtp.x.it</hostname><port>465</port><socketType>SSL</socketType></outgoingServer></c>"#
            )
        };
        assert!(
            from_xml(
                &only("<hostname>imap.x.it</hostname><port>993</port><socketType>SSL</socketType>"),
                "a@x.it",
                "domain"
            )
            .is_some()
        );
        for s in [
            "<hostname>imap.x.it</hostname><port>143</port><socketType>plain</socketType>",
            "<hostname>192.168.1.1</hostname><port>993</port><socketType>SSL</socketType>",
            "<hostname>localhost</hostname><port>993</port><socketType>SSL</socketType>",
            "<hostname>a b/c.it</hostname><port>993</port><socketType>SSL</socketType>",
            "<hostname>imap.x.it</hostname><port>0</port><socketType>SSL</socketType>",
            "<hostname>imap.x.it</hostname><port>993</port><socketType>SSL</socketType><username>a\nb</username>",
        ] {
            assert!(from_xml(&only(s), "a@x.it", "domain").is_none(), "{s}");
        }
        assert!(
            from_xml(r#"<!DOCTYPE x [<!ENTITY a "aaaa">]><x>&a;</x>"#, "a@x.it", "domain").is_none()
                && from_xml("<html>", "a@x.it", "domain").is_none()
        );
    }
    #[test]
    fn recognizes_who_wants_only_oauth() {
        let x = XML.replace("imap.x.it", "outlook.office365.com");
        assert!(from_xml(&x, "a@x.it", "thunderbird").unwrap().oauth_only);
        assert!(
            from_xml(
                &XML.replace("password-cleartext", "OAuth2")
                    .replace("STARTTLS", "plain")
                    .replace(">587</port><socketType>plain", ">587</port><socketType>STARTTLS"),
                "a@x.it",
                "thunderbird"
            )
            .unwrap()
            .oauth_only
        );
        assert!(!oauth_only("finto-outlook.com") && oauth_only("smtp.office365.com"));
    }
    #[test]
    fn names() {
        assert_eq!(domain(" Anna@Città.IT ").as_deref(), Some("xn--citt-3na.it"));
        for e in
            ["anna", "a@", "a@localhost", "a@127.0.0.1", "a@[::1]", "a@x..it", "a@x.it/../y", "a@x.it:80", "a@x.it?b"]
        {
            assert_eq!(domain(e), None, "{e}")
        }
        assert_eq!(parents("mx1.mail.ovh.net"), ["mail.ovh.net", "ovh.net"]);
        assert!(of_home("imap.x.it", "x.it") && !of_home("imapx.it", "x.it"));
    }
}
