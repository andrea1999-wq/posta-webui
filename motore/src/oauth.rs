//! Accesso alle caselle dal sito di chi le gestisce, Google o Microsoft: OAuth 2.0 con PKCE, senza password.
//! La posta resta IMAP e SMTP. Il server conserva solo il gettone di rinnovo, cifrato come le password; quello
//! d'accesso vive un'ora in memoria. Ognuno va solo a chi l'ha dato: i server di queste caselle non si cambiano.
//! L'app la registra una volta chi gestisce il server (README); chi usa Posta vede solo il pulsante. Quella di Microsoft
//! è "pubblica" e non ha segreti; Google ne vuole uno, che resta nella configurazione del server.
use crate::{cifra::{b64u, casuali, da_b64u, sha256}, errore::{Errore, Esito}, tipi::*};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashMap, sync::{Arc, LazyLock, Mutex}, time::{Duration, Instant}};
use url::Url;

const MS_IMAP: &str = "https://outlook.office.com/IMAP.AccessAsUser.All";
const MS_SMTP: &str = "https://outlook.office.com/SMTP.Send";
/// Google non ha un permesso più stretto che valga per IMAP e SMTP.
const GOOGLE: &str = "https://mail.google.com/";
const DURATA: Duration = Duration::from_secs(15 * 60);
/// L'organizzazione sotto cui Microsoft mette gli account personali.
const PERSONALI: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Chi { Google, Microsoft }
impl Chi {
    pub fn da(s: &str) -> Option<Chi> { match s { "google" => Some(Chi::Google), "microsoft" => Some(Chi::Microsoft), _ => None } }
    /// Come si scrive negli indirizzi e nel database.
    pub fn sigla(self) -> &'static str { match self { Chi::Google => "google", Chi::Microsoft => "microsoft" } }
    pub fn nome(self) -> &'static str { match self { Chi::Google => "Google", Chi::Microsoft => "Microsoft" } }
    fn ambiti(self) -> String { match self { Chi::Google => format!("openid email {GOOGLE}"), Chi::Microsoft => format!("openid email profile offline_access {MS_IMAP} {MS_SMTP}") } }
    /// Tutti i permessi che servono sono stati dati? Google e Microsoft lasciano togliere la spunta a qualcuno.
    fn bastano(self, dati: &str) -> bool {
        let dati = dati.to_lowercase();
        let ha = |a: &str| dati.split(' ').any(|s| match self { Chi::Google => s == a, Chi::Microsoft => s.rsplit('/').next() == a.to_lowercase().rsplit('/').next() });
        match self { Chi::Google => ha(GOOGLE), Chi::Microsoft => ha(MS_IMAP) && ha(MS_SMTP) }
    }
}

/// Salva il gettone di rinnovo nuovo al posto del vecchio: Microsoft lo cambia a ogni uso.
pub type Salva = Arc<dyn Fn(&str, &str) + Send + Sync>;
/// L'app registrata da chi gestisce il server.
#[derive(Clone)]
pub struct Cliente { pub chi: Chi, pub id: String, /** Vuoto con Microsoft. */ pub segreto: String, /** Solo sviluppo: un servizio finto. */ pub finto: Option<Url>, pub salva: Option<Salva> }
impl std::fmt::Debug for Cliente { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str("Cliente(…)") } }

/// (in arrivo, in uscita). Gli account personali di Microsoft spediscono da un altro server.
pub fn server(chi: Chi, utente: &str, personale: bool, finto: Option<&Url>) -> (Server, Server) {
    let s = |host: &str, port, tls| Server { host: host.into(), port, tls, user: utente.into(), password: String::new(), oauth: None };
    let Some(f) = finto else {
        return match chi {
            Chi::Google => (s("imap.gmail.com", 993, Tls::Tls), s("smtp.gmail.com", 465, Tls::Tls)),
            Chi::Microsoft => (s("outlook.office365.com", 993, Tls::Tls), s(if personale { "smtp-mail.outlook.com" } else { "smtp.office365.com" }, 587, Tls::Starttls)),
        }
    };
    let p = |n: &str| f.query_pairs().find(|q| q.0 == n).and_then(|q| q.1.parse().ok()).unwrap_or(1);
    (s("127.0.0.1", p("imap"), Tls::None), s("127.0.0.1", p("smtp"), Tls::None))
}
fn suo(s: &Server, c: &Cliente) -> bool {
    [true, false].into_iter().flat_map(|p| { let (i, u) = server(c.chi, "", p, c.finto.as_ref()); [i, u] }).any(|g| g.host == s.host && g.port == s.port && g.tls == s.tls)
}

