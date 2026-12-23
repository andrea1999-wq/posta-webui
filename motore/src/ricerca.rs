//! Trova da solo i server di una casella partendo dall'indirizzo. Nessuna password passa di qui e verso
//! l'esterno va solo il dominio, mai l'indirizzo intero. In ordine: ciò che pubblica il dominio stesso,
//! l'archivio pubblico di Thunderbird, i record DNS, chi gestisce la posta del dominio, i nomi più comuni.
use crate::{errore::{Errore, Esito}, rete, tipi::Tls};
use futures::{FutureExt, StreamExt, future::BoxFuture, stream};
use hickory_resolver::{TokioResolver, proto::rr::RData};
use serde::Serialize;
use std::time::Duration;
use tokio::{io::AsyncReadExt, time::timeout};
use url::Url;

const MAX_XML: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Trovato { pub host: String, pub port: u16, pub tls: Tls, pub user: String }
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trovati {
    pub imap: Trovato, pub smtp: Trovato,
    /// Da dove viene la risposta: "domain", "thunderbird", "dns" o "guess".
    pub source: &'static str,
    /// Il DNS non è firmato: se indica un server di un altro dominio, chi legge deve controllarlo.
    pub check: bool,
    /// Il servizio non accetta più password dai programmi di posta.
    pub oauth_only: bool,
}

