//! Accesso alle caselle Microsoft (Outlook.com e Microsoft 365) dal sito di Microsoft: OAuth 2.0 con PKCE.
//! La posta resta IMAP e SMTP, ma Microsoft non accetta più password. L'app registrata è "pubblica": non c'è
//! nessun segreto da custodire o rinnovare. Il server conserva solo il gettone di rinnovo, cifrato come le
//! password; quello d'accesso vive un'ora in memoria. Entrambi vanno solo a Microsoft.
use crate::{cifra::{b64u, casuali, da_b64u, sha256}, errore::{Errore, Esito}, tipi::*};
use serde_json::Value;
use std::{collections::HashMap, sync::{Arc, LazyLock, Mutex}, time::{Duration, Instant}};
use url::Url;

const IMAP: &str = "https://outlook.office.com/IMAP.AccessAsUser.All";
const SMTP: &str = "https://outlook.office.com/SMTP.Send";
const DURATA: Duration = Duration::from_secs(15 * 60);
/// L'organizzazione sotto cui Microsoft mette gli account personali.
const PERSONALI: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";
fn ambiti() -> String { format!("openid email profile offline_access {IMAP} {SMTP}") }

/// Salva il gettone di rinnovo nuovo al posto del vecchio: Microsoft lo cambia a ogni uso.
pub type Salva = Arc<dyn Fn(&str, &str) + Send + Sync>;
/// L'app registrata su Microsoft dal proprietario del server.
#[derive(Clone)]
pub struct Cliente { pub id: String, /** Solo sviluppo: un Microsoft finto. */ pub finto: Option<Url>, pub salva: Option<Salva> }
impl std::fmt::Debug for Cliente { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str("Cliente(…)") } }

/// (in arrivo, in uscita). Gli account personali spediscono da un altro server.
pub fn server(utente: &str, personale: bool, finto: Option<&Url>) -> (Server, Server) {
    let s = |host: &str, port, tls| Server { host: host.into(), port, tls, user: utente.into(), password: String::new(), oauth: None };
    let Some(f) = finto else { return (s("outlook.office365.com", 993, Tls::Tls), s(if personale { "smtp-mail.outlook.com" } else { "smtp.office365.com" }, 587, Tls::Starttls)) };
    let p = |n: &str| f.query_pairs().find(|q| q.0 == n).and_then(|q| q.1.parse().ok()).unwrap_or(1);
    (s("127.0.0.1", p("imap"), Tls::None), s("127.0.0.1", p("smtp"), Tls::None))
}
fn suo(s: &Server, finto: Option<&Url>) -> bool {
    [true, false].into_iter().flat_map(|p| { let (i, u) = server("", p, finto); [i, u] }).any(|g| g.host == s.host && g.port == s.port && g.tls == s.tls)
}

