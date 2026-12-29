//! Sign-in: password, second factor, revocable sessions, limits on attempts.
use crate::{api::{App, Corpo, Ip}, crypto, config::Registrazione, db::{DURATA_MASSIMA, Utente}, error::{Errore, Esito}, language};
use axum::{Json, Router, extract::{FromRequestParts, Path, State}, http::{HeaderMap, Method, StatusCode, header, request::Parts}, response::{IntoResponse, Redirect, Response}, routing::{delete, get, post, put}};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Mutex, time::{Duration, Instant}};

pub fn rotte() -> Router<App> {
    Router::new()
        .route("/auth/methods", get(metodi)).route("/auth/password/login", post(entra)).route("/auth/password/register", post(registra)).route("/auth/logout", post(esci)).route("/auth/dev-login", get(sviluppo))
        .route("/api/password", put(cambia_password)).route("/api/2fa", get(stato_2fa)).route("/api/2fa/setup", post(prepara_2fa)).route("/api/2fa/enable", post(attiva_2fa)).route("/api/2fa/disable", post(disattiva_2fa))
        .route("/api/security-events", get(registro)).route("/api/sessions", get(sessioni)).route("/api/sessions/{id}", delete(chiudi_sessione)).route("/api/sessions/revoke-others", post(chiudi_altre))
}

// ---- limiti ---------------------------------------------------------------------------------------

/// Counts failed attempts per key within a time window. On sign-in keys every block lasts longer than the one before.
#[derive(Default)]
pub struct Limiti(Mutex<HashMap<String, Conto>>);
struct Conto { tentativi: u32, da: Instant, fermo_fino: Option<Instant>, blocchi: usize }
/// Refused: how long is left, and whether the block starts with this very attempt.
#[derive(Debug, PartialEq)]
struct Fermo { attesa: Duration, nuovo: bool }

const FINESTRA: Duration = Duration::from_secs(15 * 60);
const ORA: Duration = Duration::from_secs(3600);
/// How long the first, second, third and every later block lasts.
const BLOCCHI: [Duration; 4] = [FINESTRA, ORA, Duration::from_secs(6 * 3600), Duration::from_secs(24 * 3600)];
/// After this long without reaching the limit again, blocks start over from the shortest.
const MEMORIA: Duration = Duration::from_secs(48 * 3600);

/// `None`: the key only limits how often something is done, so it never gets longer blocks.
fn durata_blocco(chiave: &str, gia_avuti: usize) -> Option<Duration> {
    let d = BLOCCHI[gia_avuti.min(BLOCCHI.len() - 1)];
    match chiave.split(':').next()? {
        // Tied to the attacker's address: it can last.
        "ip" | "ui" => Some(d),
        // Tied to the account alone: anyone can trigger it, so it must not keep the owner out for a day.
        "u" | "codice" | "pw" => Some(d.min(ORA)),
        _ => None,
    }
}
fn testo_attesa(attesa: Duration) -> String {
    let minuti = attesa.as_secs().div_ceil(60).max(2);
    if minuti <= 120 { tr!("Troppi tentativi falliti. Riprova fra {0} minuti.", minuti) } else { tr!("Troppi tentativi falliti. Riprova fra {0} ore.", minuti.div_ceil(60)) }
}

impl Limiti {
    /// Counts the attempt BEFORE verifying it: a thousand simultaneous requests must not all get through
    /// while the first is still computing. If a key is at its maximum nothing is counted.
    pub fn prova(&self, chiavi: &[(&str, u32)]) -> Esito<()> { self.conta(chiavi, Instant::now()).map_err(|f| Errore::Codice(429, testo_attesa(f.attesa))) }

