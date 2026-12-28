//! Rules that star messages by themselves: words in the subject, in the text or in the sender, alone or combined.
//! They look at each message of the inbox once, when it arrives: removing the star by hand is final.
use crate::{error::{Errore, Esito}, hub::Centro, imap::Imap, message as msg, types::Riepilogo};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, time::Duration};

pub const MAX_REGOLE: usize = 100;
/// After a long absence, or when a new rule is applied to the mail already there: the most recent ones are enough.
pub const MAX_INDIETRO: usize = 500;
/// How much of the text is read, in bytes.
const TESTO: usize = 32 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dove { /** Subject or text. */ Any, Subject, Text, From }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Condizione { #[serde(rename = "in")] pub dove: Dove, pub words: String }
/// `all`: every condition must hold; otherwise one is enough.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Regola { #[serde(default)] pub id: String, pub all: bool, pub conditions: Vec<Condizione> }

/// Lowercase, without accents and with single spaces: "Perché" and "perche" are the same word.
pub(crate) fn piana(s: &str) -> String {
    let t: String = s.to_lowercase().chars().map(|c| match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a', 'è' | 'é' | 'ê' | 'ë' => 'e', 'ì' | 'í' | 'î' | 'ï' => 'i', 'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u', 'ç' => 'c', 'ñ' => 'n', '’' | '‘' => '\'', c => c,
    }).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// At the beginning of a word: "fattur" finds "fatture", but "arte" doesn't find "partenza".
pub(crate) fn contiene(t: &str, p: &str) -> bool {
    let da_parola = p.chars().next().is_some_and(char::is_alphanumeric);
    !p.is_empty() && t.match_indices(p).any(|(i, _)| !da_parola || !t[..i].chars().next_back().is_some_and(char::is_alphanumeric))
}
impl Regola {
    /// Cleans what was typed; `None` if it makes no sense.
    pub fn pulita(mut self) -> Option<Self> {
        for c in &mut self.conditions { c.words = c.words.split_whitespace().collect::<Vec<_>>().join(" ") }
        let bene = (1..=10).contains(&self.conditions.len()) && self.conditions.iter().all(|c| (2..=100).contains(&c.words.chars().count()));
        bene.then_some(self)
    }
    /// `None`: it depends on the text, not read yet.
    pub(crate) fn vale(&self, r: &Riepilogo, testo: Option<&str>) -> Option<bool> {
        let esiti = self.conditions.iter().map(|c| {
            let p = piana(&c.words);
            let nel_testo = || testo.map(|t| contiene(t, &p));
            match c.dove {
                Dove::Subject => Some(contiene(&piana(&r.subject), &p)),
                Dove::From => Some(r.from.iter().any(|f| piana(&format!("{} {}", f.name, f.address)).contains(&p))),
                Dove::Text => nel_testo(),
                Dove::Any => if contiene(&piana(&r.subject), &p) { Some(true) } else { nel_testo() },
            }
        });
        // `all` stops at the first false, otherwise at the first true.
        let mut ignoto = false;
        for e in esiti { match e { Some(v) if v != self.all => return Some(v), None => ignoto = true, _ => {} } }
        if ignoto { None } else { Some(self.all) }
    }
}
/// Does any rule hold? `None`: the text is needed.
fn una_vale(l: &[Regola], r: &Riepilogo, testo: Option<&str>) -> Option<bool> {
    let e: Vec<_> = l.iter().map(|x| x.vale(r, testo)).collect();
    if e.contains(&Some(true)) { Some(true) } else if e.contains(&None) { None } else { Some(false) }
}

/// Stars these messages of the open folder if a rule holds, and tells which.
async fn guarda(i: &mut Imap, uids: &[u32], regole: &[Regola]) -> Esito<Vec<u32>> {
    let mut si = vec![];
    for pezzo in uids.chunks(100) {
        let presi = i.prendi(&crate::imap::values::compatta(pezzo), &format!("UID FLAGS INTERNALDATE BODYSTRUCTURE {}", msg::INTESTAZIONI), true).await?;
        let mut stelle = vec![];
        let mut dubbi: HashMap<String, Vec<(u32, msg::Parte, Riepilogo)>> = HashMap::new();
        for p in presi.iter().filter(|p| !p.flag.contains("\\flagged")) {
            let r = msg::riepilogo(p.sezioni.first().map_or(&[][..], |b| b), p.arrivo, 0, p.struttura.as_ref());
            match una_vale(regole, &r, None) {
                Some(true) => stelle.push(p.uid),
                None => if let Some(x) = p.struttura.as_ref().and_then(msg::parte_anteprima) { dubbi.entry(x.numero.clone()).or_default().push((p.uid, x, r)) },
                Some(false) => {}
            }
        }
        for (numero, l) in dubbi {
            let u: Vec<u32> = l.iter().map(|x| x.0).collect();
            for t in i.prendi(&crate::imap::values::compatta(&u), &format!("UID BODY.PEEK[{numero}]<0.{TESTO}>"), true).await? {
                if let (Some((_, p, r)), Some(b)) = (l.iter().find(|x| x.0 == t.uid), t.sezioni.first()) && una_vale(regole, r, Some(&piana(&msg::testo_di(b, p)))) == Some(true) { stelle.push(t.uid) }
            }
        }
        if !stelle.is_empty() { i.segna(&stelle, true, "\\Flagged").await?; si.extend(stelle) }
    }
    Ok(si)
}

impl Centro {
    /// The rules on what arrived in the inbox since last time. `i` has the inbox open. True if something was starred.
    pub async fn regole_arrivi(&self, utente: &str, casella: &str, i: &mut Imap) -> Esito<usize> {
        let regole = self.db.regole(utente)?;
        let Some(ap) = i.aperta.clone().filter(|_| !regole.is_empty()) else { return Ok(0) };
        let Some((_, ultimo)) = self.db.segno_regole(casella)?.filter(|s| s.0 == ap.validita) else {
            // The first time it only sets the mark.
            let u = i.ultimo_uid().await?;
            self.db.imposta_segno_regole(casella, &ap.validita, u)?;
            return Ok(0);
        };
        if ap.esistono == 0 { return Ok(0) }
        let mut uids: Vec<u32> = i.prendi(&format!("{}:*", ultimo.saturating_add(1)), "UID", true).await?.into_iter().map(|m| m.uid).filter(|u| *u > ultimo).collect();
        uids.sort_unstable();
        let Some(&max) = uids.last() else { return Ok(0) };
        self.solo_arrivati(casella, &mut uids);
        let fatte = match guarda(i, &uids[uids.len().saturating_sub(MAX_INDIETRO)..], &regole).await {
            Ok(l) => l,
            // Refused: trying again forever wouldn't help, and new messages must not wait for these.
            Err(Errore::Server(e)) => { tracing::info!(casella, errore = e, "regole non applicate"); vec![] }
            Err(e) => return Err(e),
        };
        self.db.imposta_segno_regole(casella, &ap.validita, max)?;
        self.posta.stellati(casella, &fatte);
        Ok(fatte.len())
    }
    /// A new rule starts working; `anche`: also on the latest messages already in the inbox.
    /// Tells how many were starred and which mailboxes didn't answer.
    pub async fn regola_nuova(&self, utente: &str, r: &Regola, anche: bool) -> Esito<(usize, Vec<String>)> {
        // Without rules nobody moved the marks forward: from here on, not from who knows when.
        if self.db.regole(utente)?.is_empty() { self.db.dimentica_segni_regole(utente)? }
        self.db.aggiungi_regola(utente, r)?;
        let l = futures::future::join_all(self.db.caselle(utente)?.into_iter().map(|a| async move {
            let fai = async {
                let mut i = self.posta.arrivo_con_calma(utente, &a.id).await?;
                let mut n = self.regole_arrivi(utente, &a.id, &mut i).await?;
                let esistono = i.aperta.as_ref().map_or(0, |a| a.esistono);
                if anche && esistono > 0 {
                    let da = esistono.saturating_sub(MAX_INDIETRO as u32 - 1).max(1);
                    let uids: Vec<u32> = i.prendi(&format!("{da}:{esistono}"), "UID", false).await?.into_iter().map(|m| m.uid).collect();
                    let l = guarda(&mut i, &uids, std::slice::from_ref(r)).await?;
                    self.posta.stellati(&a.id, &l);
                    n += l.len();
                }
                Ok::<_, Errore>(n)
            };
            match tokio::time::timeout(Duration::from_secs(80), fai).await {
                Ok(Ok(n)) => Ok(n),
                e => { if let Ok(Err(e)) = e { tracing::info!(casella = a.id, errore = %e, "regola non applicata") } Err(a.name) }
            }
        })).await;
        let (mut n, mut mute) = (0, vec![]);
        for x in l { match x { Ok(k) => n += k, Err(a) => mute.push(a) } }
        Ok((n, mute))
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::types::Indirizzo;

    fn mail(oggetto: &str, da: &str) -> Riepilogo { Riepilogo { subject: oggetto.into(), from: vec![Indirizzo { name: "Ditta Rossi".into(), address: da.into() }], ..msg::riepilogo(b"", None, 0, None) } }
    fn regola(all: bool, c: &[(Dove, &str)]) -> Regola { Regola { id: String::new(), all, conditions: c.iter().map(|(d, w)| Condizione { dove: *d, words: (*w).into() }).collect() } }

    #[test]
    fn parole() {
        for (t, p, si) in [("Le fatture di maggio", "fattur", true), ("La PARTENZA", "arte", false), ("Perché no", "perche", true), ("ordine  n. 12", "ordine n.", true), ("Rif:#123", "#123", true), ("ciao", "", false)] {
            assert_eq!(contiene(&piana(t), &piana(p)), si, "{t} {p}");
        }
    }
    #[test]
    fn combinazioni() {
        let m = mail("Fattura di maggio", "conti@ditta.example");
        let e = |r: &Regola, t| r.vale(&m, t);
        assert_eq!(e(&regola(true, &[(Dove::Subject, "fattura"), (Dove::From, "@ditta.example")]), None), Some(true));
        assert_eq!(e(&regola(true, &[(Dove::Subject, "fattura"), (Dove::Subject, "giugno")]), None), Some(false));
        assert_eq!(e(&regola(false, &[(Dove::Subject, "giugno"), (Dove::Subject, "maggio")]), None), Some(true));
        // The text is asked for only when it decides.
        let testo = regola(true, &[(Dove::Subject, "fattura"), (Dove::Text, "scadenza")]);
        assert_eq!([e(&testo, None), e(&testo, Some("la scadenza e domani")), e(&testo, Some("niente"))], [None, Some(true), Some(false)]);
        assert_eq!(e(&regola(true, &[(Dove::Subject, "giugno"), (Dove::Text, "scadenza")]), None), Some(false));
        assert_eq!(e(&regola(false, &[(Dove::Any, "fattura"), (Dove::Text, "scadenza")]), None), Some(true));
        assert_eq!(una_vale(&[testo, regola(true, &[(Dove::From, "rossi")])], &m, None), Some(true));
        assert_eq!(una_vale(&[], &m, None), Some(false));
    }
    #[test]
    fn si_puliscono() {
        assert_eq!(regola(true, &[(Dove::Any, "  due   parole ")]).pulita().unwrap().conditions[0].words, "due parole");
        assert!(regola(true, &[]).pulita().is_none());
        assert!(regola(true, &[(Dove::Any, " a ")]).pulita().is_none());
        assert!(regola(true, &[(Dove::Any, "bene"); 11]).pulita().is_none());
    }
}
