//! A page of one folder, and the rest of its conversations.
use super::*;

impl Posta {
    pub(super) async fn pagina(&self, utente: &str, s: usize, sorgente: &Sorgente, cursore: Option<&Posizione>, limite: usize, filtro: &Filtro) -> Esito<Pagina> {
        let linea = linea_per(&sorgente.casella, filtro.in_fondo());
        let k = format!("{utente}\0{linea}\0{}\0{}\0{limite}\0{}\0{}", sorgente.chiave(), cursore.map(|c| serde_json::to_string(c).unwrap_or_default()).unwrap_or_default(), filtro.non_letti, filtro.testo);
        if !filtro.testo.is_empty() {
            let cella = {
                let mut m = blocca(&self.cercate);
                // Those still looking are kept longer.
                m.retain(|_, x| x.0.elapsed() < if x.2.initialized() { CERCATA } else { CERCATA * 4 });
                m.entry(k).or_insert_with(|| (Instant::now(), sorgente.casella.clone(), Default::default())).2.clone()
            };
            let p = cella.get_or_try_init(|| async {
                let ora = Instant::now();
                let i = self.presa_su(utente, &sorgente.casella, &linea).await?;
                let p = self.leggi_pagina(i, s, sorgente, cursore, limite, filtro).await?;
                tracing::info!(casella = sorgente.casella, ms = ora.elapsed().as_millis() as u64, trovati = p.voci.len(), "cercato in una casella");
                Ok::<_, Errore>(p)
            }).await?;
            return Ok(rinumera(p.clone(), s));
        }
        let gia = {
            let mut f = blocca(&self.in_fila);
            match f.get(&k) { Some(t) => Some(t.subscribe()), None => { f.insert(k.clone(), broadcast::channel(1).0); None } }
        };
        // If that one fails, each tries on its own.
        let (presa, annuncia) = match gia {
            Some(mut r) => { if let Ok(p) = r.recv().await { return Ok(rinumera(p, s)) } (self.presa_su(utente, &sorgente.casella, &linea).await, None) }
            // Once reading starts, latecomers trigger another one: there may already be something new.
            None => { let p = self.presa_su(utente, &sorgente.casella, &linea).await; let t = blocca(&self.in_fila).remove(&k); (p, t) }
        };
        let p = self.leggi_pagina(presa?, s, sorgente, cursore, limite, filtro).await?;
        if let Some(t) = annuncia { let _ = t.send(p.clone()); }
        Ok(p)
    }
    pub(super) async fn leggi_pagina(&self, mut i: Presa, s: usize, sorgente: &Sorgente, cursore: Option<&Posizione>, limite: usize, filtro: &Filtro) -> Esito<Pagina> {
        // Reopened every time: only then do we notice it was deleted and recreated elsewhere. Gmail's inbox can't be, and
        // with tens of thousands of messages opening it takes a second: asking what's new is enough.
        let a = if sorgente.cartella == "INBOX" && i.sa("X-GM-EXT-1") { i.apri("INBOX").await? } else { i.riapri(&sorgente.cartella).await? };
        let azzerata = cursore.is_some_and(|c| !c.uid_validity.is_empty() && c.uid_validity != a.validita);
        let cursore = cursore.filter(|_| !azzerata);
        let mut p = Pagina { s, validita: a.validita.clone(), voci: vec![], esaurita: true, azzerata, per_data: false };
        if a.esistono == 0 || cursore.is_some_and(|c| c.done) { return Ok(p) }
        if self.db.mescolata(&sorgente.casella, &sorgente.cartella)? { return self.per_data(i, a, p, sorgente, cursore, limite, filtro).await }
        if cursore.is_some_and(|c| c.before_uid <= 1) { return Ok(p) }
        let sotto = cursore.filter(|c| c.before_uid != u32::MAX).map(|c| c.before_uid);

        let (quali, per_uid) = if !filtro.testo.is_empty() || filtro.non_letti || sorgente.stella {
            // Gmail's "All mail" repeats the inbox, which is listed on its own.
            let stella = sorgente.stella.then(|| criterio_stella(&i, &sorgente.cartella));
            let mut uid = cerca_con_ripieghi(&mut i, filtro, stella.unwrap_or_default(), sotto).await?;
            uid.sort_unstable();
            uid.dedup();
            p.esaurita = uid.len() <= limite;
            let u = &uid[uid.len().saturating_sub(limite)..];
            if u.is_empty() { return Ok(p) }
            (compatta(u), true)
        } else {
            let cima = match sotto {
                None => a.esistono,
                // Sequence number of the newest message below the bookmark.
                Some(b) => match i.cerca(&[P::C(&format!("UID {b}"))], false).await?.first() {
                    Some(n) => n - 1,
                    None => i.cerca(&[P::C(&format!("UID 1:{}", b - 1))], false).await?.into_iter().max().unwrap_or(0),
                },
            };
            if cima < 1 { return Ok(p) }
            let da = cima.saturating_sub(limite as u32 - 1).max(1);
            p.esaurita = da == 1;
            (format!("{da}:{cima}"), false)
        };
        p.voci = i.prendi(&quali, "UID FLAGS INTERNALDATE", per_uid).await?.into_iter().filter(|m| sotto.is_none_or(|b| m.uid < b))
            .map(|m| Voce { s, uid: m.uid, arrivo: m.arrivo.unwrap_or(0), flag: m.flag }).collect();
        p.voci.sort_by_key(|v| std::cmp::Reverse(v.uid));
        p.voci.dedup_by_key(|v| v.uid);
        Ok(p)
    }