    fn conta(&self, chiavi: &[(&str, u32)], ora: Instant) -> Result<(), Fermo> {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if m.len() > 20_000 { m.retain(|_, v| v.fermo_fino.is_some_and(|f| f > ora) || ora - v.da < if v.blocchi > 0 { MEMORIA } else { FINESTRA }) }
        let mut fermo: Option<Fermo> = None;
        for (k, max) in chiavi {
            let Some(v) = m.get_mut(*k) else { continue };
            if v.fermo_fino.is_none_or(|f| f <= ora) {
                if ora - v.da >= MEMORIA { v.blocchi = 0 }
                if v.fermo_fino.take().is_some() || ora - v.da >= FINESTRA { (v.tentativi, v.da) = (0, ora) }
                if v.tentativi < *max { continue }
            }
            let nuovo = v.fermo_fino.is_none();
            let fino = *v.fermo_fino.get_or_insert_with(|| match durata_blocco(k, v.blocchi) {
                Some(d) => { v.blocchi += 1; ora + d }
                None => v.da + FINESTRA,
            });
            let attesa = fino - ora;
            fermo = Some(match fermo { Some(f) => Fermo { attesa: f.attesa.max(attesa), nuovo: f.nuovo || nuovo }, None => Fermo { attesa, nuovo } });
        }
        if let Some(f) = fermo { return Err(f) }
        for (k, _) in chiavi { m.entry(k.to_string()).or_insert(Conto { tentativi: 0, da: ora, fermo_fino: None, blocchi: 0 }).tentativi += 1 }
        Ok(())
    }
    fn quanti(&self, k: &str) -> u32 { self.0.lock().unwrap_or_else(|e| e.into_inner()).get(k).map_or(0, |v| v.tentativi) }
    /// The attempt was right: it doesn't count.
    pub fn rendi(&self, chiavi: &[(&str, u32)]) {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        for (k, _) in chiavi { if let Some(v) = m.get_mut(*k) { v.tentativi = v.tentativi.saturating_sub(1); if v.tentativi == 0 && v.blocchi == 0 { m.remove(*k); } } }
    }
    /// The right person got in: their earlier mistakes from this address are forgotten.
    fn dimentica(&self, chiave: &str) { self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(chiave); }
}
/// Anyone with an IPv6 connection has billions of addresses: count the network (/64).
pub fn rete_di(ip: &str) -> String {
    match ip.parse() { Ok(std::net::IpAddr::V6(a)) if a.to_ipv4_mapped().is_none() => a.segments()[..4].iter().map(|s| format!("{s:x}:")).collect(), _ => ip.into() }
}

