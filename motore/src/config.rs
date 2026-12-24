//! Configurazione dalle variabili d'ambiente. Senza `POSTA_SVILUPPO=1` valgono sempre le regole severe.
use std::{net::SocketAddr, path::PathBuf};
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
    /// Solo sviluppo: un Microsoft finto, con le porte di IMAP e SMTP nella domanda (`?imap=…&smtp=…`).
    pub microsoft_finto: Option<Url>,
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
            microsoft_finto: finto("POSTA_PROVA_MICROSOFT"),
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
        assert!(con(&[K, ("POSTA_PROVA_IMMAGINI", "http://127.0.0.1:1")]).unwrap().immagini_finte.is_none());
    }
}