    /// List rows for these UIDs: those already seen from memory, the others from the server.
    pub(super) async fn righe(&self, i: &mut Imap, s: &Sorgente, validita: &str, uids: &[u32]) -> Esito<HashMap<u32, Riepilogo>> { self.righe_e(i, s, validita, uids, true).await }
    /// Without `tieni` nothing stays in memory or on disk: going through years of mail must not push out what is really used.
    pub(super) async fn righe_e(&self, i: &mut Imap, s: &Sorgente, validita: &str, uids: &[u32], tieni: bool) -> Esito<HashMap<u32, Riepilogo>> {
        let k = |u: u32| (s.casella.clone(), s.cartella.clone(), validita.to_string(), u);
        let mut out = HashMap::new();
        if tieni { self.righe_dal_disco(s, validita, uids) }
        {
            let mut r = blocca(&self.ricordi);
            r.giro += 1;
            let g = r.giro;
            for &u in uids { if let Some(v) = r.voci.get_mut(&k(u)) { v.0 = g; out.insert(u, v.1.clone()); } }
        }
        let mancano: Vec<u32> = uids.iter().copied().filter(|u| !out.contains_key(u)).collect();
        for pezzo in mancano.chunks(100) {
            let presi = i.prendi(&compatta(pezzo), &format!("UID FLAGS INTERNALDATE RFC822.SIZE BODYSTRUCTURE {}", msg::INTESTAZIONI), true).await?;
            // One command per part number: usually there are one or two.
            let mut per_parte: HashMap<String, Vec<(u32, Parte)>> = HashMap::new();
            for p in &presi { if let Some(x) = p.struttura.as_ref().and_then(msg::parte_anteprima) { per_parte.entry(x.numero.clone()).or_default().push((p.uid, x)) } }
            let mut anteprime = HashMap::new();
            for (n, l) in per_parte {
                let uid: Vec<u32> = l.iter().map(|x| x.0).collect();
                match i.prendi(&compatta(&uid), &format!("UID BODY.PEEK[{n}]<0.3072>"), true).await {
                    Ok(t) => for t in t { if let (Some((_, x)), Some(b)) = (l.iter().find(|x| x.0 == t.uid), t.sezioni.first()) { anteprime.insert(t.uid, msg::anteprima(b, x)); } },
                    Err(Errore::Server(_)) => {}
                    Err(e) => return Err(e),
                }
                // Some start with pages of styles: only for those it's worth reading further.
                let vuote: Vec<u32> = l.iter().filter(|(u, x)| x.misura > 3072 && anteprime.get(u).is_some_and(String::is_empty)).map(|x| x.0).collect();
                for u in vuote.chunks(20) {
                    match i.prendi(&compatta(u), &format!("UID BODY.PEEK[{n}]<0.65536>"), true).await {
                        Ok(t) => for t in t { if let (Some((_, x)), Some(b)) = (l.iter().find(|x| x.0 == t.uid), t.sezioni.first()) { anteprime.insert(t.uid, msg::anteprima(b, x)); } },
                        Err(Errore::Server(_)) => {}
                        Err(e) => return Err(e),
                    }
                }
            }
            let mut nuove = vec![];
            let mut r = blocca(&self.ricordi);
            let g = r.giro;
            for p in presi {
                let mut x = msg::riepilogo(p.sezioni.first().map_or(&[][..], |b| b), p.arrivo, p.misura, p.struttura.as_ref());
                (x.account_id, x.folder, x.uid, x.uid_validity) = (s.casella.clone(), s.cartella.clone(), p.uid, validita.into());
                x.snippet = anteprime.remove(&p.uid).unwrap_or_default();
                con_flag(&mut x, &p.flag);
                if tieni { nuove.push(x.clone()); r.voci.insert(k(p.uid), (g, x.clone())); }
                out.insert(p.uid, x);
            }
            if r.voci.len() > MAX_RIEPILOGHI {
                let mut eta: Vec<u64> = r.voci.values().map(|v| v.0).collect();
                eta.sort_unstable();
                let soglia = eta[eta.len() / 2];
                r.voci.retain(|_, v| v.0 > soglia || v.0 == g);
            }
            drop(r);
            if let Some(c) = self.cache.clone().filter(|_| tieni) { let l = nuove.clone(); tokio::task::spawn_blocking(move || if let Err(e) = c.metti_righe(&l, adesso()) { tracing::warn!(errore = %e, "righe non tenute in cache") }); }
            if tieni {
                // New mail gets its category right away. Whoever asked for the list doesn't wait for it.
                let (a, db, c) = (self.argomenti.clone(), self.db.clone(), s.casella.clone());
                tokio::task::spawn_blocking(move || if let Err(e) = db.padrone(&c).and_then(|u| u.map_or(Ok(()), |u| a.arrivate(&db, &u, &nuove))) { tracing::warn!(errore = %e, "categorie non scritte") });
            }
        }
        Ok(out)
    }