/// scrypt uses 64 MB each time: at most two computations at once, off the threads serving requests.
pub async fn lento<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Esito<T> {
    static POSTI: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let _p = POSTI.acquire().await;
    language::fuori(f).await.map_err(|e| Errore::Interno(e.to_string()))
}
async fn password_giusta(password: String, hash: Option<String>) -> Esito<bool> {
    // The same work is done even for a user that doesn't exist: timing reveals nothing.
    static FINTO: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| crypto::hash_password("nessuno"));
    lento(move || { let ok = crypto::verifica_password(&password, hash.as_deref().unwrap_or(&FINTO)); ok && hash.is_some() }).await
}
fn nome_utente(s: &str) -> Option<String> {
    let s = s.trim().to_lowercase();
    ((2..=64).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"._@-".contains(&c))).then_some(s)
}
pub fn nome_nuovo(s: &str) -> Esito<String> { nome_utente(s).ok_or_else(|| Errore::Dati(tr!("Il nome utente può avere da 2 a 64 lettere senza accenti, numeri e . _ @ -"))) }
pub fn password_nuova(s: &str, nome: &str) -> Esito<()> {
    if s.chars().count() < 8 { return Err(Errore::Dati(tr!("La password deve avere almeno 8 caratteri"))) }
    if s.len() > 1000 { return Err(Errore::Dati(tr!("La password è troppo lunga"))) }
    if banale(s, nome) { return Err(Errore::Dati(tr!("Questa password è fra le prime che si provano: usa per esempio quattro parole a caso"))) }
    Ok(())
}
/// Long but made only of pieces attackers try first: "Password1234", "qwertyuiop12", one's own name.
fn banale(s: &str, nome: &str) -> bool {
    let mut r: String = s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    if r.chars().collect::<std::collections::HashSet<_>>().len() < 5 { return true }
    for n in nome.split(|c: char| !c.is_ascii_alphanumeric()).filter(|n| n.len() >= 3) { r = r.replace(n, "") }
    for n in ["password", "passwort", "qwertyuiop", "qwertzuiop", "asdfghjkl", "qwerty", "qwertz", "asdfgh", "zxcvbnm", "letmein", "welcome", "benvenuto", "iloveyou", "tiamo", "admin", "abcdef"] { r = r.replace(n, "") }
    // Digits in a row, forwards, backwards or repeated.
    let c: Vec<char> = r.chars().collect();
    let resta = c.iter().enumerate().filter(|(i, x)| !x.is_ascii_digit() || *i == 0 || !c[i - 1].is_ascii_digit() || (**x as i32 - c[i - 1] as i32).abs() > 1).count();
    resta < 5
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
    a.c.db.sessione(&g, ip)
}
/// Requests that change something must carry a header another site cannot add.
fn anti_csrf(p: &Method, h: &HeaderMap) -> Esito<()> {
    if [Method::GET, Method::HEAD, Method::OPTIONS].contains(p) || h.get("x-posta").is_some_and(|v| v == "1") { return Ok(()) }
    Err(Errore::Codice(403, tr!("Richiesta rifiutata: manca l'intestazione di sicurezza")))
}
/// Who is making the request.
pub struct Io { pub u: Utente, pub sessione: String, ip: String, agente: String }
impl FromRequestParts<App> for Io {
    type Rejection = Errore;
    async fn from_request_parts(p: &mut Parts, a: &App) -> Esito<Self> {
        let Ip(ip) = Ip::from_request_parts(p, a).await?;
        let (sessione, u) = da_cookie(a, &p.headers, &ip)?.ok_or_else(|| Errore::Codice(401, tr!("Accesso non effettuato")))?;
        anti_csrf(&p.method, &p.headers)?;
        // Pages left open ask by themselves how things are, over and over: only reading, searching and doing something count.
        if p.method != Method::GET || ["/api/message", "/api/attachment"].iter().any(|x| p.uri.path().starts_with(x)) { a.c.posta.usata() }
        Ok(Io { u, sessione, ip, agente: agente(&p.headers) })
    }
}
/// Requests without sign-in that change something anyway.
pub struct Nostra;
impl FromRequestParts<App> for Nostra {
    type Rejection = Errore;
    async fn from_request_parts(p: &mut Parts, _: &App) -> Esito<Self> { anti_csrf(&p.method, &p.headers).map(|_| Nostra) }
}
pub fn agente(h: &HeaderMap) -> String { h.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("").chars().take(300).collect() }

