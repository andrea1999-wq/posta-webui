//! IMAP client: only what mail needs, without relying on external libraries for the protocol.
pub mod values;
use crate::{error::{Errore, Esito}, network, types::{Server, Tls}};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{collections::HashSet, time::Duration};
use tokio::{io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader}, time::timeout};
use values::{Lettore, V, a_utf7, blocco_in_coda, compatta, da_utf7, insieme};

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
    pub fn buona(&self) -> bool { !self.a_meta }

    // ---- comandi --------------------------------------------------------------------------------

    pub async fn noop(&mut self) -> Esito<()> { self.comando(&[P::C("NOOP")]).await.map(drop) }
    pub async fn esci(mut self) { let _ = timeout(Duration::from_secs(3), self.comando(&[P::C("LOGOUT")])).await; }

    /// Opens a folder; if already open it only asks for news.
    pub async fn apri(&mut self, cartella: &str) -> Esito<Aperta> {
        if self.aperta.as_ref().is_some_and(|a| a.nome == cartella) {
            self.noop().await?;
            return Ok(self.aperta.clone().expect("appena controllata"));
        }
        self.riapri(cartella).await
    }
    pub async fn riapri(&mut self, cartella: &str) -> Esito<Aperta> {
        self.aperta = None;
        let (r, _) = self.comando(&[P::C("SELECT "), P::S(&a_utf7(cartella))]).await.map_err(|e| match e {
            Errore::Server(m) => Errore::Server(tr!("Impossibile aprire la cartella \"{0}\": {1}", cartella, m)),
            e => e,
        })?;
        let mut a = Aperta { nome: cartella.into(), validita: String::new(), esistono: 0, prossimo: 0 };
        for x in &r {
            if let [n, t, ..] = &x.valori[..] && t.e("EXISTS") { a.esistono = n.numero().unwrap_or(0) as u32 }
            if let Some(s) = &x.stato && let [k, v, ..] = &s.codice[..] {
                if k.e("UIDVALIDITY") { a.validita = v.testo().unwrap_or_default() }
                if k.e("UIDNEXT") { a.prossimo = v.numero().unwrap_or(0) as u32 }
            }
        }
        if a.validita.is_empty() { a.validita = "0".into() }
        self.aperta = Some(a.clone());
        Ok(a)
    }

    pub async fn elenco(&mut self) -> Esito<Vec<VoceLista>> {
        let stato_insieme = self.sa("LIST-STATUS");
        let (r, _) = if stato_insieme {
            self.comando(&[P::C(if self.sa("SPECIAL-USE") { "LIST \"\" \"*\" RETURN (SPECIAL-USE STATUS (MESSAGES UNSEEN))" } else { "LIST \"\" \"*\" RETURN (STATUS (MESSAGES UNSEEN))" })]).await?
        } else {
            self.comando(&[P::C("LIST \"\" \"*\"")]).await?
        };
        let mut voci: Vec<VoceLista> = r.iter().filter_map(|x| match &x.valori[..] {
            [t, attr, delim, nome, ..] if t.e("LIST") => Some(VoceLista {
                path: { let p = da_utf7(nome.byte().unwrap_or(b"NIL")); if p.eq_ignore_ascii_case("INBOX") { "INBOX".into() } else { p } },
                delim: delim.testo().unwrap_or_default(),
                attr: attr.lista()?.iter().filter_map(V::testo).map(|s| s.to_lowercase()).collect(),
                non_letti: None, totale: None,
            }),
            _ => None,
        }).collect();
        voci.dedup_by(|a, b| a.path == b.path);
        let mut stati = r;
        if !stato_insieme {
            let scelte: Vec<String> = voci.iter().filter(|v| !v.attr.contains("\\noselect") && !v.attr.contains("\\nonexistent")).take(200).map(|v| v.path.clone()).collect();
            for p in scelte {
                match self.comando(&[P::C("STATUS "), P::S(&a_utf7(&p)), P::C(" (MESSAGES UNSEEN)")]).await {
                    Ok((r, _)) => stati.extend(r),
                    Err(Errore::Server(_)) => {}
                    Err(e) => return Err(e),
                }
            }
        }
        for x in &stati {
            if let [t, nome, l, ..] = &x.valori[..] && t.e("STATUS") {
                let p = da_utf7(nome.byte().unwrap_or_default());
                if let (Some(v), Some(l)) = (voci.iter_mut().find(|v| v.path == p || p.eq_ignore_ascii_case("INBOX") && v.path == "INBOX"), l.lista()) {
                    for c in l.chunks_exact(2) {
                        if c[0].e("MESSAGES") { v.totale = c[1].numero().map(|n| n as u32) }
                        if c[0].e("UNSEEN") { v.non_letti = c[1].numero().map(|n| n as u32) }
                    }
                }
            }
        }
        Ok(voci)
    }
    /// Prefix of personal folders (some servers want everything under "INBOX.").
    async fn prefisso(&mut self) -> String {
        if !self.sa("NAMESPACE") { return String::new() }
        let Ok((r, _)) = self.comando(&[P::C("NAMESPACE")]).await else { return String::new() };
        r.iter().find(|x| x.valori.first().is_some_and(|v| v.e("NAMESPACE")))
            .and_then(|x| x.valori.get(1)?.lista()?.first()?.lista()?.first()?.byte().map(da_utf7)).unwrap_or_default()
    }
    pub async fn crea(&mut self, nome: &str) -> Esito<String> {
        let path = format!("{}{nome}", self.prefisso().await);
        self.comando(&[P::C("CREATE "), P::S(&a_utf7(&path))]).await?;
        let _ = self.comando(&[P::C("SUBSCRIBE "), P::S(&a_utf7(&path))]).await;
        Ok(path)
    }

    /// UID of the newest message in the open folder, 0 if it's empty. By number and not with `*`: Outlook refuses `FETCH *`.
    pub async fn ultimo_uid(&mut self) -> Esito<u32> {
        let n = self.aperta.as_ref().map_or(0, |a| a.esistono);
        if n == 0 { return Ok(0) }
        Ok(self.prendi(&n.to_string(), "UID", false).await?.iter().map(|m| m.uid).max().unwrap_or(0))
    }
    /// `per_uid` chooses whether `quali` are UIDs or sequence numbers.
    pub async fn prendi(&mut self, quali: &str, cosa: &str, per_uid: bool) -> Esito<Vec<Preso>> {
        let (r, _) = self.comando(&[P::C(if per_uid { "UID FETCH " } else { "FETCH " }), P::C(quali), P::C(" ("), P::C(cosa), P::C(")")]).await?;
        Ok(r.into_iter().filter_map(|x| {
            let mut v = x.valori.into_iter();
            let (_n, t, l) = (v.next()?, v.next()?, v.next()?);
            if !t.e("FETCH") { return None }
            let V::Lista(l) = l else { return None };
            let mut p = Preso::default();
            let mut l = l.into_iter();
            while let (Some(k), Some(v)) = (l.next(), l.next()) {
                let k = k.testo()?.to_uppercase();
                match k.as_str() {
                    "UID" => p.uid = v.numero()? as u32,
                    "FLAGS" => p.flag = v.lista()?.iter().filter_map(V::testo).map(|s| s.to_lowercase()).collect(),
                    "X-GM-THRID" => p.gm_filo = v.numero().unwrap_or(0),
                    "RFC822.SIZE" => p.misura = v.numero().unwrap_or(0),
                    "INTERNALDATE" => p.arrivo = v.testo().and_then(|s| data_interna(&s)),
                    "BODYSTRUCTURE" => p.struttura = Some(v),
                    _ if k.starts_with("BODY[") => if let V::Testo(b) | V::Atomo(b) = v { p.sezioni.push(b) },
                    _ => {}
                }
            }
            (p.uid > 0).then_some(p)
        }).collect())
    }
    pub async fn cerca(&mut self, criteri: &[P<'_>], per_uid: bool) -> Esito<Vec<u32>> {
        let utf8 = criteri.iter().any(|p| matches!(p, P::S(s) if !s.is_ascii()));
        let mut c = vec![P::C(if per_uid { "UID SEARCH " } else { "SEARCH " })];
        if utf8 { c.push(P::C("CHARSET UTF-8 ")) }
        c.extend(criteri.iter().map(|p| match p { P::C(s) => P::C(s), P::S(s) => P::S(s), P::B(b) => P::B(b) }));
        let (r, _) = self.comando(&c).await?;
        Ok(r.iter().filter(|x| x.valori.first().is_some_and(|v| v.e("SEARCH"))).flat_map(|x| x.valori[1..].iter().filter_map(V::numero)).map(|n| n as u32).collect())
    }
    pub async fn segna(&mut self, uids: &[u32], aggiungi: bool, flag: &str) -> Esito<()> {
        self.comando(&[P::C("UID STORE "), P::C(&compatta(uids)), P::C(if aggiungi { " +FLAGS.SILENT (" } else { " -FLAGS.SILENT (" }), P::C(flag), P::C(")")]).await.map(drop)
    }
    /// Really deletes these messages, and only these.
    pub async fn elimina(&mut self, uids: &[u32]) -> Esito<()> {
        self.segna(uids, true, "\\Deleted").await?;
        if self.sa("UIDPLUS") {
            return self.comando(&[P::C("UID EXPUNGE "), P::C(&compatta(uids))]).await.map(drop);
        }
        // A plain EXPUNGE would also remove what another program only marked: protect it.
        let altri: Vec<u32> = self.cerca(&[P::C("DELETED")], true).await?.into_iter().filter(|u| !uids.contains(u)).collect();
        if !altri.is_empty() { self.segna(&altri, false, "\\Deleted").await? }
        let r = self.comando(&[P::C("EXPUNGE")]).await.map(drop);
        if !altri.is_empty() { self.segna(&altri, true, "\\Deleted").await? }
        r
    }
    /// Moves and, if the server tells, returns UIDVALIDITY and the new UIDs in the destination.
    pub async fn sposta(&mut self, uids: &[u32], dove: &str) -> Esito<Option<(String, Vec<u32>)>> {
        let (q, d) = (compatta(uids), a_utf7(dove));
        let muove = self.sa("MOVE");
        let (r, s) = self.comando(&[P::C(if muove { "UID MOVE " } else { "UID COPY " }), P::C(&q), P::C(" "), P::S(&d)]).await?;
        let nuovi = r.iter().filter_map(|x| x.stato.as_ref()).chain([&s]).find_map(|s| match &s.codice[..] {
            [k, v, _, n, ..] if k.e("COPYUID") => Some((v.testo()?, insieme(&n.testo()?, 100_000))),
            _ => None,
        });
        if !muove { self.elimina(uids).await? }
        Ok(nuovi.filter(|n| !n.1.is_empty()))
    }
    pub async fn aggiungi(&mut self, cartella: &str, flag: &str, quando: Option<i64>, crudo: &[u8]) -> Esito<Option<(String, u32)>> {
        let data = quando.map(|t| format!("\"{}\" ", scrivi_data(t))).unwrap_or_default();
        let (_, s) = self.comando(&[P::C("APPEND "), P::S(&a_utf7(cartella)), P::C(&format!(" ({flag}) {data}")), P::B(crudo)]).await?;
        Ok(match &s.codice[..] {
            [k, v, u, ..] if k.e("APPENDUID") => v.testo().zip(u.numero().map(|n| n as u32)),
            _ => None,
        })
    }
    /// Waits for news in the open folder. True if something other than new arrivals changed (read, removed).
    pub async fn attendi(&mut self, massimo: Duration) -> Esito<Option<Novita>> {
        if !self.sa("IDLE") {
            tokio::time::sleep(massimo.min(Duration::from_secs(30))).await;
            let prima = self.aperta.as_ref().map(|a| a.esistono);
            self.noop().await?;
            let dopo = self.aperta.as_ref().map(|a| a.esistono);
            return Ok((prima != dopo).then_some(Novita { arrivi: dopo > prima, cambi: dopo < prima }));
        }
        self.a_meta = true;
        let tag = self.etichetta();
        self.scrivi(format!("{tag} IDLE\r\n").as_bytes()).await?;
        let mut n = Novita::default();
        let nota = |n: &mut Novita, r: &Risposta| if let [_, t, ..] = &r.valori[..] {
            n.arrivi |= t.e("EXISTS");
            n.cambi |= t.e("EXPUNGE") || t.e("FETCH") || t.e("VANISHED");
        };
        loop {
            let (e, r) = self.leggi(ATTESA).await?;
            if e == b"+" { break }
            if e == tag.as_bytes() { return Err(Errore::Rete(tr!("IDLE rifiutato"))) }
            nota(&mut n, &r);
        }
        let scade = tokio::time::Instant::now() + massimo;
        while !n.arrivi && !n.cambi {
            // Waits for something to arrive without consuming it, so the wait can be interrupted.
            match tokio::time::timeout_at(scade, self.io.fill_buf()).await {
                Err(_) => break,
                Ok(b) => if b.map_err(di_rete)?.is_empty() { return Err(Errore::Rete(tr!("collegamento chiuso"))) },
            }
            let (_, r) = self.leggi(ATTESA).await?;
            if r.stato.as_ref().is_some_and(|s| s.tipo == "BYE") { return Err(Errore::Rete(tr!("collegamento chiuso"))) }
            nota(&mut n, &r);
        }
        self.scrivi(b"DONE\r\n").await?;
        for r in self.fino_a(&tag, vec![]).await?.0 { nota(&mut n, &r) }
        self.a_meta = false;
        Ok((n.arrivi || n.cambi).then_some(n))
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

const MESI: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
/// " 1-Jan-2026 12:00:00 +0100" -> ms
fn data_interna(s: &str) -> Option<i64> {
    let mut p = s.split_whitespace();
    let (g, o, z) = (p.next()?, p.next()?, p.next().unwrap_or("+0000"));
    let mut g = g.split('-');
    let (gg, mm, aa) = (g.next()?.parse().ok()?, g.next()?, g.next()?.parse().ok()?);
    let mm = MESI.iter().position(|m| m.eq_ignore_ascii_case(mm))? as u8 + 1;
    let mut o = o.split(':').map(|x| x.parse::<u8>().ok());
    let t = time::Date::from_calendar_date(aa, time::Month::try_from(mm).ok()?, gg).ok()?.with_hms(o.next()??, o.next()??, o.next()??).ok()?.assume_utc();
    let v: i64 = z.parse().ok()?;
    Some((t.unix_timestamp() - (v / 100 * 3600 + v % 100 * 60)) * 1000)
}
fn scrivi_data(ms: i64) -> String {
    let t = time::OffsetDateTime::from_unix_timestamp(ms / 1000).unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    format!("{:02}-{}-{:04} {:02}:{:02}:{:02} +0000", t.day(), MESI[t.month() as usize - 1], t.year(), t.hour(), t.minute(), t.second())
}

#[cfg(test)]
mod prove {
    use super::*;
    #[test]
    fn date_e_stati() {
        assert_eq!(data_interna(" 1-Jan-2026 13:30:00 +0130"), Some(1767268800000));
        assert_eq!(data_interna("01-Jan-2026 10:30:00 -0130"), Some(1767268800000));
        assert_eq!(data_interna(&scrivi_data(1767268800000)), Some(1767268800000));
        assert_eq!(data_interna("rotta"), None);
        let b = b"P3 OK [COPYUID 7 1:2 5,9] fatto\r\n";
        let (t, s, _) = testata(b).unwrap();
        let s = s.unwrap();
        assert_eq!((t, s.testo.as_str(), s.codice[3].testo().unwrap().as_str()), (&b"P3"[..], "fatto", "5,9"));
        assert!(testata(b"* 3 EXISTS\r\n").unwrap().1.is_none());
    }
}
