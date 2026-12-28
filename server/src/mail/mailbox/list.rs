//! The list as it is asked for: one or more folders together.
use super::*;

impl Posta {
    /// Why an incoming message looks like spam. Its row is usually in memory already; if we can't know, we keep quiet.
    pub async fn sembra_spam(&self, utente: &str, r: &Rif) -> Option<Vec<String>> {
        if r.folder != "INBOX" { return None }
        let mut l = timeout(Duration::from_secs(5), self.riepiloghi(utente, r, &[r.uid])).await.ok()?.ok()?;
        crate::spam::segna(&self.db, utente, &mut l).ok()?;
        l.pop()?.spam
    }
    /// The rows of these messages, if still there. Flags don't matter.
    pub async fn riepiloghi(&self, utente: &str, r: &Rif, uids: &[u32]) -> Esito<Vec<Riepilogo>> {
        let s = Sorgente::nuova(&r.account_id, &r.folder);
        let mut o = self.righe_di(utente, &s, &r.uid_validity, uids, false).await?;
        if let Some(c) = self.db.categorie(utente).ok() { for x in o.values_mut() { if let Some(c) = x.from.first().and_then(|f| c.get(&f.address.to_lowercase())) { x.category = *c } } }
        Ok(o.into_values().collect())
    }
    /// The latest read messages of a folder (all of them, if `anche_nuovi`), to learn from.
    pub async fn esempi(&self, utente: &str, casella: &str, cartella: &str, quanti: usize, anche_nuovi: bool) -> Esito<Vec<Riepilogo>> {
        let s = Sorgente::nuova(casella, cartella);
        let p = self.pagina(utente, 0, &s, None, quanti, &Filtro::default()).await?;
        let uid: Vec<u32> = p.voci.iter().filter(|v| anche_nuovi || v.flag.contains("\\seen")).map(|v| v.uid).collect();
        if uid.is_empty() { return Ok(vec![]) }
        self.riepiloghi(utente, &Rif { account_id: casella.into(), folder: cartella.into(), uid: 0, uid_validity: p.validita }, &uid).await
    }
    /// Looks up the tracked messages nothing is known about yet.
    pub async fn completa_tracciati(&self, utente: &str) -> Esito<()> {
        let mut mancano: HashMap<String, Vec<String>> = Default::default();
        for (c, m, _, d, _) in self.db.tracciati(utente)? { if d.is_none() { mancano.entry(c).or_default().push(m) } }
        futures::future::join_all(mancano.iter().map(|(c, ids)| async move {
            match timeout(CERCA_INVIATI, self.ritrova_inviati(utente, c, ids)).await { Ok(Err(e)) => tracing::info!(casella = c, errore = %e, "inviati seguiti non ritrovati"), _ => {} }
        })).await;
        Ok(())
    }
    /// The sent message with this Message-ID.
    pub async fn trova_inviato(&self, utente: &str, casella: &str, id: &str) -> Esito<Option<Rif>> {
        let Some(c) = self.speciale(utente, casella, Uso::Sent).await? else { return Ok(None) };
        let mut i = self.presa_su(utente, casella, &crate::subscriptions::linea(casella)).await?;
        let a = i.riapri(&c).await?;
        if a.esistono == 0 { return Ok(None) }
        let (uid_validity, uid) = (a.validita.clone(), per_id(&mut i, id).await?);
        Ok(uid.map(|uid| Rif { account_id: casella.into(), folder: c, uid, uid_validity }))
    }
    /// Subject and recipients of messages already sent, looked up in Sent and remembered. One no longer there has no subject.
    pub async fn ritrova_inviati(&self, utente: &str, casella: &str, ids: &[String]) -> Esito<()> {
        let c = self.speciale(utente, casella, Uso::Sent).await?;
        let mut i = self.presa_su(utente, casella, &crate::subscriptions::linea(casella)).await?;
        let vuota = match &c { Some(c) => i.riapri(c).await?.esistono == 0, None => true };
        for id in ids {
            let uid = if vuota { None } else { per_id(&mut i, id).await? };
            let r = match uid { Some(u) => i.prendi(&u.to_string(), &format!("UID {}", msg::INTESTAZIONI), true).await?.iter().find(|p| p.uid == u).and_then(|p| Some(msg::riepilogo(p.sezioni.first()?, None, 0, None))), None => None };
            self.db.descrivi_traccia(utente, casella, id, &r.map_or(json!({"subject": null, "to": []}), |r| json!({"subject": r.subject, "to": r.to})))?;
        }
        Ok(())
    }
    /// Also keeps ready the lists nobody is looking at: "Unread", sent mail and the other folders. So a
    /// click doesn't wait for the mail server. One at a time: readers pass in between.
    /// `arrivi`: only the inbox, which changes continuously; otherwise everything else.
    pub async fn scalda(self: &Arc<Self>, utente: &str, caselle: &[String], limite: usize, arrivi: bool) {
        let arrivo = |l: &[String]| -> Vec<Sorgente> { l.iter().map(|c| Sorgente::nuova(c, "INBOX")).collect() };
        // (sources, unread only, redone even if recent)
        let mut l: Vec<(Vec<Sorgente>, bool, bool)> = vec![];
        if arrivi {
            if caselle.len() > 1 { l.push((arrivo(caselle), true, true)) }
            for c in caselle { for non_letti in [true, false] { l.push((arrivo(std::slice::from_ref(c)), non_letti, true)) } }
        } else {
            l.push((self.stellate(utente, caselle).await, false, false));
            if caselle.len() > 1 { for s in [self.inviati(utente, caselle).await, self.spam(utente, caselle).await, self.cestino(utente, caselle).await, self.bozze(utente, caselle).await] { l.push((s, false, false)) } }
        }
        for c in caselle.iter().filter(|_| !arrivi) {
            let Ok(v) = self.voci(utente, c, false).await else { continue };
            let mut v: Vec<(bool, &str)> = v.iter().filter(|x| apribile(x) && x.path != "INBOX").filter_map(|x| { let u = uso_di(&v, x); (!matches!(u, Some(Uso::All | Uso::Flagged))).then_some((u.is_none(), x.path.as_str())) }).collect();
            v.sort();
            l.extend(v.into_iter().take(MAX_SCALDATE).map(|(_, p)| (vec![Sorgente::nuova(c, p)], false, false)));
        }
        for (s, non_letti, sempre) in l {
            if s.is_empty() || !sempre && blocca(&self.pronti).get(&chiave_pronto(utente, &s, limite, non_letti)).is_some_and(|p| p.quando.elapsed() < DA_RIFARE) { continue }
            let f = Filtro { non_letti, tieni: true, ..Default::default() };
            match timeout(Duration::from_secs(60), self.elenca(utente, &s, None, limite, &f, false, false)).await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => tracing::info!(errore = %e, "elenco non preparato"),
                Err(_) => tracing::info!(casella = s[0].casella, "elenco non preparato: casella lenta"),
            }
        }
    }
    /// Reads the page after the one just shown, conversations included, so everything is already in memory when whoever scrolls gets there.
    pub fn anticipa(self: &Arc<Self>, utente: &str, sorgenti: &[Sorgente], cursore: &str, limite: usize, non_letti: bool) {
        let k = format!("{}\0{cursore}", chiave_pronto(utente, sorgenti, limite, non_letti));
        {
            let mut a = blocca(&self.anticipate);
            a.retain(|_, t| t.elapsed() < ANCORA_CALDO);
            if a.insert(k, Instant::now()).is_some() { return }
        }
        let (io, u, s, c) = (self.clone(), utente.to_string(), sorgenti.to_vec(), cursore.to_string());
        crate::language::avvia(async move {
            let f = Filtro { non_letti, anticipo: true, ..Default::default() };
            match timeout(Duration::from_secs(60), io.elenca(&u, &s, Some(&c), limite, &f, true, false)).await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => tracing::info!(errore = %e, "pagina dopo non preparata"),
                Err(_) => tracing::info!("pagina dopo non preparata: casella lenta"),
            }
        });
    }
    /// `fili`: the rest of the conversations too. Assistants don't need it.
    /// `svelta`: slow mailboxes don't hold the others back. They stay at their bookmark, listed in `pending`:
    /// their messages come with the next page, which waits for them.
    #[allow(clippy::too_many_arguments)]
    pub async fn elenca(self: &Arc<Self>, utente: &str, sorgenti: &[Sorgente], cursore: Option<&str>, limite: usize, filtro: &Filtro, fili: bool, svelta: bool) -> Esito<Value> {
        let (ora, prima) = (Instant::now(), leggi_cursore(cursore));
        // Searching, what is found is shown bit by bit: the late ones go on, and the next request joins them (see `cercate`).
        let cerca = !filtro.testo.is_empty();
        // Few rows at a time, so they show sooner, and without looking up the rest of the conversations: here one looks for a message.
        let (limite, fili) = if cerca { (if svelta { limite.min(RIGHE_CERCA) } else { limite }, false) } else { (limite, fili) };
        let pazienza = (svelta && sorgenti.len() > 1 && (cerca || !filtro.non_letti)).then_some(if cerca { PAZIENZA_CERCA } else { PAZIENZA });
        let tardi = |n: usize| prima.get(&sorgenti[n].chiave()).is_some_and(|p| p.tardi);
        let attesa = |n: usize| !cerca && tardi(n);
        // While some mailboxes are still searching only those are asked: the older results of the others can wait.
        let solo_tardi = cerca && svelta && (0..sorgenti.len()).any(tardi);
        let mut errori = vec![];
        let lavori = sorgenti.iter().enumerate().filter(|(n, _)| !solo_tardi || tardi(*n)).map(|(n, s)| {
            let (io, u, s, c, f) = (self.clone(), utente.to_string(), s.clone(), prima.get(&s.chiave()).cloned(), filtro.clone());
            (n, attesa(n), crate::language::avvia(async move {
                let ora = Instant::now();
                let e = riprova!(io.pagina(&u, n, &s, c.as_ref(), limite, &f).await);
                segna_lenta(&s, "indice", ora);
                e
            }))
        }).collect();
        let (esiti, mut tarde) = raccogli(lavori, pazienza, |p| !p.voci.is_empty()).await;
        let mut pagine = vec![];
        for (n, e) in esiti {
            match e { Ok(p) => pagine.push(p), Err(e) => errori.push(json!({"accountId": sorgenti[n].casella, "error": e.to_string()})) }
        }
        pagine.sort_by_key(|p| p.s);
        let ms_indice = ora.elapsed().as_millis() as u64;
        let azzerata = cursore.is_some() && pagine.iter().any(|p| p.azzerata);
        let validita: HashMap<usize, String> = pagine.iter().map(|p| (p.s, p.validita.clone())).collect();
        let (scelte, mut nuovo, mut altro) = fondi(pagine, sorgenti, limite, &prima);
        // A mailbox that doesn't answer keeps its bookmark, so it can be retried.
        for s in sorgenti { let k = s.chiave(); if !nuovo.contains_key(&k) && let Some(p) = prima.get(&k) { altro |= solo_tardi && !p.done; nuovo.insert(k, p.clone()); } }
        if cerca { for p in nuovo.values_mut() { p.tardi = false } }

        let ordine: Vec<(usize, u32)> = scelte.iter().map(|v| (v.s, v.uid)).collect();
        let mut per_casella: HashMap<usize, Vec<Voce>> = HashMap::new();
        for v in scelte { per_casella.entry(v.s).or_default().push(v) }
        let lavori = per_casella.into_iter().map(|(n, voci)| {
            let (io, u, s, val, anticipo) = (self.clone(), utente.to_string(), sorgenti[n].clone(), validita[&n].clone(), filtro.in_fondo());
            (n, attesa(n), crate::language::avvia(async move {
                let ora = Instant::now();
                let e = io.completa(&u, &s, &val, &voci, fili, anticipo).await;
                segna_lenta(&s, "messaggi", ora);
                e
            }))
        }).collect();
        let (complete, tarde2) = raccogli(lavori, pazienza, |(r, _)| !r.is_empty()).await;
        tarde.extend(tarde2);
        let (mut righe, mut collegati) = (HashMap::new(), vec![]);
        for (n, e) in complete {
            match e {
                Ok((r, c)) => { righe.extend(r.into_iter().map(|(u, r)| ((n, u), r))); collegati.extend(c) }
                Err(e) => errori.push(json!({"accountId": sorgenti[n].casella, "error": e.to_string()})),
            }
        }
        // Nothing came out of the late ones: the bookmark goes back where it was.
        let mut in_arrivo = vec![];
        for n in tarde {
            let k = sorgenti[n].chiave();
            let mut p = prima.get(&k).cloned().unwrap_or(Posizione { uid_validity: validita.get(&n).cloned().unwrap_or_default(), before_uid: u32::MAX, before_arrived: None, done: false, tardi: false });
            if !p.done { p.tardi = true; altro = true; in_arrivo.push(sorgenti[n].casella.clone()) }
            nuovo.insert(k, p);
        }
        let mut messaggi: Vec<Riepilogo> = ordine.iter().filter_map(|k| righe.remove(k)).collect();
        if sorgenti.iter().any(|s| s.stella) {
            // The same message under several labels is one.
            let mut visti = HashSet::new();
            messaggi.retain(|m| m.filo.message_id.as_ref().is_none_or(|id| visti.insert((m.account_id.clone(), id.clone()))));
        }
        let cursore_dopo = altro.then(|| scrivi_cursore(&nuovo));
        // If a mailbox didn't answer the list is incomplete: it isn't the one to find again next time.
        if (fili || filtro.tieni) && cursore.is_none() && filtro.testo.is_empty() && errori.is_empty() && in_arrivo.is_empty() {
            let tutta = !filtro.non_letti && sorgenti.iter().all(|s| s.cartella == "INBOX" && !s.stella) && (sorgenti.len() > 1 || self.db.caselle(utente)?.len() == 1);
            if tutta && let Err(e) = self.salva_elenco(utente, &chiave_pronto(utente, sorgenti, limite, false), &messaggi) { tracing::warn!(errore = %e, "elenco non salvato") }
            let mut p = blocca(&self.pronti);
            if p.len() >= MAX_PRONTI && let Some(k) = p.iter().min_by_key(|(_, p)| p.quando).map(|(k, _)| k.clone()) { p.remove(&k); }
            p.insert(chiave_pronto(utente, sorgenti, limite, filtro.non_letti), Pronto { quando: Instant::now(), non_letti: filtro.non_letti, sorgenti: sorgenti.to_vec(), messaggi: messaggi.clone(), cursore: cursore_dopo.clone() });
        }
        self.rifinisci(utente, &mut messaggi)?;
        self.rifinisci(utente, &mut collegati)?;
        let ms = ora.elapsed().as_millis() as u64;
        if cerca { tracing::info!(ms, ms_indice, caselle = sorgenti.len(), trovati = messaggi.len(), in_arrivo = in_arrivo.len(), errori = errori.len(), "ricerca") }
        else if ms > 1000 { tracing::info!(ms, ms_indice, caselle = sorgenti.len(), fondo = filtro.in_fondo(), in_arrivo = in_arrivo.len(), "elenco lento") }
        Ok(json!({"messages": messaggi, "related": collegati, "cursor": cursore_dopo, "errors": errori, "reset": azzerata, "pending": in_arrivo}))
    }
}
