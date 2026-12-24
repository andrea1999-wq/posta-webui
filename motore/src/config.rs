//! Configurazione dalle variabili d'ambiente. Senza `POSTA_SVILUPPO=1` valgono sempre le regole severe.
use crate::oauth::{Chi, Cliente};
use std::{collections::HashMap, net::SocketAddr, path::PathBuf};
use url::Url;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Registrazione { Aperta, Primo, Chiusa }

#[derive(Clone, Debug)]
pub struct Config {
    pub ascolto: SocketAddr,
    pub base: Url,
    pub chiave: String,
    pub dati: PathBuf,
    pub web: PathBuf,
    /// Il server sta dietro un solo proxy fidato: l'indirizzo del client è l'ultimo di X-Forwarded-For.
    pub proxy: bool,
    pub registrazione: Registrazione,
    /// Permette server IMAP/SMTP su indirizzi interni.
    pub host_interni: bool,
    pub max_messaggio: usize,
    pub max_allegati: usize,
    pub vapid_contatto: String,
    /// Socket di clamd, se sul server c'è un antivirus.
    pub antivirus: Option<PathBuf>,
    /// Solo sviluppo: accesso senza password su /auth/dev-login.
    pub sviluppo: bool,
    /// Solo sviluppo: le immagini remote si chiedono a questo indirizzo invece che alla rete.
    pub immagini_finte: Option<Url>,
    /// Solo sviluppo: le disiscrizioni si mandano a questo indirizzo.
    pub disdette_finte: Option<Url>,
    /// Solo sviluppo: le notifiche push si consegnano a questo indirizzo.
    pub push_finto: Option<Url>,
    /// Solo sviluppo: le configurazioni automatiche si chiedono a questo indirizzo.
    pub ricerca_finta: Option<Url>,
    /// Le app registrate da chi gestisce il server per entrare dal sito di Google e Microsoft. Chi usa Posta non le vede.
    pub oauth: HashMap<Chi, Cliente>,
}

