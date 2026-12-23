//! Web Push: cifratura del contenuto (RFC 8291) e firma VAPID (RFC 8292). Il servizio di Google o
//! Apple trasporta solo byte che può aprire soltanto il browser dell'utente.
use crate::{cifra::{self, b64u, da_b64u}, errore::{Errore, Esito}, rete, tipi::*};
use aes_gcm::{Aes128Gcm, KeyInit, Nonce, aead::Aead};
use hkdf::Hkdf;
use p256::{PublicKey, SecretKey, ecdsa::{Signature, SigningKey, signature::Signer}, elliptic_curve::sec1::ToSec1Point};
use sha2::Sha256;
use url::{Host, Url};

pub const MAX_CONTENUTO: usize = 3000;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Consegna { Fatta, Sparita, Fallita }

pub struct Push { segreta: SecretKey, pub pubblica: String, contatto: String, http: reqwest::Client, finto: Option<Url> }

fn punto(k: &PublicKey) -> Vec<u8> { k.to_sec1_point(false).as_bytes().to_vec() }

/// L'indirizzo arriva dal browser: solo HTTPS, porta normale, nomi veri. Che porti a un indirizzo
/// pubblico lo verifica di nuovo ogni collegamento.
pub fn indirizzo(e: &str) -> Esito<Url> {
    let no = |m: &str| Errore::Dati(format!("Servizio di notifiche non supportato{m}"));
    let u = Url::parse(e).map_err(|_| no(""))?;
    let Some(Host::Domain(h)) = u.host() else { return Err(no(&format!(" ({})", u.host_str().unwrap_or("nessun nome")))) };
    let h = h.to_lowercase();
    if h.ends_with(".invalid") { return Err(Errore::Dati("Questo browser non ha un servizio di notifiche funzionante: provane un altro.".into())) }
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() || u.port().is_some() || !h.contains('.')
        || [".localhost", ".local", ".internal", ".home.arpa", ".test", ".example"].iter().any(|s| h.ends_with(s)) { return Err(no(&format!(" ({h})"))) }
    Ok(u)
}
pub fn chiavi_valide(k: &ChiaviPush) -> bool {
    da_b64u(&k.auth).is_some_and(|a| a.len() == 16) && da_b64u(&k.p256dh).is_some_and(|p| p.len() == 65 && PublicKey::from_sec1_bytes(&p).is_ok())
}
fn cifra_per(k: &ChiaviPush, chiaro: &[u8], effimera: &SecretKey, sale: [u8; 16]) -> Option<Vec<u8>> {
    let (loro, auth) = (da_b64u(&k.p256dh)?, da_b64u(&k.auth)?);
    let nostra = punto(&effimera.public_key());
    let comune = effimera.diffie_hellman(&PublicKey::from_sec1_bytes(&loro).ok()?);
    let ricava = |sale: &[u8], ikm: &[u8], info: &[u8], out: &mut [u8]| Hkdf::<Sha256>::new(Some(sale), ikm).expand(info, out).ok();
    let (mut ikm, mut chiave, mut nonce) = ([0u8; 32], [0u8; 16], [0u8; 12]);
    ricava(&auth, comune.raw_secret_bytes(), &[&b"WebPush: info\0"[..], &loro, &nostra].concat(), &mut ikm)?;
    ricava(&sale, &ikm, b"Content-Encoding: aes128gcm\0", &mut chiave)?;
    ricava(&sale, &ikm, b"Content-Encoding: nonce\0", &mut nonce)?;
    // Un solo blocco: contenuto e segno di fine (2).
    let c = Aes128Gcm::new(&chiave.into()).encrypt(&Nonce::from(nonce), &[chiaro, &[2]].concat()[..]).ok()?;
    Some([&sale[..], &4096u32.to_be_bytes(), &[65], &nostra, &c].concat())
}

