//! Web Push: content encryption (RFC 8291) and VAPID signature (RFC 8292). Google's or
//! Apple's service only carries bytes that only the user's browser can open.
use crate::{
    crypto::{self, b64u, from_b64u},
    error::{AppError, Outcome},
    network,
    types::*,
};
use aes_gcm::{Aes128Gcm, KeyInit, Nonce, aead::Aead};
use hkdf::Hkdf;
use p256::{
    PublicKey, SecretKey,
    ecdsa::{Signature, SigningKey, signature::Signer},
    elliptic_curve::sec1::ToSec1Point,
};
use sha2::Sha256;
use url::{Host, Url};

pub const MAX_CONTENT: usize = 3000;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Delivery {
    Done,
    Vanished,
    Failed,
}

pub struct Push {
    secret: SecretKey,
    pub publish: String,
    contact: String,
    http: reqwest::Client,
    fake: Option<Url>,
}

fn point(k: &PublicKey) -> Vec<u8> {
    k.to_sec1_point(false).as_bytes().to_vec()
}

/// The address comes from the browser: HTTPS only, normal port, real names. That it leads to a public
/// address is checked again at every connection.
pub fn address(e: &str) -> Outcome<Url> {
    let no = |m: &str| AppError::Data(format!("{}{m}", tr!("Servizio di notifiche non supportato")));
    let u = Url::parse(e).map_err(|_| no(""))?;
    let Some(Host::Domain(h)) = u.host() else { return Err(no(&format!(" ({})", u.host_str().unwrap_or("?")))) };
    let h = h.to_lowercase();
    if h.ends_with(".invalid") {
        return Err(AppError::Data(tr!(
            "Questo browser non ha un servizio di notifiche funzionante: provane un altro."
        )));
    }
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
        || !h.contains('.')
        || [".localhost", ".local", ".internal", ".home.arpa", ".test", ".example"].iter().any(|s| h.ends_with(s))
    {
        return Err(no(&format!(" ({h})")));
    }
    Ok(u)
}
pub fn valid_keys(k: &PushKeys) -> bool {
    from_b64u(&k.auth).is_some_and(|a| a.len() == 16)
        && from_b64u(&k.p256dh).is_some_and(|p| p.len() == 65 && PublicKey::from_sec1_bytes(&p).is_ok())
}
fn encrypt_for(k: &PushKeys, plain: &[u8], ephemeral: &SecretKey, salt: [u8; 16]) -> Option<Vec<u8>> {
    let (theirs, auth) = (from_b64u(&k.p256dh)?, from_b64u(&k.auth)?);
    let our = point(&ephemeral.public_key());
    let common = ephemeral.diffie_hellman(&PublicKey::from_sec1_bytes(&theirs).ok()?);
    let derive_from = |salt: &[u8], ikm: &[u8], info: &[u8], out: &mut [u8]| {
        Hkdf::<Sha256>::new(Some(salt), ikm).expand(info, out).ok()
    };
    let (mut ikm, mut key, mut nonce) = ([0u8; 32], [0u8; 16], [0u8; 12]);
    derive_from(&auth, common.raw_secret_bytes(), &[&b"WebPush: info\0"[..], &theirs, &our].concat(), &mut ikm)?;
    derive_from(&salt, &ikm, b"Content-Encoding: aes128gcm\0", &mut key)?;
    derive_from(&salt, &ikm, b"Content-Encoding: nonce\0", &mut nonce)?;
    // A single block: content and end mark (2).
    let c = Aes128Gcm::new(&key.into()).encrypt(&Nonce::from(nonce), &[plain, &[2]].concat()[..]).ok()?;
    Some([&salt[..], &4096u32.to_be_bytes(), &[65], &our, &c].concat())
}