#[derive(Clone, Debug)]
pub enum Stato { Attesa, /** Casella collegata, ed eventualmente un avviso. */ Fatto(String, Option<String>), Errore(String) }
struct Richiesta { chi: Chi, utente: String, verifica: String, colore: String, nome: String, nata: Instant, stato: Stato, usata: bool }
/// Accessi cominciati e non ancora finiti. Ognuno vale una volta sola, per pochi minuti e per un solo servizio.
#[derive(Default)]
pub struct Richieste(Mutex<HashMap<String, Richiesta>>);
pub struct Ritorno { pub utente: String, pub verifica: String, pub colore: String, pub nome: String }
impl Richieste {
    pub fn nuova(&self, chi: Chi, utente: &str, colore: &str, nome: &str) -> (String, String) {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|_, r| r.nata.elapsed() < DURATA);
        while m.values().filter(|r| r.utente == utente).count() >= 10 {
            let Some(k) = m.iter().filter(|r| r.1.utente == utente).min_by_key(|r| r.1.nata).map(|r| r.0.clone()) else { break };
            m.remove(&k);
        }
        let (id, verifica) = (b64u(&casuali::<32>()), b64u(&casuali::<48>()));
        m.insert(id.clone(), Richiesta { chi, utente: utente.into(), verifica: verifica.clone(), colore: colore.into(), nome: nome.into(), nata: Instant::now(), stato: Stato::Attesa, usata: false });
        (id, verifica)
    }
    /// Di chi è un accesso ancora buono, senza consumarlo.
    pub fn di(&self, chi: Chi, id: &str) -> Option<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).get(id).filter(|r| r.chi == chi && !r.usata && r.nata.elapsed() < DURATA).map(|r| r.utente.clone())
    }
    /// Il ritorno dal sito: la seconda volta non vale più.
    pub fn consuma(&self, chi: Chi, id: &str) -> Option<Ritorno> {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let r = m.get_mut(id).filter(|r| r.chi == chi && !r.usata && r.nata.elapsed() < DURATA)?;
        r.usata = true;
        Some(Ritorno { utente: r.utente.clone(), verifica: std::mem::take(&mut r.verifica), colore: r.colore.clone(), nome: r.nome.clone() })
    }
    pub fn esito(&self, id: &str, s: Stato) { if let Some(r) = self.0.lock().unwrap_or_else(|e| e.into_inner()).get_mut(id) { r.stato = s } }
    pub fn stato(&self, chi: Chi, id: &str, utente: &str) -> Option<Stato> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).get(id).filter(|r| r.chi == chi && r.utente == utente && r.nata.elapsed() < DURATA).map(|r| r.stato.clone())
    }
}

