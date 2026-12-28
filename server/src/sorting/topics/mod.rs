//! Categories ("Lavoro", "Banca", "Bollette"…): which one each received message belongs to. In order: what the user said about
//! that message, their rules, what they said about the sender, the built-in clues, and finally a Bayesian model for what the
//! clues don't recognise. Each message is read once, when it arrives or when the server has nothing better to do
//! (`aggiorna_argomenti` in `mailbox.rs`); what stays is the link between message and category (`links.rs`) and what the model
//! learned from it, never the message.
use crate::{cache::aspetta, crypto::Chiavi, db::Archivio, error::{Errore, Esito}, links::{self, Legame, Noto, Nuovo}, mailbox::Posta, rules::{Regola, piana}, spam, types::{Categoria, Rif, Riepilogo}};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, sync::{Arc, LazyLock, Mutex, MutexGuard}};

mod defaults;
mod model;
mod requests;
#[cfg(test)]
mod tests;

use defaults::*;
use model::*;
use requests::*;

pub const MASSIMO: usize = 40;
/// What the user said, remembered at most: the oldest go.
const MAX_DETTI: usize = 3000;
/// Words the model remembers at most: past these the rarest go.
const MAX_PAROLE: usize = 30_000;
/// After learning from this many messages, those left without a clear category are looked at once more.
const SCUOLA: u32 = 2000;
/// Senders without a category that are remembered, to propose one.
const MAX_SOLI: usize = 400;
/// After a change of rules, this many messages are looked at right away, if their rows are at hand.
const SUBITO: usize = 1000;
/// A message the user moved by hand counts as this many.
const DI_MANO: f32 = 6.0;
/// The folder that means "the messages of this category", followed by its id.
pub const CARTELLA: &str = "\\Topic:";
/// How sure the clues must be to decide, and to teach the model.
const DECIDE: f32 = 2.0;
const INSEGNA: f32 = 3.0;
/// How sure the model must be.
const SICURO: f32 = 0.85;

/// `name` empty: a built-in category with its own name, in the reader's language.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Argomento { pub id: String, #[serde(default)] pub name: String, #[serde(default)] pub rules: Vec<Regola>, /** Kept, but out of the menu. */ #[serde(default)] pub hidden: bool }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scelte {
    pub on: bool,
    pub topics: Vec<Argomento>,
    /// Fingerprint of a message or of a sender -> category; empty: none.
    #[serde(default)]
    pub said: Vec<(String, String)>,
}
impl Default for Scelte {
    fn default() -> Self { Scelte { on: true, topics: SERIE.iter().map(|s| Argomento { id: s.id.into(), name: String::new(), rules: vec![], hidden: false }).collect(), said: vec![] } }
}
impl Scelte {
    /// Built-in categories that were deleted come back, where they were at first; the others stay.
    fn rimetti(&mut self) {
        let (mut nuove, mut mie): (Vec<_>, Vec<_>) = (Scelte::default().topics, std::mem::take(&mut self.topics));
        for n in &mut nuove { if let Some(i) = mie.iter().position(|m| m.id == n.id) { *n = mie.remove(i) } }
        nuove.extend(mie);
        self.topics = nuove;
    }
    fn dice(&mut self, chi: String, cosa: &str) {
        self.said.retain(|x| x.0 != chi);
        self.said.push((chi, cosa.into()));
        let troppe = self.said.len().saturating_sub(MAX_DETTI);
        self.said.drain(..troppe);
    }
}

fn esa(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }

fn corta(i: &[u8]) -> u64 { i.iter().take(8).fold(0, |n, b| n << 8 | *b as u64) }
/// The same from how it is written among the choices.
fn corta_da(s: &str) -> u64 { s.get(..16).and_then(|s| u64::from_str_radix(s, 16).ok()).unwrap_or(0) }

/// Category and sender as numbers, for the links. Zero is no category.
fn numero(k: &Chiavi, u: &str, id: &str) -> i64 { if id.is_empty() { 0 } else { corta(&spam::impronta(k, u, &format!("topic:{id}"))) as i64 | 1 } }
/// Common mail services: the domain says nothing about who writes.
const COMUNI: &[&str] = &["gmail.com", "outlook.com", "hotmail.com", "yahoo.com", "icloud.com", "libero.it", "duck.com", "live.com", "virgilio.it"];