#[derive(Clone, Debug)]
pub enum Stato { Attesa, /** Casella collegata, ed eventualmente un avviso. */ Fatto(String, Option<String>), Errore(String) }
struct Richiesta { utente: String, verifica: String, colore: String, nome: String, nata: Instant, stato: Stato, usata: bool }
/// Accessi cominciati e non ancora finiti. Ognuno vale una volta sola e per pochi minuti.
#[derive(Default)]
pub struct Richieste(Mutex<HashMap<String, Richiesta>>);
pub struct Ritorno { pub utente: String, pub verifica: String, pub colore: String, pub nome: String }
impl Richieste {
    pub fn nuova(&self, utente: &str, colore: &str, nome: &str) -> (String, String) {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|_, r| r.nata.elapsed() < DURATA);
        while m.values().filter(|r| r.utente == utente).count() >= 10 {
            let Some(k) = m.iter().filter(|r| r.1.utente == utente).min_by_key(|r| r.1.nata).map(|r| r.0.clone()) else { break };
            m.remove(&k);
        }
        let (id, verifica) = (b64u(&casuali::<32>()), b64u(&casuali::<48>()));
        m.insert(id.clone(), Richiesta { utente: utente.into(), verifica: verifica.clone(), colore: colore.into(), nome: nome.into(), nata: Instant::now(), stato: Stato::Attesa, usata: false });
        (id, verifica)
    }
    /// Il ritorno da Microsoft: la seconda volta non vale più.
    pub fn consuma(&self, id: &str) -> Option<Ritorno> {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let r = m.get_mut(id).filter(|r| !r.usata && r.nata.elapsed() < DURATA)?;
        r.usata = true;
        Some(Ritorno { utente: r.utente.clone(), verifica: r.verifica.clone(), colore: r.colore.clone(), nome: r.nome.clone() })
    }
    pub fn esito(&self, id: &str, s: Stato) { if let Some(r) = self.0.lock().unwrap_or_else(|e| e.into_inner()).get_mut(id) { r.stato = s } }
    pub fn stato(&self, id: &str, utente: &str) -> Option<Stato> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).get(id).filter(|r| r.utente == utente && r.nata.elapsed() < DURATA).map(|r| r.stato.clone())
    }
}

