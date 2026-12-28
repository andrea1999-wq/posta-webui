//! Signing in to mailboxes on their provider's site, Google or Microsoft: OAuth 2.0 with PKCE, no password. With Google
//! to calendars too, with a separate permission. Mail stays IMAP and SMTP, calendars CalDAV. The server only keeps the refresh token, encrypted like passwords; the
//! access token lives an hour in memory. Each goes only to whoever issued it: these mailboxes' servers can't be changed.
//! The server's manager registers the app once (from the settings or as the README says); Posta users only see the button. Microsoft's
//! is "public" and has no secrets; Google wants one, which stays in the server's configuration.
use crate::{crypto::{b64u, casuali, da_b64u, sha256}, error::{Errore, Esito}, types::*};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashMap, sync::{Arc, LazyLock, Mutex}, time::{Duration, Instant}};
use url::Url;

const MS_IMAP: &str = "https://outlook.office.com/IMAP.AccessAsUser.All";
const MS_SMTP: &str = "https://outlook.office.com/SMTP.Send";
/// Google has no narrower permission that works for IMAP and SMTP.
const GOOGLE: &str = "https://mail.google.com/";
/// The only one that works for CalDAV.
const GOOGLE_CALENDARI: &str = "https://www.googleapis.com/auth/calendar";
/// Only the files Posta itself creates.
const GOOGLE_FILE: &str = "https://www.googleapis.com/auth/drive.file";
/// Microsoft has nothing narrower that also creates links.
const MS_FILE: &str = "https://graph.microsoft.com/Files.ReadWrite";
const DURATA: Duration = Duration::from_secs(15 * 60);
/// The organisation Microsoft puts personal accounts under.
const PERSONALI: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Chi { Google, Microsoft }
impl Chi {
    pub fn da(s: &str) -> Option<Chi> { match s { "google" => Some(Chi::Google), "microsoft" => Some(Chi::Microsoft), _ => None } }
    /// How it's written in addresses and in the database.
    pub fn sigla(self) -> &'static str { match self { Chi::Google => "google", Chi::Microsoft => "microsoft" } }
    pub fn nome(self) -> &'static str { match self { Chi::Google => "Google", Chi::Microsoft => "Microsoft" } }
    /// Where the files go.
    pub fn disco(self) -> &'static str { match self { Chi::Google => "Google Drive", Chi::Microsoft => "OneDrive" } }
    /// Do the registered app's data have the right shape? Whether they really work only the first sign-in tells.
    pub fn valida(self, id: &str, segreto: &str) -> bool {
        match self {
            Chi::Google => id.ends_with(".apps.googleusercontent.com") && !segreto.is_empty() && [id, segreto].iter().all(|s| s.len() <= 300 && s.bytes().all(|b| b.is_ascii_graphic())),
            Chi::Microsoft => segreto.is_empty() && id.split('-').map(str::len).eq([8, 4, 4, 4, 12]) && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'),
        }
    }
}
/// Each permission is requested on its own: connecting mail doesn't also grant calendars.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scopo { Posta, Calendario, /** Drive or OneDrive, for files too big for a message. */ File }