/// What is needed of a message to choose its category.
struct Voce {
    dominio: String,
    /// Fingerprints of the message and of its sender, as in what the user said.
    questo: u64, mittente: u64,
    mio: bool, risposto: bool,
    /// Categories given by a rule or, for those added by hand without rules, by their name in the subject.
    regola: Option<String>, nome: Option<String>,
    indizio: Option<(u8, f32, f32)>, parole: Vec<u32>,
}
/// What stays of the messages read, for the next ones.
#[derive(Default, Serialize, Deserialize)]
struct Appreso {
    modello: Modello,
    /// Domains whose mail is in no category, and how much of it.
    soli: HashMap<String, u32>,
    lezioni: u32,
    /// The messages read when little was known were looked at once more.
    maturo: bool,
    /// All the mail has been gone through at least once.
    completo: bool,
}
/// Everything known about a user's categories.
pub struct Stato { scelte: Scelte, detti: HashMap<u64, String>, miei: HashSet<String>, appreso: Appreso, /** Something learned, not on disk yet. */ cambiato: bool }
impl Stato {
    fn nuovo(scelte: Scelte, miei: HashSet<String>, appreso: Appreso) -> Self { Stato { detti: Self::detti(&scelte), scelte, miei, appreso, cambiato: false } }
    fn detti(s: &Scelte) -> HashMap<u64, String> { s.said.iter().map(|x| (corta_da(&x.0), x.1.clone())).collect() }
    fn ce(&self, id: &str) -> bool { self.scelte.topics.iter().any(|t| t.id == id) }
    fn voce(&self, db: &Archivio, u: &str, r: &Riepilogo) -> Voce {
        let mio = r.draft || r.from.first().is_some_and(|a| self.miei.contains(&a.address.to_lowercase()));
        let d = dominio(r);
        let (regola, nome) = self.regole(r);
        Voce {
            mio, risposto: r.answered && r.category == Categoria::Person, questo: corta(&spam::quale(db.chiavi(), u, r)), mittente: spam::mittente(db.chiavi(), u, r).map_or(0, |m| corta(&m)),
            regola, nome, indizio: if mio { None } else { indizi(r, &d) }, parole: if mio { vec![] } else { Modello::parole_di(r) }, dominio: d,
        }
    }
    fn regole(&self, r: &Riepilogo) -> (Option<String>, Option<String>) {
        if !self.scelte.topics.iter().any(Argomento::guarda) { return (None, None) }
        let (oggetto, testo) = (piana(&r.subject), piana(&r.snippet));
        (self.scelte.topics.iter().find(|t| t.rules.iter().any(|x| x.vale(r, Some(&testo)) == Some(true))).map(|t| t.id.clone()),
            self.scelte.topics.iter().find(|t| t.per_nome() && inizia(&oggetto, &piana(&t.name))).map(|t| t.id.clone()))
    }
    /// What the user said, or what the rules say, and which of the two. Empty: said to be in none.
    fn deciso<'a>(&'a self, v: &'a Voce) -> Option<(&'a str, u8)> {
        let detto = |k: u64| self.detti.get(&k).filter(|t| t.is_empty() || self.ce(t)).map(String::as_str);
        detto(v.questo).map(|t| (t, links::DETTO)).or_else(|| v.regola.as_deref().map(|t| (t, links::REGOLA)))
            .or_else(|| detto(v.mittente).map(|t| (t, links::MITTENTE))).or_else(|| v.nome.as_deref().map(|t| (t, links::NOME)))
    }
    /// The category and the reason. It may be one the user deleted: it still takes its messages, which must not end up in the
    /// second best, and has them back at once if it returns. Whoever shows it checks that it's there.
    fn scegli<'a>(&'a self, v: &'a Voce) -> (&'a str, u8) {
        if v.mio { return ("", links::MIO) }
        if let Some(x) = self.deciso(v) { return x }
        let i = v.indizio.map(|(s, n, stacco)| (SERIE[s as usize].id, n, stacco));
        if let Some((id, n, stacco)) = i && n >= INSEGNA && stacco >= 1.0 { return (id, links::INDIZI) }
        // Someone writing in person isn't put away on a hunch.
        if v.risposto { return ("", links::NIENTE) }
        self.appreso.modello.dice(&v.parole).or_else(|| i.filter(|(_, n, stacco)| *n >= DECIDE && *stacco > 0.5).map(|x| x.0)).map_or(("", links::NIENTE), |t| (t, links::IPOTESI))
    }
    fn classifica(&self, db: &Archivio, u: &str, r: &Riepilogo) -> Option<String> { let v = self.voce(db, u, r); Some(self.scegli(&v).0).filter(|t| self.ce(t)).map(Into::into) }
    /// What a message teaches: only those that are sure do.
    fn lezione(&self, v: &Voce) -> Option<(String, f32)> {
        if v.mio { return None }
        match (self.deciso(v), v.indizio) {
            // A rule already says it all, and what it taught would outlive it.
            (Some((_, links::REGOLA | links::NOME)), _) => None,
            (Some((t, _)), _) => Some((t.into(), DI_MANO)),
            (None, Some((s, n, stacco))) if n >= INSEGNA && stacco >= 1.0 => Some((SERIE[s as usize].id.into(), 1.0)),
            // Hardly any clue: probably none of these. It counts less, it may just be a category not recognised yet.
            (None, None | Some((_, ..1.0, _))) => Some((String::new(), 0.4)),
            _ => None,
        }
    }
    fn impara(&mut self, v: &Voce, segno: f32) {
        let Some((t, peso)) = self.lezione(v) else { return };
        self.appreso.modello.impara(&t, &v.parole, peso * segno);
        self.cambiato = true;
    }
    /// A sender with one message more, or less, in no category.
    fn solo(&mut self, dominio: &str, uno_in_piu: bool) {
        if dominio.is_empty() || COMUNI.contains(&dominio) { return }
        let l = &mut self.appreso.soli;
        if !uno_in_piu { if let Some(n) = l.get_mut(dominio) { *n = n.saturating_sub(1) } return }
        *l.entry(dominio.into()).or_default() += 1;
        if l.len() > MAX_SOLI * 2 {
            let mut n: Vec<u32> = l.values().copied().collect();
            n.sort_unstable();
            let soglia = n[n.len() - MAX_SOLI];
            // Among the equal ones, those of the message in hand stay.
            l.retain(|d, x| *x > soglia || d == dominio);
        }
    }
    /// The link for a message, unless there is already a good one. Learns from it the first time.
    fn lega(&mut self, db: &Archivio, u: &str, r: &Riepilogo, noto: Option<Noto>) -> Option<Nuovo> {
        if noto.is_some_and(|n| !n.ancora) { return None }
        let v = self.voce(db, u, r);
        let (id, come) = { let (t, c) = self.scegli(&v); (t.to_string(), c) };
        match noto {
            None => { self.impara(&v, 1.0); self.appreso.lezioni = self.appreso.lezioni.saturating_add(1); if come == links::NIENTE { self.solo(&v.dominio, true) } }
            Some(n) => {
                // The rule that decided is gone: only now it has something to teach.
                if matches!(n.come, links::NOME | links::REGOLA) { self.impara(&v, 1.0) }
                if n.come == links::NIENTE && come != links::NIENTE { self.solo(&v.dominio, false) }
            }
        }
        Some(Nuovo { uid: r.uid, arrivo: r.arrivo, letto: r.seen, topic: numero(db.chiavi(), u, &id), mittente: v.mittente as i64, come })
    }
    /// Senders with a lot of mail in no category: one of their own can be proposed.
    fn proposte(&self) -> Vec<Value> {
        let gia = |d: &str| self.scelte.topics.iter().flat_map(|t| &t.rules).flat_map(|r| &r.conditions).any(|c| c.words.to_lowercase().contains(d));
        let mut l: Vec<(&str, u32)> = self.appreso.soli.iter().map(|(d, n)| (d.as_str(), *n)).filter(|(d, n)| *n >= 8 && !gia(d)).collect();
        l.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        l.into_iter().take(4).map(|(d, n)| {
            let pezzi: Vec<&str> = d.split('.').collect();
            let nome = pezzi[pezzi.len().saturating_sub(2)];
            let mut c = nome.chars();
            json!({"name": c.next().map(|p| p.to_uppercase().chain(c).collect::<String>()).unwrap_or_default(), "words": d, "count": n})
        }).collect()
    }
}
impl Argomento {
    /// A category added by hand works by its name too, until it has rules.
    fn per_nome(&self) -> bool { self.rules.is_empty() && nome_di(&self.id).is_none() && self.name.chars().count() >= 4 }
    fn guarda(&self) -> bool { !self.rules.is_empty() || self.per_nome() }
}