enum Dove { Accesso, Gettoni, Revoca }
fn indirizzo(c: &Cliente, dove: Dove) -> Url {
    if let Some(f) = &c.finto { return f.join(match dove { Dove::Accesso => "authorize", Dove::Gettoni => "token", Dove::Revoca => "revoke" }).expect("indirizzo") }
    Url::parse(match (c.chi, dove) {
        (Chi::Google, Dove::Accesso) => "https://accounts.google.com/o/oauth2/v2/auth",
        (Chi::Google, Dove::Gettoni) => "https://oauth2.googleapis.com/token",
        (Chi::Google, Dove::Revoca) => "https://oauth2.googleapis.com/revoke",
        (Chi::Microsoft, Dove::Accesso) => "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
        (Chi::Microsoft, _) => "https://login.microsoftonline.com/common/oauth2/v2.0/token",
    }).expect("indirizzo")
}
pub fn indirizzo_accesso(c: &Cliente, ritorno: &str, stato: &str, verifica: &str, email: &str) -> String {
    let mut u = indirizzo(c, Dove::Accesso);
    u.query_pairs_mut().clear().extend_pairs([("client_id", c.id.as_str()), ("redirect_uri", ritorno), ("response_type", "code"), ("scope", &c.chi.ambiti()),
        ("state", stato), ("code_challenge", &b64u(&sha256(verifica.as_bytes()))), ("code_challenge_method", "S256")]);
    u.query_pairs_mut().extend_pairs(match c.chi {
        // Senza "consent" Google dà il gettone di rinnovo solo la prima volta.
        Chi::Google => [("access_type", "offline"), ("prompt", "consent select_account")],
        Chi::Microsoft => [("response_mode", "query"), ("prompt", "select_account")],
    });
    if !email.is_empty() { u.query_pairs_mut().append_pair("login_hint", email); }
    u.into()
}
/// "AADSTS65001" e simili: è il codice da cercare quando qualcosa non va con Microsoft.
fn codice(descrizione: &str) -> Option<String> {
    let c: String = descrizione[descrizione.find("AADSTS")?..].chars().take_while(char::is_ascii_alphanumeric).take(16).collect();
    Some(c)
}
/// Spiega un rifiuto senza mai riportarne il testo così com'è.
pub fn spiega(chi: Chi, errore: &str, descrizione: &str) -> String {
    let c = if chi == Chi::Microsoft { codice(descrizione).unwrap_or_default() } else { String::new() };
    let n = chi.nome();
    match (chi, errore, c.as_str()) {
        (_, _, "AADSTS65001" | "AADSTS90094" | "AADSTS90095" | "AADSTS900941") => format!("Serve l'approvazione dell'amministratore dell'organizzazione ({c})"),
        // L'app è registrata male: chi usa Posta non può farci nulla, chi gestisce il server trova il codice nel README.
        (Chi::Microsoft, _, "AADSTS7000218" | "AADSTS50011" | "AADSTS700016") | (_, "invalid_client" | "unauthorized_client" | "deleted_client" | "redirect_uri_mismatch", _) => format!("Su questo server l'accesso con {n} non è impostato bene: avvisa chi lo gestisce ({})", if c.is_empty() { errore } else { &c }),
        (Chi::Google, "admin_policy_enforced", _) => "L'amministratore dell'organizzazione non permette a Posta di entrare".into(),
        (_, "access_denied", "") => format!("Hai annullato l'accesso con {n}"),
        (_, "invalid_grant" | "interaction_required" | "consent_required", _) => format!("{n} ha chiuso l'accesso a questa casella: ricollegala da Caselle con \"Continua con {n}\"{}", if c.is_empty() { String::new() } else { format!(" ({c})") }),
        (_, e, _) => format!("{n} ha rifiutato la richiesta ({})", if c.is_empty() { e.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(40).collect() } else { c }),
    }
}
/// Il server di posta non ha accettato il gettone.
pub fn rifiuto_imap(chi: Chi) -> String {
    match chi {
        Chi::Google => "Google ha rifiutato l'accesso IMAP: ricollega la casella con \"Continua con Google\"".into(),
        Chi::Microsoft => "Microsoft ha rifiutato l'accesso IMAP: ricollega la casella con \"Continua con Microsoft\" oppure chiedi all'amministratore se IMAP è acceso".into(),
    }
}
async fn manda(c: &Cliente, dove: Dove, campi: &[(&str, &str)]) -> Esito<(reqwest::StatusCode, Value)> {
    static HTTP: LazyLock<reqwest::Client> = LazyLock::new(crate::rete::client_http);
    let http = if c.finto.is_some() { reqwest::Client::builder().tls_backend_preconfigured(crate::rete::config_tls()).no_proxy().build().expect("client HTTP") } else { HTTP.clone() };
    let muto = || Errore::Rete(format!("{} in questo momento non risponde", c.chi.nome()));
    let corpo = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(campi).finish();
    let r = http.post(indirizzo(c, dove)).header("content-type", "application/x-www-form-urlencoded").body(corpo).send().await.map_err(|_| muto())?;
    let (stato, testo) = (r.status(), r.text().await.map_err(|_| muto())?);
    if stato.is_server_error() || stato.as_u16() == 429 { return Err(muto()) }
    Ok((stato, serde_json::from_str(&testo).unwrap_or_default()))
}
async fn chiedi(c: &Cliente, campi: &[(&str, &str)]) -> Esito<Value> {
    let ambiti = c.chi.ambiti();
    let suoi = match c.chi { Chi::Google => ("client_secret", c.segreto.as_str()), Chi::Microsoft => ("scope", ambiti.as_str()) };
    let (stato, v) = manda(c, Dove::Gettoni, &[campi, &[("client_id", c.id.as_str()), suoi]].concat()).await?;
    if stato.is_success() { return Ok(v) }
    Err(Errore::Server(spiega(c.chi, v["error"].as_str().unwrap_or_default(), v["error_description"].as_str().unwrap_or_default())))
}
pub struct Accesso { /** Nome con cui si entra. */ pub utente: String, pub email: String, /** Outlook.com e simili. */ pub personale: bool, pub rinnovo: String }
/// Scambia il codice del ritorno con i gettoni e legge di chi è la casella.
pub async fn scambia(c: &Cliente, codice: &str, verifica: &str, ritorno: &str) -> Esito<Accesso> {
    let n = c.chi.nome();
    let v = chiedi(c, &[("grant_type", "authorization_code"), ("code", codice), ("code_verifier", verifica), ("redirect_uri", ritorno)]).await?;
    if !c.chi.bastano(v["scope"].as_str().unwrap_or_default()) { return Err(Errore::Dati("Non hai dato a Posta il permesso di leggere e inviare la posta: riprova e lascia tutte le spunte".into())) }
    // Arriva direttamente da Google o Microsoft via TLS: la firma del gettone non aggiunge nulla.
    let id: Value = v["id_token"].as_str().and_then(|t| t.split('.').nth(1)).and_then(da_b64u).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let campo = |k: &str| id[k].as_str().filter(|e| id["aud"] == c.id.as_str() && crate::scrivi::indirizzo_valido(e)).map(String::from);
    let ignoto = || Errore::Server(format!("{n} non ha detto di chi è la casella"));
    let (utente, email) = match c.chi {
        Chi::Google => { let e = campo("email").filter(|_| id["email_verified"] == true).ok_or_else(ignoto)?; (e.clone(), e) }
        // Con Microsoft "email" la può scrivere l'amministratore di un'altra organizzazione: si mostra, ma si entra con l'altro nome.
        Chi::Microsoft => { let u = campo("preferred_username").or_else(|| campo("email")).ok_or_else(ignoto)?; (u.clone(), campo("email").unwrap_or(u)) }
    };
    let rinnovo = v["refresh_token"].as_str().unwrap_or_default().to_string();
    if rinnovo.is_empty() { return Err(Errore::Server(format!("{n} non ha dato un accesso duraturo: riprova"))) }
    Ok(Accesso { utente, email, personale: id["tid"] == PERSONALI, rinnovo })
}
/// Chiude l'accesso anche dal lato di Google. Microsoft non lo permette: il gettone scade da solo se non lo si usa.
pub async fn revoca(c: &Cliente, rinnovo: &str) -> Esito<()> {
    if c.chi != Chi::Google { return Ok(()) }
    let (stato, v) = manda(c, Dove::Revoca, &[("token", rinnovo)]).await?;
    // "invalid_token": era già chiuso.
    if stato.is_success() || v["error"] == "invalid_token" { Ok(()) } else { Err(Errore::Server(spiega(c.chi, v["error"].as_str().unwrap_or_default(), ""))) }
}

