//! Accesso: password, doppio fattore, sessioni revocabili, limiti ai tentativi.
use crate::{api::{App, Corpo, Ip}, cifra, config::Registrazione, db::{DURATA_SESSIONE, Utente}, errore::{Errore, Esito}};
use axum::{Json, Router, extract::{FromRequestParts, Path, State}, http::{HeaderMap, Method, StatusCode, header, request::Parts}, response::{IntoResponse, Redirect, Response}, routing::{delete, get, post, put}};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Mutex, time::{Duration, Instant}};

pub fn rotte() -> Router<App> {
    Router::new()
        .route("/auth/methods", get(metodi)).route("/auth/password/login", post(entra)).route("/auth/password/register", post(registra)).route("/auth/logout", post(esci)).route("/auth/dev-login", get(sviluppo))
        .route("/api/password", put(cambia_password)).route("/api/2fa", get(stato_2fa)).route("/api/2fa/setup", post(prepara_2fa)).route("/api/2fa/enable", post(attiva_2fa)).route("/api/2fa/disable", post(disattiva_2fa))
        .route("/api/sessions", get(sessioni)).route("/api/sessions/{id}", delete(chiudi_sessione)).route("/api/sessions/revoke-others", post(chiudi_altre))
}

// ---- limiti ---------------------------------------------------------------------------------------

/// Conta i tentativi falliti per chiave in una finestra di tempo.
#[derive(Default)]
pub struct Limiti(Mutex<HashMap<String, (u32, Instant)>>);
const FINESTRA: Duration = Duration::from_secs(15 * 60);
impl Limiti {
    /// Conta il tentativo PRIMA di verificarlo: mille richieste insieme non devono passare tutte
    /// mentre la prima sta ancora calcolando. Se una chiave è al massimo non si conta nulla.
    pub fn prova(&self, chiavi: &[(&str, u32)]) -> Esito<()> {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if m.len() > 20_000 { m.retain(|_, v| v.1.elapsed() < FINESTRA) }
        if chiavi.iter().any(|(k, max)| m.get(*k).is_some_and(|(n, t)| n >= max && t.elapsed() < FINESTRA)) { return Err(Errore::Codice(429, "Troppi tentativi falliti. Riprova fra qualche minuto.".into())) }
        for (k, _) in chiavi {
            let v = m.entry(k.to_string()).or_insert((0, Instant::now()));
            if v.1.elapsed() >= FINESTRA { *v = (0, Instant::now()) }
            v.0 += 1;
        }
        Ok(())
    }
    /// Il tentativo era giusto: non conta.
    pub fn rendi(&self, chiavi: &[(&str, u32)]) {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        for (k, _) in chiavi { if let Some(v) = m.get_mut(*k) { v.0 = v.0.saturating_sub(1); if v.0 == 0 { m.remove(*k); } } }
    }
}
/// Chi ha un collegamento IPv6 dispone di miliardi di indirizzi: conta la rete (/64).
pub fn rete_di(ip: &str) -> String {
    match ip.parse() { Ok(std::net::IpAddr::V6(a)) if a.to_ipv4_mapped().is_none() => a.segments()[..4].iter().map(|s| format!("{s:x}:")).collect(), _ => ip.into() }
}

/// scrypt usa 64 MB per volta: al massimo due calcoli insieme, fuori dai fili che servono le richieste.
async fn lento<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Esito<T> {
    static POSTI: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let _p = POSTI.acquire().await;
    tokio::task::spawn_blocking(f).await.map_err(|e| Errore::Interno(e.to_string()))
}
async fn password_giusta(password: String, hash: Option<String>) -> Esito<bool> {
    // Anche per un utente che non esiste si fa lo stesso lavoro: i tempi non rivelano nulla.
    static FINTO: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| cifra::hash_password("nessuno"));
    lento(move || { let ok = cifra::verifica_password(&password, hash.as_deref().unwrap_or(&FINTO)); ok && hash.is_some() }).await
}
fn nome_utente(s: &str) -> Option<String> {
    let s = s.trim().to_lowercase();
    ((2..=64).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"._@-".contains(&c))).then_some(s)
}
fn password_nuova(s: &str) -> Esito<()> {
    if s.chars().count() < 12 { return Err(Errore::Dati("La password deve avere almeno 12 caratteri".into())) }
    if s.len() > 1000 { return Err(Errore::Dati("La password è troppo lunga".into())) }
    Ok(())
}

