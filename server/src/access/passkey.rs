//! Passkeys (WebAuthn): you sign in with the device's fingerprint, face or PIN, without typing the password.
//! The server only keeps the public key. The signature is valid for this address, for a fresh challenge and only
//! once, so a site imitating Posta can't do anything with it. The device must verify who is using it: for
//! this reason a passkey alone is worth the two steps.
use crate::{auth::{self, Io, Nostra, apri, rete_di}, api::{App, Corpo, Ip}, crypto, error::{Errore, Esito}, types::adesso};
use axum::{Json, Router, extract::{Path, State}, http::HeaderMap, response::Response, routing::{delete, get, post}};
use ring::signature::{ECDSA_P256_SHA256_ASN1, RSA_PKCS1_2048_8192_SHA256, UnparsedPublicKey, VerificationAlgorithm};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Mutex};

const DURATA: i64 = 5 * 60_000;
const ES256: i64 = -7;
const RS256: i64 = -257;

pub fn rotte() -> Router<App> {
    Router::new().route("/auth/passkey/start", post(inizia_accesso)).route("/auth/passkey/login", post(entra))
        .route("/auth/app/code", post(codice_app)).route("/auth/app/token", post(entra_app))
        .route("/api/passkeys", get(elenco).post(salva)).route("/api/passkeys/start", post(inizia)).route("/api/passkeys/{id}", delete(togli))
}

// ---- sfide ----------------------------------------------------------------------------------------------

/// Challenges are sealed and carry their own expiry: requesting them without signing in takes up no memory.
/// Only the ones already used are remembered, for as long as they'd still be valid.
#[derive(Default)]
pub struct Usate(Mutex<HashMap<String, i64>>);
impl Usate {
    fn consuma(&self, sfida: &str, scade: i64) -> bool {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let ora = adesso();
        m.retain(|_, t| *t > ora);
        m.insert(sfida.into(), scade).is_none()
    }
}
fn sfida(a: &App, scopo: &str) -> String { crypto::b64u(&crypto::cifra(a.c.db.sfide(), &(adesso() + DURATA).to_be_bytes(), scopo)) }
fn sfida_buona(a: &App, scopo: &str, s: &str) -> bool {
    let Some(b) = crypto::da_b64u(s) else { return false };
    let scade = crypto::decifra(a.c.db.sfide(), &b, scopo).ok().and_then(|b| b.try_into().ok()).map(i64::from_be_bytes);
    // Rewritten from scratch: two ways of writing the same challenge must not count twice.
    scade.is_some_and(|t| t > adesso() && a.passkey.consuma(&crypto::b64u(&b), t))
}

