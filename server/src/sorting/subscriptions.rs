//! Who sends newsletters and lists, mailbox by mailbox. Taken from the headers of inbox mail, a chunk at
//! a time from the newest and on a separate connection, so the reader doesn't wait. It's done in the background, every
//! so often, not when the page opens. Stays only in memory: after a restart it's read again, then only what changed is looked at.
use crate::{error::{Errore, Esito}, imap::{P, values::compatta}, language, message::{self as msg, Disdetta}, mailbox::Posta, types::*};
use futures::future::join_all;
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, sync::{Arc, Mutex, MutexGuard}, time::{Duration, Instant}};
use tokio::{task::JoinHandle, time::timeout};

/// Past this many messages per mailbox the oldest aren't looked at, and we say so.
const MAX_LETTI: usize = 50_000;
const A_PEZZI: usize = 300;
/// How long to wait for the reading before answering with what is already known.
const ATTESA: Duration = Duration::from_millis(1500);
const TEMPO: Duration = Duration::from_secs(15 * 60);
/// How long a failed or partial reading holds before whoever opens the page has it tried again.
const FRESCA: Duration = Duration::from_secs(20);
/// How often each mailbox is read again in the background. Longer than idle connections last, so none stays open just for this.
const PERIODO: Duration = Duration::from_secs(30 * 60);
/// After a start the mailboxes on screen come first.
const PRIMA: Duration = Duration::from_secs(15);
const GIRO: Duration = Duration::from_secs(60);
/// Only the mail of the last three months (in ms) is looked at: whoever hasn't written since has already stopped.
const FERMA: i64 = 92 * 24 * 3600 * 1000;

/// After the request what was already leaving may still arrive: the apps say "still writing" past the same days.
const PAZIENZA: i64 = 3 * 24 * 3600 * 1000;

/// Asked to stop: out of the list, unless they still write days later.
pub fn ha_smesso(chiesto: Option<i64>, ultima: i64) -> bool { chiesto.is_some_and(|t| ultima - t <= PAZIENZA) }
/// A message sent to these people with this subject is the one the list wants to stop writing (`mailto` of its headers).
fn chiede(mailto: &str, a: &[Indirizzo], oggetto: &str) -> bool {
    let Ok(u) = url::Url::parse(mailto) else { return false };
    let dove = percent_encoding::percent_decode_str(u.path()).decode_utf8_lossy().to_lowercase();
    // A plus is a space for some programs and a plus for others.
    let piano = |s: &str| s.replace('+', " ").trim().to_lowercase();
    let voluto = u.query_pairs().find(|(k, _)| k.eq_ignore_ascii_case("subject")).map(|(_, v)| piano(&v));
    dove.split(',').any(|d| a.iter().any(|x| x.address.to_lowercase() == d.trim())) && voluto.is_none_or(|v| v.is_empty() || v == piano(oggetto))
}

struct Voce { da: Indirizzo, arrivo: i64, disdetta: Option<Disdetta>, categoria: Categoria }
impl Voce {
    /// Recent list mail. What the user said about the sender counts more than the headers.
    fn conta(&self, corrette: &HashMap<String, Categoria>) -> bool {
        self.arrivo >= adesso() - FERMA && *corrette.get(&self.da.address.to_lowercase()).unwrap_or(&self.categoria) == Categoria::Newsletter
    }
}
/// A day as IMAP searches write it: "05-Mar-2026".
fn giorno_imap(ms: i64) -> String {
    let t = time::OffsetDateTime::from_unix_timestamp(ms / 1000).unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    format!("{:02}-{}-{}", t.day(), &t.month().to_string()[..3], t.year())
}
#[derive(Default)]
struct Raccolta {
    validita: String, visti: HashSet<u32>, voci: HashMap<u32, Voce>, totale: usize, tagliata: bool,
    in_corso: bool, finita: Option<Instant>, errore: Option<String>,
    /// Read in full at least once: only then "all their mail" is really all of it.
    completa: bool,
    /// Mail arrived since the last reading: whoever opens the page has it read again. The background round doesn't hurry for it.
    arrivi: bool,
}
#[derive(Default)]
pub struct Iscrizioni(Mutex<HashMap<String, Raccolta>>);
impl Iscrizioni {
    fn blocca(&self) -> MutexGuard<'_, HashMap<String, Raccolta>> { self.0.lock().unwrap_or_else(|e| e.into_inner()) }
    pub fn dimentica(&self, casella: &str) { self.blocca().remove(casella); }
    /// Messages no longer in the inbox.
    pub fn togli(&self, casella: &str, uids: &[u32]) {
        if let Some(r) = self.blocca().get_mut(casella) { for u in uids { r.voci.remove(u); r.visti.remove(u); } }
    }
    pub fn arrivata(&self, casella: &str) { if let Some(r) = self.blocca().get_mut(casella) { r.arrivi = true } }
    /// Something came back to the inbox: read again right away next time.
    pub fn invecchia(&self, casella: &str) { if let Some(r) = self.blocca().get_mut(casella) { r.finita = None } }
}
pub fn linea(casella: &str) -> String { format!("{casella}\0liste") }