// ---- sessione --------------------------------------------------------------------------------------

fn nome_cookie(a: &App) -> &'static str { if a.c.cfg.base.scheme() == "https" { "__Host-posta" } else { "posta" } }
fn cookie(a: &App, v: &str, durata: i64) -> String {
    let s = if a.c.cfg.base.scheme() == "https" { "; Secure" } else { "" };
    format!("{}={v}; Path=/; HttpOnly; SameSite=Lax; Max-Age={durata}{s}", nome_cookie(a))
}
fn gettone(a: &App, h: &HeaderMap) -> Option<String> {
    let n = nome_cookie(a);
    h.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).filter_map(|c| c.trim().split_once('=')).find(|c| c.0 == n).map(|c| c.1.to_string())
}
pub fn da_cookie(a: &App, h: &HeaderMap, ip: &str) -> Esito<Option<(String, Utente)>> {
    let Some(g) = gettone(a, h) else { return Ok(None) };
    Ok(a.c.db.sessione(&g, ip)?.map(|(s, u, _)| (s, u)))
}
/// Le richieste che cambiano qualcosa devono portare un'intestazione che un altro sito non può aggiungere.
fn anti_csrf(p: &Method, h: &HeaderMap) -> Esito<()> {
    if [Method::GET, Method::HEAD, Method::OPTIONS].contains(p) || h.get("x-posta").is_some_and(|v| v == "1") { return Ok(()) }
    Err(Errore::Codice(403, "Richiesta rifiutata: manca l'intestazione di sicurezza".into()))
}
/// Chi fa la richiesta.
pub struct Io { pub u: Utente, pub sessione: String }
impl FromRequestParts<App> for Io {
    type Rejection = Errore;
    async fn from_request_parts(p: &mut Parts, a: &App) -> Esito<Self> {
        let Ip(ip) = Ip::from_request_parts(p, a).await?;
        let (sessione, u) = da_cookie(a, &p.headers, &ip)?.ok_or_else(|| Errore::Codice(401, "Accesso non effettuato".into()))?;
        anti_csrf(&p.method, &p.headers)?;
        Ok(Io { u, sessione })
    }
}
/// Richieste senza accesso che comunque cambiano qualcosa.
pub struct Nostra;
impl FromRequestParts<App> for Nostra {
    type Rejection = Errore;
    async fn from_request_parts(p: &mut Parts, _: &App) -> Esito<Self> { anti_csrf(&p.method, &p.headers).map(|_| Nostra) }
}
pub fn apri(a: &App, id: &str, h: &HeaderMap, ip: &str, corpo: Value) -> Esito<Response> {
    let ag = h.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
    let g = a.c.db.apri_sessione(id, ag, ip)?;
    Ok(([(header::SET_COOKIE, cookie(a, &g, DURATA_SESSIONE / 1000))], Json(corpo)).into_response())
}
fn registrazione_aperta(a: &App) -> Esito<bool> {
    Ok(match a.c.cfg.registrazione { Registrazione::Aperta => true, Registrazione::Primo => a.c.db.quanti_utenti()? == 0, Registrazione::Chiusa => false })
}

// ---- rotte -------------------------------------------------------------------------------------------

