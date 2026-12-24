//! Chi manda newsletter e liste, casella per casella. Si ricava dalle intestazioni della posta in arrivo, un pezzo per
//! volta dalla più recente e su un collegamento a parte, così chi legge non aspetta. Resta solo in memoria: dopo un
//! riavvio si rilegge, poi ogni volta si guarda soltanto ciò che è cambiato.
use crate::{errore::{Errore, Esito}, imap::{P, valori::compatta}, lingua, messaggio::{self as msg, Disdetta}, posta::Posta, tipi::*};
use futures::future::join_all;
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, sync::{Arc, Mutex, MutexGuard}, time::{Duration, Instant}};
use tokio::{task::JoinHandle, time::timeout};

/// Oltre questi messaggi per casella i più vecchi non si guardano, e lo si dice.
const MAX_LETTI: usize = 50_000;
const A_PEZZI: usize = 300;
/// Quanto si aspetta la lettura prima di rispondere con ciò che si sa già.
const ATTESA: Duration = Duration::from_millis(1500);
const TEMPO: Duration = Duration::from_secs(15 * 60);
/// Per quanto una lettura finita vale ancora.
const FRESCA: Duration = Duration::from_secs(20);

struct Voce { da: Indirizzo, arrivo: i64, disdetta: Option<Disdetta> }
#[derive(Default)]
struct Raccolta {
    validita: String, visti: HashSet<u32>, voci: HashMap<u32, Voce>, totale: usize, tagliata: bool,
    in_corso: bool, finita: Option<Instant>, errore: Option<String>,
    /// Letta tutta almeno una volta: solo allora "tutte le sue mail" sono davvero tutte.
    completa: bool,
}
#[derive(Default)]
pub struct Iscrizioni(Mutex<HashMap<String, Raccolta>>);
impl Iscrizioni {
    fn blocca(&self) -> MutexGuard<'_, HashMap<String, Raccolta>> { self.0.lock().unwrap_or_else(|e| e.into_inner()) }
    pub fn dimentica(&self, casella: &str) { self.blocca().remove(casella); }
    /// Messaggi non più in arrivo.
    pub fn togli(&self, casella: &str, uids: &[u32]) {
        if let Some(r) = self.blocca().get_mut(casella) { for u in uids { r.voci.remove(u); r.visti.remove(u); } }
    }
    /// È tornato qualcosa in arrivo: la prossima volta si rilegge subito.
    pub fn invecchia(&self, casella: &str) { if let Some(r) = self.blocca().get_mut(casella) { r.finita = None } }
}
pub fn linea(casella: &str) -> String { format!("{casella}\0liste") }

/// Se è posta di una lista: chi la manda e, se si può, come smettere di riceverla.
fn voce(intestazioni: &[u8], arrivo: Option<i64>) -> Option<Voce> {
    let r = msg::riepilogo(intestazioni, arrivo, 0, None);
    let l = msg::leggi(intestazioni);
    // Con un mittente falso, chiedere di uscire conferma solo che l'indirizzo è vivo.
    let falso = msg::dominio_mittente(&l).is_some_and(|d| msg::dmarc_fallito(&l, &d));
    let disdetta = l.disdetta.filter(|_| !falso);
    if disdetta.is_none() && r.category != Categoria::Newsletter { return None }
    Some(Voce { da: r.from.into_iter().next().filter(|a| a.address.contains('@'))?, arrivo: r.arrivo, disdetta })
}