/// If it's list mail: who sends it and, if possible, how to stop receiving it.
fn voce(intestazioni: &[u8], arrivo: Option<i64>) -> Option<Voce> {
    let r = msg::riepilogo(intestazioni, None, 0, None);
    // In a mailbox copied from another provider everything arrived on the day of the copy: the date written in the message counts.
    let arrivo = match arrivo { Some(a) if r.arrivo > 0 => a.min(r.arrivo), Some(a) => a, None => r.arrivo };
    let l = msg::leggi(intestazioni);
    // With a forged sender, asking to leave only confirms the address is alive.
    let falso = msg::dominio_mittente(&l).is_some_and(|d| msg::dmarc_fallito(&l, &d));
    let disdetta = l.disdetta.filter(|_| !falso);
    if disdetta.is_none() && r.category != Categoria::Newsletter { return None }
    Some(Voce { da: r.from.into_iter().next().filter(|a| a.address.contains('@'))?, arrivo, disdetta, categoria: r.category })
}

impl Posta {
    async fn leggi_liste(&self, utente: &str, casella: &str) -> Esito<()> {
        let mut i = self.presa_su(utente, casella, &linea(casella)).await?;
        let a = i.riapri("INBOX").await?;
        // A day more: servers count days in their own time zone.
        let da_quando = format!("SINCE {}", giorno_imap(adesso() - FERMA - 24 * 3600 * 1000));
        let mut tutti = if a.esistono == 0 { vec![] } else { i.cerca(&[P::C(&da_quando)], true).await? };
        tutti.sort_unstable_by(|a, b| b.cmp(a));
        tutti.dedup();
        let tagliata = tutti.len() > MAX_LETTI;
        tutti.truncate(MAX_LETTI);
        let mancano: Vec<u32> = {
            let mut l = self.iscrizioni.blocca();
            let Some(r) = l.get_mut(casella) else { return Ok(()) };
            if r.validita != a.validita { (r.validita, r.completa) = (a.validita.clone(), false); r.visti.clear(); r.voci.clear(); }
            let ci_sono: HashSet<u32> = tutti.iter().copied().collect();
            r.visti.retain(|u| ci_sono.contains(u));
            r.voci.retain(|u, _| ci_sono.contains(u));
            (r.totale, r.tagliata) = (tutti.len(), tagliata);
            tutti.into_iter().filter(|u| !r.visti.contains(u)).collect()
        };
        for pezzo in mancano.chunks(A_PEZZI) {
            let presi = i.prendi(&compatta(pezzo), &format!("UID INTERNALDATE {}", msg::INTESTAZIONI_LISTE), true).await?;
            let nuove: Vec<(u32, Voce)> = presi.iter().filter_map(|p| Some((p.uid, voce(p.sezioni.first()?, p.arrivo)?))).collect();
            let mut l = self.iscrizioni.blocca();
            // Mailbox removed or changed meanwhile.
            let Some(r) = l.get_mut(casella).filter(|r| r.validita == a.validita) else { return Ok(()) };
            r.visti.extend(pezzo);
            r.voci.extend(nuove);
        }
        Ok(())
    }
    /// Keeps the lists of every mailbox ready, one mailbox at a time.
    pub async fn liste_pronte(self: Arc<Self>) {
        tokio::time::sleep(PRIMA).await;
        loop {
            match self.db.tutte_le_caselle() {
                Ok(l) => for (utente, casella) in l {
                    let r = language::qui(self.db.lingua(&utente), || self.avvia_liste(&utente, &casella, PERIODO));
                    if let Some(r) = r {
                        let _ = r.await;
                        // On the same connection, one job after the other.
                        self.aggiorna_rubrica(&utente, &casella).await;
                    }
                },
                Err(e) => tracing::warn!(errore = %e, "iscrizioni non preparate"),
            }
            tokio::time::sleep(GIRO).await;
        }
    }
    /// Starts reading, unless it's already under way or was done less than `dopo` ago.
    fn avvia_liste(self: &Arc<Self>, utente: &str, casella: &str, dopo: Duration) -> Option<JoinHandle<()>> {
        {
            let mut l = self.iscrizioni.blocca();
            let r = l.entry(casella.into()).or_default();
            if r.in_corso || !(r.arrivi && dopo == FRESCA) && r.finita.is_some_and(|t| t.elapsed() < dopo) { return None }
            (r.in_corso, r.arrivi) = (true, false);
        }
        let (io, utente, casella) = (self.clone(), utente.to_string(), casella.to_string());
        Some(language::avvia(async move {
            let ora = Instant::now();
            let (io2, u, c) = (io.clone(), utente, casella.clone());
            // In a task of its own: even if a message made it crash, we still get to the end here.
            let r = language::avvia(async move { timeout(TEMPO, io2.leggi_liste(&u, &c)).await.unwrap_or_else(|_| Err(Errore::Tempo(tr!("La casella è troppo lenta: riprova più tardi.")))) }).await
                .unwrap_or_else(|e| Err(Errore::Interno(format!("iscrizioni: {e}"))));
            let ms = ora.elapsed().as_millis() as u64;
            match &r {
                Err(e) => tracing::warn!(casella, ms, errore = %e, "iscrizioni non lette"),
                Ok(()) if ms > 3000 => tracing::info!(casella, ms, "iscrizioni lette"),
                Ok(()) => {}
            }
            if let Some(x) = io.iscrizioni.blocca().get_mut(&casella) {
                (x.in_corso, x.finita) = (false, Some(Instant::now()));
                x.completa |= r.is_ok();
                x.errore = r.err().map(|e| e.to_string());
            }
        }))
    }
    /// List senders of these mailboxes who wrote in the last year, with all their mail, older too. Usually it's all ready;
    /// if a mailbox still has to be read we answer with what is there, and the caller tries again.
    pub async fn mittenti_liste(self: &Arc<Self>, utente: &str, caselle: &[String]) -> Esito<Value> {
        for c in caselle { self.db.possiede(utente, c)? }
        let da_leggere: Vec<&String> = {
            let l = self.iscrizioni.blocca();
            caselle.iter().filter(|c| l.get(*c).is_none_or(|r| !r.completa || r.arrivi || r.errore.is_some() || r.finita.is_none())).collect()
        };
        let _ = timeout(ATTESA, join_all(da_leggere.into_iter().filter_map(|c| self.avvia_liste(utente, c, FRESCA)))).await;
        let (disdette, corrette) = (self.db.disdette(utente)?, self.db.categorie(utente)?);
        let l = self.iscrizioni.blocca();
        let (mut mittenti, mut stato) = (vec![], vec![]);
        for c in caselle {
            let Some(r) = l.get(c) else { continue };
            stato.push(json!({"accountId": c, "scanned": r.visti.len(), "total": r.totale, "scanning": r.in_corso, "complete": r.completa, "limited": r.tagliata, "error": r.errore}));
            let mut per: HashMap<String, Vec<(u32, &Voce)>> = HashMap::new();
            for (u, v) in r.voci.iter().filter(|(_, v)| v.conta(&corrette)) { per.entry(v.da.address.to_lowercase()).or_default().push((*u, v)) }
            for (indirizzo, mut v) in per {
                v.sort_unstable_by_key(|(u, x)| std::cmp::Reverse((x.arrivo, *u)));
                let ultima = v[0].1;
                let chiesto = disdette.get(&(c.clone(), indirizzo.clone())).copied();
                if ha_smesso(chiesto, ultima.arrivo) { continue }
                // The newest message that tells how wins: its link is the most likely to still work.
                let come = v.iter().find_map(|(u, x)| Some((*u, x.disdetta.as_ref()?)));
                mittenti.push((v.len(), ultima.arrivo, json!({
                    "accountId": c, "address": indirizzo, "name": v.iter().map(|x| x.1.da.name.as_str()).find(|n| !n.is_empty()).unwrap_or(""), "count": v.len(), "last": iso(ultima.arrivo),
                    "message": come.map(|(uid, _)| Rif { account_id: c.clone(), folder: "INBOX".into(), uid, uid_validity: r.validita.clone() }), "unsubscribe": come.map(|x| x.1),
                    "unsubscribedAt": chiesto.map(iso),
                })));
            }
        }
        mittenti.sort_by_key(|m| std::cmp::Reverse((m.0, m.1)));
        Ok(json!({"senders": mittenti.into_iter().map(|m| m.2).collect::<Vec<_>>(), "mailboxes": stato}))
    }
    /// A message has left: if it asks a list to stop, its senders are written down as with the one-click request.
    pub fn disdette_per_mail(&self, utente: &str, casella: &str, a: &[Indirizzo], oggetto: &str) -> Esito<()> {
        let chi: HashSet<String> = self.iscrizioni.blocca().get(casella).into_iter().flat_map(|r| r.voci.values())
            .filter(|v| matches!(&v.disdetta, Some(Disdetta::Mail { mailto }) if chiede(mailto, a, oggetto))).map(|v| v.da.address.to_lowercase()).collect();
        for c in chi { self.db.segna_disdetta(utente, casella, &c)? }
        Ok(())
    }
    /// A sender's list messages still in the inbox, newest first.
    pub fn messaggi_lista(&self, utente: &str, casella: &str, indirizzo: &str) -> Esito<Vec<Rif>> {
        self.db.possiede(utente, casella)?;
        let corrette = self.db.categorie(utente)?;
        let l = self.iscrizioni.blocca();
        let Some(r) = l.get(casella).filter(|r| r.completa) else { return Err(Errore::Dati(tr!("Sto ancora leggendo questa casella: riprova fra poco."))) };
        let mut u: Vec<u32> = r.voci.iter().filter(|(_, v)| v.da.address.eq_ignore_ascii_case(indirizzo) && v.conta(&corrette)).map(|(u, _)| *u).collect();
        u.sort_unstable_by(|a, b| b.cmp(a));
        Ok(u.into_iter().map(|uid| Rif { account_id: casella.into(), folder: "INBOX".into(), uid, uid_validity: r.validita.clone() }).collect())
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn solo_recenti_e_l_utente_ha_ragione() {
        let v = |giorni: i64, categoria| Voce { da: Indirizzo { name: String::new(), address: "Ciao@negozio.it".into() }, arrivo: adesso() - giorni * 24 * 3600 * 1000, disdetta: None, categoria };
        let (niente, detto) = (HashMap::new(), |c| HashMap::from([("ciao@negozio.it".to_string(), c)]));
        assert!(v(5, Categoria::Newsletter).conta(&niente) && !v(120, Categoria::Newsletter).conta(&niente) && !v(5, Categoria::Notification).conta(&niente));
        assert!(!v(5, Categoria::Newsletter).conta(&detto(Categoria::Notification)) && v(5, Categoria::Notification).conta(&detto(Categoria::Newsletter)));
        assert_eq!(giorno_imap(1_772_668_800_000), "05-Mar-2026");
    }
    #[test]
    fn chi_ha_smesso() {
        assert!(ha_smesso(Some(10), 9) && ha_smesso(Some(10), 11) && ha_smesso(Some(10), 10 + PAZIENZA));
        assert!(!ha_smesso(Some(10), 11 + PAZIENZA) && !ha_smesso(None, 9));
    }
    #[test]
    fn la_mail_che_chiede_di_smettere() {
        let a = |x: &str| vec![Indirizzo { name: String::new(), address: "altri@x.it".into() }, Indirizzo { name: String::new(), address: x.into() }];
        assert!(chiede("mailto:via@x.it", &a("Via@X.it"), "qualunque"));
        assert!(chiede("mailto:via%2B1@x.it?subject=Basta%20cos%C3%AC", &a("via+1@x.it"), "basta così"));
        assert!(chiede("mailto:via@x.it?subject=basta+grazie", &a("via@x.it"), "basta+grazie"));
        assert!(!chiede("mailto:via@x.it?subject=basta", &a("via@x.it"), "Re: novità") && !chiede("mailto:via@x.it", &a("news@x.it"), "basta") && !chiede("boh", &a("via@x.it"), ""));
    }
    #[test]
    fn solo_posta_di_liste() {
        let v = |h: &str| voce(format!("{h}\r\n\r\n").as_bytes(), Some(5));
        let x = v("From: Negozio <Ciao@negozio.it>\r\nList-Unsubscribe: <https://negozio.it/via>").unwrap();
        assert!(x.da.name == "Negozio" && x.arrivo == 5 && matches!(x.disdetta, Some(Disdetta::Pagina { .. })));
        // Copied from another mailbox: the date it was written counts, unless it's in the future or missing.
        let datata = |d: &str, arrivo| voce(format!("From: news@negozio.it\r\nDate: {d}\r\n\r\n").as_bytes(), arrivo).unwrap().arrivo;
        assert_eq!(datata("Wed, 01 Jan 2020 00:00:00 +0000", Some(1_790_000_000_000)), 1_577_836_800_000);
        assert_eq!(datata("Fri, 01 Jan 2100 00:00:00 +0000", Some(1_790_000_000_000)), 1_790_000_000_000);
        assert_eq!(datata("boh", Some(7)), 7);
        // Newsletter that doesn't tell how to stop: listed, but without a button.
        assert!(v("From: newsletter@negozio.it").unwrap().disdetta.is_none());
        assert!(v("From: Anna <anna@example.com>").is_none());
        assert!(v("From: no-reply@negozio.it").is_none());
        assert!(v("Authentication-Results: mx.x.it; dmarc=fail header.from=negozio.it\r\nFrom: no-reply@negozio.it\r\nList-Unsubscribe: <https://negozio.it/via>").is_none_or(|x| x.disdetta.is_none()));
        assert!(v("List-Unsubscribe: <https://negozio.it/via>").is_none(), "senza mittente non c'è a chi attribuirla");
    }
}