fn dominio(email: &str) -> Option<String> {
    let d = idna::domain_to_ascii(email.trim().rsplit_once('@')?.1).ok()?.to_lowercase();
    // Un nome vero, non un indirizzo numerico né un nome interno.
    let ok = d.len() <= 253 && d.contains('.') && d.split('.').all(|p| !p.is_empty() && p.len() <= 63 && p.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'))
        && d.rsplit('.').next()?.bytes().any(|c| c.is_ascii_alphabetic());
    ok.then_some(d)
}
fn nome_host(s: &str) -> Option<String> { let s = s.trim().trim_end_matches('.'); dominio(&format!("x@{s}")) }
/// Vero se `host` appartiene allo stesso dominio (o a un suo sottodominio).
fn di_casa(host: &str, dom: &str) -> bool { host == dom || host.ends_with(&format!(".{dom}")) }
/// Microsoft ha spento le password per IMAP e SMTP: serve l'accesso dal suo sito.
fn solo_oauth(host: &str) -> bool { ["outlook.com", "office365.com", "office.com", "hotmail.com", "live.com"].iter().any(|d| di_casa(host, d)) }

/// Legge il formato "clientConfig" di Thunderbird. I collegamenti senza cifratura non si propongono mai.
fn da_xml(xml: &str, email: &str, source: &'static str) -> Option<Trovati> {
    let doc = roxmltree::Document::parse(xml).ok()?; // rifiuta i DTD: niente entità che si espandono
    let (locale, dom) = email.trim().rsplit_once('@')?;
    let riempi = |s: &str| s.replace("%EMAILADDRESS%", email.trim()).replace("%EMAILLOCALPART%", locale).replace("%EMAILDOMAIN%", dom);
    let mut oauth = false;
    let mut cerca = |tag: &str, tipo: &str| {
        let l: Vec<_> = doc.descendants().filter(|n| n.has_tag_name(tag) && n.attribute("type") == Some(tipo)).filter_map(|n| {
            let t = |k: &str| n.children().find(|c| c.has_tag_name(k)).and_then(|c| c.text()).map(|s| s.trim());
            let tls = match t("socketType")? { "SSL" => Tls::Tls, "STARTTLS" => Tls::Starttls, _ => return None };
            let user = riempi(t("username").unwrap_or("%EMAILADDRESS%"));
            if user.is_empty() || user.len() > 320 || user.chars().any(char::is_control) { return None }
            let modi: Vec<&str> = n.children().filter(|c| c.has_tag_name("authentication")).filter_map(|c| c.text()).map(str::trim).collect();
            let password = modi.is_empty() || modi.iter().any(|m| m.starts_with("password") || *m == "plain" || *m == "secure");
            Some((Trovato { host: nome_host(&riempi(t("hostname")?))?, port: t("port")?.parse().ok().filter(|p| *p > 0)?, tls, user }, password))
        }).collect();
        // Prima la cifratura dall'inizio, poi STARTTLS.
        let (s, password) = l.iter().find(|s| s.1 && s.0.tls == Tls::Tls).or(l.iter().find(|s| s.1)).or(l.first())?.clone();
        oauth |= !password || solo_oauth(&s.host);
        Some(s)
    };
    Some(Trovati { imap: cerca("incomingServer", "imap")?, smtp: cerca("outgoingServer", "smtp")?, source, check: false, oauth_only: oauth })
}

/// Scarica un file di configurazione: solo HTTPS, solo indirizzi pubblici, dimensione limitata.
async fn scarica(http: &reqwest::Client, finta: Option<&Url>, u: String) -> Option<String> {
    let mut u = Url::parse(&u).ok()?;
    for _ in 0..3 {
        if u.scheme() != "https" || !matches!(u.host(), Some(url::Host::Domain(_))) { return None }
        let r = match finta {
            Some(f) => { let mut x = f.clone(); x.query_pairs_mut().append_pair("url", u.as_str()); http.get(x.as_str()) }
            None => http.get(u.as_str()),
        }.timeout(Duration::from_secs(6)).header("accept", "application/xml, text/xml").send().await.ok()?;
        if r.status().is_redirection() { u = u.join(r.headers().get("location")?.to_str().ok()?).ok()?; continue }
        if r.status() != 200 { return None }
        let (mut r, mut dati) = (r, vec![]);
        while let Some(p) = r.chunk().await.ok()? { dati.extend_from_slice(&p); if dati.len() > MAX_XML { return None } }
        return String::from_utf8(dati).ok();
    }
    None
}

/// Il server risponde davvero, con un certificato valido per quel nome?
async fn risponde(host: &str, porta: u16, tls: Tls, saluto: &[u8]) -> bool {
    let prova = async {
        let s = rete::collega(host, porta, false).await.ok()?;
        let mut b = vec![0; saluto.len()];
        // Con STARTTLS qui si vede solo il saluto: il certificato lo controlla il collegamento vero.
        if tls == Tls::Tls { rete::tls(host, s).await.ok()?.read_exact(&mut b).await.ok()? } else { let mut s = s; s.read_exact(&mut b).await.ok()? };
        (b == saluto).then_some(())
    };
    matches!(timeout(Duration::from_secs(6), prova).await, Ok(Some(())))
}
/// Il primo della lista che risponde, provandoli tutti insieme ma rispettando l'ordine.
async fn primo(l: Vec<(String, u16, Tls)>, saluto: &'static [u8], user: &str) -> Option<Trovato> {
    let esiti = stream::iter(l).map(|(h, p, t)| async move { risponde(&h, p, t, saluto).await.then_some((h, p, t)) }).buffered(12);
    futures::pin_mut!(esiti);
    while let Some(e) = esiti.next().await { if let Some((host, port, tls)) = e { return Some(Trovato { host, port, tls, user: user.into() }) } }
    None
}

async fn srv(dns: &TokioResolver, nome: String) -> Option<(String, u16)> {
    let r = timeout(Duration::from_secs(5), dns.srv_lookup(nome)).await.ok()?.ok()?;
    let mut l: Vec<_> = r.answers().iter().filter_map(|r| if let RData::SRV(s) = &r.data { Some((s.priority, u16::MAX - s.weight, s.target.to_utf8(), s.port)) } else { None }).collect();
    l.sort();
    // Un solo punto come nome vuol dire "questo servizio non c'è".
    l.into_iter().find_map(|(_, _, h, p)| Some((nome_host(&h)?, p)).filter(|x| x.1 > 0))
}
async fn da_dns(dns: &TokioResolver, dom: &str, email: &str) -> Option<Trovati> {
    let c = |s: &str| srv(dns, format!("{s}._tcp.{dom}."));
    let (imaps, imap, subs, sub) = futures::join!(c("_imaps"), c("_imap"), c("_submissions"), c("_submission"));
    let lista = |a: Option<(String, u16)>, b: Option<(String, u16)>| a.map(|(h, p)| (h, p, Tls::Tls)).into_iter().chain(b.map(|(h, p)| (h, p, if [465, 993].contains(&p) { Tls::Tls } else { Tls::Starttls }))).collect::<Vec<_>>();
    let (i, s) = futures::join!(primo(lista(imaps, imap), b"* OK", email), primo(lista(subs, sub), b"220", email));
    let (imap, smtp) = (i?, s?);
    Some(Trovati { check: !di_casa(&imap.host, dom) || !di_casa(&smtp.host, dom), oauth_only: solo_oauth(&imap.host), imap, smtp, source: "dns" })
}
async fn mx(dns: &TokioResolver, dom: &str) -> Vec<String> {
    let Ok(Ok(r)) = timeout(Duration::from_secs(5), dns.mx_lookup(format!("{dom}."))).await else { return vec![] };
    let mut l: Vec<_> = r.answers().iter().filter_map(|r| if let RData::MX(m) = &r.data { Some((m.preference, nome_host(&m.exchange.to_utf8())?)) } else { None }).collect();
    l.sort();
    l.into_iter().map(|x| x.1).take(2).collect()
}
/// mx1.mail.ovh.net -> mail.ovh.net, ovh.net
fn genitori(host: &str) -> Vec<String> {
    let p: Vec<&str> = host.split('.').collect();
    (1..p.len().saturating_sub(1)).map(|i| p[i..].join(".")).take(4).collect()
}

pub async fn cerca(email: &str, finta: Option<&Url>) -> Esito<Option<Trovati>> {
    let dom = dominio(email).ok_or_else(|| Errore::Dati("Indirizzo email non valido".into()))?;
    let email = email.trim();
    let http = match finta { Some(_) => reqwest::Client::builder().no_proxy().tls_backend_preconfigured(rete::config_tls()).build().map_err(|e| Errore::Interno(e.to_string()))?, None => rete::client_http() };
    let xml = |u: String, da: &'static str| { let http = &http; async move { da_xml(&scarica(http, finta, u).await?, email, da) } };
    let archivio = |d: &str| xml(format!("https://autoconfig.thunderbird.net/v1.1/{d}"), "thunderbird");
    // Nelle prove si usa solo il finto archivio: niente DNS né rete vera.
    let dns = if finta.is_some() { None } else { TokioResolver::builder_tokio().and_then(|b| b.build()).map_err(|e| tracing::warn!(errore = %e, "DNS non disponibile per la ricerca")).ok() };
    let per_mx = async {
        let Some(dns) = &dns else { return (vec![], None) };
        let m = mx(dns, &dom).await;
        for d in m.first().map(|h| genitori(h)).unwrap_or_default() { if d != dom && let Some(t) = archivio(&d).await { return (m, Some(t)) } }
        (m, None)
    };
    let tentativi: Vec<BoxFuture<'_, Option<Trovati>>> = vec![
        xml(format!("https://autoconfig.{dom}/mail/config-v1.1.xml"), "domain").boxed(),
        xml(format!("https://{dom}/.well-known/autoconfig/mail/config-v1.1.xml"), "domain").boxed(),
        archivio(&dom).boxed(),
        async { da_dns(dns.as_ref()?, &dom, email).await }.boxed(),
    ];
    let trova = async {
        // Insieme ma in ordine di fiducia: appena c'è una risposta sicura non si aspettano le altre.
        let primi = async { let s = stream::iter(tentativi).buffered(4); futures::pin_mut!(s); while let Some(t) = s.next().await { if t.is_some() { return t } } None };
        futures::pin_mut!(primi, per_mx);
        let mut m = None;
        let t = loop { tokio::select! { t = &mut primi => break t, x = &mut per_mx, if m.is_none() => m = Some(x) } };
        if t.is_some() { return t }
        let (server_mx, da_mx) = match m { Some(x) => x, None => per_mx.await };
        if da_mx.is_some() { return da_mx }
        if finta.is_some() { return None }
        let nomi = |primo: &[&str]| primo.iter().map(|p| format!("{p}.{dom}")).chain([dom.clone()]).chain(server_mx.iter().cloned()).collect::<Vec<_>>();
        let i = nomi(&["imap", "mail"]).into_iter().map(|h| (h, 993, Tls::Tls)).collect();
        let s = nomi(&["smtp", "mail"]).into_iter().flat_map(|h| [(h.clone(), 465, Tls::Tls), (h, 587, Tls::Starttls)]).collect();
        let (i, s) = futures::join!(primo(i, b"* OK", email), primo(s, b"220", email));
        let (imap, smtp) = (i?, s?);
        Some(Trovati { oauth_only: solo_oauth(&imap.host), check: !di_casa(&imap.host, &dom) || !di_casa(&smtp.host, &dom), imap, smtp, source: "guess" })
    };
    Ok(timeout(Duration::from_secs(25), trova).await.ok().flatten())
}