    /// Messages of a folder belonging to these conversations. The index remembers what was already searched:
    /// from the second time only mail that arrived meanwhile is looked at. Saved at every step, so an interrupted
    /// search doesn't start over. The second value tells whether the server refused something.
    pub(super) async fn per_termini(&self, i: &mut Imap, s: &Sorgente, t: &[Termine]) -> Esito<(Vec<Riepilogo>, bool)> {
        let a = i.riapri(&s.cartella).await?;
        if a.esistono == 0 { return Ok((vec![], false)) }
        let prossimo = i.ultimo_uid().await? + 1;
        let k = (s.casella.clone(), s.cartella.clone());
        let mut per_inizio = HashMap::<u32, Vec<&Termine>>::new();
        {
            let mut x = blocca(&self.indice);
            let f = x.entry(k.clone()).or_default();
            if f.0 != a.validita { *f = (a.validita.clone(), HashMap::new()) }
            if f.1.len() > 5000 { f.1.clear() }
            for t in t { let da = f.1.get(t).map_or(1, |v| v.0); if da < prossimo { per_inizio.entry(da).or_default().push(t) } }
        }
        let mut rifiutato = false;
        for (da, l) in per_inizio {
            for l in l.chunks(20) {
                let ambito = format!("UID {da}:* ");
                let mut c = vec![P::C(&ambito)];
                for _ in 1..l.len() { c.push(P::C("OR ")) }
                for (n, (campo, id)) in l.iter().enumerate() {
                    if n > 0 { c.push(P::C(" ")) }
                    c.push(P::C(match campo { Campo::Riferimenti => "HEADER REFERENCES ", Campo::Risposta => "HEADER IN-REPLY-TO ", Campo::Id => "HEADER MESSAGE-ID " }));
                    c.push(P::S(id));
                }
                // "n:*" always includes the last message, even if it's older than n.
                let mut u: Vec<u32> = match i.cerca(&c, true).await { Ok(r) => r.into_iter().filter(|u| *u >= da).collect(), Err(Errore::Server(_)) => { rifiutato = true; continue } Err(e) => return Err(e) };
                u.sort_unstable_by(|a, b| b.cmp(a));
                u.truncate(MAX_COLLEGATI);
                let righe = if u.is_empty() { HashMap::new() } else { self.righe(i, s, &a.validita, &u).await? };
                let mut x = blocca(&self.indice);
                let Some(f) = x.get_mut(&k).filter(|f| f.0 == a.validita) else { continue };
                for t in l {
                    let v = f.1.entry((*t).clone()).or_insert((da, vec![]));
                    v.0 = prossimo;
                    v.1.extend(righe.values().filter(|r| corrisponde(t, &r.filo)).map(|r| r.uid));
                    v.1.sort_unstable();
                    v.1.dedup();
                }
            }
        }
        let mut u: Vec<u32> = blocca(&self.indice).get(&k).filter(|f| f.0 == a.validita).map(|f| t.iter().filter_map(|t| f.1.get(t)).flat_map(|v| v.1.iter().copied()).collect::<HashSet<_>>().into_iter().collect()).unwrap_or_default();
        Ok((self.con_i_flag(i, s, &a.validita, &mut u).await?, rifiutato))
    }
    /// Current rows and flags for these UIDs; those gone meanwhile are skipped.
    pub(super) async fn con_i_flag(&self, i: &mut Imap, s: &Sorgente, validita: &str, u: &mut Vec<u32>) -> Esito<Vec<Riepilogo>> {
        u.sort_unstable_by(|a, b| b.cmp(a));
        u.truncate(MAX_COLLEGATI);
        if u.is_empty() { return Ok(vec![]) }
        let flag: HashMap<u32, HashSet<String>> = i.prendi(&compatta(u), "UID FLAGS", true).await?.into_iter().map(|m| (m.uid, m.flag)).collect();
        u.retain(|u| flag.contains_key(u));
        if u.is_empty() { return Ok(vec![]) }
        Ok(self.righe(i, s, validita, u).await?.into_iter().map(|(uid, mut r)| { con_flag(&mut r, &flag[&uid]); r }).collect())
    }
    /// Searches for the rest of these messages' conversations, in their folder and in Sent, and keeps it in memory.
    pub(super) async fn cerca_collegati(&self, utente: &str, s: &Sorgente, uids: &[u32], t: &HashSet<Termine>) -> Esito<bool> {
        let inviati = self.speciale(utente, &s.casella, Uso::Sent).await.ok().flatten();
        let cartelle: Vec<String> = [Some(s.cartella.clone()), inviati.filter(|c| *c != s.cartella)].into_iter().flatten().collect();
        let mut i = self.presa_su(utente, &s.casella, &linea_fili(&s.casella)).await?;
        let (mut trovati, mut rifiutato) = (vec![], false);
        if i.sa("X-GM-EXT-1") {
            // Gmail numbers conversations and finds them right away; searching headers there is extremely slow instead.
            i.riapri(&s.cartella).await?;
            let mut fili: Vec<u64> = i.prendi(&compatta(uids), "UID X-GM-THRID", true).await?.into_iter().map(|m| m.gm_filo).filter(|f| *f > 0).collect();
            fili.sort_unstable();
            fili.dedup();
            for c in &cartelle {
                let x = Sorgente::nuova(&s.casella, c);
                let a = i.apri(c).await?;
                if a.esistono == 0 { continue }
                let mut u = vec![];
                for l in fili.chunks(20) { u.extend(i.cerca(&[P::C(&format!("{}{}", "OR ".repeat(l.len() - 1), l.iter().map(|f| format!("X-GM-THRID {f}")).collect::<Vec<_>>().join(" ")))], true).await?) }
                trovati.extend(self.con_i_flag(&mut i, &x, &a.validita, &mut u).await?);
            }
        } else {
            let l: Vec<Termine> = t.iter().cloned().collect();
            for c in &cartelle {
                let (r, no) = self.per_termini(&mut i, &Sorgente::nuova(&s.casella, c), &l).await?;
                trovati.extend(r);
                rifiutato |= no;
            }
        }
        drop(i);
        let mut n = blocca(&self.noti);
        let n = n.entry((s.casella.clone(), s.cartella.clone())).or_default();
        if n.len() > MAX_NOTI { n.clear() }
        n.retain(|_, r| !tocca(t, &r.filo));
        n.extend(trovati.into_iter().filter(|r| tocca(t, &r.filo)).map(|r| ((r.folder.clone(), r.uid), r)));
        Ok(rifiutato)
    }
    /// What is already known of these messages' conversations, except themselves.
    pub(super) fn collegati_noti(&self, s: &Sorgente, elencati: &HashSet<u32>, t: &HashSet<Termine>) -> Vec<Riepilogo> {
        let n = blocca(&self.noti);
        let mut l: Vec<Riepilogo> = n.get(&(s.casella.clone(), s.cartella.clone())).into_iter().flat_map(|n| n.values()).filter(|r| !(r.folder == s.cartella && elencati.contains(&r.uid)) && tocca(t, &r.filo)).cloned().collect();
        l.sort_by(|a, b| (&a.folder, a.uid).cmp(&(&b.folder, b.uid)));
        l
    }
    /// The rest of the conversations: if the server is quick it comes with the list, otherwise later.
    /// `anticipo`: a page nobody is looking at yet. It gives way to the others, and when it's late there's no one to tell.
    pub(super) async fn collegati(self: &Arc<Self>, utente: &str, s: &Sorgente, elencati: HashSet<u32>, t: HashSet<Termine>, anticipo: bool) -> Vec<Riepilogo> {
        let prima = self.collegati_noti(s, &elencati, &t);
        if t.is_empty() || blocca(&self.riposo).get(&s.casella).is_some_and(|q| q.elapsed() < RIPOSO) { return prima }
        { let mut c = blocca(&self.in_coda); let n = c.entry(s.casella.clone()).or_default(); if *n >= if anticipo { 1 } else { MAX_CODA } { return prima } *n += 1; }
        let (fatto, pronto) = oneshot::channel();
        let (io, utente, s2, noi) = (self.clone(), utente.to_string(), s.clone(), (elencati.clone(), t.clone()));
        tokio::spawn(async move {
            let ora = Instant::now();
            let u: Vec<u32> = { let mut u: Vec<u32> = noi.0.iter().copied().collect(); u.sort_unstable(); u };
            let r = timeout(TEMPO_COLLEGATI, async { riprova!(io.cerca_collegati(&utente, &s2, &u, &noi.1).await) }).await.unwrap_or_else(|_| Err(Errore::Tempo("conversazioni".into())));
            if let Some(n) = blocca(&io.in_coda).get_mut(&s2.casella) { *n = n.saturating_sub(1) }
            let ms = ora.elapsed().as_millis() as u64;
            match &r {
                Err(e) => tracing::warn!(casella = s2.casella, ms, errore = %e, "conversazioni non completate"),
                Ok(true) => tracing::warn!(casella = s2.casella, ms, "il server rifiuta la ricerca delle conversazioni"),
                Ok(false) if ms > 3000 => tracing::info!(casella = s2.casella, ms, "conversazioni lente"),
                Ok(false) => {}
            }
            if !matches!(r, Ok(false)) { blocca(&io.riposo).insert(s2.casella.clone(), Instant::now()); }
            // Nobody is waiting any more: the page must be told, but only if something is really different.
            if fatto.send(()).is_err() && !anticipo && !uguali(&prima, &io.collegati_noti(&s2, &noi.0, &noi.1)) && let Some(f) = io.avviso.get() { f(&utente) }
        });
        let _ = timeout(ATTESA_COLLEGATI, pronto).await;
        self.collegati_noti(s, &elencati, &t)
    }

