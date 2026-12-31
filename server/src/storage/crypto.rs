//! All the server's cryptography. From a single master key HKDF derives separate
//! keys for each use: a text encrypted for one purpose never opens for another.
use crate::error::{AppError, Outcome};
use aes_gcm::{
    Aes256Gcm, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use unicode_normalization::UnicodeNormalization;

pub struct Keys {
    pub credentials: [u8; 32],
    pub outgoing: [u8; 32],
    pub drafts: [u8; 32],
    pub vapid: [u8; 32],
    pub challenges: [u8; 32],
    pub spam: [u8; 32],
    /// What is kept on disk to answer sooner (see cache.rs), and what the categories learned (see links.rs).
    pub archive: [u8; 32],
}
impl Keys {
    pub fn new(primary: &str) -> Self {
        let hk = Hkdf::<Sha256>::new(Some(b"posta"), primary.as_bytes());
        let derive_from = |purpose: &str| {
            let mut k = [0u8; 32];
            hk.expand(purpose.as_bytes(), &mut k).expect("32 byte sono sempre ammessi");
            k
        };
        Keys {
            credentials: derive_from("credenziali-v1"),
            outgoing: derive_from("posta-in-uscita-v1"),
            drafts: derive_from("bozze-v1"),
            vapid: derive_from("web-push-vapid-v1"),
            challenges: derive_from("sfide-passkey-v1"),
            spam: derive_from("parole-spam-v1"),
            archive: derive_from("archivio-mail-v1"),
        }
    }
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("generatore casuale del sistema");
    b
}
pub fn b64u(b: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(b)
}
pub fn from_b64u(s: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(s.trim_end_matches('=')).ok()
}
pub fn b64(b: &[u8]) -> String {
    STANDARD.encode(b)
}
pub fn from_b64(s: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD_NO_PAD.decode(s.trim_end_matches('=')).ok()
}
/// Random identifier (UUID v4).
pub fn new_id() -> String {
    let mut b = random::<16>();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}
pub fn sha256(b: &[u8]) -> Vec<u8> {
    Sha256::digest(b).to_vec()
}
pub fn sha256_hex(b: &[u8]) -> String {
    sha256(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// AES-256-GCM: random nonce (12 bytes) + ciphertext. `context` ties the data to its row: if
/// copied elsewhere, it doesn't open.
pub fn encrypt(key: &[u8; 32], plain: &[u8], context: &str) -> Vec<u8> {
    let iv = random::<12>();
    let c = Aes256Gcm::new(&(*key).into());
    let mut out = iv.to_vec();
    out.extend(c.encrypt(&Nonce::from(iv), Payload { msg: plain, aad: context.as_bytes() }).expect("AES-GCM"));
    out
}
pub fn decrypt(key: &[u8; 32], sealed: &[u8], context: &str) -> Outcome<Vec<u8>> {
    let broken =
        || AppError::Internal(format!("dato cifrato non leggibile ({})", context.split(':').next().unwrap_or("")));
    let iv: [u8; 12] = sealed.get(..12).ok_or_else(broken)?.try_into().map_err(|_| broken())?;
    Aes256Gcm::new(&(*key).into())
        .decrypt(&Nonce::from(iv), Payload { msg: &sealed[12..], aad: context.as_bytes() })
        .map_err(|_| broken())
}

// ---- password -------------------------------------------------------------------------------

/// scrypt N=2^16, r=8, p=1 (64 MiB).
const LOG_N: u8 = 16;

fn derive(password: &str, sale: &[u8], log_n: u8, r: u32, p: u32) -> Option<[u8; 32]> {
    let pw: String = password.nfkc().collect();
    let mut out = [0u8; 32];
    scrypt::scrypt(pw.as_bytes(), sale, &scrypt::Params::new(log_n, r, p).ok()?, &mut out).ok()?;
    Some(out)
}
pub fn hash_password(password: &str) -> String {
    let sale = random::<16>();
    let h = derive(password, &sale, LOG_N, 8, 1).expect("parametri scrypt validi");
    format!("scrypt${LOG_N}$8$1${}${}", b64u(&sale), b64u(&h))
}
pub fn verify_password(password: &str, saved: &str) -> bool {
    let p: Vec<&str> = saved.split('$').collect();
    let ["scrypt", n, r, pp, sale, expected] = p[..] else { return false };
    let (Ok(n), Ok(r), Ok(pp), Some(sale), Some(expected)) =
        (n.parse(), r.parse(), pp.parse(), from_b64u(sale), from_b64u(expected))
    else {
        return false;
    };
    if n > 20 {
        return false;
    }
    derive(password, &sale, n, r, pp).is_some_and(|h| bool::from(h[..].ct_eq(&expected[..])))
}

// ---- time-based codes (TOTP, RFC 6238) ---------------------------------------------------------

pub const STEP: i64 = 30;

pub fn hotp(secret: &[u8], counter: u64) -> u32 {
    let mut m = Hmac::<sha1::Sha1>::new_from_slice(secret).expect("HMAC accetta ogni lunghezza");
    m.update(&counter.to_be_bytes());
    let h = m.finalize().into_bytes();
    let o = (h[19] & 15) as usize;
    (u32::from_be_bytes([h[o], h[o + 1], h[o + 2], h[o + 3]]) & 0x7fff_ffff) % 1_000_000
}
/// Time step the code matches (30-second tolerance). `last` is the last step
/// already used: the same code isn't valid twice.
pub fn verify_totp(secret: &[u8], code: &str, right_now: i64, last: i64) -> Option<i64> {
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    if code.len() != 6 {
        return None;
    }
    let now = right_now / STEP;
    (now - 1..=now + 1)
        .filter(|t| *t > last)
        .find(|t| bool::from(format!("{:06}", hotp(secret, *t as u64)).as_bytes().ct_eq(code.as_bytes())))
}
pub fn base32(b: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let (mut out, mut acc, mut n) = (String::new(), 0u32, 0);
    for x in b {
        acc = (acc << 8) | *x as u32;
        n += 8;
        while n >= 5 {
            n -= 5;
            out.push(A[(acc >> n) as usize & 31] as char);
        }
    }
    if n > 0 {
        out.push(A[(acc << (5 - n)) as usize & 31] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn encryption_is_tied_to_the_context() {
        let k = Keys::new("una chiave di prova lunga almeno 32 caratteri").credentials;
        let s = encrypt(&k, b"segreto", "a:1");
        assert_eq!(decrypt(&k, &s, "a:1").unwrap(), b"segreto");
        assert!(decrypt(&k, &s, "a:2").is_err());
        let mut damaged = s.clone();
        *damaged.last_mut().unwrap() ^= 1;
        assert!(decrypt(&k, &damaged, "a:1").is_err());
        assert!(decrypt(&k, b"corto", "a:1").is_err());
    }
    #[test]
    fn password() {
        let h = hash_password("correct horse");
        assert!(verify_password("correct horse", &h));
        assert!(!verify_password("correct horsf", &h));
        assert!(!verify_password("x", "scrypt$99$8$1$aa$bb"));
        assert!(!verify_password("x", "altro"));
    }
    #[test]
    fn totp_rfc6238() {
        let s = b"12345678901234567890";
        assert_eq!(hotp(s, 59 / 30), 287082);
        assert_eq!(hotp(s, 1111111109 / 30), 81804);
        assert_eq!(verify_totp(s, "287 082", 59, -1), Some(1));
        assert_eq!(verify_totp(s, "287082", 59, 1), None, "un codice già usato non vale più");
        assert_eq!(verify_totp(s, "287082", 59 + 90, -1), None);
        assert_eq!(base32(s), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
    }
}