/// Saves the new refresh token in place of the old one: Microsoft changes it at every use.
pub type Salva = Arc<dyn Fn(&str, &str) + Send + Sync>;
/// The app registered by the server's manager.
#[derive(Clone)]
pub struct Cliente { pub chi: Chi, pub uso: Scopo, pub id: String, /** Empty with Microsoft. */ pub segreto: String, /** Development only: a fake service. */ pub finto: Option<Url>, pub salva: Option<Salva> }
impl std::fmt::Debug for Cliente { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str("Cliente(…)") } }
impl Cliente {
    pub fn nuovo(chi: Chi, id: String, segreto: String) -> Self { Cliente { chi, uso: Scopo::Posta, id, segreto, finto: None, salva: None } }
    pub fn per(self, uso: Scopo) -> Self { Cliente { uso, ..self } }
    fn ambiti(&self) -> String {
        match (self.chi, self.uso) {
            (Chi::Google, Scopo::Posta) => format!("openid email {GOOGLE}"),
            (Chi::Google, Scopo::Calendario) => format!("openid email {GOOGLE_CALENDARI}"),
            (Chi::Google, Scopo::File) => format!("openid email {GOOGLE_FILE}"),
            (Chi::Microsoft, Scopo::File) => format!("openid email profile offline_access {MS_FILE}"),
            (Chi::Microsoft, _) => format!("openid email profile offline_access {MS_IMAP} {MS_SMTP}"),
        }
    }
    /// Were all the needed permissions granted? Google and Microsoft let people untick some.
    fn bastano(&self, dati: &str) -> bool {
        let dati = dati.to_lowercase();
        let ha = |a: &str| dati.split(' ').any(|s| match self.chi { Chi::Google => s == a, Chi::Microsoft => s.rsplit('/').next() == a.to_lowercase().rsplit('/').next() });
        match (self.chi, self.uso) { (Chi::Google, Scopo::Posta) => ha(GOOGLE), (Chi::Google, Scopo::Calendario) => ha(GOOGLE_CALENDARI), (Chi::Google, Scopo::File) => ha(GOOGLE_FILE), (Chi::Microsoft, Scopo::File) => ha(MS_FILE), (Chi::Microsoft, _) => ha(MS_IMAP) && ha(MS_SMTP) }
    }
}

/// (incoming, outgoing). Microsoft personal accounts send from another server.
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

/// Google calendars: the API listing them and the CalDAV root, where the events are.
pub fn calendari(c: &Cliente) -> (Url, Url) {
    let u = |vero: &str, finto: &str| c.finto.as_ref().map_or_else(|| Url::parse(vero), |f| f.join(finto)).expect("indirizzo");
    (u("https://www.googleapis.com/calendar/v3/users/me/calendarList", "/calendar/v3/users/me/calendarList"), u("https://apidata.googleusercontent.com/caldav/v2/", "/caldav/v2/"))
}