    pub(super) async fn righe_di(&self, utente: &str, s: &Sorgente, validita: &str, uid: &[u32], fondo: bool) -> Esito<HashMap<u32, Riepilogo>> {
        // All in memory, or on disk, already: no queue.
        self.righe_dal_disco(s, validita, uid);
        {
            let mut r = blocca(&self.ricordi);
            r.giro += 1;
            let g = r.giro;
            let note: HashMap<u32, Riepilogo> = uid.iter().filter_map(|&u| r.voci.get_mut(&(s.casella.clone(), s.cartella.clone(), validita.to_string(), u)).map(|v| { v.0 = g; (u, v.1.clone()) })).collect();
            if note.len() == uid.len() { self.db.possiede(utente, &s.casella)?; return Ok(note) }
        }
        let mut i = self.presa_su(utente, &s.casella, &linea_per(&s.casella, fondo)).await?;
        apri_valida(&mut i, &s.cartella, validita).await?;
        self.righe(&mut i, s, validita, uid).await
    }
    /// Full rows of a source and the rest of their conversations (replies in Sent, older messages).
    pub(super) async fn completa(self: &Arc<Self>, utente: &str, s: &Sorgente, validita: &str, voci: &[Voce], fili: bool, anticipo: bool) -> Esito<(HashMap<u32, Riepilogo>, Vec<Riepilogo>)> {
        let uid: Vec<u32> = voci.iter().map(|v| v.uid).collect();
        let mut righe = riprova!(self.righe_di(utente, s, validita, &uid, anticipo).await)?;
        for v in voci { if let Some(r) = righe.get_mut(&v.uid) { con_flag(r, &v.flag) } }
        {
            let (mut n, ora) = (blocca(&self.viste), Instant::now());
            if n.len() + righe.len() > MAX_VISTE { n.retain(|_, v| ora.duration_since(v.0) < VISTA) }
            if n.len() + righe.len() > MAX_VISTE { n.clear() }
            for r in righe.values() { n.insert((s.casella.clone(), s.cartella.clone(), validita.to_string(), r.uid), (ora, r.seen, r.flagged, r.arrivo)); }
        }
        if !fili || s.stella || s.cartella != "INBOX" && self.speciale(utente, &s.casella, Uso::Drafts).await.ok().flatten().as_deref() == Some(&s.cartella) { return Ok((righe, vec![])) }
        let t = righe.values().flat_map(|r| termini(&r.filo)).collect();
        let altri = self.collegati(utente, s, righe.keys().copied().collect(), t, anticipo).await;
        Ok((righe, altri))
    }

    /// Categories corrected by the user and snoozes: they live in the store, not in the mailbox.
    pub(crate) fn rifinisci(&self, utente: &str, l: &mut [Riepilogo]) -> Esito<()> {
        let corrette = self.db.categorie(utente)?;
        let mut sospesi: HashMap<(String, String, String), HashMap<u32, i64>> = HashMap::new();
        for r in l.iter_mut() {
            if let Some(c) = r.from.first().and_then(|f| corrette.get(&f.address.to_lowercase())) { r.category = *c }
            let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone());
            if !sospesi.contains_key(&k) { sospesi.insert(k.clone(), self.db.posticipati(&k.0, &k.1, &k.2)?); }
            r.snoozed_until = sospesi[&k].get(&r.uid).map(|t| iso(*t));
        }
        self.argomenti.segna(&self.db, utente, l)?;
        crate::spam::segna(&self.db, utente, l)
    }
}