impl Push {
    pub fn new(seed: &[u8; 32], contact: String, fake: Option<Url>) -> Outcome<Self> {
        let secret = SecretKey::from_slice(seed).map_err(|_| AppError::Internal("chiave VAPID".into()))?;
        Ok(Push { publish: b64u(&point(&secret.public_key())), secret, contact, http: network::client_http(), fake })
    }
    fn signature(&self, u: &Url) -> String {
        let t = b64u(br#"{"typ":"JWT","alg":"ES256"}"#);
        let c = b64u(
            serde_json::json!({
                "aud": u.origin().ascii_serialization(),
                "exp": right_now() / 1000 + 12 * 3600,
                "sub": self.contact,
            })
            .to_string()
            .as_bytes(),
        );
        let f: Signature = SigningKey::from(&self.secret).sign(format!("{t}.{c}").as_bytes());
        format!("vapid t={t}.{c}.{}, k={}", b64u(&f.to_bytes()), self.publish)
    }
    pub async fn deliver(
        &self,
        i: &PushSubscription,
        content: &serde_json::Value,
        duration: u32,
        urgent: bool,
    ) -> Delivery {
        let Ok(u) = address(&i.endpoint) else { return Delivery::Vanished };
        let urg = if urgent { "high" } else { "normal" };
        let r = if let Some(f) = &self.fake {
            // Development only: clear content to a local test server.
            let v = serde_json::json!({
                "subscription": {"endpoint": i.endpoint, "p256dh": i.keys.p256dh, "auth": i.keys.auth},
                "payload": content,
                "ttl": duration,
                "urgency": urg,
            });
            let Ok(c) = reqwest::Client::builder().no_proxy().tls_backend_preconfigured(network::config_tls()).build()
            else {
                return Delivery::Failed;
            };
            c.post(f.as_str()).body(v.to_string()).send().await
        } else {
            let Ok(k) = SecretKey::from_slice(&crypto::random::<32>()) else { return Delivery::Failed };
            let Some(b) = encrypt_for(&i.keys, content.to_string().as_bytes(), &k, crypto::random()) else {
                return Delivery::Vanished;
            };
            self.http
                .post(u.as_str())
                .header("authorization", self.signature(&u))
                .header("content-encoding", "aes128gcm")
                .header("content-type", "application/octet-stream")
                .header("ttl", duration.to_string())
                .header("urgency", urg)
                .body(b)
                .send()
                .await
        };
        match r.map(|r| r.status().as_u16()) {
            Ok(404 | 410) => Delivery::Vanished,
            Ok(200..=299) => Delivery::Done,
            _ => Delivery::Failed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Official example from RFC 8291, appendix A.
    #[test]
    fn rfc_8291() {
        let k = PushKeys {
            p256dh: "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4".into(),
            auth: "BTBZMqHH6r4Tts7J_aSIgg".into(),
        };
        assert!(valid_keys(&k));
        let e = SecretKey::from_slice(&from_b64u("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw").unwrap()).unwrap();
        let salt: [u8; 16] = from_b64u("DGv6ra1nlYgDCS1FRnbzlw").unwrap().try_into().unwrap();
        assert_eq!(
            b64u(&encrypt_for(&k, b"When I grow up, I want to be a watermelon", &e, salt).unwrap()),
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN"
        );
    }
    #[test]
    fn addresses() {
        for e in [
            "https://fcm.googleapis.com/fcm/send/x",
            "https://web.push.apple.com/x",
            "https://updates.push.services.mozilla.com/x",
        ] {
            assert!(address(e).is_ok(), "{e}")
        }
        for e in [
            "http://fcm.googleapis.com/x",
            "https://127.0.0.1/x",
            "https://[::1]/x",
            "https://localhost/x",
            "https://a.internal/x",
            "https://u:p@fcm.googleapis.com/x",
            "https://fcm.googleapis.com:8443/x",
            "x",
            "https://permanently-removed.invalid/x",
        ] {
            assert!(address(e).is_err(), "{e}")
        }
        assert!(!valid_keys(&PushKeys { p256dh: b64u(&[4; 65]), auth: b64u(&[0; 16]) }));
    }
}