#[derive(Clone, Debug)]
pub enum Stato { Attesa, /** Mailbox connected, and possibly a warning. */ Fatto(String, Option<String>), Errore(String) }
struct Richiesta { chi: Chi, uso: Scopo, utente: String, verifica: String, colore: String, nome: String, nata: Instant, stato: Stato, usata: bool }
/// Sign-ins started and not yet finished. Each is valid only once, for a few minutes and for a single service.
#[derive(Default)]
pub struct Richieste(Mutex<HashMap<String, Richiesta>>);
pub struct Ritorno { pub uso: Scopo, pub utente: String, pub verifica: String, pub colore: String, pub nome: String }
impl Richieste {
    pub fn nuova(&self, chi: Chi, uso: Scopo, utente: &str, colore: &str, nome: &str) -> (String, String) {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        m.retain(|_, r| r.nata.elapsed() < DURATA);
        while m.values().filter(|r| r.utente == utente).count() >= 10 {
            let Some(k) = m.iter().filter(|r| r.1.utente == utente).min_by_key(|r| r.1.nata).map(|r| r.0.clone()) else { break };
            m.remove(&k);
        }
        let (id, verifica) = (b64u(&casuali::<32>()), b64u(&casuali::<48>()));
        m.insert(id.clone(), Richiesta { chi, uso, utente: utente.into(), verifica: verifica.clone(), colore: colore.into(), nome: nome.into(), nata: Instant::now(), stato: Stato::Attesa, usata: false });
        (id, verifica)
    }
    /// Whose a still valid sign-in is and what it's for, without consuming it.
    pub fn di(&self, chi: Chi, id: &str) -> Option<(String, Scopo)> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).get(id).filter(|r| r.chi == chi && !r.usata && r.nata.elapsed() < DURATA).map(|r| (r.utente.clone(), r.uso))
    }
    /// The return from the site: the second time it's no longer valid.
    pub fn consuma(&self, chi: Chi, id: &str) -> Option<Ritorno> {
        let mut m = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let r = m.get_mut(id).filter(|r| r.chi == chi && !r.usata && r.nata.elapsed() < DURATA)?;
        r.usata = true;
        Some(Ritorno { uso: r.uso, utente: r.utente.clone(), verifica: std::mem::take(&mut r.verifica), colore: r.colore.clone(), nome: r.nome.clone() })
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
    u.query_pairs_mut().clear().extend_pairs([("client_id", c.id.as_str()), ("redirect_uri", ritorno), ("response_type", "code"), ("scope", &c.ambiti()),
        ("state", stato), ("code_challenge", &b64u(&sha256(verifica.as_bytes()))), ("code_challenge_method", "S256")]);
    u.query_pairs_mut().extend_pairs(match c.chi {
        // Without "consent" Google only gives the refresh token the first time.
        Chi::Google => [("access_type", "offline"), ("prompt", "consent select_account")],
        Chi::Microsoft => [("response_mode", "query"), ("prompt", "select_account")],
    });
    if !email.is_empty() { u.query_pairs_mut().append_pair("login_hint", email); }
    u.into()
}
/// "AADSTS65001" and the like: it's the code to look up when something goes wrong with Microsoft.
fn codice(descrizione: &str) -> Option<String> {
    let c: String = descrizione[descrizione.find("AADSTS")?..].chars().take_while(char::is_ascii_alphanumeric).take(16).collect();
    Some(c)
}
/// Explains a refusal without ever repeating its text as is.
pub fn spiega(chi: Chi, uso: Scopo, errore: &str, descrizione: &str) -> String {
    let c = if chi == Chi::Microsoft { codice(descrizione).unwrap_or_default() } else { String::new() };
    let n = chi.nome();
    match (chi, errore, c.as_str()) {
        (_, _, "AADSTS65001" | "AADSTS90094" | "AADSTS90095" | "AADSTS900941") => tr!("Serve l'approvazione dell'amministratore dell'organizzazione ({0})", c),
        // The app is badly registered: Posta users can't do anything about it, the server's manager finds the code in the README.
        (Chi::Microsoft, _, "AADSTS7000218" | "AADSTS50011" | "AADSTS700016") | (_, "invalid_client" | "unauthorized_client" | "deleted_client" | "redirect_uri_mismatch", _) => tr!("Su questo server l'accesso con {0} non è impostato bene: avvisa chi lo gestisce ({1})", n, if c.is_empty() { errore } else { &c }),
        (Chi::Google, "admin_policy_enforced", _) => tr!("L'amministratore dell'organizzazione non permette a Posta di entrare"),
        (_, "access_denied", "") => tr!("Hai annullato l'accesso con {0}", n),
        (_, "invalid_grant" | "interaction_required" | "consent_required", _) if uso == Scopo::Calendario => tr!("{0} ha chiuso l'accesso ai calendari: ricollegali da Calendari con \"Continua con {0}\"", n),
        (_, "invalid_grant" | "interaction_required" | "consent_required", _) if uso == Scopo::File => tr!("{0} ha chiuso l'accesso: scollegalo e ricollegalo da Impostazioni, Scrittura", chi.disco()),
        (_, "invalid_grant" | "interaction_required" | "consent_required", _) => tr!("{0} ha chiuso l'accesso a questa casella: ricollegala da Caselle con \"Continua con {0}\"{1}", n, if c.is_empty() { String::new() } else { format!(" ({c})") }),
        (_, e, _) => tr!("{0} ha rifiutato la richiesta ({1})", n, if c.is_empty() { e.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(40).collect() } else { c }),
    }
}
/// The mail server didn't accept the token.
pub fn rifiuto_imap(chi: Chi) -> String {
    match chi {
        Chi::Google => tr!("Google ha rifiutato l'accesso IMAP: ricollega la casella con \"Continua con Google\""),
        Chi::Microsoft => tr!("Microsoft ha rifiutato l'accesso IMAP: ricollega la casella con \"Continua con Microsoft\" oppure chiedi all'amministratore se IMAP è acceso"),
    }
}
async fn manda(c: &Cliente, dove: Dove, campi: &[(&str, &str)]) -> Esito<(reqwest::StatusCode, Value)> {
    static HTTP: LazyLock<reqwest::Client> = LazyLock::new(crate::network::client_http);
    let http = if c.finto.is_some() { reqwest::Client::builder().tls_backend_preconfigured(crate::network::config_tls()).no_proxy().build().expect("client HTTP") } else { HTTP.clone() };
    let muto = || Errore::Rete(tr!("{0} in questo momento non risponde", c.chi.nome()));
    let corpo = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(campi).finish();
    let r = http.post(indirizzo(c, dove)).header("content-type", "application/x-www-form-urlencoded").body(corpo).send().await.map_err(|_| muto())?;
    let (stato, testo) = (r.status(), r.text().await.map_err(|_| muto())?);
    if stato.is_server_error() || stato.as_u16() == 429 { return Err(muto()) }
    Ok((stato, serde_json::from_str(&testo).unwrap_or_default()))
}
async fn chiedi(c: &Cliente, campi: &[(&str, &str)]) -> Esito<Value> {
    let ambiti = c.ambiti();
    let suoi = match c.chi { Chi::Google => ("client_secret", c.segreto.as_str()), Chi::Microsoft => ("scope", ambiti.as_str()) };
    let (stato, v) = manda(c, Dove::Gettoni, &[campi, &[("client_id", c.id.as_str()), suoi]].concat()).await?;
    if stato.is_success() { return Ok(v) }
    Err(Errore::Server(spiega(c.chi, c.uso, v["error"].as_str().unwrap_or_default(), v["error_description"].as_str().unwrap_or_default())))
}
pub struct Accesso { /** Name used to sign in. */ pub utente: String, pub email: String, /** Outlook.com and the like. */ pub personale: bool, pub rinnovo: String }
/// Exchanges the returned code for the tokens and reads whose mailbox it is.
pub async fn scambia(c: &Cliente, codice: &str, verifica: &str, ritorno: &str) -> Esito<Accesso> {
    let n = c.chi.nome();
    let v = chiedi(c, &[("grant_type", "authorization_code"), ("code", codice), ("code_verifier", verifica), ("redirect_uri", ritorno)]).await?;
    if !c.bastano(v["scope"].as_str().unwrap_or_default()) {
        return Err(Errore::Dati(match c.uso { Scopo::Posta => tr!("Non hai dato a Posta il permesso di leggere e inviare la posta: riprova e lascia tutte le spunte"), Scopo::Calendario => tr!("Non hai dato a Posta il permesso di vedere e cambiare i calendari: riprova e lascia tutte le spunte"), Scopo::File => tr!("Non hai dato a Posta il permesso di caricare file: riprova e lascia tutte le spunte") }))
    }
    // It comes straight from Google or Microsoft over TLS: the token's signature adds nothing.
    let id: Value = v["id_token"].as_str().and_then(|t| t.split('.').nth(1)).and_then(da_b64u).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let campo = |k: &str| id[k].as_str().filter(|e| id["aud"] == c.id.as_str() && crate::compose::indirizzo_valido(e)).map(String::from);
    let ignoto = || Errore::Server(tr!("{0} non ha detto di chi è la casella", n));
    let (utente, email) = match c.chi {
        Chi::Google => { let e = campo("email").filter(|_| id["email_verified"] == true).ok_or_else(ignoto)?; (e.clone(), e) }
        // With Microsoft "email" can be written by the administrator of another organisation: we show it, but sign in with the other name.
        Chi::Microsoft => { let u = campo("preferred_username").or_else(|| campo("email")).ok_or_else(ignoto)?; (u.clone(), campo("email").unwrap_or(u)) }
    };
    let rinnovo = v["refresh_token"].as_str().unwrap_or_default().to_string();
    if rinnovo.is_empty() { return Err(Errore::Server(tr!("{0} non ha dato un accesso duraturo: riprova", n))) }
    Ok(Accesso { utente, email, personale: id["tid"] == PERSONALI, rinnovo })
}
/// Closes the access on Google's side too. Microsoft doesn't allow it: the token expires by itself if unused.
pub async fn revoca(c: &Cliente, rinnovo: &str) -> Esito<()> {
    if c.chi != Chi::Google { return Ok(()) }
    let (stato, v) = manda(c, Dove::Revoca, &[("token", rinnovo)]).await?;
    // "invalid_token": it was already closed.
    if stato.is_success() || v["error"] == "invalid_token" { Ok(()) } else { Err(Errore::Server(spiega(c.chi, c.uso, v["error"].as_str().unwrap_or_default(), ""))) }
}