impl Config {
    pub fn da_ambiente(leggi: impl Fn(&str) -> Option<String>) -> Result<Config, String> {
        let v = |n: &str| leggi(n).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let si = |n: &str| v(n).is_some_and(|s| ["1", "si", "sì", "true", "yes", "on"].contains(&s.to_lowercase().as_str()));
        let mb = |n: &str, d: usize| -> Result<usize, String> {
            v(n).map_or(Ok(d), |s| s.parse().map_err(|_| format!("{n} deve essere un numero"))).map(|m| m * 1024 * 1024)
        };
        let sviluppo = si("POSTA_SVILUPPO");
        let ascolto: SocketAddr = v("POSTA_ASCOLTO").unwrap_or("127.0.0.1:8080".into()).parse().map_err(|_| "POSTA_ASCOLTO deve essere indirizzo:porta")?;
        // La chiave può stare in un file (segreti di Docker/systemd), così non compare nell'ambiente.
        let chiave = match v("POSTA_CHIAVE_FILE") {
            Some(f) => std::fs::read_to_string(&f).map_err(|e| format!("POSTA_CHIAVE_FILE: {e}"))?.trim().to_string(),
            None => v("POSTA_CHIAVE").unwrap_or_default(),
        };
        if chiave.len() < 32 {
            return Err("POSTA_CHIAVE (o POSTA_CHIAVE_FILE) deve contenere almeno 32 caratteri casuali".into());
        }
        let base = Url::parse(&v("POSTA_INDIRIZZO").unwrap_or(format!("http://localhost:{}", ascolto.port()))).map_err(|_| "POSTA_INDIRIZZO non è un indirizzo valido")?;
        let host = base.host_str().ok_or("POSTA_INDIRIZZO non ha un nome host")?.to_string();
        if base.scheme() != "https" && !sviluppo && !["localhost", "127.0.0.1"].contains(&host.as_str()) {
            return Err("POSTA_INDIRIZZO deve essere https: senza, password e posta viaggerebbero in chiaro".into());
        }
        if sviluppo && (!ascolto.ip().is_loopback() || !["localhost", "127.0.0.1"].contains(&host.as_str())) {
            return Err("POSTA_SVILUPPO lascia entrare senza password: funziona solo su localhost".into());
        }
        let registrazione = match v("POSTA_REGISTRAZIONE").unwrap_or("chiusa".into()).as_str() {
            "aperta" => Registrazione::Aperta,
            "primo" => Registrazione::Primo,
            "chiusa" => Registrazione::Chiusa,
            _ => return Err("POSTA_REGISTRAZIONE deve essere aperta, primo o chiusa".into()),
        };
        let finto = |n: &str| v(n).filter(|_| sviluppo).and_then(|s| Url::parse(&s).ok());
        let mut oauth = HashMap::new();
        // I servizi finti delle prove hanno le porte di IMAP e SMTP nella domanda (`?imap=…&smtp=…`).
        let mut app = |chi, id: &str, segreto: &str, prova| { oauth.insert(chi, Cliente { chi, uso: crate::oauth::Scopo::Posta, id: id.into(), segreto: segreto.into(), finto: finto(prova), salva: None }); };
        if let Some(f) = v("POSTA_GOOGLE_FILE") {
            // Il file così come lo dà Google. Gli errori non ne riportano mai il contenuto.
            let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&f).map_err(|e| format!("POSTA_GOOGLE_FILE: {e}"))?).unwrap_or_default();
            let campo = |k: &str| j["web"][k].as_str().filter(|s| s.len() <= 300 && s.bytes().all(|b| b.is_ascii_graphic())).unwrap_or_default();
            let (id, segreto) = (campo("client_id"), campo("client_secret"));
            if !id.ends_with(".apps.googleusercontent.com") || segreto.is_empty() { return Err("POSTA_GOOGLE_FILE deve essere il file JSON di un client \"Applicazione web\" scaricato da Google, con il segreto".into()) }
            app(Chi::Google, id, segreto, "POSTA_PROVA_GOOGLE");
        }
        if let Some(id) = v("POSTA_MICROSOFT_ID") {
            if !id.split('-').map(str::len).eq([8, 4, 4, 4, 12]) || !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') { return Err("POSTA_MICROSOFT_ID ha questa forma: 00000000-0000-0000-0000-000000000000".into()) }
            app(Chi::Microsoft, &id.to_lowercase(), "", "POSTA_PROVA_MICROSOFT");
        }
        Ok(Config {
            ascolto,
            chiave,
            dati: v("POSTA_DATI").unwrap_or("./dati".into()).into(),
            web: v("POSTA_WEB").unwrap_or("./dist/web".into()).into(),
            proxy: si("POSTA_PROXY"),
            registrazione,
            host_interni: si("POSTA_HOST_INTERNI"),
            max_messaggio: mb("POSTA_MAX_MESSAGGIO_MB", 50)?,
            max_allegati: mb("POSTA_MAX_ALLEGATI_MB", 25)?,
            vapid_contatto: v("POSTA_PUSH_CONTATTO").unwrap_or(if base.scheme() == "https" { base.origin().ascii_serialization() } else { format!("mailto:postmaster@{host}") }),
            antivirus: v("POSTA_ANTIVIRUS").map(PathBuf::from),
            immagini_finte: finto("POSTA_PROVA_IMMAGINI"),
            disdette_finte: finto("POSTA_PROVA_DISDETTE"),
            push_finto: finto("POSTA_PROVA_PUSH"),
            ricerca_finta: finto("POSTA_PROVA_RICERCA"),
            oauth,
            sviluppo,
            base,
        })
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    fn con(v: &[(&str, &str)]) -> Result<Config, String> {
        Config::da_ambiente(|n| v.iter().find(|x| x.0 == n).map(|x| x.1.to_string()))
    }
    const K: (&str, &str) = ("POSTA_CHIAVE", "0123456789012345678901234567890123");
    #[test]
    fn severa_di_serie() {
        assert!(con(&[]).is_err());
        let c = con(&[K]).unwrap();
        assert!(c.registrazione == Registrazione::Chiusa && !c.host_interni && !c.sviluppo && !c.proxy);
        assert!(con(&[K, ("POSTA_INDIRIZZO", "http://posta.example.com")]).is_err());
        assert!(con(&[K, ("POSTA_INDIRIZZO", "https://posta.example.com")]).is_ok());
        for x in [("POSTA_INDIRIZZO", "https://posta.example.com"), ("POSTA_ASCOLTO", "0.0.0.0:8080")] { assert!(con(&[K, ("POSTA_SVILUPPO", "1"), x]).is_err()) }
        let c = con(&[K, ("POSTA_PROVA_IMMAGINI", "http://127.0.0.1:1"), ("POSTA_PROVA_MICROSOFT", "http://127.0.0.1:1"), ("POSTA_MICROSOFT_ID", "AAAAAAAA-2222-3333-4444-555555555555")]).unwrap();
        assert!(c.immagini_finte.is_none() && c.oauth.len() == 1 && c.oauth[&Chi::Microsoft].finto.is_none() && c.oauth[&Chi::Microsoft].id.starts_with("aaaaaaaa-"));
    }
    #[test]
    fn app_di_google_e_microsoft() {
        assert!(con(&[K]).unwrap().oauth.is_empty());
        for id in ["altro", "11111111-2222-3333-4444-55555555555", "1111111g-2222-3333-4444-555555555555"] { assert!(con(&[K, ("POSTA_MICROSOFT_ID", id)]).is_err(), "{id}") }
        let f = std::env::temp_dir().join(format!("posta-google-{}", crate::cifra::nuovo_id()));
        let prova = |t: &str| { std::fs::write(&f, t).unwrap(); con(&[K, ("POSTA_GOOGLE_FILE", f.to_str().unwrap())]) };
        let c = prova(r#"{"web":{"client_id":"1-a.apps.googleusercontent.com","client_secret":"sss","redirect_uris":[]}}"#).unwrap();
        assert!(c.oauth[&Chi::Google].id == "1-a.apps.googleusercontent.com" && c.oauth[&Chi::Google].segreto == "sss" && !format!("{:?}", c.oauth).contains("sss"));
        // Un client per programmi da PC, un ID che non è di Google, un segreto mancante, un file che non c'entra.
        for t in [r#"{"installed":{"client_id":"1-a.apps.googleusercontent.com","client_secret":"sss"}}"#, r#"{"web":{"client_id":"altro","client_secret":"sss"}}"#, r#"{"web":{"client_id":"1-a.apps.googleusercontent.com"}}"#, "sss"] {
            assert!(prova(t).is_err_and(|e| !e.contains("sss")), "{t}")
        }
        std::fs::remove_file(&f).unwrap();
        assert!(con(&[K, ("POSTA_GOOGLE_FILE", f.to_str().unwrap())]).is_err());
    }
}