fn indirizzo(c: &Cliente, che: &str) -> Url {
    match &c.finto { Some(f) => f.join(che), None => Url::parse(&format!("https://login.microsoftonline.com/common/oauth2/v2.0/{che}")) }.expect("indirizzo")
}
pub fn indirizzo_accesso(c: &Cliente, ritorno: &str, stato: &str, verifica: &str, email: &str) -> String {
    let mut u = indirizzo(c, "authorize");
    u.query_pairs_mut().clear().extend_pairs([("client_id", c.id.as_str()), ("redirect_uri", ritorno), ("response_type", "code"), ("response_mode", "query"), ("scope", &ambiti()), ("prompt", "select_account"),
        ("state", stato), ("code_challenge", &b64u(&sha256(verifica.as_bytes()))), ("code_challenge_method", "S256")]);
    if !email.is_empty() { u.query_pairs_mut().append_pair("login_hint", email); }
    u.into()
}
/// "AADSTS65001" e simili: è il codice da cercare quando qualcosa non va.
fn codice(descrizione: &str) -> Option<String> {
    let c: String = descrizione[descrizione.find("AADSTS")?..].chars().take_while(char::is_ascii_alphanumeric).take(16).collect();
    Some(c)
}
/// Spiega un rifiuto di Microsoft senza mai riportarne il testo così com'è.
pub fn spiega(errore: &str, descrizione: &str) -> String {
    let c = codice(descrizione).unwrap_or_default();
    match (errore, c.as_str()) {
        (_, "AADSTS7000218") => "L'indirizzo di ritorno è registrato come \"Web\": va messo sotto \"Mobile and desktop applications\"".into(),
        (_, "AADSTS50011") => "L'indirizzo di ritorno non è registrato nell'app: copialo di nuovo da Caselle".into(),
        (_, "AADSTS700016") | ("unauthorized_client" | "invalid_client", _) => "Microsoft non riconosce l'ID dell'app: controllalo in Caselle, e che l'app accetti account di qualunque organizzazione e personali".into(),
        (_, "AADSTS65001" | "AADSTS90094" | "AADSTS90095" | "AADSTS900941") => format!("Serve l'approvazione dell'amministratore dell'organizzazione ({c})"),
        ("access_denied", "") => "Hai annullato l'accesso con Microsoft".into(),
        ("invalid_grant" | "interaction_required" | "consent_required", _) => format!("Microsoft ha chiuso l'accesso a questa casella: ricollegala da Caselle con \"Accedi con Microsoft\"{}", if c.is_empty() { String::new() } else { format!(" ({c})") }),
        (e, _) => format!("Microsoft ha rifiutato la richiesta ({})", if c.is_empty() { e.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(40).collect() } else { c }),
    }
}
async fn chiedi(c: &Cliente, campi: &[(&str, &str)]) -> Esito<Value> {
    static HTTP: LazyLock<reqwest::Client> = LazyLock::new(crate::rete::client_http);
    let http = if c.finto.is_some() { reqwest::Client::builder().tls_backend_preconfigured(crate::rete::config_tls()).no_proxy().build().expect("client HTTP") } else { HTTP.clone() };
    let muto = || Errore::Rete("Microsoft in questo momento non risponde".into());
    let corpo = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(campi).extend_pairs([("client_id", c.id.as_str()), ("scope", &ambiti())]).finish();
    let r = http.post(indirizzo(c, "token")).header("content-type", "application/x-www-form-urlencoded").body(corpo).send().await.map_err(|_| muto())?;
    let (stato, testo) = (r.status(), r.text().await.map_err(|_| muto())?);
    let v: Value = serde_json::from_str(&testo).unwrap_or_default();
    if stato.is_success() { return Ok(v) }
    if stato.is_server_error() || stato.as_u16() == 429 { return Err(muto()) }
    Err(Errore::Server(spiega(v["error"].as_str().unwrap_or_default(), v["error_description"].as_str().unwrap_or_default())))
}
pub struct Accesso { /** Nome con cui si entra. */ pub utente: String, pub email: String, pub personale: bool, pub rinnovo: String }
/// Scambia il codice del ritorno con i gettoni e legge di chi è la casella.
pub async fn scambia(c: &Cliente, codice: &str, verifica: &str, ritorno: &str) -> Esito<Accesso> {
    let v = chiedi(c, &[("grant_type", "authorization_code"), ("code", codice), ("code_verifier", verifica), ("redirect_uri", ritorno)]).await?;
    let dati = v["scope"].as_str().unwrap_or_default().to_lowercase();
    if ![IMAP, SMTP].iter().all(|a| dati.split(' ').any(|s| s.rsplit('/').next() == a.to_lowercase().rsplit('/').next())) { return Err(Errore::Dati("Non hai dato a Posta il permesso di leggere e inviare la posta: riprova e accetta entrambi".into())) }
    // Arriva direttamente da Microsoft via TLS: la firma del gettone non aggiunge nulla.
    let id: Value = v["id_token"].as_str().and_then(|t| t.split('.').nth(1)).and_then(da_b64u).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let campo = |n: &str| id[n].as_str().filter(|e| id["aud"] == c.id.as_str() && crate::scrivi::indirizzo_valido(e)).map(String::from);
    let utente = campo("preferred_username").or_else(|| campo("email")).ok_or_else(|| Errore::Server("Microsoft non ha detto di chi è la casella".into()))?;
    let rinnovo = v["refresh_token"].as_str().unwrap_or_default().to_string();
    if rinnovo.is_empty() { return Err(Errore::Server("Microsoft non ha dato un accesso duraturo: riprova".into())) }
    Ok(Accesso { email: campo("email").unwrap_or_else(|| utente.clone()), utente, personale: id["tid"] == PERSONALI, rinnovo })
}