static GETTONI: LazyLock<Mutex<HashMap<Vec<u8>, (String, Instant)>>> = LazyLock::new(Default::default);
/// One refresh at a time per mailbox: with Microsoft two at once would steal each other's token.
static TURNI: LazyLock<Mutex<HashMap<Vec<u8>, Arc<tokio::sync::Mutex<()>>>>> = LazyLock::new(Default::default);
/// The mailbox, not the refresh token: Microsoft's changes at every use.
fn chiave(c: &Cliente, utente: &str) -> Vec<u8> { sha256(format!("{}\0{:?}\0{}\0{utente}", c.chi.sigla(), c.uso, c.id).as_bytes()) }
/// The access token of `utente`, valid for an hour: obtained from the refresh token if there isn't a good one yet.
pub async fn gettone(c: &Cliente, utente: &str, rinnovo: &str) -> Esito<String> {
    let k = chiave(c, utente);
    let leggi = || GETTONI.lock().unwrap_or_else(|e| e.into_inner()).get(&k).filter(|g| g.1 > Instant::now()).map(|g| g.0.clone());
    if let Some(g) = leggi() { return Ok(g) }
    let turno = TURNI.lock().unwrap_or_else(|e| e.into_inner()).entry(k.clone()).or_default().clone();
    let _turno = turno.lock().await;
    if let Some(g) = leggi() { return Ok(g) }
    let v = chiedi(c, &[("grant_type", "refresh_token"), ("refresh_token", rinnovo)]).await?;
    let g = v["access_token"].as_str().filter(|g| !g.is_empty() && g.bytes().all(|b| b.is_ascii_graphic())).ok_or_else(|| Errore::Server(tr!("{0} non ha dato l'accesso", c.chi.nome())))?.to_string();
    if let (Some(n), Some(salva)) = (v["refresh_token"].as_str().filter(|n| !n.is_empty() && *n != rinnovo), &c.salva) { salva(rinnovo, n) }
    let vale = Duration::from_secs(v["expires_in"].as_u64().unwrap_or(300).clamp(120, 86_400) - 90);
    let mut m = GETTONI.lock().unwrap_or_else(|e| e.into_inner());
    m.retain(|_, g| g.1 > Instant::now());
    m.insert(k, (g.clone(), Instant::now() + vale));
    Ok(g)
}
/// Puts the access token in place of the refresh token; mailboxes with a password stay as they are.
pub async fn pronto(s: &Server) -> Esito<Server> {
    let Some(c) = &s.oauth else { return Ok(s.clone()) };
    // Extra safeguard: a token must never end up on another server.
    if !suo(s, c) { return Err(Errore::Interno(format!("casella {} con un server diverso", c.chi.nome()))) }
    let g = gettone(c, &s.user, &s.password).await?;
    Ok(Server { password: g, ..s.clone() })
}
/// The sign-in was refused or the mailbox was reconnected or removed: next time a new one is requested.
pub fn scorda(s: &Server) { if let Some(c) = &s.oauth { dimentica(c, &s.user) } }
pub fn dimentica(c: &Cliente, utente: &str) { GETTONI.lock().unwrap_or_else(|e| e.into_inner()).remove(&chiave(c, utente)); }

