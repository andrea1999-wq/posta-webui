//! What is remembered to answer at once, and how it is corrected when something changes.
use super::*;

pub(super) fn chiave_ricerca(utente: &str, s: &[Sorgente], f: &Filtro) -> String { format!("{utente}\0{}\0{}\0{}", f.non_letti, f.testo.trim().to_lowercase(), s.iter().map(Sorgente::chiave).collect::<Vec<_>>().join("\0")) }
pub(super) fn chiave_pronto(utente: &str, s: &[Sorgente], limite: usize, non_letti: bool) -> String { format!("{utente}\0{limite}\0{non_letti}\0{}", s.iter().map(Sorgente::chiave).collect::<Vec<_>>().join("\0")) }
pub(super) fn uguali(a: &[Riepilogo], b: &[Riepilogo]) -> bool {
    let k = |r: &Riepilogo| (r.folder.clone(), r.uid, r.seen, r.flagged, r.answered);
    a.len() == b.len() && a.iter().map(k).eq(b.iter().map(k))
}
pub(super) fn con_flag(r: &mut Riepilogo, f: &HashSet<String>) {
    (r.seen, r.flagged, r.answered, r.draft) = (f.contains("\\seen"), f.contains("\\flagged"), f.contains("\\answered"), f.contains("\\draft"));
}

