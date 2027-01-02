//! Passkeys (WebAuthn): you sign in with the device's fingerprint, face or PIN, without typing the password.
//! The server only keeps the public key. The signature is valid for this address, for a fresh challenge and only
//! once, so a site imitating Posta can't do anything with it. The device must verify who is using it: for
//! this reason a passkey alone is worth the two steps.
use crate::{
    api::{App, Ip, JsonBody},
    auth::{self, Me, OurPage, network_of, open},
    crypto,
    error::{AppError, Outcome},
    types::right_now,
};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    response::Response,
    routing::{delete, get, post},
};
use ring::signature::{ECDSA_P256_SHA256_ASN1, RSA_PKCS1_2048_8192_SHA256, UnparsedPublicKey, VerificationAlgorithm};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Mutex};

const LIFETIME: i64 = 5 * 60_000;
const ES256: i64 = -7;
const RS256: i64 = -257;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/auth/passkey/start", post(start_sign_in))
        .route("/auth/passkey/login", post(sign_in))
        .route("/auth/app/code", post(app_code))
        .route("/auth/app/token", post(enter_app))
        .route("/api/passkeys", get(listing).post(save))
        .route("/api/passkeys/start", post(start))
        .route("/api/passkeys/{id}", delete(remove))
}

// ---- challenges -----------------------------------------------------------------------------------------

/// Challenges are sealed and carry their own expiry: requesting them without signing in takes up no memory.
/// Only the ones already used are remembered, for as long as they'd still be valid.
#[derive(Default)]
pub struct Used(Mutex<HashMap<String, i64>>);
impl Used {
    pub fn consume(&self, challenge: &str, expires: i64) -> bool {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let now = right_now();
        m.retain(|_, t| *t > now);
        m.insert(challenge.into(), expires).is_none()
    }
}
fn challenge(a: &App, purpose: &str) -> String {
    crypto::b64u(&crypto::encrypt(a.c.db.challenges(), &(right_now() + LIFETIME).to_be_bytes(), purpose))
}
fn good_challenge(a: &App, purpose: &str, s: &str) -> bool {
    let Some(b) = crypto::from_b64u(s) else { return false };
    let expires =
        crypto::decrypt(a.c.db.challenges(), &b, purpose).ok().and_then(|b| b.try_into().ok()).map(i64::from_be_bytes);
    // Rewritten from scratch: two ways of writing the same challenge must not count twice.
    expires.is_some_and(|t| t > right_now() && a.passkey.consume(&crypto::b64u(&b), t))
}

