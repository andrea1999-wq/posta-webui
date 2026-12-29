//! All the server's cryptography. From a single master key HKDF derives separate
//! keys for each use: a text encrypted for one purpose never opens for another.
use crate::error::{Errore, Esito};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce, aead::{Aead, Payload}};
use base64::{Engine, engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD}};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use unicode_normalization::UnicodeNormalization;

pub struct Chiavi {
    pub credenziali: [u8; 32],
    pub uscita: [u8; 32],
    pub bozze: [u8; 32],
    pub vapid: [u8; 32],
    pub sfide: [u8; 32],
    pub spam: [u8; 32],
    /// What is kept on disk to answer sooner (see cache.rs), and what the categories learned (see links.rs).
    pub archivio: [u8; 32],
}
impl Chiavi {
    pub fn nuove(principale: &str) -> Self {
        let hk = Hkdf::<Sha256>::new(Some(b"posta"), principale.as_bytes());
        let ricava = |scopo: &str| {
            let mut k = [0u8; 32];
            hk.expand(scopo.as_bytes(), &mut k).expect("32 byte sono sempre ammessi");
            k
        };
        Chiavi { credenziali: ricava("credenziali-v1"), uscita: ricava("posta-in-uscita-v1"), bozze: ricava("bozze-v1"), vapid: ricava("web-push-vapid-v1"), sfide: ricava("sfide-passkey-v1"), spam: ricava("parole-spam-v1"), archivio: ricava("archivio-mail-v1") }
    }
}

pub fn casuali<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("generatore casuale del sistema");
    b
}
pub fn b64u(b: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(b)
}
pub fn da_b64u(s: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(s.trim_end_matches('=')).ok()
}
pub fn b64(b: &[u8]) -> String {
    STANDARD.encode(b)
}
pub fn da_b64(s: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD_NO_PAD.decode(s.trim_end_matches('=')).ok()
}
/// Random identifier (UUID v4).
pub fn nuovo_id() -> String {
    let mut b = casuali::<16>();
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

/// AES-256-GCM: random nonce (12 bytes) + ciphertext. `contesto` ties the data to its row: if
/// copied elsewhere, it doesn't open.
pub fn cifra(chiave: &[u8; 32], chiaro: &[u8], contesto: &str) -> Vec<u8> {
    let iv = casuali::<12>();
    let c = Aes256Gcm::new(&(*chiave).into());
    let mut out = iv.to_vec();
    out.extend(c.encrypt(&Nonce::from(iv), Payload { msg: chiaro, aad: contesto.as_bytes() }).expect("AES-GCM"));
    out
}
pub fn decifra(chiave: &[u8; 32], sigillato: &[u8], contesto: &str) -> Esito<Vec<u8>> {
    let guasto = || Errore::Interno(format!("dato cifrato non leggibile ({})", contesto.split(':').next().unwrap_or("")));
    let iv: [u8; 12] = sigillato.get(..12).ok_or_else(guasto)?.try_into().map_err(|_| guasto())?;
    Aes256Gcm::new(&(*chiave).into())
        .decrypt(&Nonce::from(iv), Payload { msg: &sigillato[12..], aad: contesto.as_bytes() })
        .map_err(|_| guasto())
}

// ---- password -------------------------------------------------------------------------------

/// scrypt N=2^16, r=8, p=1 (64 MiB).
const LOG_N: u8 = 16;

fn deriva(password: &str, sale: &[u8], log_n: u8, r: u32, p: u32) -> Option<[u8; 32]> {
    let pw: String = password.nfkc().collect();
    let mut out = [0u8; 32];
    scrypt::scrypt(pw.as_bytes(), sale, &scrypt::Params::new(log_n, r, p).ok()?, &mut out).ok()?;
    Some(out)
}
pub fn hash_password(password: &str) -> String {
    let sale = casuali::<16>();
    let h = deriva(password, &sale, LOG_N, 8, 1).expect("parametri scrypt validi");
    format!("scrypt${LOG_N}$8$1${}${}", b64u(&sale), b64u(&h))
}
pub fn verifica_password(password: &str, salvato: &str) -> bool {
    let p: Vec<&str> = salvato.split('$').collect();
    let [ "scrypt", n, r, pp, sale, atteso ] = p[..] else { return false };
    let (Ok(n), Ok(r), Ok(pp), Some(sale), Some(atteso)) = (n.parse(), r.parse(), pp.parse(), da_b64u(sale), da_b64u(atteso)) else { return false };
    if n > 20 {
        return false;
    }
    deriva(password, &sale, n, r, pp).is_some_and(|h| bool::from(h[..].ct_eq(&atteso[..])))
}

// ---- time-based codes (TOTP, RFC 6238) ---------------------------------------------------------

pub const PASSO: i64 = 30;

pub fn hotp(segreto: &[u8], contatore: u64) -> u32 {
    let mut m = Hmac::<sha1::Sha1>::new_from_slice(segreto).expect("HMAC accetta ogni lunghezza");
    m.update(&contatore.to_be_bytes());
    let h = m.finalize().into_bytes();
    let o = (h[19] & 15) as usize;
    (u32::from_be_bytes([h[o], h[o + 1], h[o + 2], h[o + 3]]) & 0x7fff_ffff) % 1_000_000
}
/// Time step the code matches (30-second tolerance). `ultimo` is the last step
/// already used: the same code isn't valid twice.
pub fn verifica_totp(segreto: &[u8], codice: &str, adesso: i64, ultimo: i64) -> Option<i64> {
    let codice: String = codice.chars().filter(|c| !c.is_whitespace()).collect();
    if codice.len() != 6 {
        return None;
    }
    let ora = adesso / PASSO;
    (ora - 1..=ora + 1).filter(|t| *t > ultimo).find(|t| bool::from(format!("{:06}", hotp(segreto, *t as u64)).as_bytes().ct_eq(codice.as_bytes())))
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
mod prove {
    use super::*;
    #[test]
    fn cifratura_legata_al_contesto() {
        let k = Chiavi::nuove("una chiave di prova lunga almeno 32 caratteri").credenziali;
        let s = cifra(&k, b"segreto", "a:1");
        assert_eq!(decifra(&k, &s, "a:1").unwrap(), b"segreto");
        assert!(decifra(&k, &s, "a:2").is_err());
        let mut rotto = s.clone();
        *rotto.last_mut().unwrap() ^= 1;
        assert!(decifra(&k, &rotto, "a:1").is_err());
        assert!(decifra(&k, b"corto", "a:1").is_err());
    }
    #[test]
    fn password() {
        let h = hash_password("correct horse");
        assert!(verifica_password("correct horse", &h));
        assert!(!verifica_password("correct horsf", &h));
        assert!(!verifica_password("x", "scrypt$99$8$1$aa$bb"));
        assert!(!verifica_password("x", "altro"));
    }
    #[test]
    fn totp_rfc6238() {
        let s = b"12345678901234567890";
        assert_eq!(hotp(s, 59 / 30), 287082);
        assert_eq!(hotp(s, 1111111109 / 30), 81804);
        assert_eq!(verifica_totp(s, "287 082", 59, -1), Some(1));
        assert_eq!(verifica_totp(s, "287082", 59, 1), None, "un codice già usato non vale più");
        assert_eq!(verifica_totp(s, "287082", 59 + 90, -1), None);
        assert_eq!(base32(s), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
    }
}