// ---- device data -----------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct Cliente { #[serde(rename = "type")] tipo: String, challenge: String, origin: String, #[serde(default, rename = "crossOrigin")] altrove: bool }
/// Checks what and for whom the browser signed; returns the fingerprint that goes into the signature.
fn cliente(a: &App, dati: &[u8], tipo: &str, scopo: &str) -> Option<Vec<u8>> {
    let c: Cliente = serde_json::from_slice(dati).ok()?;
    let ok = c.tipo == tipo && !c.altrove && c.origin == a.c.cfg.base.origin().ascii_serialization() && sfida_buona(a, scopo, &c.challenge);
    ok.then(|| crypto::sha256(dati))
}
/// (counter, what follows). Only if it's for this site and the device verified who is using it.
fn autenticatore<'a>(b: &'a [u8], sito: &str) -> Option<(u8, u32, &'a [u8])> {
    const PRESENTE_E_VERIFICATO: u8 = 1 | 4;
    let ok = b.len() >= 37 && b[..32] == crypto::sha256(sito.as_bytes())[..] && b[32] & PRESENTE_E_VERIFICATO == PRESENTE_E_VERIFICATO;
    ok.then(|| (b[32], u32::from_be_bytes([b[33], b[34], b[35], b[36]]), &b[37..]))
}
/// A piece of DER: (content, what follows).
fn der(b: &[u8], tipo: u8) -> Option<(&[u8], &[u8])> {
    let (&t, &l) = (b.first()?, b.get(1)?);
    let (n, da) = if l < 0x80 { (l as usize, 2) } else { let k = (l & 0x7f) as usize; if !(1..=3).contains(&k) { return None } (b.get(2..2 + k)?.iter().fold(0, |n, x| n << 8 | *x as usize), 2 + k) };
    (t == tipo).then_some(())?;
    Some((b.get(da..da + n)?, &b[da + n..]))
}
/// The key as ring wants it, from the one the browser gives (SPKI). Only P-256 and RSA.
fn chiave_pubblica(spki: &[u8], alg: i64) -> Option<Vec<u8>> {
    const EC: &[u8] = &[0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
    const RSA: &[u8] = &[0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
    let (tutto, dopo) = der(spki, 0x30)?;
    let (tipo, resto) = der(tutto, 0x30)?;
    let (bit, fine) = der(resto, 0x03)?;
    let (0, k) = (*bit.first()?, &bit[1..]) else { return None };
    let giusta = match alg { ES256 => tipo == EC && k.len() == 65 && k[0] == 4, RS256 => tipo.starts_with(RSA) && k.len() >= 256, _ => false };
    (giusta && dopo.is_empty() && fine.is_empty()).then(|| k.to_vec())
}

/// Passkeys are valid for a name, never for an IP address.
pub fn sito(a: &App) -> Option<String> { match a.c.cfg.base.host()? { url::Host::Domain(d) => Some(d.into()), _ => None } }
fn sito_o_errore(a: &App) -> Esito<String> { sito(a).ok_or_else(|| Errore::Dati(tr!("Le passkey funzionano solo con un nome di dominio, non con un indirizzo IP"))) }

// ---- gestione --------------------------------------------------------------------------------------------------

async fn elenco(State(a): State<App>, io: Io) -> Esito<Json<Value>> { Ok(Json(json!({"available": sito(&a).is_some(), "passkeys": a.c.db.passkey(&io.u.id)?}))) }
#[derive(Deserialize)]
struct Password { #[serde(default)] password: String, #[serde(default)] code: String }
async fn inizia(State(a): State<App>, io: Io, Corpo(d): Corpo<Password>) -> Esito<Json<Value>> {
    let sito = sito_o_errore(&a)?;
    let gia = a.c.db.passkey(&io.u.id)?;
    if gia.len() >= 20 { return Err(Errore::Dati(tr!("Al massimo 20 passkey"))) }
    auth::conferma(&a, &io, d.password).await?;
    // A passkey alone is worth the two steps: creating one takes both.
    if io.u.totp { auth::conferma_codice(&a, &io, &d.code)? }
    Ok(Json(json!({"challenge": sfida(&a, &format!("passkey-nuova:{}", io.u.id)), "rpId": sito, "userId": crypto::b64u(io.u.id.as_bytes()), "userName": io.u.username, "exclude": gia.iter().map(|p| &p["id"]).collect::<Vec<_>>()})))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Nuova { name: String, id: String, client_data: String, authenticator_data: String, public_key: String, alg: i64 }
async fn salva(State(a): State<App>, io: Io, Corpo(d): Corpo<Nuova>) -> Esito<Json<Value>> {
    let sito = sito_o_errore(&a)?;
    let nome = d.name.trim();
    if nome.is_empty() || nome.chars().count() > 60 || nome.chars().any(char::is_control) { return Err(Errore::Dati(tr!("Dai un nome alla passkey"))) }
    let k = (|| {
        let [id, dati, auth, spki] = [&d.id, &d.client_data, &d.authenticator_data, &d.public_key].map(|s| crypto::da_b64u(s));
        let (id, auth) = (id?, auth?);
        cliente(&a, &dati?, "webauthn.create", &format!("passkey-nuova:{}", io.u.id))?;
        let (segni, contatore, resto) = autenticatore(&auth, &sito)?;
        // After the model identifier (16 bytes) comes the credential just created: it must be this one.
        let n = u16::from_be_bytes(resto.get(16..18)?.try_into().ok()?) as usize;
        (segni & 0x40 != 0 && (1..=1023).contains(&id.len()) && resto.get(18..18 + n)? == &id[..]).then_some(())?;
        Some((crypto::b64u(&id), chiave_pubblica(&spki?, d.alg)?, contatore))
    })();
    let Some((id, k, contatore)) = k else { return Err(Errore::Dati(tr!("La passkey non è valida o ci è voluto troppo: riprova"))) };
    if !a.c.db.nuova_passkey(&io.u.id, &id, nome, d.alg, &k, contatore)? { return Err(Errore::Codice(409, tr!("Questa passkey c'è già"))) }
    io.segna(&a, "passkey-added", nome);
    elenco(State(a), io).await
}
async fn togli(State(a): State<App>, io: Io, Path(id): Path<String>) -> Esito<Json<Value>> {
    if !a.c.db.togli_passkey(&io.u.id, &id)? { return Err(Errore::Assente(tr!("Passkey non trovata"))) }
    io.segna(&a, "passkey-removed", "");
    elenco(State(a), io).await
}

// ---- accesso ----------------------------------------------------------------------------------------------------

async fn inizia_accesso(State(a): State<App>, _: Nostra) -> Esito<Json<Value>> { Ok(Json(json!({"challenge": sfida(&a, "passkey-accesso"), "rpId": sito_o_errore(&a)?}))) }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Prova { id: String, client_data: String, authenticator_data: String, signature: String, #[serde(default)] user_handle: Option<String> }
async fn entra(State(a): State<App>, _: Nostra, Ip(ip): Ip, h: HeaderMap, Corpo(d): Corpo<Prova>) -> Esito<Response> {
    let sito = sito_o_errore(&a)?;
    let k = format!("ip:{}", rete_di(&ip));
    a.limiti.prova(&[(&k, 30)])?;
    let utente = (|| {
        let [id, dati, auth, firma] = [&d.id, &d.client_data, &d.authenticator_data, &d.signature].map(|s| crypto::da_b64u(s));
        let auth = auth?;
        let id = crypto::b64u(&id?);
        let (utente, alg, chiave, prima) = a.c.db.chiave_passkey(&id).ok()??;
        let (_, contatore, _) = autenticatore(&auth, &sito)?;
        let mut m = auth.clone();
        m.extend(cliente(&a, &dati?, "webauthn.get", "passkey-accesso")?);
        let v: &'static dyn VerificationAlgorithm = match alg { ES256 => &ECDSA_P256_SHA256_ASN1, RS256 => &RSA_PKCS1_2048_8192_SHA256, _ => return None };
        UnparsedPublicKey::new(v, &chiave).verify(&m, &firma?).ok()?;
        if let Some(u) = &d.user_handle && crypto::da_b64u(u)? != utente.as_bytes() { return None }
        // A counter that doesn't advance means the key was copied. Synced ones stay at zero.
        if (prima > 0 || contatore > 0) && contatore <= prima { tracing::warn!("passkey con il contatore fermo: rifiutata"); return None }
        a.c.db.passkey_usata(&id, contatore).ok()?.then_some(utente)
    })();
    let Some(u) = utente else { return Err(Errore::Codice(401, tr!("Passkey non riconosciuta. Entra con la password."))) };
    a.limiti.rendi(&[(&k, 30)]);
    let r = apri(&a, &u, &h, &ip, json!({"ok": true}))?;
    auth::segna(&a, &u, "passkey-login", &ip, &auth::agente(&h), "");
    Ok(r)
}

// ---- app ----------------------------------------------------------------------------------------------------------
// Passkeys live in the browser: the phone app opens it, the user signs in there and confirms, and the app gets a code
// valid for two minutes and only once. The secret the fingerprint came from is needed too (PKCE): another app
// intercepting the code wouldn't know what to do with it.

const DURATA_CODICE: i64 = 2 * 60_000;
#[derive(Deserialize)]
struct Collega { challenge: String }
async fn codice_app(State(a): State<App>, io: Io, Corpo(d): Corpo<Collega>) -> Esito<Json<Value>> {
    if crypto::da_b64u(&d.challenge).is_none_or(|b| b.len() != 32) { return Err(Errore::Dati(tr!("La richiesta dell'app non è valida: riprova dall'app"))) }
    let dati = json!([adesso() + DURATA_CODICE, io.u.id, io.sessione, d.challenge]).to_string();
    Ok(Json(json!({"code": crypto::b64u(&crypto::cifra(a.c.db.sfide(), dati.as_bytes(), "app-codice"))})))
}
#[derive(Deserialize)]
struct Ritorno { code: String, verifier: String }
async fn entra_app(State(a): State<App>, _: Nostra, Ip(ip): Ip, h: HeaderMap, Corpo(d): Corpo<Ritorno>) -> Esito<Response> {
    let k = format!("ip:{}", rete_di(&ip));
    a.limiti.prova(&[(&k, 30)])?;
    let utente = (|| {
        let b = crypto::da_b64u(&d.code)?;
        let (scade, utente, sessione, impronta): (i64, String, String, String) = serde_json::from_slice(&crypto::decifra(a.c.db.sfide(), &b, "app-codice").ok()?).ok()?;
        // The secret first: whoever doesn't know it must not be able to burn someone else's code.
        (scade > adesso() && crypto::da_b64u(&impronta)? == crypto::sha256(d.verifier.as_bytes())).then_some(())?;
        // If whoever requested it was disconnected meanwhile (or changed password) the code is no longer valid.
        a.c.db.sessioni(&utente).ok()?.iter().any(|s| s["id"] == sessione.as_str()).then_some(())?;
        a.passkey.consuma(&crypto::b64u(&b), scade).then_some(utente)
    })();
    let Some(u) = utente else { return Err(Errore::Codice(401, tr!("Il collegamento dell'app è scaduto: riprova"))) };
    a.limiti.rendi(&[(&k, 30)]);
    let r = apri(&a, &u, &h, &ip, json!({"ok": true}))?;
    auth::segna(&a, &u, "app-login", &ip, &auth::agente(&h), "");
    Ok(r)
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn dati_storti() {
        assert!(der(&[0x30, 0x02, 1, 2, 9], 0x30).is_some_and(|x| x == (&[1u8, 2][..], &[9u8][..])));
        for b in [&[][..], &[0x30], &[0x30, 5, 1], &[0x30, 0x84, 0xff, 0xff, 0xff, 0xff], &[0x30, 0x80], &[0x31, 0]] { assert!(der(b, 0x30).is_none(), "{b:?}") }
        assert!(chiave_pubblica(&[0x30, 0], ES256).is_none() && autenticatore(&[0; 36], "x").is_none());
        let mut b = crypto::sha256(b"posta.example");
        b.extend([5, 0, 0, 0, 7]);
        assert_eq!(autenticatore(&b, "posta.example").map(|x| x.1), Some(7));
        assert!(autenticatore(&b, "altro.example").is_none());
        // Present, but without fingerprint or PIN: not enough.
        b[32] = 1;
        assert!(autenticatore(&b, "posta.example").is_none());
    }
}