impl Push {
    pub fn nuovo(seme: &[u8; 32], contatto: String, finto: Option<Url>) -> Esito<Self> {
        let segreta = SecretKey::from_slice(seme).map_err(|_| Errore::Interno("chiave VAPID".into()))?;
        Ok(Push { pubblica: b64u(&punto(&segreta.public_key())), segreta, contatto, http: rete::client_http(), finto })
    }
    fn firma(&self, u: &Url) -> String {
        let t = b64u(br#"{"typ":"JWT","alg":"ES256"}"#);
        let c = b64u(serde_json::json!({"aud": u.origin().ascii_serialization(), "exp": adesso() / 1000 + 12 * 3600, "sub": self.contatto}).to_string().as_bytes());
        let f: Signature = SigningKey::from(&self.segreta).sign(format!("{t}.{c}").as_bytes());
        format!("vapid t={t}.{c}.{}, k={}", b64u(&f.to_bytes()), self.pubblica)
    }
    pub async fn consegna(&self, i: &Iscrizione, contenuto: &serde_json::Value, durata: u32, urgente: bool) -> Consegna {
        let Ok(u) = indirizzo(&i.endpoint) else { return Consegna::Sparita };
        let urg = if urgente { "high" } else { "normal" };
        let r = if let Some(f) = &self.finto {
            // Solo sviluppo: contenuto in chiaro a un server di prova locale.
            let v = serde_json::json!({"subscription": {"endpoint": i.endpoint, "p256dh": i.keys.p256dh, "auth": i.keys.auth}, "payload": contenuto, "ttl": durata, "urgency": urg});
            let Ok(c) = reqwest::Client::builder().no_proxy().tls_backend_preconfigured(rete::config_tls()).build() else { return Consegna::Fallita };
            c.post(f.as_str()).body(v.to_string()).send().await
        } else {
            let Ok(k) = SecretKey::from_slice(&cifra::casuali::<32>()) else { return Consegna::Fallita };
            let Some(b) = cifra_per(&i.keys, contenuto.to_string().as_bytes(), &k, cifra::casuali()) else { return Consegna::Sparita };
            self.http.post(u.as_str()).header("authorization", self.firma(&u)).header("content-encoding", "aes128gcm").header("content-type", "application/octet-stream")
                .header("ttl", durata.to_string()).header("urgency", urg).body(b).send().await
        };
        match r.map(|r| r.status().as_u16()) { Ok(404 | 410) => Consegna::Sparita, Ok(200..=299) => Consegna::Fatta, _ => Consegna::Fallita }
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    /// Esempio ufficiale della RFC 8291, appendice A.
    #[test]
    fn rfc_8291() {
        let k = ChiaviPush { p256dh: "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4".into(), auth: "BTBZMqHH6r4Tts7J_aSIgg".into() };
        assert!(chiavi_valide(&k));
        let e = SecretKey::from_slice(&da_b64u("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw").unwrap()).unwrap();
        let sale: [u8; 16] = da_b64u("DGv6ra1nlYgDCS1FRnbzlw").unwrap().try_into().unwrap();
        assert_eq!(b64u(&cifra_per(&k, b"When I grow up, I want to be a watermelon", &e, sale).unwrap()),
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN");
    }
    #[test]
    fn indirizzi() {
        for e in ["https://fcm.googleapis.com/fcm/send/x", "https://web.push.apple.com/x", "https://updates.push.services.mozilla.com/x"] { assert!(indirizzo(e).is_ok(), "{e}") }
        for e in ["http://fcm.googleapis.com/x", "https://127.0.0.1/x", "https://[::1]/x", "https://localhost/x", "https://a.internal/x", "https://u:p@fcm.googleapis.com/x", "https://fcm.googleapis.com:8443/x", "x", "https://permanently-removed.invalid/x"] { assert!(indirizzo(e).is_err(), "{e}") }
        assert!(!chiavi_valide(&ChiaviPush { p256dh: b64u(&[4; 65]), auth: b64u(&[0; 16]) }));
    }
}
