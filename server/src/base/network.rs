//! Connections to the outside. Internal addresses are refused and we connect to the very
//! address that was checked, so a DNS that changes its answer is of no use.
use crate::error::{AppError, Outcome};
use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::{Arc, LazyLock},
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::{TcpStream, lookup_host},
};
use tokio_rustls::{TlsConnector, client::TlsStream};

/// True only for addresses reachable from the Internet.
pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => v4(a),
        IpAddr::V6(a) => a.to_ipv4_mapped().map_or_else(|| v6(a), v4),
    }
}
fn v4(a: Ipv4Addr) -> bool {
    let o = a.octets();
    !(a.is_private()
        || a.is_loopback()
        || a.is_link_local()
        || a.is_multicast()
        || a.is_broadcast()
        || a.is_documentation()
        || a.is_unspecified()
        || o[0] == 0
        || o[0] >= 240
        || o[0] == 100 && (64..128).contains(&o[1])
        || o[0] == 192 && o[1] == 0 && o[2] == 0
        || o[0] == 192 && o[1] == 88 && o[2] == 99
        || o[0] == 198 && (18..20).contains(&o[1]))
}
fn v6(a: Ipv6Addr) -> bool {
    let s = a.segments();
    // Only 2000::/3, minus the tunnels hiding an IPv4 address and the reserved ranges.
    s[0] & 0xe000 == 0x2000 && s[0] != 0x2002 && !(s[0] == 0x2001 && (s[1] < 0x200 || s[1] == 0xdb8)) && s[0] != 0x3fff
}
pub async fn resolve(host: &str, port: u16, internal: bool) -> Outcome<Vec<SocketAddr>> {
    let h = host.trim_start_matches('[').trim_end_matches(']');
    let addresses: Vec<SocketAddr> =
        lookup_host((h, port)).await.map_err(|_| AppError::Network(tr!("host non trovato")))?.collect();
    let good: Vec<SocketAddr> = addresses.iter().copied().filter(|a| internal || public(a.ip())).collect();
    if good.is_empty() {
        return Err(AppError::Server(tr!("gli indirizzi interni non sono ammessi")));
    }
    Ok(good)
}
pub async fn connect(host: &str, port: u16, internal: bool) -> Outcome<TcpStream> {
    let mut last = String::new();
    for a in resolve(host, port, internal).await? {
        match tokio::time::timeout(Duration::from_secs(12), TcpStream::connect(a)).await {
            Ok(Ok(s)) => {
                let _ = s.set_nodelay(true);
                return Ok(s);
            }
            Ok(Err(e)) => last = e.kind().to_string(),
            Err(_) => last = tr!("tempo scaduto"),
        }
    }
    Err(AppError::Network(tr!("impossibile collegarsi ({0})", last)))
}
#[allow(deprecated)] // ring: compiles everywhere without other tools
pub fn config_tls() -> rustls::ClientConfig {
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .expect("TLS 1.2 e 1.3")
        .with_root_certificates(roots)
        .with_no_client_auth()
}
static TLS: LazyLock<TlsConnector> = LazyLock::new(|| TlsConnector::from(Arc::new(config_tls())));
pub async fn tls<S: AsyncRead + AsyncWrite + Unpin>(host: &str, s: S) -> Outcome<TlsStream<S>> {
    let name = rustls::pki_types::ServerName::try_from(host.trim_start_matches('[').trim_end_matches(']').to_string())
        .map_err(|_| AppError::Server(tr!("nome host non valido")))?;
    TLS.connect(name, s).await.map_err(|e| AppError::Server(tr!("connessione cifrata non riuscita: {0}", e)))
}

/// Resolver for reqwest with the same ban.
pub struct PublicOnly;
impl reqwest::dns::Resolve for PublicOnly {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            let l = resolve(name.as_str(), 0, false)
                .await
                .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?;
            Ok(Box::new(l.into_iter()) as reqwest::dns::Addrs)
        })
    }
}
/// HTTP client without cookies, without automatic redirects, only to public addresses.
pub fn client_http() -> reqwest::Client {
    reqwest::Client::builder()
        .tls_backend_preconfigured(config_tls())
        .dns_resolver(Arc::new(PublicOnly))
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .connect_timeout(Duration::from_secs(8))
        .no_proxy()
        .build()
        .expect("client HTTP")
}

/// For the public lists the server downloads by itself: some are moved from one address to another.
pub fn following_client(time: Duration) -> reqwest::Client {
    reqwest::Client::builder()
        .tls_backend_preconfigured(config_tls())
        .dns_resolver(Arc::new(PublicOnly))
        .redirect(reqwest::redirect::Policy::limited(5))
        .https_only(true)
        .timeout(time)
        .connect_timeout(Duration::from_secs(8))
        .no_proxy()
        .build()
        .expect("client HTTP")
}

/// Unsubscribe request: no cookies, no redirects, only HTTPS to a public name.
pub async fn unsubscribe(u: &url::Url, fake: Option<&url::Url>) -> Outcome<()> {
    if u.scheme() != "https" || !matches!(u.host(), Some(url::Host::Domain(_))) {
        return Err(AppError::Data(tr!("Indirizzo di disiscrizione non valido")));
    }
    let (client, real) = match fake {
        Some(f) => {
            let mut x = f.clone();
            x.query_pairs_mut().append_pair("url", u.as_str());
            (
                reqwest::Client::builder()
                    .no_proxy()
                    .tls_backend_preconfigured(config_tls())
                    .build()
                    .map_err(|e| AppError::Internal(e.to_string()))?,
                x,
            )
        }
        None => (client_http(), u.clone()),
    };
    let r = client
        .post(real.as_str())
        .header("content-type", "application/x-www-form-urlencoded")
        .body("List-Unsubscribe=One-Click")
        .send()
        .await
        .map_err(|_| AppError::Network(tr!("Il servizio della newsletter non risponde: riprova più tardi")))?;
    if r.status().is_success() {
        Ok(())
    } else {
        Err(AppError::Server(tr!(
            "Il servizio della newsletter non ha accettato la richiesta ({0})",
            r.status().as_u16()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() {
        for a in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.1",
            "172.16.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "198.18.0.1",
            "::1",
            "::",
            "fe80::1",
            "fc00::1",
            "::ffff:127.0.0.1",
            "64:ff9b::7f00:1",
            "2002:7f00:1::",
            "2001:0:1::",
            "2001:db8::1",
            "ff02::1",
        ] {
            assert!(!public(a.parse().unwrap()), "{a}");
        }
        for a in ["8.8.8.8", "142.250.1.1", "2606:4700::1111", "2a00:1450:4001::1", "2001:4860:4860::8888"] {
            assert!(public(a.parse().unwrap()), "{a}");
        }
    }
}
