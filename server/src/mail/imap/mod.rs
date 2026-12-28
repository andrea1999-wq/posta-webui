//! IMAP client: only what mail needs, without relying on external libraries for the protocol.
pub mod values;
use crate::{error::{Errore, Esito}, network, types::{Server, Tls}};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{collections::HashSet, time::Duration};
use tokio::{io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader}, time::timeout};
use values::{Lettore, V, a_utf7, blocco_in_coda, compatta, da_utf7, insieme};

mod dates;
mod commands;
#[cfg(test)]
mod tests;

use dates::*;

/// Longest server silence during a command.
const ATTESA: Duration = Duration::from_secs(60);
/// A single response can't exceed this size.
const MAX_RISPOSTA: usize = 120 * 1024 * 1024;

pub trait Flusso: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Flusso for T {}

#[derive(Clone, Debug)]
pub struct Aperta { pub nome: String, pub validita: String, pub esistono: u32, pub prossimo: u32 }

#[derive(Debug)]
struct Risposta { stato: Option<Stato>, valori: Vec<V> }
#[derive(Debug, Clone)]
struct Stato { tipo: String, codice: Vec<V>, testo: String }

#[derive(Clone, Debug)]
pub struct VoceLista { pub path: String, pub delim: String, pub attr: HashSet<String>, pub non_letti: Option<u32>, pub totale: Option<u32> }

#[derive(Default, Debug, Clone)]
pub struct Preso {
    pub uid: u32,
    pub flag: HashSet<String>,
    pub misura: u64,
    /// ms
    pub arrivo: Option<i64>,
    pub struttura: Option<V>,
    pub sezioni: Vec<Vec<u8>>,
    /// Conversation number, only on Gmail.
    pub gm_filo: u64,
}

/// Pieces of a command: ready text or values to protect.
pub enum P<'a> { C(&'a str), S(&'a str), B(&'a [u8]) }

pub struct Imap {
    io: BufReader<Box<dyn Flusso>>,
    n: u32,
    capacita: HashSet<String>,
    pub aperta: Option<Aperta>,
    /// A command was left halfway (network error or interrupted request): the connection must be thrown away.
    a_meta: bool,
}

fn di_rete(e: std::io::Error) -> Errore {
    Errore::Rete(tr!("collegamento con il server di posta interrotto ({0})", e))
}
fn scaduto() -> Errore {
    Errore::Rete(tr!("il server di posta non risponde"))
}
/// The server refused the command: the connection is still good.
fn rifiuto(s: &Stato) -> Errore {
    Errore::Server(tr!("Il server di posta ha rifiutato la richiesta: {0}", s.testo))
}

impl Imap {
    pub async fn collega(s: &Server, host_interni: bool) -> Esito<Imap> {
        let nome = format!("IMAP {}", s.host);
        timeout(Duration::from_secs(30), Self::collega_ora(s, host_interni)).await
            .unwrap_or_else(|_| Err(Errore::Rete(tr!("impossibile collegarsi (tempo scaduto)"))))
            .map_err(|e| match e {
                Errore::Rete(m) => Errore::Rete(format!("{nome}: {m}")),
                Errore::Server(m) => Errore::Server(format!("{nome}: {m}")),
                e => e,
            })
    }
    async fn collega_ora(s: &Server, host_interni: bool) -> Esito<Imap> {
        let tcp = network::collega(&s.host, s.port, host_interni).await?;
        let flusso: Box<dyn Flusso> = if s.tls == Tls::Tls { Box::new(network::tls(&s.host, tcp).await?) } else { Box::new(tcp) };
        let mut c = Imap { io: BufReader::new(flusso), n: 0, capacita: HashSet::new(), aperta: None, a_meta: false };
        let saluto = c.leggi(ATTESA).await?.1;
        let gia_dentro = match &saluto.stato {
            Some(st) if st.tipo == "OK" => false,
            Some(st) if st.tipo == "PREAUTH" => true,
            _ => return Err(Errore::Server(tr!("il server ha rifiutato il collegamento"))),
        };
        if s.tls == Tls::Starttls {
            // What arrives before encryption can't be trusted: start from scratch.
            c.comando(&[P::C("STARTTLS")]).await?;
            if !c.io.buffer().is_empty() {
                return Err(Errore::Server(tr!("risposta sospetta prima della cifratura")));
            }
            let nudo = c.io.into_inner();
            c = Imap { io: BufReader::new(Box::new(network::tls(&s.host, nudo).await?)), n: 1, capacita: HashSet::new(), aperta: None, a_meta: false };
        }
        c.leggi_capacita().await?;
        if !gia_dentro { c.accedi(&crate::oauth::pronto(s).await?).await.inspect_err(|_| crate::oauth::scorda(s))?; }
        c.leggi_capacita().await?;
        Ok(c)
    }
    async fn leggi_capacita(&mut self) -> Esito<()> {
        let (r, _) = self.comando(&[P::C("CAPABILITY")]).await?;
        self.capacita = r.iter().filter(|r| r.valori.first().is_some_and(|v| v.e("CAPABILITY"))).flat_map(|r| r.valori[1..].iter().filter_map(V::testo)).map(|s| s.to_uppercase()).collect();
        Ok(())
    }
    pub fn sa(&self, c: &str) -> bool { self.capacita.contains(c) }

