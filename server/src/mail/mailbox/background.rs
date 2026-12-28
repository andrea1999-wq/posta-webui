//! Work done while nobody is using the mail: filling the categories.
use super::*;

/// Lists have their own connection: opening a message doesn't wait for them to finish.
/// The machine has little to spare: seven tenths of its processors were busy in the last minute.
pub(super) fn carico_alto() -> bool {
    let Some(n) = std::fs::read_to_string("/proc/loadavg").ok().and_then(|s| s.split(' ').next()?.parse::<f32>().ok()) else { return false };
    n > 0.7 * std::thread::available_parallelism().map_or(1.0, |n| n.get() as f32)
}
/// By mailbox, folder and UIDVALIDITY.
pub(super) fn raggruppa(l: &[Legame]) -> HashMap<(String, String, String), Vec<u32>> {
    let mut o: HashMap<_, Vec<u32>> = HashMap::new();
    for x in l { o.entry((x.casella.clone(), x.cartella.clone(), x.validita.clone())).or_default().push(x.uid) }
    o
}

impl Posta {
    pub fn usata(&self) { *blocca(&self.usata) = Some(Instant::now()) }
    /// Work that can wait stands aside while someone is using the mail.
    pub(super) async fn con_calma(&self, calma: Duration) { while blocca(&self.usata).is_some_and(|t| t.elapsed() < calma) { tokio::time::sleep(Duration::from_secs(3)).await } }
    /// The same, and not while the machine is busy with something else either: at most half an hour, or it would never be done.
    pub(super) async fn con_poco_carico(&self, calma: Duration) {
        let da = Instant::now();
        loop {
            self.con_calma(calma).await;
            if calma.is_zero() || !carico_alto() || da.elapsed() > Duration::from_secs(30 * 60) { return }
            tokio::time::sleep(Duration::from_secs(20)).await;
        }
    }
    /// Puts in its category the mail that has none yet, newest first, one mailbox at a time and only when nobody has asked for
    /// anything for `calma`; and follows what was read, moved or deleted elsewhere.
    pub async fn aggiorna_argomenti(&self, caselle: &[(String, String)], calma: Duration) {
        let utenti: std::collections::BTreeSet<&str> = caselle.iter().map(|c| c.0.as_str()).collect();
        for u in utenti {
            if !self.argomenti.accese(&self.db, u).unwrap_or(false) { continue }
            // Twice only when enough was just learned to look again at the first ones.
            for _ in 0..2 {
                let (ora, mut finita, mut lette) = (Instant::now(), true, 0);
                for (_, c) in caselle.iter().filter(|c| c.0 == u) {
                    match self.aggiorna_casella(u, c, calma, &mut lette).await {
                        Ok(f) => finita &= f,
                        // One that doesn't answer must not keep the others waiting forever.
                        Err(e) => tracing::info!(casella = c, errore = %e, "mail non divise in categorie"),
                    }
                }
                let ancora = self.argomenti.matura(&self.db, u, finita).unwrap_or(false);
                if let Err(e) = self.argomenti.tieni(&self.db, u, finita) { tracing::warn!(errore = %e, "categorie: quello che hanno imparato non è salvato") }
                if lette > 0 { tracing::info!(lette, finita, secondi = ora.elapsed().as_secs(), "mail divise in categorie") }
                if !ancora { break }
            }
        }
    }
    /// True if nothing is left to do.
    pub(super) async fn aggiorna_casella(&self, utente: &str, casella: &str, calma: Duration, lette: &mut usize) -> Esito<bool> {
        self.con_poco_carico(calma).await;
        let fine = Instant::now() + LEGAMI_TURNO;
        let v = self.voci(utente, casella, false).await?;
        // Inbox and sent mail first. Not what is about to be thrown away, drafts, or Gmail's "All mail", which repeats the others.
        let mut cartelle: Vec<(u8, &str)> = v.iter().filter(|x| apribile(x) && sospetta(&v, &x.path) != Some(true)).filter_map(|x| Some((match uso_di(&v, x) {
            Some(Uso::Inbox) => 0, Some(Uso::Sent) => 1, None | Some(Uso::Archive) => 2, _ => return None,
        }, x.path.as_str()))).collect();
        cartelle.sort_unstable();
        self.db.solo_luoghi(casella, &cartelle.iter().map(|x| x.1.to_string()).collect())?;
        for (_, cartella) in cartelle {
            let (s, chi) = (Sorgente::nuova(casella, cartella), (casella.to_string(), cartella.to_string()));
            let tutta = blocca(&self.ripassate).get(&chi).is_none_or(|t| t.elapsed() > LEGAMI_BUONI);
            let mut i = self.presa_su(utente, casella, &linea_fondo(casella)).await?;
            let a = i.apri(cartella).await?;
            let luogo = self.db.apri_luogo(casella, cartella, &a.validita)?;
            let prima = a.esistono.saturating_sub(if tutta { LEGAMI_MASSIMO } else { LEGAMI_RECENTI } - 1).max(1);
            let l = if a.esistono == 0 { vec![] } else { i.prendi(&format!("{prima}:*"), "UID FLAGS", false).await? };
            drop(i);
            let ha = self.db.legami_in(luogo)?;
            let ci: HashSet<u32> = l.iter().map(|m| m.uid).collect();
            let minimo = if prima == 1 { 0 } else { ci.iter().copied().min().unwrap_or(0) };
            // Deleted or moved elsewhere. Below the first one looked at nothing is known.
            self.db.togli_legami(luogo, &ha.keys().copied().filter(|u| *u >= minimo && !ci.contains(u)).collect::<Vec<_>>())?;
            self.db.legami_letti(luogo, &l.iter().map(|m| (m.uid, m.flag.contains("\\seen"))).filter(|(u, letto)| ha.get(u).is_some_and(|x| x.letto != *letto)).collect::<Vec<_>>())?;
            // Those to be looked at again may be further down than where it looked this time.
            let mut mancano: Vec<u32> = ci.iter().copied().filter(|u| !ha.contains_key(u)).chain(ha.iter().filter(|(u, x)| x.ancora && (**u < minimo || ci.contains(u))).map(|x| *x.0)).collect();
            mancano.sort_unstable_by(|a, b| b.cmp(a));
            for (n, uids) in mancano.chunks(LEGAMI_INSIEME).enumerate() {
                self.con_poco_carico(calma).await;
                if Instant::now() > fine { return Ok(false) }
                let ora = Instant::now();
                let mut i = self.presa_su(utente, casella, &linea_fondo(casella)).await?;
                apri_valida(&mut i, cartella, &a.validita).await?;
                let righe: Vec<Riepilogo> = self.righe_e(&mut i, &s, &a.validita, uids, false).await?.into_values().collect();
                drop(i);
                // Gone in the meantime: it isn't waited for.
                self.db.togli_legami(luogo, &uids.iter().copied().filter(|u| !righe.iter().any(|r| r.uid == *u)).collect::<Vec<_>>())?;
                self.argomenti.arrivate(&self.db, utente, &righe)?;
                *lette += righe.len();
                if n % 20 == 19 { self.argomenti.tieni(&self.db, utente, false)? }
                // It rests as long as it worked: never more than half of a processor.
                if !calma.is_zero() { tokio::time::sleep(ora.elapsed().clamp(Duration::from_millis(300), Duration::from_secs(5))).await }
            }
            if tutta { blocca(&self.ripassate).insert(chi, Instant::now()); }
        }
        Ok(true)
    }
    /// Rows for these links, only if they are at hand: nothing is asked of the mail servers.
    pub(crate) fn righe_note(&self, l: &[Legame]) -> Vec<Riepilogo> {
        let mut o = vec![];
        for ((c, f, v), uids) in raggruppa(l) {
            self.righe_dal_disco(&Sorgente::nuova(&c, &f), &v, &uids);
            let r = blocca(&self.ricordi);
            o.extend(uids.iter().filter_map(|u| r.voci.get(&(c.clone(), f.clone(), v.clone(), *u))).map(|x| x.1.clone()));
        }
        o
    }
    /// The rows of these links as they are now, newest first, and which mailboxes didn't answer. Links to messages that are gone go too.
    pub(crate) async fn righe_dei_legami(&self, utente: &str, l: Vec<Legame>) -> (Vec<Riepilogo>, Vec<Value>) {
        let lavori = raggruppa(&l).into_iter().map(|((c, f, v), uids)| async move {
            let s = Sorgente::nuova(&c, &f);
            let e = riprova!(self.righe_vere(utente, &s, &v, &uids).await);
            (c, f, uids, e)
        });
        let (mut righe, mut errori) = (vec![], vec![]);
        for (c, f, uids, e) in futures::future::join_all(lavori).await {
            match e {
                Ok(l) => {
                    let via: Vec<u32> = uids.into_iter().filter(|u| !l.iter().any(|r| r.uid == *u)).collect();
                    if let Err(e) = self.db.correggi_legami(&c, &f, &via, None) { tracing::warn!(errore = %e, "categorie non aggiornate") }
                    righe.extend(l);
                }
                // The folder was made again: the next round starts over with it.
                Err(Errore::Scaduto) => {}
                Err(e) => { let e = json!({"accountId": c, "error": e.to_string()}); if !errori.contains(&e) { errori.push(e) } }
            }
        }
        righe.sort_by_key(|r| std::cmp::Reverse((r.arrivo, r.uid)));
        let mut n = blocca(&self.viste);
        let ora = Instant::now();
        if n.len() + righe.len() > MAX_VISTE { n.clear() }
        for r in &righe { n.insert((r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid), (ora, r.seen, r.flagged, r.arrivo)); }
        (righe, errori)
    }
    pub(super) async fn righe_vere(&self, utente: &str, s: &Sorgente, validita: &str, uids: &[u32]) -> Esito<Vec<Riepilogo>> {
        let mut i = self.presa_su(utente, &s.casella, &linea_elenco(&s.casella)).await?;
        apri_valida(&mut i, &s.cartella, validita).await?;
        self.con_i_flag(&mut i, s, validita, &mut uids.to_vec()).await
    }
    /// Which messages of these folders match, by place, and which mailboxes didn't answer.
    pub(crate) async fn cerca_nei_luoghi(&self, utente: &str, l: Vec<Legame>, testo: &str, non_letti: bool) -> (HashMap<i64, HashSet<u32>>, Vec<Value>) {
        let f = &Filtro { testo: testo.trim().into(), non_letti, ..Default::default() };
        let lavori = l.into_iter().map(|x| async move {
            let e = riprova!(async {
                let mut i = self.presa_su(utente, &x.casella, &linea_elenco(&x.casella)).await?;
                apri_valida(&mut i, &x.cartella, &x.validita).await?;
                cerca_con_ripieghi(&mut i, f, "", None).await
            }.await);
            (x, e)
        });
        let (mut o, mut errori) = (HashMap::new(), vec![]);
        for (x, e) in futures::future::join_all(lavori).await {
            match e {
                Ok(u) => { o.insert(x.luogo, u.into_iter().collect()); }
                Err(Errore::Scaduto) => {}
                Err(e) => { let e = json!({"accountId": x.casella, "error": e.to_string()}); if !errori.contains(&e) { errori.push(e) } }
            }
        }
        (o, errori)
    }
}