/// Writes to the user's log and tells their devices about what would be an intrusion, if it wasn't them.
/// Outside the request: whoever tries a password must not be able to measure whether the user exists, nor wait for notifications.
pub fn segna(a: &App, utente: &str, cosa: &'static str, ip: &str, agente: &str, dettaglio: &str) {
    let fallito = cosa.starts_with("wrong-") || cosa == "login-blocked";
    let avviso = || Some(match cosa {
        "login" | "passkey-login" | "app-login" | "recovery-login" => tr!("Nuovo accesso a Posta"),
        "wrong-code" => tr!("Qualcuno conosce la tua password"),
        "login-blocked" => tr!("Troppi tentativi di entrare in Posta: accesso bloccato per un po'"),
        "password-changed" => tr!("Password di Posta cambiata"),
        "2fa-on" => tr!("Verifica in due passaggi attivata"),
        "2fa-off" => tr!("Verifica in due passaggi disattivata"),
        "passkey-added" => tr!("Nuova passkey per Posta"),
        "assistant-added" => tr!("Nuovo assistente collegato a Posta"),
        "access-link" => tr!("Chi gestisce il server ha creato un collegamento per entrare nel tuo utente"),
        "user-joined" => tr!("Un invitato si è iscritto a Posta"),
        "manager-on" => tr!("Ora gestisci anche tu il server di Posta"),
        "manager-off" => tr!("Non gestisci più il server di Posta"),
        "owner-received" => tr!("Il server di Posta ora è tuo"),
        "owner-given" => tr!("Hai ceduto il server di Posta"),
        _ => return None,
    });
    // Recipients are chosen now: whoever steals the access and disconnects the others must not be able to keep them in the dark.
    // In the user's language, not that of whoever is trying to get in.
    let busta = language::qui(a.c.db.lingua(utente), || avviso().map(|titolo| {
        let che = if dettaglio.is_empty() { String::new() } else { format!("“{dettaglio}”, ") };
        a.c.imbusta(utente, &json!({"title": titolo, "body": format!("{che}{} · {ip}\n{}", dispositivo(agente), tr!("Se non sei tu, apri Sicurezza.")), "tag": format!("sicurezza:{cosa}"), "url": "/?settings=sicurezza"}))
    }));
    let (c, u, ip, agente, dettaglio) = (a.c.clone(), utente.to_string(), ip.to_string(), agente.to_string(), dettaglio.to_string());
    tokio::spawn(async move {
        if let Err(e) = c.db.segna(&u, cosa, fallito, &ip, &agente, &dettaglio) { tracing::error!(errore = %e, "registro degli accessi") }
        if let Some(b) = busta { c.manda(&u, b, 86_400, true).await; }
    });
}
/// "Chrome on Windows": like `nomeDispositivo` in the interface.
fn dispositivo(ua: &str) -> String {
    let c = |l: &[(&str, &'static str)]| l.iter().find(|x| ua.contains(x.0)).map(|x| x.1);
    let b = c(&[("PostaApp/", "App"), ("Edg/", "Edge"), ("OPR/", "Opera"), ("Firefox/", "Firefox"), ("FxiOS", "Firefox"), ("Chrome/", "Chrome"), ("CriOS", "Chrome"), ("Safari/", "Safari")]);
    let s = c(&[("Android", "Android"), ("iPhone", "iPhone"), ("iPad", "iPad"), ("Windows", "Windows"), ("Mac OS X", "Mac"), ("Linux", "Linux")]);
    match (b, s) { (Some(b), Some(s)) => tr!("{0} su {1}", b, s), (Some(x), _) | (_, Some(x)) => x.into(), _ => tr!("Dispositivo sconosciuto") }
}
impl Io { pub fn segna(&self, a: &App, cosa: &'static str, dettaglio: &str) { segna(a, &self.u.id, cosa, &self.ip, &self.agente, dettaglio) } }

pub fn apri(a: &App, id: &str, h: &HeaderMap, ip: &str, corpo: Value) -> Esito<Response> {
    let g = a.c.db.apri_sessione(id, &agente(h), ip)?;
    Ok(([(header::SET_COOKIE, cookie(a, &g, DURATA_MASSIMA / 1000))], Json(corpo)).into_response())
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
    let n = nome.clone().unwrap_or_else(|| crypto::sha256_hex(c.username.as_bytes()));
    let sbagliato = |m: &str| Errore::Codice(401, m.into());
    let r = rete_di(&ip);
    let (ki, kui, ku) = (format!("ip:{r}"), format!("ui:{r}:{n}"), format!("u:{n}"));
    // The strict limit applies to name and address together. The one on the name alone stops attacks from many
    // addresses, but doesn't lock the owner out: it doesn't apply where they have already signed in from.
    let mut chiavi = vec![(ki.as_str(), 30), (kui.as_str(), 10)];
    if !a.c.db.indirizzo_noto(&n, &ip)? { chiavi.push((&ku, 50)) }
    if let Err(f) = a.limiti.conta(&chiavi, Instant::now()) {
        // The owner must know that someone is insisting, but an attack from many addresses must not flood them with alerts.
        if f.nuovo && let Some((id, _)) = nome.as_deref().map(|x| a.c.db.utente_per_nome(x)).transpose()?.flatten() && a.limiti.prova(&[(&format!("avviso:{id}"), 1)]).is_ok() {
            segna(&a, &id, "login-blocked", &ip, &agente(&h), "");
        }
        return Err(Errore::Codice(429, testo_attesa(f.attesa)));
    }
    let trovato = match &nome { Some(n) => a.c.db.utente_per_nome(n)?, None => None };
    let (id, hash) = trovato.map_or((None, None), |(i, h)| (Some(i), h));
    if c.password.len() > 1000 || !password_giusta(c.password, hash).await? {
        if let Some(id) = &id { segna(&a, id, "wrong-password", &ip, &agente(&h), "") }
        return Err(sbagliato(&tr!("Nome utente o password errati")));
    }
    let u = a.c.db.utente(&id.unwrap_or_default())?.ok_or_else(|| Errore::Codice(401, tr!("Nome utente o password errati")))?;
    let mut come = "login";
    if u.totp {
        if c.code.trim().is_empty() { a.limiti.rendi(&chiavi); return Ok((StatusCode::UNAUTHORIZED, Json(json!({"error": tr!("Serve il codice di verifica"), "totpRequired": true}))).into_response()) }
        // Here the password is already right: whoever stole it gets very few attempts, from any address.
        let kc = format!("codice:{}", u.id);
        a.limiti.prova(&[(&kc, 10)])?;
        if codice_giusto(&a, &u.id, &c.code, true)? {
            a.limiti.rendi(&[(&kc, 10)]);
            if c.code.chars().filter(|x| x.is_ascii_alphanumeric()).count() > 6 { come = "recovery-login" }
        } else {
            // Slips happen: we warn from the third in a row. The log has them all.
            segna(&a, &u.id, if a.limiti.quanti(&kc) == 3 { "wrong-code" } else { "wrong-code-once" }, &ip, &agente(&h), "");
            return Ok((StatusCode::UNAUTHORIZED, Json(json!({"error": tr!("Codice di verifica errato o già usato"), "totpRequired": true}))).into_response());
        }
    }
    a.limiti.rendi(&chiavi);
    a.limiti.dimentica(&kui);
    let r = apri(&a, &u.id, &h, &ip, json!({"ok": true}))?;
    segna(&a, &u.id, come, &ip, &agente(&h), "");
    Ok(r)
}
/// Code from the app or, if allowed, one of the recovery codes (valid only once).
fn codice_giusto(a: &App, id: &str, codice: &str, recupero: bool) -> Esito<bool> {
    let Some((s, ultimo)) = a.c.db.totp(id)? else { return Ok(false) };
    if let Some(p) = crypto::verifica_totp(&s, codice, crate::types::adesso() / 1000, ultimo) { return a.c.db.usa_totp(id, p) }
    if !recupero { return Ok(false) }
    let n: String = codice.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    Ok(n.len() == 16 && a.c.db.usa_recupero(id, &crypto::sha256(n.as_bytes()))?)
}
async fn registra(State(a): State<App>, _: Nostra, Ip(ip): Ip, h: HeaderMap, Corpo(c): Corpo<Credenziali>) -> Esito<Response> {
    let chiusa = || Errore::Codice(403, tr!("La registrazione è chiusa"));
    if !registrazione_aperta(&a)? { return Err(chiusa()) }
    a.limiti.prova(&[(&format!("reg:{}", rete_di(&ip)), 10)])?;
    if a.codice_avvio.as_ref().is_some_and(|x| crypto::sha256(x.as_bytes()) != crypto::sha256(c.code.trim().as_bytes())) {
        return Err(Errore::Codice(403, tr!("Codice di avvio errato: è scritto nel registro del server")));
    }
    let nome = nome_nuovo(&c.username)?;
    password_nuova(&c.password, &nome)?;
    let hash = lento(move || crypto::hash_password(&c.password)).await?;
    // Again after the slow computation: two simultaneous first users must not both get through.
    let _solo_uno = a.registrazione.lock().await;
    if !registrazione_aperta(&a)? { return Err(chiusa()) }
    let id = a.c.db.crea_utente(&nome, Some(&hash))?.ok_or_else(|| Errore::Codice(409, tr!("Questo nome utente è già preso")))?;
    segna(&a, &id, "registered", &ip, &agente(&h), "");
    apri(&a, &id, &h, &ip, json!({"ok": true}))
}
async fn esci(State(a): State<App>, _: Nostra, Ip(ip): Ip, h: HeaderMap) -> Esito<Response> {
    if let Some((s, u)) = da_cookie(&a, &h, &ip)? { a.c.db.chiudi_sessione(&u.id, &s)?; a.c.stacca(&u.id, |x| x == s) }
    Ok(([(header::SET_COOKIE, cookie(&a, "", 0))], Json(json!({"redirect": "/"}))).into_response())
}
#[derive(Deserialize)]
struct Chi { user: Option<String> }
async fn sviluppo(State(a): State<App>, Ip(ip): Ip, h: HeaderMap, axum::extract::Query(q): axum::extract::Query<Chi>) -> Esito<Response> {
    if !a.c.cfg.sviluppo { return Err(Errore::Assente(tr!("Non trovato"))) }
    let nome = nome_utente(q.user.as_deref().unwrap_or("prova")).ok_or_else(|| Errore::Dati(tr!("Nome non valido")))?;
    a.c.db.crea_utente(&nome, None)?;
    let (id, hash) = a.c.db.utente_per_nome(&nome)?.ok_or_else(|| Errore::Interno("utente di prova".into()))?;
    if hash.is_some() { return Err(Errore::Codice(403, tr!("Questo utente ha una password"))) }
    let mut r = Redirect::to("/").into_response();
    r.headers_mut().extend(apri(&a, &id, &h, &ip, json!({}))?.headers().get(header::SET_COOKIE).cloned().map(|v| (header::SET_COOKIE, v)));
    Ok(r)
}

/// Sensitive operations ask for the password again, with the same limit on attempts.
pub async fn conferma(a: &App, io: &Io, password: String) -> Esito<()> {
    let k = format!("pw:{}", io.u.id);
    a.limiti.prova(&[(&k, 10)])?;
    let h = a.c.db.hash_utente(&io.u.id)?.ok_or_else(|| Errore::Dati(tr!("Questo utente non ha una password")))?;
    if !password_giusta(password, Some(h)).await? { io.segna(a, "wrong-password", ""); return Err(Errore::Codice(403, tr!("La password attuale è errata"))) }
    a.limiti.rendi(&[(&k, 10)]);
    Ok(())
}
/// With two-step on, the password alone is not enough for what replaces or removes the two steps.
pub fn conferma_codice(a: &App, io: &Io, codice: &str) -> Esito<()> {
    let k = format!("codice:{}", io.u.id);
    a.limiti.prova(&[(&k, 10)])?;
    if !codice_giusto(a, &io.u.id, codice, true)? { return Err(Errore::Codice(403, tr!("Codice di verifica errato o già usato"))) }
    a.limiti.rendi(&[(&k, 10)]);
    Ok(())
}
#[derive(Deserialize)]
struct CambioPassword { current: String, next: String }
async fn cambia_password(State(a): State<App>, io: Io, Corpo(c): Corpo<CambioPassword>) -> Esito<Json<Value>> {
    password_nuova(&c.next, &io.u.username)?;
    conferma(&a, &io, c.current).await?;
    let h = lento(move || crypto::hash_password(&c.next)).await?;
    a.c.db.cambia_password(&io.u.id, &h)?;
    io.segna(&a, "password-changed", "");
    via_le_altre(&a, &io)?;
    // Whoever changes the password wants a fresh start: assistants and passkeys must be set up again too.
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
    if io.u.totp { return Err(Errore::Dati(tr!("La verifica in due passaggi è già attiva"))) }
    conferma(&a, &io, c.password).await?;
    let s = crypto::casuali::<20>();
    a.c.db.prepara_totp(&io.u.id, &s)?;
    let segreto = crypto::base32(&s);
    let uri = format!("otpauth://totp/Posta:{}?secret={segreto}&issuer=Posta", percent_encoding::utf8_percent_encode(&io.u.username, percent_encoding::NON_ALPHANUMERIC));
    let qr = qrcode::QrCode::new(&uri).map_err(|e| Errore::Interno(e.to_string()))?.render::<qrcode::render::svg::Color>().min_dimensions(220, 220).build();
    Ok(Json(json!({"secret": segreto, "uri": uri, "qr": format!("data:image/svg+xml;base64,{}", crypto::b64(qr.as_bytes()))})))
}
async fn attiva_2fa(State(a): State<App>, io: Io, Corpo(c): Corpo<Conferma>) -> Esito<Json<Value>> {
    if io.u.totp { return Err(Errore::Dati(tr!("La verifica in due passaggi è già attiva"))) }
    let k = format!("pw:{}", io.u.id);
    a.limiti.prova(&[(&k, 10)])?;
    if !codice_giusto(&a, &io.u.id, &c.code, false)? { return Err(Errore::Dati(tr!("Codice errato: controlla che l'ora del telefono sia giusta"))) }
    a.limiti.rendi(&[(&k, 10)]);
    let codici: Vec<String> = (0..10).map(|_| crypto::casuali::<8>().iter().map(|b| format!("{b:02x}")).collect()).collect();
    a.c.db.attiva_totp(&io.u.id, &codici.iter().map(|c| crypto::sha256(c.as_bytes())).collect::<Vec<_>>())?;
    io.segna(&a, "2fa-on", "");
    // Sessions opened without the second factor are no longer valid.
    via_le_altre(&a, &io)?;
    Ok(Json(json!({"recoveryCodes": codici.iter().map(|c| format!("{}-{}-{}-{}", &c[..4], &c[4..8], &c[8..12], &c[12..])).collect::<Vec<_>>()})))
}
async fn disattiva_2fa(State(a): State<App>, io: Io, Corpo(c): Corpo<Conferma>) -> Esito<Json<Value>> {
    conferma(&a, &io, c.password).await?;
    conferma_codice(&a, &io, &c.code)?;
    a.c.db.disattiva_totp(&io.u.id)?;
    io.segna(&a, "2fa-off", "");
    Ok(Json(json!({"ok": true})))
}
async fn registro(State(a): State<App>, io: Io) -> Esito<Json<Value>> { Ok(Json(a.c.db.segnati(&io.u.id)?.into())) }
async fn sessioni(State(a): State<App>, io: Io) -> Esito<Json<Value>> {
    let mut l = a.c.db.sessioni(&io.u.id)?;
    for s in &mut l { s["current"] = (s["id"] == io.sessione.as_str()).into() }
    Ok(Json(l.into()))
}
async fn chiudi_sessione(State(a): State<App>, io: Io, Path(id): Path<String>) -> Esito<Json<Value>> {
    if !a.c.db.chiudi_sessione(&io.u.id, &id)? { return Err(Errore::Assente(tr!("Sessione non trovata"))) }
    a.c.stacca(&io.u.id, |s| s == id);
    Ok(Json(json!({"ok": true})))
}
fn via_le_altre(a: &App, io: &Io) -> Esito<usize> {
    let n = a.c.db.chiudi_altre(&io.u.id, &io.sessione)?;
    a.c.stacca(&io.u.id, |s| s != io.sessione);
    Ok(n)
}
async fn chiudi_altre(State(a): State<App>, io: Io) -> Esito<Json<Value>> {
    let n = via_le_altre(&a, &io)?;
    io.segna(&a, "sessions-closed", "");
    Ok(Json(json!({"closed": n})))
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn password_banali() {
        for p in ["Password1234", "password123456!", "123456789012", "aaaaaaaaaaaaa", "qwertyuiop12", "Qwertz123456", "anna.rossi-1985", "abababababab", "987654321098"] { assert!(banale(p, "anna.rossi"), "{p}") }
        for p in ["cavallo batteria graffetta", "la posta di casa mia", "xK9$mPq2vL7z", "7319-8264-0573", "correct horse battery"] { assert!(!banale(p, "anna.rossi"), "{p}") }
    }
    #[test]
    fn blocchi_sempre_piu_lunghi() {
        let (l, inizio) = (Limiti::default(), Instant::now());
        let minuti = |n: u64| inizio + Duration::from_secs(n * 60);
        let sbaglia = |k: &str, quando: u64| { for _ in 0..10 { l.conta(&[(k, 10)], minuti(quando)).unwrap() } l.conta(&[(k, 10)], minuti(quando)).unwrap_err() };
        // 15 minutes, 1 hour, 6 hours, then a day each time.
        let mut quando = 0;
        for attesi in [15, 60, 360, 1440, 1440] {
            assert_eq!(sbaglia("ui:a", quando), Fermo { attesa: Duration::from_secs(attesi * 60), nuovo: true });
            // Insisting during the block neither gets through nor makes it longer, and doesn't alert again.
            assert_eq!(l.conta(&[("ui:a", 10)], minuti(quando + attesi - 1)).unwrap_err(), Fermo { attesa: Duration::from_secs(60), nuovo: false });
            quando += attesi;
        }
        // After two quiet days it starts over.
        assert_eq!(sbaglia("ui:a", quando + 48 * 60).attesa, FINESTRA);
        // What anyone can trigger against an account stops at an hour; plain rate limits never get longer.
        for (k, ultimo) in [("u:a", 60), ("codice:a", 60), ("mcp:a", 15)] {
            let mut q = 0;
            for _ in 0..4 { q += sbaglia(k, q).attesa.as_secs() / 60 }
            assert_eq!(sbaglia(k, q).attesa.as_secs() / 60, ultimo, "{k}");
        }
    }
    #[test]
    fn chi_entra_non_resta_segnato() {
        let l = Limiti::default();
        for _ in 0..9 { l.prova(&[("ui:a", 10)]).unwrap() }
        l.dimentica("ui:a");
        for _ in 0..10 { l.prova(&[("ui:a", 10)]).unwrap() }
        assert!(l.prova(&[("ui:a", 10)]).unwrap_err().to_string().contains("15 minuti"));
        // A right attempt gives its place back, even as the tenth.
        for _ in 0..30 { l.prova(&[("ui:b", 1)]).unwrap(); l.rendi(&[("ui:b", 1)]) }
        assert!(testo_attesa(Duration::from_secs(5 * 3600 + 60)).contains("6 ore"));
    }
    #[test]
    fn nomi_dei_dispositivi() {
        assert_eq!(dispositivo("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36 Edg/140.0"), "Edge su Windows");
        assert_eq!(dispositivo("Mozilla/5.0 (Linux; Android 16) Chrome/140.0 Mobile Safari/537.36 PostaApp/0.6.0"), "App su Android");
        assert_eq!(dispositivo("curl"), "Dispositivo sconosciuto");
    }
}