    async fn accedi(&mut self, s: &Server) -> Esito<()> {
        let esito = if s.oauth.is_some() {
            let g = STANDARD.encode(format!("user={}\x01auth=Bearer {}\x01\x01", s.user, s.password));
            self.con_continuazione("AUTHENTICATE XOAUTH2", g.as_bytes()).await
        } else if self.sa("LOGINDISABLED") || !(s.user.is_ascii() && s.password.is_ascii()) && self.sa("AUTH=PLAIN") {
            let g = STANDARD.encode(format!("\0{}\0{}", s.user, s.password));
            self.con_continuazione("AUTHENTICATE PLAIN", g.as_bytes()).await
        } else {
            self.comando(&[P::C("LOGIN "), P::S(&s.user), P::C(" "), P::S(&s.password)]).await.map(drop)
        };
        esito.map_err(|e| match (e, &s.oauth) {
            (Errore::Server(_), Some(c)) => Errore::Server(crate::oauth::rifiuto_imap(c.chi)),
            (Errore::Server(_), None) => Errore::Server(tr!("accesso rifiutato, controlla nome utente e password")),
            (e, _) => e,
        })
    }

    // ---- reading and writing -------------------------------------------------------------------

    async fn leggi(&mut self, attesa: Duration) -> Esito<(Vec<u8>, Risposta)> {
        let mut b: Vec<u8> = vec![];
        loop {
            let da = b.len();
            let mut limitato = (&mut self.io).take(8 * 1024 * 1024);
            let n = timeout(attesa, limitato.read_until(b'\n', &mut b)).await.map_err(|_| scaduto())?.map_err(di_rete)?;
            if n == 0 || b.last() != Some(&b'\n') {
                return Err(Errore::Rete(tr!("il server di posta ha chiuso il collegamento")));
            }
            let Some(k) = blocco_in_coda(&b[da..]) else { break };
            if da == 0 && testata(&b).is_some_and(|t| t.1.is_some()) { break; }
            if b.len() + k > MAX_RISPOSTA { return Err(Errore::Server(tr!("risposta troppo grande"))); }
            let mut manca = k;
            while manca > 0 {
                let q = b.len();
                b.resize(q + manca.min(256 * 1024), 0);
                let letti = timeout(attesa, self.io.read(&mut b[q..])).await.map_err(|_| scaduto())?.map_err(di_rete)?;
                if letti == 0 { return Err(Errore::Rete(tr!("il server di posta ha chiuso il collegamento"))); }
                b.truncate(q + letti);
                manca -= letti;
            }
        }
        let (etichetta, stato, resto) = match testata(&b) {
            Some((e, Some(s), _)) => (e.to_vec(), Some(s), &b[..0]),
            Some((e, None, r)) => (e.to_vec(), None, r),
            None => (vec![], None, &b[..]),
        };
        let r = Risposta { stato, valori: Lettore::tutto(resto) };
        if etichetta == b"*" { self.aggiorna(&r); }
        Ok((etichetta, r))
    }
    /// Keeps up with what the server announces on its own.
    fn aggiorna(&mut self, r: &Risposta) {
        let Some(a) = self.aperta.as_mut() else { return };
        if let [n, tipo, ..] = &r.valori[..] && let Some(n) = n.numero() {
            if tipo.e("EXISTS") { a.esistono = n as u32 }
            if tipo.e("EXPUNGE") { a.esistono = a.esistono.saturating_sub(1) }
        }
    }
    async fn scrivi(&mut self, b: &[u8]) -> Esito<()> {
        timeout(ATTESA, async { self.io.write_all(b).await?; self.io.flush().await }).await.map_err(|_| scaduto())?.map_err(di_rete)
    }
    /// Sends a command and collects the responses until it completes.
    async fn comando(&mut self, pezzi: &[P<'_>]) -> Esito<(Vec<Risposta>, Stato)> {
        if self.a_meta { return Err(scaduto()); }
        self.a_meta = true;
        let ora = std::time::Instant::now();
        let r = self.comando_ora(pezzi).await;
        // Only the command name: the rest may contain names, searches and passwords.
        if ora.elapsed() > Duration::from_secs(1) && let Some(P::C(c)) = pezzi.first() {
            let nome = c.split_whitespace().take(if c.starts_with("UID") { 2 } else { 1 }).collect::<Vec<_>>().join(" ");
            tracing::info!(comando = nome, ms = ora.elapsed().as_millis() as u64, "comando lento");
        }
        // Only an explicit refusal leaves the connection in a known state.
        if matches!(r, Ok(_) | Err(Errore::Server(_))) { self.a_meta = false; }
        r
    }
    fn etichetta(&mut self) -> String {
        self.n += 1;
        format!("P{}", self.n)
    }
    async fn comando_ora(&mut self, pezzi: &[P<'_>]) -> Esito<(Vec<Risposta>, Stato)> {
        let tag = self.etichetta();
        let mut via = format!("{tag} ").into_bytes();
        let mut raccolte = vec![];
        for p in pezzi {
            let dati = match p {
                P::C(s) => { via.extend(s.as_bytes()); continue }
                P::S(s) if s.len() < 1000 && s.bytes().all(|c| (0x20..0x7f).contains(&c)) => {
                    via.push(b'"');
                    for c in s.bytes() { if c == b'"' || c == b'\\' { via.push(b'\\') } via.push(c); }
                    via.push(b'"');
                    continue;
                }
                P::S(s) => s.as_bytes(),
                P::B(b) => b,
            };
            via.extend(format!("{{{}}}\r\n", dati.len()).as_bytes());
            self.scrivi(&via).await?;
            via.clear();
            loop {
                let (e, r) = self.leggi(ATTESA).await?;
                if e == b"+" { break }
                if e == tag.as_bytes() { return Err(rifiuto(&r.stato.unwrap_or(Stato { tipo: "NO".into(), codice: vec![], testo: "rifiutato".into() }))) }
                raccolte.push(r);
            }
            for c in dati.chunks(64 * 1024) { self.scrivi(c).await?; }
        }
        via.extend(b"\r\n");
        self.scrivi(&via).await?;
        self.fino_a(&tag, raccolte).await
    }
    async fn fino_a(&mut self, tag: &str, mut raccolte: Vec<Risposta>) -> Esito<(Vec<Risposta>, Stato)> {
        let mut byte = 0usize;
        loop {
            let (e, r) = self.leggi(ATTESA).await?;
            if e == tag.as_bytes() {
                return match r.stato {
                    Some(s) if s.tipo == "OK" => Ok((raccolte, s)),
                    Some(s) => Err(rifiuto(&s)),
                    None => Err(Errore::Rete(tr!("risposta incomprensibile dal server di posta"))),
                };
            }
            if r.stato.as_ref().is_some_and(|s| s.tipo == "BYE") {
                return Err(Errore::Rete(tr!("il server di posta ha chiuso il collegamento")));
            }
            byte += r.valori.len();
            if byte > 50_000_000 { return Err(Errore::Rete(tr!("risposta troppo grande"))); }
            raccolte.push(r);
        }
    }
    async fn con_continuazione(&mut self, cmd: &str, risposta: &[u8]) -> Esito<()> {
        self.a_meta = true;
        let tag = self.etichetta();
        self.scrivi(format!("{tag} {cmd}\r\n").as_bytes()).await?;
        loop {
            let (e, r) = self.leggi(ATTESA).await?;
            if e == b"+" { break }
            if e == tag.as_bytes() { return Err(rifiuto(r.stato.as_ref().unwrap_or(&Stato { tipo: "NO".into(), codice: vec![], testo: String::new() }))) }
        }
        self.scrivi(&[risposta, b"\r\n"].concat()).await?;
        let r = loop {
            let (e, r) = self.leggi(ATTESA).await?;
            // With XOAUTH2 the reason for refusal comes as another challenge: answer empty and the NO follows.
            if e == b"+" { self.scrivi(b"\r\n").await?; continue }
            let Some(s) = &r.stato else { continue };
            if e == tag.as_bytes() { break if s.tipo == "OK" { Ok(()) } else { Err(rifiuto(s)) } }
            if s.tipo == "BYE" { return Err(Errore::Rete(tr!("il server di posta ha chiuso il collegamento"))) }
        };
        if matches!(r, Ok(_) | Err(Errore::Server(_))) { self.a_meta = false; }
        r
    }
}
#[derive(Default, Debug, Clone, Copy)]
pub struct Novita { pub arrivi: bool, pub cambi: bool }

/// Tag of the line and, for OK/NO/BAD/BYE/PREAUTH, the status already read; otherwise the rest.
fn testata(b: &[u8]) -> Option<(&[u8], Option<Stato>, &[u8])> {
    let p = b.iter().position(|c| *c == b' ' || *c == b'\r')?;
    let (tag, resto) = (&b[..p], b[p..].trim_ascii_start());
    if tag == b"+" { return Some((tag, None, &b[..0])) }
    let fine = resto.iter().position(|c| *c == b' ' || *c == b'\r' || *c == b'\n').unwrap_or(resto.len());
    let tipo = String::from_utf8_lossy(&resto[..fine]).to_uppercase();
    if !["OK", "NO", "BAD", "BYE", "PREAUTH"].contains(&tipo.as_str()) { return Some((tag, None, resto)) }
    let mut t = resto[fine..].trim_ascii();
    let mut codice = vec![];
    if t.first() == Some(&b'[') && let Some(f) = t.iter().position(|c| *c == b']') {
        codice = Lettore::tutto(&t[1..f]);
        t = t[f + 1..].trim_ascii();
    }
    Some((tag, Some(Stato { tipo, codice, testo: String::from_utf8_lossy(t).chars().take(300).collect() }), &b[..0]))
}