static GETTONI: LazyLock<Mutex<HashMap<Vec<u8>, (String, Instant)>>> = LazyLock::new(Default::default);
/// Un rinnovo per volta per casella: con Microsoft due insieme si ruberebbero il gettone.
static TURNI: LazyLock<Mutex<HashMap<Vec<u8>, Arc<tokio::sync::Mutex<()>>>>> = LazyLock::new(Default::default);
/// La casella, non il gettone di rinnovo: quello di Microsoft cambia a ogni uso.
fn chiave(c: &Cliente, s: &Server) -> Vec<u8> { sha256(format!("{}\0{}\0{}", c.chi.sigla(), c.id, s.user).as_bytes()) }
/// Mette al posto del gettone di rinnovo quello d'accesso; le caselle con la password restano come sono.
pub async fn pronto(s: &Server) -> Esito<Server> {
    let Some(c) = &s.oauth else { return Ok(s.clone()) };
    // Difesa in più: un gettone non deve mai finire a un altro server.
    if !suo(s, c) { return Err(Errore::Interno(format!("casella {} con un server diverso", c.chi.nome()))) }
    let k = chiave(c, s);
    let leggi = || GETTONI.lock().unwrap_or_else(|e| e.into_inner()).get(&k).filter(|g| g.1 > Instant::now()).map(|g| g.0.clone());
    let g = match leggi() {
        Some(g) => g,
        None => {
            let turno = TURNI.lock().unwrap_or_else(|e| e.into_inner()).entry(k.clone()).or_default().clone();
            let _turno = turno.lock().await;
            if let Some(g) = leggi() { return Ok(Server { password: g, ..s.clone() }) }
            let v = chiedi(c, &[("grant_type", "refresh_token"), ("refresh_token", &s.password)]).await?;
            let g = v["access_token"].as_str().filter(|g| !g.is_empty() && g.bytes().all(|b| b.is_ascii_graphic())).ok_or_else(|| Errore::Server(format!("{} non ha dato l'accesso", c.chi.nome())))?.to_string();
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
/// L'accesso è stato rifiutato o la casella è stata ricollegata o tolta: la prossima volta se ne chiede uno nuovo.
pub fn scorda(s: &Server) { if let Some(c) = &s.oauth { GETTONI.lock().unwrap_or_else(|e| e.into_inner()).remove(&chiave(c, s)); } }

#[cfg(test)]
mod prove {
    use super::*;
    fn cliente(chi: Chi) -> Cliente { Cliente { chi, id: "i".into(), segreto: "sss".into(), finto: None, salva: None } }
    #[test]
    fn richieste_una_volta_sola() {
        let r = Richieste::default();
        let (id, v) = r.nuova(Chi::Google, "u", "#112233", "Anna");
        assert!(v.len() >= 43 && r.stato(Chi::Google, &id, "altro").is_none() && matches!(r.stato(Chi::Google, &id, "u"), Some(Stato::Attesa)));
        // Il ritorno di un servizio non vale per l'altro.
        assert!(r.consuma(Chi::Microsoft, &id).is_none() && r.di(Chi::Microsoft, &id).is_none() && r.stato(Chi::Microsoft, &id, "u").is_none());
        assert_eq!(r.di(Chi::Google, &id).as_deref(), Some("u"));
        assert_eq!(r.consuma(Chi::Google, &id).unwrap().verifica, v);
        assert!(r.consuma(Chi::Google, &id).is_none() && r.di(Chi::Google, &id).is_none() && r.consuma(Chi::Google, "inventato").is_none());
        for _ in 0..15 { r.nuova(Chi::Google, "u", "", ""); }
        assert!(r.0.lock().unwrap().len() == 10);
    }
    #[tokio::test]
    async fn ogni_gettone_solo_al_suo_servizio() {
        let gmail = [("imap.altro.it", 993, Tls::Tls), ("imap.gmail.com", 143, Tls::Tls), ("imap.gmail.com", 993, Tls::None), ("outlook.office365.com", 993, Tls::Tls)];
        let outlook = [("imap.altro.it", 993, Tls::Tls), ("outlook.office365.com", 143, Tls::Tls), ("outlook.office365.com", 993, Tls::None), ("imap.gmail.com", 993, Tls::Tls)];
        for (chi, sbagliati) in [(Chi::Google, gmail), (Chi::Microsoft, outlook)] {
            let (mut i, _) = server(chi, "a@x.it", true, None);
            (i.password, i.oauth) = ("rinnovo".into(), Some(cliente(chi)));
            for (h, p, t) in sbagliati { assert!(matches!(pronto(&Server { host: h.into(), port: p, tls: t, ..i.clone() }).await, Err(Errore::Interno(_))), "{h}") }
            assert_eq!(pronto(&Server { oauth: None, ..i }).await.unwrap().password, "rinnovo");
        }
        assert_eq!([true, false].map(|p| server(Chi::Microsoft, "a@x.it", p, None).1.host), ["smtp-mail.outlook.com", "smtp.office365.com"]);
    }
    #[test]
    fn indirizzi_senza_segreti() {
        for (chi, inizio) in [(Chi::Google, "https://accounts.google.com/"), (Chi::Microsoft, "https://login.microsoftonline.com/common/")] {
            let u = indirizzo_accesso(&cliente(chi), "https://p.it/auth/x/ritorno", "st", "vv", "a@x.it");
            assert!(u.starts_with(inizio) && u.contains("code_challenge_method=S256") && !u.contains("secret") && !u.contains("sss") && !u.contains("=vv"), "{u}");
        }
        assert!(format!("{:?}", cliente(Chi::Google)) == "Cliente(…)");
    }
    #[test]
    fn permessi_tutti_o_niente() {
        assert!(Chi::Google.bastano("openid https://mail.google.com/ email") && !Chi::Google.bastano("openid email https://www.googleapis.com/auth/gmail.readonly"));
        assert!(Chi::Microsoft.bastano("IMAP.AccessAsUser.All https://outlook.office.com/SMTP.Send") && !Chi::Microsoft.bastano(MS_IMAP) && !Chi::Microsoft.bastano(""));
    }
    #[test]
    fn errori_spiegati() {
        assert!(spiega(Chi::Microsoft, "invalid_request", "AADSTS7000218: The request body must contain").contains("avvisa chi lo gestisce (AADSTS7000218)"));
        assert!(spiega(Chi::Google, "invalid_client", "The OAuth client was not found.").contains("avvisa chi lo gestisce (invalid_client)"));
        assert!(spiega(Chi::Microsoft, "access_denied", "AADSTS90094: admin").contains("amministratore"));
        assert!(spiega(Chi::Google, "invalid_grant", "Token has been expired or revoked.").contains("Continua con Google"));
        for chi in [Chi::Google, Chi::Microsoft] { assert!(spiega(chi, "<b>x</b>", "<script>").ends_with("ha rifiutato la richiesta (bxb)")) }
    }
}