impl Posta {
    async fn leggi_liste(&self, utente: &str, casella: &str) -> Esito<()> {
        let mut i = self.presa_su(utente, casella, &linea(casella)).await?;
        let a = i.riapri("INBOX").await?;
        let mut tutti = if a.esistono == 0 { vec![] } else { i.cerca(&[P::C("ALL")], true).await? };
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
            // Casella tolta o cambiata nel frattempo.
            let Some(r) = l.get_mut(casella).filter(|r| r.validita == a.validita) else { return Ok(()) };
            r.visti.extend(pezzo);
            r.voci.extend(nuove);
        }
        Ok(())
    }
    /// Comincia a leggere, se non lo si sta già facendo o non lo si è appena fatto.
    fn avvia_liste(self: &Arc<Self>, utente: &str, casella: &str) -> Option<JoinHandle<()>> {
        {
            let mut l = self.iscrizioni.blocca();
            let r = l.entry(casella.into()).or_default();
            if r.in_corso || r.finita.is_some_and(|t| t.elapsed() < FRESCA) { return None }
            r.in_corso = true;
        }
        let (io, utente, casella) = (self.clone(), utente.to_string(), casella.to_string());
        Some(lingua::avvia(async move {
            let ora = Instant::now();
            let (io2, u, c) = (io.clone(), utente, casella.clone());
            // In un compito suo: anche se un messaggio lo facesse cadere, qui si arriva comunque in fondo.
            let r = lingua::avvia(async move { timeout(TEMPO, io2.leggi_liste(&u, &c)).await.unwrap_or_else(|_| Err(Errore::Tempo(tr!("La casella è troppo lenta: riprova più tardi.")))) }).await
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
    /// Mittenti di liste di queste caselle. Se la lettura è lunga si risponde con ciò che c'è già, e chi chiede riprova.
    pub async fn mittenti_liste(self: &Arc<Self>, utente: &str, caselle: &[String]) -> Esito<Value> {
        for c in caselle { self.db.possiede(utente, c)? }
        let _ = timeout(ATTESA, join_all(caselle.iter().filter_map(|c| self.avvia_liste(utente, c)))).await;
        let disdette = self.db.disdette(utente)?;
        let l = self.iscrizioni.blocca();
        let (mut mittenti, mut stato) = (vec![], vec![]);
        for c in caselle {
            let Some(r) = l.get(c) else { continue };
            stato.push(json!({"accountId": c, "scanned": r.visti.len(), "total": r.totale, "scanning": r.in_corso, "complete": r.completa, "limited": r.tagliata, "error": r.errore}));
            let mut per: HashMap<String, Vec<(u32, &Voce)>> = HashMap::new();
            for (u, v) in &r.voci { per.entry(v.da.address.to_lowercase()).or_default().push((*u, v)) }
            for (indirizzo, mut v) in per {
                v.sort_unstable_by_key(|(u, x)| std::cmp::Reverse((x.arrivo, *u)));
                let ultima = v[0].1;
                // Vale il messaggio più recente che dice come fare: è il collegamento con più probabilità di funzionare ancora.
                let come = v.iter().find_map(|(u, x)| Some((*u, x.disdetta.as_ref()?)));
                mittenti.push((v.len(), ultima.arrivo, json!({
                    "accountId": c, "address": indirizzo, "name": v.iter().map(|x| x.1.da.name.as_str()).find(|n| !n.is_empty()).unwrap_or(""), "count": v.len(), "last": iso(ultima.arrivo),
                    "message": come.map(|(uid, _)| Rif { account_id: c.clone(), folder: "INBOX".into(), uid, uid_validity: r.validita.clone() }), "unsubscribe": come.map(|x| x.1),
                    "unsubscribedAt": disdette.get(&(c.clone(), indirizzo.clone())).map(|t| iso(*t)),
                })));
            }
        }
        mittenti.sort_by_key(|m| std::cmp::Reverse((m.0, m.1)));
        Ok(json!({"senders": mittenti.into_iter().map(|m| m.2).collect::<Vec<_>>(), "mailboxes": stato}))
    }
    /// I messaggi di lista di un mittente ancora in arrivo, dal più recente.
    pub fn messaggi_lista(&self, utente: &str, casella: &str, indirizzo: &str) -> Esito<Vec<Rif>> {
        self.db.possiede(utente, casella)?;
        let l = self.iscrizioni.blocca();
        let Some(r) = l.get(casella).filter(|r| r.completa) else { return Err(Errore::Dati(tr!("Sto ancora leggendo questa casella: riprova fra poco."))) };
        let mut u: Vec<u32> = r.voci.iter().filter(|(_, v)| v.da.address.eq_ignore_ascii_case(indirizzo)).map(|(u, _)| *u).collect();
        u.sort_unstable_by(|a, b| b.cmp(a));
        Ok(u.into_iter().map(|uid| Rif { account_id: casella.into(), folder: "INBOX".into(), uid, uid_validity: r.validita.clone() }).collect())
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn solo_posta_di_liste() {
        let v = |h: &str| voce(format!("{h}\r\n\r\n").as_bytes(), Some(5));
        let x = v("From: Negozio <Ciao@negozio.it>\r\nList-Unsubscribe: <https://negozio.it/via>").unwrap();
        assert!(x.da.name == "Negozio" && x.arrivo == 5 && matches!(x.disdetta, Some(Disdetta::Pagina { .. })));
        // Newsletter che non dice come smettere: in elenco, ma senza pulsante.
        assert!(v("From: newsletter@negozio.it").unwrap().disdetta.is_none());
        assert!(v("From: Anna <anna@example.com>").is_none());
        assert!(v("From: no-reply@negozio.it").is_none());
        assert!(v("Authentication-Results: mx.x.it; dmarc=fail header.from=negozio.it\r\nFrom: no-reply@negozio.it\r\nList-Unsubscribe: <https://negozio.it/via>").is_none_or(|x| x.disdetta.is_none()));
        assert!(v("List-Unsubscribe: <https://negozio.it/via>").is_none(), "senza mittente non c'è a chi attribuirla");
    }
}