static GETTONI: LazyLock<Mutex<HashMap<Vec<u8>, (String, Instant)>>> = LazyLock::new(Default::default);
/// Per i server Microsoft mette al posto del gettone di rinnovo quello d'accesso; gli altri restano come sono.
pub async fn pronto(s: &Server) -> Esito<Server> {
    let Some(c) = &s.oauth else { return Ok(s.clone()) };
    // Difesa in più: un gettone non deve mai finire a un altro server.
    if !suo(s, c.finto.as_ref()) { return Err(Errore::Interno("casella Microsoft con un server diverso".into())) }
    // La chiave è la casella: il gettone di rinnovo cambia a ogni uso.
    let k = sha256(format!("{}\0{}", c.id, s.user).as_bytes());
    // Un rinnovo per volta, così due collegamenti insieme non si rubano il gettone.
    static UNO: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let leggi = || GETTONI.lock().unwrap_or_else(|e| e.into_inner()).get(&k).filter(|g| g.1 > Instant::now()).map(|g| g.0.clone());
    let g = match leggi() {
        Some(g) => g,
        None => {
            let _uno = UNO.lock().await;
            if let Some(g) = leggi() { return Ok(Server { password: g, ..s.clone() }) }
            let v = chiedi(c, &[("grant_type", "refresh_token"), ("refresh_token", &s.password)]).await?;
            let g = v["access_token"].as_str().filter(|g| !g.is_empty() && g.bytes().all(|b| b.is_ascii_graphic())).ok_or_else(|| Errore::Server("Microsoft non ha dato l'accesso".into()))?.to_string();
            if let (Some(n), Some(salva)) = (v["refresh_token"].as_str().filter(|n| !n.is_empty() && *n != s.password), &c.salva) { salva(&s.password, n) }
            let vale = Duration::from_secs(v["expires_in"].as_u64().unwrap_or(300).clamp(120, 86_400) - 90);
            let mut m = GETTONI.lock().unwrap_or_else(|e| e.into_inner());
            m.retain(|_, g| g.1 > Instant::now());
            m.insert(k, (g.clone(), Instant::now() + vale));
            g
        }
    };
    Ok(Server { password: g, ..s.clone() })
}
/// L'accesso è stato rifiutato o la casella è stata ricollegata: la prossima volta se ne chiede uno nuovo.
pub fn scorda(s: &Server) { if let Some(c) = &s.oauth { GETTONI.lock().unwrap_or_else(|e| e.into_inner()).remove(&sha256(format!("{}\0{}", c.id, s.user).as_bytes())); } }

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn richieste_una_volta_sola() {
        let r = Richieste::default();
        let (id, v) = r.nuova("u", "#112233", "Anna");
        assert!(v.len() >= 43 && r.stato(&id, "altro").is_none() && matches!(r.stato(&id, "u"), Some(Stato::Attesa)));
        assert_eq!(r.consuma(&id).unwrap().verifica, v);
        assert!(r.consuma(&id).is_none() && r.consuma("inventato").is_none());
        for _ in 0..15 { r.nuova("u", "", ""); }
        assert!(r.0.lock().unwrap().len() == 10);
    }
    #[tokio::test]
    async fn gettone_solo_a_microsoft() {
        let c = Cliente { id: "i".into(), finto: None, salva: None };
        let (mut i, u) = server("a@outlook.com", true, None);
        assert_eq!((u.host.as_str(), server("a@x.it", false, None).1.host.as_str()), ("smtp-mail.outlook.com", "smtp.office365.com"));
        (i.password, i.oauth) = ("rinnovo".into(), Some(c.clone()));
        for (h, p, t) in [("imap.altro.it", 993, Tls::Tls), ("outlook.office365.com", 143, Tls::Tls), ("outlook.office365.com", 993, Tls::None)] { assert!(matches!(pronto(&Server { host: h.into(), port: p, tls: t, ..i.clone() }).await, Err(Errore::Interno(_)))) }
        assert_eq!(pronto(&Server { oauth: None, ..i }).await.unwrap().password, "rinnovo");
        let u = indirizzo_accesso(&c, "https://p.it/auth/microsoft/ritorno", "st", "vv", "a@outlook.com");
        assert!(u.starts_with("https://login.microsoftonline.com/common/") && u.contains("code_challenge_method=S256") && !u.contains("secret") && !u.contains("=vv"));
    }
    #[test]
    fn errori_spiegati() {
        assert!(spiega("invalid_request", "AADSTS7000218: The request body must contain").contains("Mobile and desktop"));
        assert!(spiega("access_denied", "AADSTS90094: admin").contains("amministratore"));
        assert!(spiega("<b>x</b>", "<script>") == "Microsoft ha rifiutato la richiesta (bxb)");
    }
}