impl Posta {
    /// Deleted, or it became another one: its mail doesn't stay here.
    pub fn svuota_casella(&self, casella: &str) {
        blocca(&self.ripassate).retain(|k, _| k.0 != casella);
        if let Some(d) = &self.cache && let Err(e) = d.togli_casella(casella) { tracing::warn!(errore = %e, "mail della casella non tolte dalla cache") }
        if let Err(e) = self.db.solo_luoghi(casella, &HashSet::new()) { tracing::warn!(errore = %e, "categorie della casella non tolte") }
    }
    /// How many bytes each mailbox, and each user for their searches and pictures, keeps on disk.
    pub fn pesi_in_cache(&self) -> HashMap<String, i64> {
        self.cache.as_ref().map(|c| c.pesi().unwrap_or_else(|e| { tracing::warn!(errore = %e, "spazio della cache non letto"); HashMap::new() })).unwrap_or_default()
    }
    /// Within `mb` for this user: what they haven't opened for longest goes.
    pub fn sfoltisci(&self, utente: &str, mb: u32) {
        let Some(c) = &self.cache else { return };
        let suoi: Vec<String> = self.db.caselle(utente).unwrap_or_default().into_iter().map(|c| c.id).chain([utente.to_string()]).collect();
        if let Err(e) = c.sfoltisci(&suoi, mb as i64 * 1024 * 1024) { tracing::warn!(errore = %e, "cache di un utente non sfoltita") }
    }
    /// Rows wanted and not in memory: back from the disk, if they are there.
    pub(super) fn righe_dal_disco(&self, s: &Sorgente, validita: &str, uids: &[u32]) {
        let Some(c) = &self.cache else { return };
        let k = |u: u32| (s.casella.clone(), s.cartella.clone(), validita.to_string(), u);
        let mut mancano: Vec<u32> = { let r = blocca(&self.ricordi); uids.iter().copied().filter(|&u| !r.voci.contains_key(&k(u))).collect() };
        if mancano.is_empty() { return }
        mancano.sort_unstable();
        let l = c.righe(&s.casella, &s.cartella, validita, &mancano, adesso());
        let mut r = blocca(&self.ricordi);
        let g = r.giro;
        for (u, x) in l { r.voci.entry(k(u)).or_insert((g, x)); }
    }
    pub(super) fn corpo_dal_disco(&self, r: &Rif) -> Option<(Vec<u8>, Option<i64>)> {
        let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid);
        let x = self.cache.as_ref().and_then(|c| c.mail(&k, adesso()))?;
        // The check for fraud asks for it right after.
        blocca(&self.scorta).metti(k, x.0.clone(), x.1);
        Some(x)
    }
    /// To the small cache, without anybody waiting for the disk.
    pub(super) fn in_cache(&self, l: Vec<(crate::habits::Quale, Option<i64>, Vec<u8>)>) {
        let Some(c) = self.cache.clone().filter(|_| !l.is_empty()) else { return };
        tokio::task::spawn_blocking(move || for (k, arrivo, b) in l { if let Err(e) = c.metti_mail(&k, arrivo, &b, adesso()) { tracing::warn!(errore = %e, "messaggio non tenuto in cache") } });
    }
    /// The whole message, if it was already downloaded: it never changes. Whoever asks has just seen that it still exists.
    pub(super) fn gia_letto(&self, r: &Rif) -> Option<Vec<u8>> {
        let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid);
        let pronto = blocca(&self.scorta).prendi(&k);
        pronto.or_else(|| self.corpo_dal_disco(r)).map(|x| x.0)
    }
    /// Just downloaded whole: next time it comes from memory (the check for fraud asks for it right after), or from the disk.
    pub(super) fn tieni_corpo(&self, r: &Rif, arrivo: Option<i64>, b: &[u8]) {
        if b.len() as u64 > msg::LEGGERO { return }
        blocca(&self.scorta).metti((r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid), b.to_vec(), arrivo);
        self.in_cache(vec![((r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid), arrivo, b.to_vec())]);
    }
    /// What the same search found last time, at once: whoever shows it asks the mail servers right after (`stale`).
    pub fn ricerca_di_prima(&self, utente: &str, sorgenti: &[Sorgente], f: &Filtro) -> Esito<Option<Value>> {
        Ok(self.ricerca_tenuta(utente, sorgenti, f)?.map(|m| json!({"messages": m, "related": [], "cursor": null, "errors": [], "reset": false, "stale": true})))
    }
    /// The same search as last time, if any: without what has left since, and with today's marks.
    pub(super) fn ricerca_tenuta(&self, utente: &str, sorgenti: &[Sorgente], f: &Filtro) -> Esito<Option<Vec<Value>>> {
        let Some(c) = &self.cache else { return Ok(None) };
        for s in sorgenti { self.db.possiede(utente, &s.casella)? }
        let Some(mut m) = c.ricerca(&chiave_ricerca(utente, sorgenti, f), adesso()).and_then(|b| serde_json::from_slice::<Vec<Value>>(&b).ok()) else { return Ok(None) };
        let (andati, viste) = (blocca(&self.andati), blocca(&self.viste));
        m.retain_mut(|r| {
            let t = |k: &str| r[k].as_str().unwrap_or("").to_string();
            let (casella, cartella, validita, uid) = (t("accountId"), t("folder"), t("uidValidity"), r["uid"].as_u64().unwrap_or(0) as u32);
            if andati.contains(&(casella.clone(), cartella.clone(), uid)) { return false }
            if let Some(v) = viste.get(&(casella, cartella, validita, uid)) { (r["seen"], r["flagged"]) = (v.1.into(), v.2.into()) }
            !(f.non_letti && r["seen"] == true)
        });
        Ok((!m.is_empty()).then_some(m))
    }
    /// The answer to a search (`prima`: its first page), to show it at once the next time. Pages come in as the slower
    /// mailboxes answer: it's written once, when they all have.
    pub fn tieni_ricerca(&self, utente: &str, sorgenti: &[Sorgente], f: &Filtro, prima: bool, v: &Value) {
        let Some(c) = self.cache.clone() else { return };
        let k = chiave_ricerca(utente, sorgenti, f);
        let mut l = {
            let mut a = blocca(&self.a_meta);
            a.retain(|_, x| x.0.elapsed() < RICERCA_A_META);
            let nuove = v["messages"].as_array().cloned().unwrap_or_default();
            if prima { a.insert(k.clone(), (Instant::now(), nuove)); } else if let Some(x) = a.get_mut(&k) { x.1.extend(nuove) } else { return }
            // A mailbox didn't answer: better what was known before.
            if v["errors"].as_array().is_some_and(|e| !e.is_empty()) { a.remove(&k); return }
            if v["pending"].as_array().is_some_and(|p| !p.is_empty()) { return }
            let Some(x) = a.remove(&k) else { return };
            x.1
        };
        l.sort_by(|a, b| b["date"].as_str().cmp(&a["date"].as_str()));
        l.truncate(RICERCA_TENUTA);
        let u = utente.to_string();
        tokio::task::spawn_blocking(move || if let Err(e) = c.metti_ricerca(&u, &k, Value::Array(l).to_string().as_bytes(), adesso()) { tracing::warn!(errore = %e, "ricerca non tenuta") });
    }
    /// Ready lists containing this mailbox are no longer valid.
    pub fn scorda_pronti(&self, casella: &str) { blocca(&self.pronti).retain(|_, p| p.sorgenti.iter().all(|s| s.casella != casella)); self.scorda_salvati(casella) }
    pub(super) fn scorda_salvati(&self, casella: &str) {
        blocca(&self.salvati).retain(|_, s| !s.contains(casella));
        if let Err(e) = self.db.scorda_elenco(casella) { tracing::warn!(errore = %e, "elenco salvato non cancellato") }
    }
    /// The first rows of the unified inbox go to the store, encrypted: after a restart they are on screen before the mail servers answer.
    pub(super) fn salva_elenco(&self, utente: &str, chiave: &str, l: &[Riepilogo]) -> Esito<()> {
        // What isn't sent to the page (reply address, failed check) is kept next to each row.
        let righe: Vec<_> = l.iter().take(RIGHE_SALVATE).map(|r| (r, &r.rispondi_a, r.falso)).collect();
        let s = json!({"key": chiave, "rows": righe}).to_string();
        if blocca(&self.salvati).get(utente) == Some(&s) { return Ok(()) }
        self.db.salva_elenco(utente, &s)?;
        blocca(&self.salvati).insert(utente.into(), s);
        Ok(())
    }
    /// After a restart: back in memory, as if just read. Only the very same list.
    pub(super) fn riprendi_elenco(&self, utente: &str, sorgenti: &[Sorgente], chiave: &str) -> Option<()> {
        #[derive(serde::Deserialize)]
        struct Salvato { key: String, rows: Vec<(Riepilogo, Option<Indirizzo>, bool)> }
        let s: Salvato = serde_json::from_str(&self.db.elenco_salvato(utente).ok()??).ok()?;
        if s.key != chiave { return None }
        let messaggi = s.rows.into_iter().map(|(mut r, a, f)| { (r.rispondi_a, r.falso) = (a, f); r }).collect();
        // Already old: whoever prepares lists must not take it for good.
        let quando = Instant::now().checked_sub(ANCORA_CALDO).unwrap_or_else(Instant::now);
        blocca(&self.pronti).entry(chiave.into()).or_insert(Pronto { quando, non_letti: false, sorgenti: sorgenti.to_vec(), messaggi, cursore: None });
        Some(())
    }
    /// Starred by a rule.
    pub fn stellati(&self, casella: &str, uids: &[u32]) { if !uids.is_empty() { self.corregge(casella, "INBOX", uids, Cambio::Stella(true)) } }
    /// One of our actions applies right away to what is remembered too.
    pub(super) fn corregge(&self, casella: &str, cartella: &str, uids: &[u32], c: Cambio) {
        if let Err(e) = match c { Cambio::Letto(v) => self.db.correggi_legami(casella, cartella, uids, Some(v)), Cambio::Via => self.db.correggi_legami(casella, cartella, uids, None), Cambio::Stella(_) => Ok(()) } { tracing::warn!(errore = %e, "categorie non aggiornate") }
        if matches!(c, Cambio::Via) && let Some(d) = &self.cache && let Err(e) = d.togli(casella, cartella, uids) { tracing::warn!(errore = %e, "mail in cache non tolte") }
        blocca(&self.cercate).retain(|_, x| x.1 != casella);
        let u: HashSet<u32> = uids.iter().copied().collect();
        // False if the message must be removed.
        let resta = |m: &mut Riepilogo| {
            if m.account_id != casella || m.folder != cartella || !u.contains(&m.uid) { return true }
            match c { Cambio::Letto(v) => m.seen = v, Cambio::Stella(v) => m.flagged = v, Cambio::Via => return false }
            true
        };
        blocca(&self.viste).retain(|k, v| {
            if k.0 != casella || k.1 != cartella || !u.contains(&k.3) { return true }
            match c { Cambio::Letto(x) => v.1 = x, Cambio::Stella(x) => v.2 = x, Cambio::Via => return false }
            true
        });
        if matches!(c, Cambio::Via) {
            let mut a = blocca(&self.andati);
            if a.len() > MAX_ANDATI { a.clear() }
            a.extend(uids.iter().map(|&x| (casella.to_string(), cartella.to_string(), x)));
        }
        // Just starred: straight into the starred list, without waiting for the mail server.
        let mut stellati: Vec<Riepilogo> = if !matches!(c, Cambio::Stella(true)) { vec![] } else {
            blocca(&self.ricordi).voci.iter().filter(|(k, _)| k.0 == casella && k.1 == cartella && u.contains(&k.3)).map(|(_, v)| v.1.clone()).collect()
        };
        for r in &mut stellati { r.flagged = true }
        for p in blocca(&self.pronti).values_mut() {
            let (nuovi, qui) = (p.non_letti, p.sorgenti.iter().any(|s| s.stella && s.casella == casella && s.cartella == cartella));
            let stelle = p.sorgenti.iter().any(|s| s.stella);
            p.messaggi.retain_mut(|m| resta(m) && !(nuovi && m.seen) && !(stelle && !m.flagged));
            if qui && !nuovi {
                for r in &stellati { if !p.messaggi.iter().any(|m| m.account_id == r.account_id && m.folder == r.folder && m.uid == r.uid) { p.messaggi.push(r.clone()) } }
                p.messaggi.sort_by_key(|m| std::cmp::Reverse(m.arrivo));
            }
        }
        if matches!(c, Cambio::Via) { blocca(&self.scorta).togli(|k| k.0 == casella && k.1 == cartella && u.contains(&k.3)) }
        for n in blocca(&self.noti).values_mut() { n.retain(|_, m| resta(m)) }
        if cartella == "INBOX" && matches!(c, Cambio::Via) { self.iscrizioni.togli(casella, uids) }
    }
    /// The first page as it was last time, if any: whoever shows it requests the real one right after (`stale`).
    pub fn pronto(&self, utente: &str, sorgenti: &[Sorgente], limite: usize, non_letti: bool) -> Esito<Option<Value>> {
        let k = chiave_pronto(utente, sorgenti, limite, non_letti);
        let gia = blocca(&self.pronti).contains_key(&k);
        if !gia && !non_letti && sorgenti.iter().all(|s| s.cartella == "INBOX" && !s.stella) { self.riprendi_elenco(utente, sorgenti, &k); }
        let Some((mut m, c)) = blocca(&self.pronti).get(&k).map(|p| (p.messaggi.clone(), p.cursore.clone())) else { return Ok(None) };
        let mut altri = vec![];
        for s in sorgenti {
            let suoi: Vec<&Riepilogo> = m.iter().filter(|r| r.account_id == s.casella && r.folder == s.cartella).collect();
            if s.stella { continue }
            altri.extend(self.collegati_noti(s, &suoi.iter().map(|r| r.uid).collect(), &suoi.iter().flat_map(|r| termini(&r.filo)).collect()));
        }
        self.rifinisci(utente, &mut m)?;
        self.rifinisci(utente, &mut altri)?;
        Ok(Some(json!({"messages": m, "related": altri, "cursor": c, "errors": [], "reset": false, "stale": true})))
    }
}