#[cfg(test)]
mod prove {
    use super::*;
    const XML: &str = r#"<?xml version="1.0"?><clientConfig version="1.1"><emailProvider id="x.it">
      <incomingServer type="pop3"><hostname>pop.x.it</hostname><port>995</port><socketType>SSL</socketType></incomingServer>
      <incomingServer type="imap"><hostname>vecchio.x.it</hostname><port>143</port><socketType>plain</socketType></incomingServer>
      <incomingServer type="imap"><hostname>imap.%EMAILDOMAIN%</hostname><port>143</port><socketType>STARTTLS</socketType><username>%EMAILLOCALPART%</username></incomingServer>
      <incomingServer type="imap"><hostname>imap.x.it</hostname><port>993</port><socketType>SSL</socketType><username>%EMAILADDRESS%</username><authentication>password-cleartext</authentication></incomingServer>
      <outgoingServer type="smtp"><hostname>smtp.x.it</hostname><port>587</port><socketType>STARTTLS</socketType><username>%EMAILLOCALPART%</username></outgoingServer>
    </emailProvider></clientConfig>"#;
    #[test]
    fn legge_la_configurazione() {
        let t = da_xml(XML, "anna@x.it", "domain").unwrap();
        assert_eq!(t.imap, Trovato { host: "imap.x.it".into(), port: 993, tls: Tls::Tls, user: "anna@x.it".into() });
        assert_eq!(t.smtp, Trovato { host: "smtp.x.it".into(), port: 587, tls: Tls::Starttls, user: "anna".into() });
        assert!(!t.oauth_only && !t.check);
    }
    #[test]
    fn mai_senza_cifratura_ne_nomi_strani() {
        let solo = |s: &str| format!(r#"<c><incomingServer type="imap">{s}</incomingServer><outgoingServer type="smtp"><hostname>smtp.x.it</hostname><port>465</port><socketType>SSL</socketType></outgoingServer></c>"#);
        assert!(da_xml(&solo("<hostname>imap.x.it</hostname><port>993</port><socketType>SSL</socketType>"), "a@x.it", "domain").is_some());
        for s in ["<hostname>imap.x.it</hostname><port>143</port><socketType>plain</socketType>", "<hostname>192.168.1.1</hostname><port>993</port><socketType>SSL</socketType>", "<hostname>localhost</hostname><port>993</port><socketType>SSL</socketType>",
            "<hostname>a b/c.it</hostname><port>993</port><socketType>SSL</socketType>", "<hostname>imap.x.it</hostname><port>0</port><socketType>SSL</socketType>", "<hostname>imap.x.it</hostname><port>993</port><socketType>SSL</socketType><username>a\nb</username>"] {
            assert!(da_xml(&solo(s), "a@x.it", "domain").is_none(), "{s}");
        }
        assert!(da_xml(r#"<!DOCTYPE x [<!ENTITY a "aaaa">]><x>&a;</x>"#, "a@x.it", "domain").is_none() && da_xml("<html>", "a@x.it", "domain").is_none());
    }
    #[test]
    fn riconosce_chi_vuole_solo_oauth() {
        let x = XML.replace("imap.x.it", "outlook.office365.com");
        assert!(da_xml(&x, "a@x.it", "thunderbird").unwrap().oauth_only);
        assert!(da_xml(&XML.replace("password-cleartext", "OAuth2").replace("STARTTLS", "plain").replace(">587</port><socketType>plain", ">587</port><socketType>STARTTLS"), "a@x.it", "thunderbird").unwrap().oauth_only);
        assert!(!solo_oauth("finto-outlook.com") && solo_oauth("smtp.office365.com"));
    }
    #[test]
    fn nomi() {
        assert_eq!(dominio(" Anna@Città.IT ").as_deref(), Some("xn--citt-3na.it"));
        for e in ["anna", "a@", "a@localhost", "a@127.0.0.1", "a@[::1]", "a@x..it", "a@x.it/../y", "a@x.it:80", "a@x.it?b"] { assert_eq!(dominio(e), None, "{e}") }
        assert_eq!(genitori("mx1.mail.ovh.net"), ["mail.ovh.net", "ovh.net"]);
        assert!(di_casa("imap.x.it", "x.it") && !di_casa("imapx.it", "x.it"));
    }
}