/// One state per user, made when first needed. Whoever holds it may ask the store, never the other way round.
#[derive(Default)]
pub struct Argomenti { stati: Mutex<HashMap<String, Arc<Mutex<Option<Stato>>>>> }
fn blocca<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
fn miei(db: &Archivio, u: &str) -> Esito<HashSet<String>> { Ok(db.caselle(u)?.iter().map(|c| c.email.to_lowercase()).collect()) }
type Cartella = (String, String, String);
fn per_cartella<'a>(l: impl Iterator<Item = &'a Riepilogo>) -> HashMap<Cartella, Vec<&'a Riepilogo>> {
    let mut o: HashMap<Cartella, Vec<&Riepilogo>> = HashMap::new();
    for r in l { o.entry((r.account_id.clone(), r.folder.clone(), r.uid_validity.clone())).or_default().push(r) }
    o
}
impl Argomenti {
    fn con<T>(&self, db: &Archivio, u: &str, f: impl FnOnce(&mut Stato) -> Esito<T>) -> Esito<T> { aspetta(|| {
        let s = blocca(&self.stati).entry(u.into()).or_default().clone();
        let mut s = blocca(&s);
        if s.is_none() { *s = Some(Stato::nuovo(db.argomenti(u)?.unwrap_or_default(), miei(db, u)?, db.appreso(u).unwrap_or_default())) }
        f(s.as_mut().expect("appena fatto"))
    }) }
    /// The category of each row: the one it was given, or for those not looked at yet the one it would get.
    pub fn segna(&self, db: &Archivio, u: &str, l: &mut [Riepilogo]) -> Esito<()> { self.con(db, u, |s| {
        if !s.scelte.on || l.is_empty() { return Ok(()) }
        let nomi: HashMap<i64, &str> = s.scelte.topics.iter().map(|t| (numero(db.chiavi(), u, &t.id), t.id.as_str())).collect();
        let mut noti: HashMap<(String, String, u32), i64> = HashMap::new();
        for ((c, f, v), righe) in per_cartella(l.iter()) {
            let Some(n) = db.luogo(&c, &f, &v)? else { continue };
            for (uid, x) in db.legami(n, &righe.iter().map(|r| r.uid).collect::<Vec<_>>())? { noti.insert((c.clone(), f.clone(), uid), x.topic); }
        }
        for r in l {
            r.topic = match noti.get(&(r.account_id.clone(), r.folder.clone(), r.uid)) { Some(t) => nomi.get(t).map(|t| t.to_string()), None => s.classifica(db, u, r) };
        }
        Ok(())
    }) }
    /// Rows just read: those in a folder that is being sorted get their link.
    pub fn arrivate(&self, db: &Archivio, u: &str, l: &[Riepilogo]) -> Esito<()> { self.con(db, u, |s| {
        if !s.scelte.on { return Ok(()) }
        for ((c, f, v), righe) in per_cartella(l.iter()) {
            let Some(n) = db.luogo(&c, &f, &v)? else { continue };
            let noti = db.legami(n, &righe.iter().map(|r| r.uid).collect::<Vec<_>>())?;
            let nuovi: Vec<Nuovo> = righe.iter().filter_map(|r| s.lega(db, u, r, noti.get(&r.uid).copied())).collect();
            db.metti_legami(n, &nuovi)?;
        }
        Ok(())
    }) }
    /// Turned on? Its own addresses may have changed since the last time.
    pub fn accese(&self, db: &Archivio, u: &str) -> Esito<bool> { self.con(db, u, |s| { s.miei = miei(db, u)?; Ok(s.scelte.on) }) }
    /// Those read when little was known have to be looked at again, once: true if this is the moment. `finita`: there is nothing left to read.
    pub fn matura(&self, db: &Archivio, u: &str, finita: bool) -> Esito<bool> { self.con(db, u, |s| {
        if s.appreso.maturo || !finita && s.appreso.lezioni < SCUOLA { return Ok(false) }
        db.riguarda(u, links::NIENTE, links::IPOTESI)?;
        (s.appreso.maturo, s.cambiato) = (true, true);
        Ok(true)
    }) }
    /// What was learned goes to disk, if there is something new.
    pub fn tieni(&self, db: &Archivio, u: &str, finita: bool) -> Esito<()> { self.con(db, u, |s| {
        if finita && !s.appreso.completo { (s.appreso.completo, s.cambiato) = (true, true) }
        if s.cambiato { db.salva_appreso(u, &s.appreso)?; s.cambiato = false }
        Ok(())
    }) }
}