async fn metodi(State(a): State<App>) -> Esito<Json<Value>> {
    let r = registrazione_aperta(&a)?;
    Ok(Json(json!({"password": true, "registration": r, "registrationCode": r && a.codice_avvio.is_some(), "passkey": crate::passkey::sito(&a).is_some() && a.c.db.ci_sono_passkey()?, "oidc": null, "dev": a.c.cfg.sviluppo})))
}
#[derive(Deserialize)]
struct Credenziali { username: String, password: String, #[serde(default)] code: String }

async fn entra(State(a): State<App>, _: Nostra, Ip(ip): Ip, h: HeaderMap, Corpo(c): Corpo<Credenziali>) -> Esito<Response> {
    let nome = nome_utente(&c.username);
    let n = nome.clone().unwrap_or_else(|| cifra::sha256_hex(c.username.as_bytes()));
    let sbagliato = |m: &str| Errore::Codice(401, m.into());
    let r = rete_di(&ip);
    let (ki, kui, ku) = (format!("ip:{r}"), format!("ui:{r}:{n}"), format!("u:{n}"));
    // Il limite stretto vale per nome e indirizzo insieme. Quello per solo nome ferma chi attacca da molti
    // indirizzi, ma non chiude fuori il proprietario: da dove è già entrato non vale.
    let mut chiavi = vec![(ki.as_str(), 30), (kui.as_str(), 10)];
    if !a.c.db.indirizzo_noto(&n, &ip)? { chiavi.push((&ku, 100)) }
    a.limiti.prova(&chiavi)?;
    let trovato = match &nome { Some(n) => a.c.db.utente_per_nome(n)?, None => None };
    let (id, hash) = trovato.map_or((None, None), |(i, h)| (Some(i), h));
    if c.password.len() > 1000 || !password_giusta(c.password, hash).await? { return Err(sbagliato("Nome utente o password errati")) }
    let u = a.c.db.utente(&id.unwrap_or_default())?.ok_or_else(|| Errore::Codice(401, "Nome utente o password errati".into()))?;
    if u.totp {
        if c.code.trim().is_empty() { a.limiti.rendi(&chiavi); return Ok((StatusCode::UNAUTHORIZED, Json(json!({"error": "Serve il codice di verifica", "totpRequired": true}))).into_response()) }
        // Qui la password è già giusta: chi l'ha rubata ha pochissimi tentativi, da qualunque indirizzo.
        let kc = format!("codice:{}", u.id);
        a.limiti.prova(&[(&kc, 10)])?;
        if codice_giusto(&a, &u.id, &c.code, true)? { a.limiti.rendi(&[(&kc, 10)]) } else {
            return Ok((StatusCode::UNAUTHORIZED, Json(json!({"error": "Codice di verifica errato o già usato", "totpRequired": true}))).into_response());
        }
    }
    a.limiti.rendi(&chiavi);
    apri(&a, &u.id, &h, &ip, json!({"ok": true}))
}
/// Codice dell'app oppure, se ammesso, uno dei codici di recupero (vale una volta sola).
fn codice_giusto(a: &App, id: &str, codice: &str, recupero: bool) -> Esito<bool> {
    let Some((s, ultimo)) = a.c.db.totp(id)? else { return Ok(false) };
    if let Some(p) = cifra::verifica_totp(&s, codice, crate::tipi::adesso() / 1000, ultimo) { return a.c.db.usa_totp(id, p) }
    if !recupero { return Ok(false) }
    let n: String = codice.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    Ok(n.len() == 16 && a.c.db.usa_recupero(id, &cifra::sha256(n.as_bytes()))?)
}
async fn registra(State(a): State<App>, _: Nostra, Ip(ip): Ip, h: HeaderMap, Corpo(c): Corpo<Credenziali>) -> Esito<Response> {
    let chiusa = || Errore::Codice(403, "La registrazione è chiusa".into());
    if !registrazione_aperta(&a)? { return Err(chiusa()) }
    a.limiti.prova(&[(&format!("reg:{}", rete_di(&ip)), 10)])?;
    if a.codice_avvio.as_ref().is_some_and(|x| cifra::sha256(x.as_bytes()) != cifra::sha256(c.code.trim().as_bytes())) {
        return Err(Errore::Codice(403, "Codice di avvio errato: è scritto nel registro del server".into()));
    }
    let nome = nome_utente(&c.username).ok_or_else(|| Errore::Dati("Il nome utente può avere da 2 a 64 lettere senza accenti, numeri e . _ @ -".into()))?;
    password_nuova(&c.password)?;
    let hash = lento(move || cifra::hash_password(&c.password)).await?;
    // Di nuovo dopo il calcolo lento: due primi utenti insieme non devono passare entrambi.
    let _solo_uno = a.registrazione.lock().await;
    if !registrazione_aperta(&a)? { return Err(chiusa()) }
    let id = a.c.db.crea_utente(&nome, Some(&hash))?.ok_or_else(|| Errore::Codice(409, "Questo nome utente è già preso".into()))?;
    apri(&a, &id, &h, &ip, json!({"ok": true}))
}
async fn esci(State(a): State<App>, _: Nostra, Ip(ip): Ip, h: HeaderMap) -> Esito<Response> {
    if let Some((s, u)) = da_cookie(&a, &h, &ip)? { a.c.db.chiudi_sessione(&u.id, &s)?; a.c.stacca(&u.id, |x| x == s) }
    Ok(([(header::SET_COOKIE, cookie(&a, "", 0))], Json(json!({"redirect": "/"}))).into_response())
}
#[derive(Deserialize)]
struct Chi { user: Option<String> }
async fn sviluppo(State(a): State<App>, Ip(ip): Ip, h: HeaderMap, axum::extract::Query(q): axum::extract::Query<Chi>) -> Esito<Response> {
    if !a.c.cfg.sviluppo { return Err(Errore::Assente("Non trovato".into())) }
    let nome = nome_utente(q.user.as_deref().unwrap_or("prova")).ok_or_else(|| Errore::Dati("Nome non valido".into()))?;
    a.c.db.crea_utente(&nome, None)?;
    let (id, hash) = a.c.db.utente_per_nome(&nome)?.ok_or_else(|| Errore::Interno("utente di prova".into()))?;
    if hash.is_some() { return Err(Errore::Codice(403, "Questo utente ha una password".into())) }
    let mut r = Redirect::to("/").into_response();
    r.headers_mut().extend(apri(&a, &id, &h, &ip, json!({}))?.headers().get(header::SET_COOKIE).cloned().map(|v| (header::SET_COOKIE, v)));
    Ok(r)
}

/// Le operazioni delicate chiedono di nuovo la password, con lo stesso limite ai tentativi.
pub async fn conferma(a: &App, io: &Io, password: String) -> Esito<()> {
    let k = format!("pw:{}", io.u.id);
    a.limiti.prova(&[(&k, 10)])?;
    let h = a.c.db.hash_utente(&io.u.id)?.ok_or_else(|| Errore::Dati("Questo utente non ha una password".into()))?;
    if !password_giusta(password, Some(h)).await? { return Err(Errore::Codice(403, "La password attuale è errata".into())) }
    a.limiti.rendi(&[(&k, 10)]);
    Ok(())
}
/// Con i due passaggi attivi la sola password non basta per ciò che poi li sostituisce o li toglie.
pub fn conferma_codice(a: &App, io: &Io, codice: &str) -> Esito<()> {
    let k = format!("codice:{}", io.u.id);
    a.limiti.prova(&[(&k, 10)])?;
    if !codice_giusto(a, &io.u.id, codice, true)? { return Err(Errore::Codice(403, "Codice di verifica errato o già usato".into())) }
    a.limiti.rendi(&[(&k, 10)]);
    Ok(())
}
#[derive(Deserialize)]
struct CambioPassword { current: String, next: String }
async fn cambia_password(State(a): State<App>, io: Io, Corpo(c): Corpo<CambioPassword>) -> Esito<Json<Value>> {
    password_nuova(&c.next)?;
    conferma(&a, &io, c.current).await?;
    let h = lento(move || cifra::hash_password(&c.next)).await?;
    a.c.db.cambia_password(&io.u.id, &h)?;
    via_le_altre(&a, &io)?;
    // Chi cambia la password vuole ripartire da zero: anche assistenti e passkey vanno rimessi.
    a.c.db.togli_gettoni(&io.u.id)?;
    a.c.db.togli_tutte_passkey(&io.u.id)?;
    Ok(Json(json!({"ok": true})))
}
async fn stato_2fa(State(a): State<App>, io: Io) -> Esito<Json<Value>> {
    Ok(Json(json!({"enabled": io.u.totp, "recoveryCodes": a.c.db.recuperi_rimasti(&io.u.id)?})))
}
#[derive(Deserialize)]
struct Conferma { #[serde(default)] password: String, #[serde(default)] code: String }
async fn prepara_2fa(State(a): State<App>, io: Io, Corpo(c): Corpo<Conferma>) -> Esito<Json<Value>> {
    if io.u.totp { return Err(Errore::Dati("La verifica in due passaggi è già attiva".into())) }
    conferma(&a, &io, c.password).await?;
    let s = cifra::casuali::<20>();
    a.c.db.prepara_totp(&io.u.id, &s)?;
    let segreto = cifra::base32(&s);
    let uri = format!("otpauth://totp/Posta:{}?secret={segreto}&issuer=Posta", percent_encoding::utf8_percent_encode(&io.u.username, percent_encoding::NON_ALPHANUMERIC));
    let qr = qrcode::QrCode::new(&uri).map_err(|e| Errore::Interno(e.to_string()))?.render::<qrcode::render::svg::Color>().min_dimensions(220, 220).build();
    Ok(Json(json!({"secret": segreto, "uri": uri, "qr": format!("data:image/svg+xml;base64,{}", cifra::b64(qr.as_bytes()))})))
}
async fn attiva_2fa(State(a): State<App>, io: Io, Corpo(c): Corpo<Conferma>) -> Esito<Json<Value>> {
    if io.u.totp { return Err(Errore::Dati("La verifica in due passaggi è già attiva".into())) }
    let k = format!("pw:{}", io.u.id);
    a.limiti.prova(&[(&k, 10)])?;
    if !codice_giusto(&a, &io.u.id, &c.code, false)? { return Err(Errore::Dati("Codice errato: controlla che l'ora del telefono sia giusta".into())) }
    a.limiti.rendi(&[(&k, 10)]);
    let codici: Vec<String> = (0..10).map(|_| cifra::casuali::<8>().iter().map(|b| format!("{b:02x}")).collect()).collect();
    a.c.db.attiva_totp(&io.u.id, &codici.iter().map(|c| cifra::sha256(c.as_bytes())).collect::<Vec<_>>())?;
    // Le sessioni aperte senza il secondo fattore non valgono più.
    via_le_altre(&a, &io)?;
    Ok(Json(json!({"recoveryCodes": codici.iter().map(|c| format!("{}-{}-{}-{}", &c[..4], &c[4..8], &c[8..12], &c[12..])).collect::<Vec<_>>()})))
}
async fn disattiva_2fa(State(a): State<App>, io: Io, Corpo(c): Corpo<Conferma>) -> Esito<Json<Value>> {
    conferma(&a, &io, c.password).await?;
    conferma_codice(&a, &io, &c.code)?;
    a.c.db.disattiva_totp(&io.u.id)?;
    Ok(Json(json!({"ok": true})))
}
async fn sessioni(State(a): State<App>, io: Io) -> Esito<Json<Value>> {
    let mut l = a.c.db.sessioni(&io.u.id)?;
    for s in &mut l { s["current"] = (s["id"] == io.sessione.as_str()).into() }
    Ok(Json(l.into()))
}
async fn chiudi_sessione(State(a): State<App>, io: Io, Path(id): Path<String>) -> Esito<Json<Value>> {
    if !a.c.db.chiudi_sessione(&io.u.id, &id)? { return Err(Errore::Assente("Sessione non trovata".into())) }
    a.c.stacca(&io.u.id, |s| s == id);
    Ok(Json(json!({"ok": true})))
}
fn via_le_altre(a: &App, io: &Io) -> Esito<usize> {
    let n = a.c.db.chiudi_altre(&io.u.id, &io.sessione)?;
    a.c.stacca(&io.u.id, |s| s != io.sessione);
    Ok(n)
}
async fn chiudi_altre(State(a): State<App>, io: Io) -> Esito<Json<Value>> { Ok(Json(json!({"closed": via_le_altre(&a, &io)?}))) }
