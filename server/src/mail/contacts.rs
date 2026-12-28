//! Address book for the suggestions while writing: who writes to the user and whom the user writes to, read in the
//! background from the headers of the inbox and of Sent. Encrypted, one per mailbox; newsletters and automatic mail stay out.
use crate::{error::Esito, imap::values::compatta, mailbox::Posta, message as msg, rules::piana, types::{adesso, Categoria, Indirizzo}};
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, sync::Arc, time::Duration};

/// How far back the first reading goes, in each folder.
const INDIETRO: usize = 3000;
const A_PEZZI: usize = 200;
const TEMPO: Duration = Duration::from_secs(300);
/// The least useful ones are forgotten beyond this.
const MAX_PERSONE: usize = 5000;
const CAMPI: &str = "INTERNALDATE BODY.PEEK[HEADER.FIELDS (DATE FROM TO CC SUBJECT LIST-ID LIST-UNSUBSCRIBE PRECEDENCE AUTO-SUBMITTED REPLY-TO)]";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Persona { name: String, #[serde(default)] to: u32, #[serde(default)] from: u32, last: i64 }
impl Persona {
    /// Whom the user writes to matters much more than who writes; then the most recent.
    fn peso(&self, ora: i64) -> i64 {
        let giorni = (ora - self.last).max(0) / 86_400_000;
        i64::from(self.to.min(100)) * 5 + i64::from(self.from.min(50)) + if giorni < 30 { 10 } else if giorni < 180 { 4 } else { 0 }
    }
}
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Rubrica {
    /// Folder -> validity and last message read.
    folders: HashMap<String, (String, u32)>,
    people: HashMap<String, Persona>,
}
impl Rubrica {
    fn segna(&mut self, a: &Indirizzo, scritto: bool, quando: i64) {
        let k = a.address.trim().to_lowercase();
        if k.len() > 254 || !crate::compose::indirizzo_valido(&k) { return }
        let p = self.people.entry(k.clone()).or_default();
        if scritto { p.to += 1 } else { p.from += 1 }
        // The most recent name; an address repeated as a name says nothing.
        let n: String = a.name.trim().chars().filter(|c| !c.is_control()).take(100).collect();
        if !n.is_empty() && n.to_lowercase() != k && (quando >= p.last || p.name.is_empty()) { p.name = n }
        p.last = p.last.max(quando);
    }
    fn sfoltisci(&mut self, ora: i64) {
        if self.people.len() <= MAX_PERSONE { return }
        let mut l: Vec<(i64, i64, String)> = self.people.iter().map(|(k, p)| (p.peso(ora), p.last, k.clone())).collect();
        l.sort_unstable_by(|a, b| b.cmp(a));
        for (_, _, k) in l.split_off(MAX_PERSONE) { self.people.remove(&k); }
    }
}
/// The best addresses for what was typed: first where a word begins that way ("ros" -> "Anna Rossi"), then the rest.
/// `recenti`: whom the user wrote to from here, already in order. The user's own addresses come last.
pub fn suggerisci(q: &str, recenti: Vec<Indirizzo>, rubriche: &[Rubrica], miei: &HashSet<String>, ora: i64) -> Vec<Indirizzo> {
    let q = piana(q);
    if q.is_empty() { return vec![] }
    let mut l: HashMap<String, (i64, String)> = HashMap::new();
    for (i, a) in recenti.into_iter().enumerate() { l.insert(a.address.to_lowercase(), (60 - (i as i64).min(50), a.name)); }
    for (k, p) in rubriche.iter().flat_map(|r| &r.people) {
        let v = l.entry(k.clone()).or_default();
        v.0 += p.peso(ora);
        if v.1.is_empty() { v.1.clone_from(&p.name) }
    }
    let mut l: Vec<(bool, bool, i64, String, String)> = l.into_iter().filter_map(|(k, (peso, nome))| {
        let dove = format!("{} {k}", piana(&nome));
        if !dove.contains(&q) { return None }
        let inizio = dove.match_indices(&q).any(|(i, _)| !dove[..i].chars().next_back().is_some_and(char::is_alphanumeric));
        Some((!miei.contains(&k), inizio, peso, k, nome))
    }).collect();
    l.sort_unstable_by(|a, b| (b.0, b.1, b.2).cmp(&(a.0, a.1, a.2)).then_with(|| a.3.cmp(&b.3)));
    l.into_iter().take(8).map(|(_, _, _, address, name)| Indirizzo { name, address }).collect()
}

impl Posta {
    /// Suggestions for what is being typed, from every mailbox of the user.
    pub fn suggerimenti(&self, utente: &str, q: &str) -> Esito<Vec<Indirizzo>> {
        let rubriche: Vec<Rubrica> = self.db.rubriche(utente)?.iter().filter_map(|s| serde_json::from_str(s).ok()).collect();
        Ok(suggerisci(q, self.db.cerca_destinatari(utente, q)?, &rubriche, &self.db.miei_indirizzi(utente)?, adesso()))
    }
    /// Reads what arrived and what was sent since last time. If it stops halfway, next time it goes on from there.
    pub async fn aggiorna_rubrica(self: &Arc<Self>, utente: &str, casella: &str) {
        match tokio::time::timeout(TEMPO, self.leggi_rubrica(utente, casella)).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => tracing::warn!(casella, errore = %e, "rubrica non aggiornata"),
            Err(_) => tracing::info!(casella, "rubrica: continua la prossima volta"),
        }
    }
    async fn leggi_rubrica(&self, utente: &str, casella: &str) -> Esito<()> {
        let miei = self.db.miei_indirizzi(utente)?;
        let mut cartelle = vec![("INBOX".to_string(), false)];
        cartelle.extend(self.inviati(utente, &[casella.to_string()]).await.into_iter().map(|s| (s.cartella, true)));
        let mut r: Rubrica = self.db.rubrica(casella)?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        for (cartella, inviati) in cartelle {
            let mut i = self.presa_su(utente, casella, &crate::subscriptions::linea(casella)).await?;
            let a = i.riapri(&cartella).await?;
            // Numbered again by the server: only what comes from now on, or everyone would count twice.
            let ultimo = match r.folders.get(&cartella) {
                Some((v, u)) if *v == a.validita => *u,
                Some(_) => { let u = i.ultimo_uid().await?; r.folders.insert(cartella.clone(), (a.validita.clone(), u)); self.db.salva_rubrica(casella, &serde_json::to_string(&r).unwrap_or_default())?; u }
                None => 0,
            };
            if a.esistono == 0 { continue }
            let mut uids: Vec<u32> = i.prendi(&format!("{}:*", ultimo.saturating_add(1)), "UID", true).await?.into_iter().map(|m| m.uid).filter(|u| *u > ultimo).collect();
            uids.sort_unstable();
            uids.dedup();
            for pezzo in uids[uids.len().saturating_sub(INDIETRO)..].chunks(A_PEZZI) {
                for p in i.prendi(&compatta(pezzo), &format!("UID {CAMPI}"), true).await? {
                    let Some(h) = p.sezioni.first() else { continue };
                    let m = msg::leggi(h);
                    let quando = m.data.or(p.arrivo).unwrap_or(0).min(adesso());
                    if inviati { for x in m.a.iter().chain(&m.cc) { r.segna(x, true, quando) } }
                    else if m.categoria == Categoria::Person && let Some(x) = m.da.first().filter(|x| !miei.contains(&x.address.to_lowercase())) { r.segna(x, false, quando) }
                }
                r.folders.insert(cartella.clone(), (a.validita.clone(), pezzo[pezzo.len() - 1]));
                r.sfoltisci(adesso());
                self.db.salva_rubrica(casella, &serde_json::to_string(&r).unwrap_or_default())?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    const GIORNO: i64 = 86_400_000;
    fn a(name: &str, address: &str) -> Indirizzo { Indirizzo { name: name.into(), address: address.into() } }
    fn trova(q: &str, r: &[Rubrica], recenti: Vec<Indirizzo>) -> Vec<String> {
        suggerisci(q, recenti, r, &["io@example.com".to_string()].into(), 1000 * GIORNO).into_iter().map(|x| x.address).collect()
    }
    #[test]
    fn chi_conta_viene_prima() {
        let mut r = Rubrica::default();
        for _ in 0..9 { r.segna(&a("Marco Rossi", "marco@example.com"), false, 500 * GIORNO) }
        for _ in 0..3 { r.segna(&a("Anna Róssi", "anna@example.com"), true, 500 * GIORNO) }
        r.segna(&a("", "grossista@example.com"), true, 999 * GIORNO);
        r.segna(&a("Io Rossi", "IO@example.com"), true, 999 * GIORNO);
        // Whom one writes to first; "ros" in the middle of a word after; oneself at the end.
        assert_eq!(trova("ros", &[r], vec![]), ["anna@example.com", "marco@example.com", "grossista@example.com", "io@example.com"]);
    }
    #[test]
    fn nomi_e_doppioni() {
        let mut r = Rubrica::default();
        r.segna(&a("Vecchio nome", "Carla@Example.com"), false, 10);
        r.segna(&a("Carla Bianchi", "carla@example.com"), false, 20);
        r.segna(&a("carla@example.com", "carla@example.com"), false, 30);
        r.segna(&a("Rotto", "non un indirizzo"), false, 30);
        assert_eq!((r.people.len(), r.people["carla@example.com"].name.as_str(), r.people["carla@example.com"].from), (1, "Carla Bianchi", 3));
        // The same person written to from here appears once, with the name found in the mail.
        let l = suggerisci("carla", vec![a("", "carla@example.com")], &[r], &HashSet::new(), 0);
        assert_eq!((l.len(), l[0].name.as_str()), (1, "Carla Bianchi"));
        assert!(trova("", &[], vec![a("", "x@example.com")]).is_empty());
    }
    #[test]
    fn non_cresce_senza_fine() {
        let mut r = Rubrica::default();
        for n in 0..MAX_PERSONE + 10 { r.segna(&a("", &format!("p{n}@example.com")), false, n as i64) }
        r.segna(&a("", "cara@example.com"), true, 0);
        r.sfoltisci(1000 * GIORNO);
        assert_eq!(r.people.len(), MAX_PERSONE);
        assert!(r.people.contains_key("cara@example.com") && !r.people.contains_key("p0@example.com"));
    }
}
