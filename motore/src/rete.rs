//! Collegamenti verso l'esterno. Gli indirizzi interni sono rifiutati e ci si collega proprio
//! all'indirizzo controllato, così un DNS che cambia risposta non serve a nulla.
use crate::errore::{Errore, Esito};
use std::{net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr}, sync::{Arc, LazyLock}, time::Duration};
use tokio::{io::{AsyncRead, AsyncWrite}, net::{TcpStream, lookup_host}};
use tokio_rustls::{TlsConnector, client::TlsStream};

/// Vero solo per indirizzi raggiungibili da Internet.
pub fn pubblico(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => v4(a),
        IpAddr::V6(a) => a.to_ipv4_mapped().map_or_else(|| v6(a), v4),
    }
}
fn v4(a: Ipv4Addr) -> bool {
    let o = a.octets();
    !(a.is_private() || a.is_loopback() || a.is_link_local() || a.is_multicast() || a.is_broadcast() || a.is_documentation() || a.is_unspecified()
        || o[0] == 0 || o[0] >= 240 || o[0] == 100 && (64..128).contains(&o[1]) || o[0] == 192 && o[1] == 0 && o[2] == 0
        || o[0] == 192 && o[1] == 88 && o[2] == 99 || o[0] == 198 && (18..20).contains(&o[1]))
}
fn v6(a: Ipv6Addr) -> bool {
    let s = a.segments();
    // Solo 2000::/3, meno i tunnel che nascondono un indirizzo IPv4 e gli intervalli riservati.
    s[0] & 0xe000 == 0x2000 && s[0] != 0x2002 && !(s[0] == 0x2001 && (s[1] < 0x200 || s[1] == 0xdb8)) && s[0] != 0x3fff
}
pub async fn risolvi(host: &str, porta: u16, interni: bool) -> Esito<Vec<SocketAddr>> {
    let h = host.trim_start_matches('[').trim_end_matches(']');
    let tutti: Vec<SocketAddr> = lookup_host((h, porta)).await.map_err(|_| Errore::Rete("host non trovato".into()))?.collect();
    let buoni: Vec<SocketAddr> = tutti.iter().copied().filter(|a| interni || pubblico(a.ip())).collect();
    if buoni.is_empty() { return Err(Errore::Server("gli indirizzi interni non sono ammessi".into())) }
    Ok(buoni)
}
pub async fn collega(host: &str, porta: u16, interni: bool) -> Esito<TcpStream> {
    let mut ultimo = String::new();
    for a in risolvi(host, porta, interni).await? {
        match tokio::time::timeout(Duration::from_secs(12), TcpStream::connect(a)).await {
            Ok(Ok(s)) => {
                let _ = s.set_nodelay(true);
                return Ok(s);
            }
            Ok(Err(e)) => ultimo = e.kind().to_string(),
            Err(_) => ultimo = "tempo scaduto".into(),
        }
    }
    Err(Errore::Rete(format!("impossibile collegarsi ({ultimo})")))
}
#[allow(deprecated)] // ring: si compila ovunque senza altri strumenti
pub fn config_tls() -> rustls::ClientConfig {
    let radici = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions().expect("TLS 1.2 e 1.3").with_root_certificates(radici).with_no_client_auth()
}
static TLS: LazyLock<TlsConnector> = LazyLock::new(|| TlsConnector::from(Arc::new(config_tls())));
pub async fn tls<S: AsyncRead + AsyncWrite + Unpin>(host: &str, s: S) -> Esito<TlsStream<S>> {
    let nome = rustls::pki_types::ServerName::try_from(host.trim_start_matches('[').trim_end_matches(']').to_string()).map_err(|_| Errore::Server("nome host non valido".into()))?;
    TLS.connect(nome, s).await.map_err(|e| Errore::Server(format!("connessione cifrata non riuscita: {e}")))
}

/// Risolutore per reqwest con lo stesso divieto.
pub struct SoloPubblici;
impl reqwest::dns::Resolve for SoloPubblici {
    fn resolve(&self, nome: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            let l = risolvi(nome.as_str(), 0, false).await.map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)?;
            Ok(Box::new(l.into_iter()) as reqwest::dns::Addrs)
        })
    }
}
/// Client HTTP senza cookie, senza reindirizzamenti automatici, solo verso indirizzi pubblici.
pub fn client_http() -> reqwest::Client {
    reqwest::Client::builder().tls_backend_preconfigured(config_tls()).dns_resolver(Arc::new(SoloPubblici)).redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15)).connect_timeout(Duration::from_secs(8)).no_proxy().build().expect("client HTTP")
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn indirizzi() {
        for a in ["127.0.0.1", "10.1.2.3", "192.168.1.1", "172.16.0.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "224.0.0.1", "255.255.255.255", "198.18.0.1", "::1", "::", "fe80::1", "fc00::1", "::ffff:127.0.0.1", "64:ff9b::7f00:1", "2002:7f00:1::", "2001:0:1::", "2001:db8::1", "ff02::1"] {
            assert!(!pubblico(a.parse().unwrap()), "{a}");
        }
        for a in ["8.8.8.8", "142.250.1.1", "2606:4700::1111", "2a00:1450:4001::1", "2001:4860:4860::8888"] { assert!(pubblico(a.parse().unwrap()), "{a}"); }
    }
}