// ---- device data -----------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct Client {
    #[serde(rename = "type")]
    kind: String,
    challenge: String,
    origin: String,
    #[serde(default, rename = "crossOrigin")]
    elsewhere: bool,
}
/// Checks what and for whom the browser signed; returns the fingerprint that goes into the signature.
fn client(a: &App, data: &[u8], kind: &str, purpose: &str) -> Option<Vec<u8>> {
    let c: Client = serde_json::from_slice(data).ok()?;
    let ok = c.kind == kind
        && !c.elsewhere
        && c.origin == a.c.cfg.base.origin().ascii_serialization()
        && good_challenge(a, purpose, &c.challenge);
    ok.then(|| crypto::sha256(data))
}
/// (counter, what follows). Only if it's for this site and the device verified who is using it.
fn authenticator_data<'a>(b: &'a [u8], site: &str) -> Option<(u8, u32, &'a [u8])> {
    const PRESENT_AND_VERIFIED: u8 = 1 | 4;
    let ok = b.len() >= 37
        && b[..32] == crypto::sha256(site.as_bytes())[..]
        && b[32] & PRESENT_AND_VERIFIED == PRESENT_AND_VERIFIED;
    ok.then(|| (b[32], u32::from_be_bytes([b[33], b[34], b[35], b[36]]), &b[37..]))
}
/// A piece of DER: (content, what follows).
fn der(b: &[u8], kind: u8) -> Option<(&[u8], &[u8])> {
    let (&t, &l) = (b.first()?, b.get(1)?);
    let (n, from) = if l < 0x80 {
        (l as usize, 2)
    } else {
        let k = (l & 0x7f) as usize;
        if !(1..=3).contains(&k) {
            return None;
        }
        (b.get(2..2 + k)?.iter().fold(0, |n, x| n << 8 | *x as usize), 2 + k)
    };
    (t == kind).then_some(())?;
    Some((b.get(from..from + n)?, &b[from + n..]))
}
/// The key as ring wants it, from the one the browser gives (SPKI). Only P-256 and RSA.
fn public_key(spki: &[u8], alg: i64) -> Option<Vec<u8>> {
    const EC: &[u8] = &[
        0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01,
        0x07,
    ];
    const RSA: &[u8] = &[0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
    let (everything, after) = der(spki, 0x30)?;
    let (kind, rest) = der(everything, 0x30)?;
    let (bit, end) = der(rest, 0x03)?;
    let (0, k) = (*bit.first()?, &bit[1..]) else { return None };
    let right = match alg {
        ES256 => kind == EC && k.len() == 65 && k[0] == 4,
        RS256 => kind.starts_with(RSA) && k.len() >= 256,
        _ => false,
    };
    (right && after.is_empty() && end.is_empty()).then(|| k.to_vec())
}

/// Passkeys are valid for a name, never for an IP address.
pub fn site(a: &App) -> Option<String> {
    match a.c.cfg.base.host()? {
        url::Host::Domain(d) => Some(d.into()),
        _ => None,
    }
}
fn site_or_error(a: &App) -> Outcome<String> {
    site(a).ok_or_else(|| {
        AppError::Data(tr!("Le passkey funzionano solo con un nome di dominio, non con un indirizzo IP"))
    })
}

// ---- management ------------------------------------------------------------------------------------------------

async fn listing(State(a): State<App>, me: Me) -> Outcome<Json<Value>> {
    Ok(Json(json!({"available": site(&a).is_some(), "passkeys": a.c.db.passkey(&me.u.id)?})))
}
#[derive(Deserialize)]
struct Password {
    #[serde(default)]
    password: String,
    #[serde(default)]
    code: String,
}
async fn start(State(a): State<App>, me: Me, JsonBody(d): JsonBody<Password>) -> Outcome<Json<Value>> {
    let site = site_or_error(&a)?;
    let already = a.c.db.passkey(&me.u.id)?;
    if already.len() >= 20 {
        return Err(AppError::Data(tr!("Al massimo 20 passkey")));
    }
    auth::confirm(&a, &me, d.password).await?;
    // A passkey alone is worth the two steps: creating one takes both.
    if me.u.totp {
        auth::confirm_code(&a, &me, &d.code)?
    }
    Ok(Json(json!({
        "challenge": challenge(&a, &format!("passkey-nuova:{}", me.u.id)),
        "rpId": site,
        "userId": crypto::b64u(me.u.id.as_bytes()),
        "userName": me.u.username,
        "exclude": already.iter().map(|p| &p["id"]).collect::<Vec<_>>(),
    })))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct New {
    name: String,
    id: String,
    client_data: String,
    authenticator_data: String,
    public_key: String,
    alg: i64,
}
async fn save(State(a): State<App>, me: Me, JsonBody(d): JsonBody<New>) -> Outcome<Json<Value>> {
    let site = site_or_error(&a)?;
    let name = d.name.trim();
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
        return Err(AppError::Data(tr!("Dai un nome alla passkey")));
    }
    let k = (|| {
        let [id, data, auth, spki] =
            [&d.id, &d.client_data, &d.authenticator_data, &d.public_key].map(|s| crypto::from_b64u(s));
        let (id, auth) = (id?, auth?);
        client(&a, &data?, "webauthn.create", &format!("passkey-nuova:{}", me.u.id))?;
        let (marks, counter, rest) = authenticator_data(&auth, &site)?;
        // After the model identifier (16 bytes) comes the credential just created: it must be this one.
        let n = u16::from_be_bytes(rest.get(16..18)?.try_into().ok()?) as usize;
        (marks & 0x40 != 0 && (1..=1023).contains(&id.len()) && rest.get(18..18 + n)? == &id[..]).then_some(())?;
        Some((crypto::b64u(&id), public_key(&spki?, d.alg)?, counter))
    })();
    let Some((id, k, counter)) = k else {
        return Err(AppError::Data(tr!("La passkey non è valida o ci è voluto troppo: riprova")));
    };
    if !a.c.db.new_passkey(&me.u.id, &id, name, d.alg, &k, counter)? {
        return Err(AppError::Code(409, tr!("Questa passkey c'è già")));
    }
    me.mark(&a, "passkey-added", name);
    listing(State(a), me).await
}
async fn remove(State(a): State<App>, me: Me, Path(id): Path<String>) -> Outcome<Json<Value>> {
    if !a.c.db.remove_passkey(&me.u.id, &id)? {
        return Err(AppError::Missing(tr!("Passkey non trovata")));
    }
    me.mark(&a, "passkey-removed", "");
    listing(State(a), me).await
}

// ---- sign-in ----------------------------------------------------------------------------------------------------

async fn start_sign_in(State(a): State<App>, _: OurPage) -> Outcome<Json<Value>> {
    Ok(Json(json!({"challenge": challenge(&a, "passkey-accesso"), "rpId": site_or_error(&a)?})))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Attempt {
    id: String,
    client_data: String,
    authenticator_data: String,
    signature: String,
    #[serde(default)]
    user_handle: Option<String>,
}
async fn sign_in(
    State(a): State<App>,
    _: OurPage,
    Ip(ip): Ip,
    h: HeaderMap,
    JsonBody(d): JsonBody<Attempt>,
) -> Outcome<Response> {
    let site = site_or_error(&a)?;
    let k = format!("ip:{}", network_of(&ip));
    a.limits.attempt(&[(&k, 30)])?;
    let user = (|| {
        let [id, data, auth, signature] =
            [&d.id, &d.client_data, &d.authenticator_data, &d.signature].map(|s| crypto::from_b64u(s));
        let auth = auth?;
        let id = crypto::b64u(&id?);
        let (user, alg, key, before) = a.c.db.passkey_key(&id).ok()??;
        let (_, counter, _) = authenticator_data(&auth, &site)?;
        let mut m = auth.clone();
        m.extend(client(&a, &data?, "webauthn.get", "passkey-accesso")?);
        let v: &'static dyn VerificationAlgorithm = match alg {
            ES256 => &ECDSA_P256_SHA256_ASN1,
            RS256 => &RSA_PKCS1_2048_8192_SHA256,
            _ => return None,
        };
        UnparsedPublicKey::new(v, &key).verify(&m, &signature?).ok()?;
        if let Some(u) = &d.user_handle
            && crypto::from_b64u(u)? != user.as_bytes()
        {
            return None;
        }
        // A counter that doesn't advance means the key was copied. Synced ones stay at zero.
        if (before > 0 || counter > 0) && counter <= before {
            tracing::warn!("passkey con il contatore fermo: rifiutata");
            return None;
        }
        a.c.db.used_passkey(&id, counter).ok()?.then_some(user)
    })();
    let Some(u) = user else {
        return Err(AppError::Code(401, tr!("Passkey non riconosciuta. Entra con la password.")));
    };
    a.limits.give_back(&[(&k, 30)]);
    let r = open(&a, &u, &h, &ip, json!({"ok": true}))?;
    auth::mark(&a, &u, "passkey-login", &ip, &auth::user_agent(&h), "");
    Ok(r)
}

// ---- app ----------------------------------------------------------------------------------------------------------
// Passkeys live in the browser: the phone app opens it, the user signs in there and confirms, and the app gets a code
// valid for two minutes and only once. The secret the fingerprint came from is needed too (PKCE): another app
// intercepting the code wouldn't know what to do with it.

const CODE_LIFETIME: i64 = 2 * 60_000;
#[derive(Deserialize)]
struct Connect {
    challenge: String,
}
async fn app_code(State(a): State<App>, me: Me, JsonBody(d): JsonBody<Connect>) -> Outcome<Json<Value>> {
    if crypto::from_b64u(&d.challenge).is_none_or(|b| b.len() != 32) {
        return Err(AppError::Data(tr!("La richiesta dell'app non è valida: riprova dall'app")));
    }
    let data = json!([right_now() + CODE_LIFETIME, me.u.id, me.session, d.challenge]).to_string();
    Ok(Json(json!({"code": crypto::b64u(&crypto::encrypt(a.c.db.challenges(), data.as_bytes(), "app-codice"))})))
}
#[derive(Deserialize)]
struct Callback {
    code: String,
    verifier: String,
}
async fn enter_app(
    State(a): State<App>,
    _: OurPage,
    Ip(ip): Ip,
    h: HeaderMap,
    JsonBody(d): JsonBody<Callback>,
) -> Outcome<Response> {
    let k = format!("ip:{}", network_of(&ip));
    a.limits.attempt(&[(&k, 30)])?;
    let user = (|| {
        let b = crypto::from_b64u(&d.code)?;
        let (expires, user, session, fingerprint): (i64, String, String, String) =
            serde_json::from_slice(&crypto::decrypt(a.c.db.challenges(), &b, "app-codice").ok()?).ok()?;
        // The secret first: whoever doesn't know it must not be able to burn someone else's code.
        (expires > right_now() && crypto::from_b64u(&fingerprint)? == crypto::sha256(d.verifier.as_bytes()))
            .then_some(())?;
        // If whoever requested it was disconnected meanwhile (or changed password) the code is no longer valid.
        a.c.db.sessions(&user).ok()?.iter().any(|s| s["id"] == session.as_str()).then_some(())?;
        a.passkey.consume(&crypto::b64u(&b), expires).then_some(user)
    })();
    let Some(u) = user else { return Err(AppError::Code(401, tr!("Il collegamento dell'app è scaduto: riprova"))) };
    a.limits.give_back(&[(&k, 30)]);
    let r = open(&a, &u, &h, &ip, json!({"ok": true}))?;
    auth::mark(&a, &u, "app-login", &ip, &auth::user_agent(&h), "");
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crooked_data() {
        assert!(der(&[0x30, 0x02, 1, 2, 9], 0x30).is_some_and(|x| x == (&[1u8, 2][..], &[9u8][..])));
        for b in [&[][..], &[0x30], &[0x30, 5, 1], &[0x30, 0x84, 0xff, 0xff, 0xff, 0xff], &[0x30, 0x80], &[0x31, 0]] {
            assert!(der(b, 0x30).is_none(), "{b:?}")
        }
        assert!(public_key(&[0x30, 0], ES256).is_none() && authenticator_data(&[0; 36], "x").is_none());
        let mut b = crypto::sha256(b"posta.example");
        b.extend([5, 0, 0, 0, 7]);
        assert_eq!(authenticator_data(&b, "posta.example").map(|x| x.1), Some(7));
        assert!(authenticator_data(&b, "altro.example").is_none());
        // Present, but without fingerprint or PIN: not enough.
        b[32] = 1;
        assert!(authenticator_data(&b, "posta.example").is_none());
    }
}