#[cfg(test)]
mod prove {
    use super::*;
    fn cliente(chi: Chi) -> Cliente { Cliente { chi, uso: Scopo::Posta, id: "i".into(), segreto: "sss".into(), finto: None, salva: None } }
    #[test]
    fn richieste_una_volta_sola() {
        let r = Richieste::default();
        let (id, v) = r.nuova(Chi::Google, Scopo::Calendario, "u", "#112233", "Anna");
        assert!(v.len() >= 43 && r.stato(Chi::Google, &id, "altro").is_none() && matches!(r.stato(Chi::Google, &id, "u"), Some(Stato::Attesa)));
        // One service's return isn't valid for the other.
        assert!(r.consuma(Chi::Microsoft, &id).is_none() && r.di(Chi::Microsoft, &id).is_none() && r.stato(Chi::Microsoft, &id, "u").is_none());
        assert_eq!(r.di(Chi::Google, &id), Some(("u".into(), Scopo::Calendario)));
        assert_eq!(r.consuma(Chi::Google, &id).unwrap().verifica, v);
        assert!(r.consuma(Chi::Google, &id).is_none() && r.di(Chi::Google, &id).is_none() && r.consuma(Chi::Google, "inventato").is_none());
        for _ in 0..15 { r.nuova(Chi::Google, Scopo::Posta, "u", "", ""); }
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
        let (g, m) = (cliente(Chi::Google), cliente(Chi::Microsoft));
        assert!(g.bastano("openid https://mail.google.com/ email") && !g.bastano("openid email https://www.googleapis.com/auth/gmail.readonly"));
        assert!(m.bastano("IMAP.AccessAsUser.All https://outlook.office.com/SMTP.Send") && !m.bastano(MS_IMAP) && !m.bastano(""));
        // Mail and calendars are two permissions: one can't do the other's work.
        let c = cliente(Chi::Google).per(Scopo::Calendario);
        assert!(!c.ambiti().contains(GOOGLE) && !g.ambiti().contains(GOOGLE_CALENDARI) && !c.bastano(&g.ambiti()) && !g.bastano(&c.ambiti()) && c.bastano(&c.ambiti()));
        for chi in [Chi::Google, Chi::Microsoft] {
            let (f, p) = (cliente(chi).per(Scopo::File), cliente(chi));
            assert!(f.bastano(&f.ambiti()) && !f.bastano(&p.ambiti()) && !p.bastano(&f.ambiti()) && chiave(&f, "a@example.com") != chiave(&p, "a@example.com"));
        }
        assert!(!c.bastano("openid email https://www.googleapis.com/auth/calendar.readonly") && chiave(&c, "a@example.com") != chiave(&g, "a@example.com"));
    }
    #[test]
    fn errori_spiegati() {
        assert!(spiega(Chi::Microsoft, Scopo::Posta, "invalid_request", "AADSTS7000218: The request body must contain").contains("avvisa chi lo gestisce (AADSTS7000218)"));
        assert!(spiega(Chi::Google, Scopo::Posta, "invalid_client", "The OAuth client was not found.").contains("avvisa chi lo gestisce (invalid_client)"));
        assert!(spiega(Chi::Microsoft, Scopo::Posta, "access_denied", "AADSTS90094: admin").contains("amministratore"));
        assert!(spiega(Chi::Google, Scopo::Posta, "invalid_grant", "Token has been expired or revoked.").contains("Continua con Google"));
        assert!(spiega(Chi::Google, Scopo::Calendario, "invalid_grant", "").contains("ai calendari"));
        for chi in [Chi::Google, Chi::Microsoft] { assert!(spiega(chi, Scopo::Posta, "<b>x</b>", "<script>").ends_with("ha rifiutato la richiesta (bxb)")) }
    }
}
