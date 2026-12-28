//! Snoozed messages, coming back when it is time.
use super::*;

impl Centro {
    pub(super) fn aspetta_riemerso(&self, casella: &str, id: &str) {
        let mut r = b(&self.riemersi);
        r.retain(|_, t| *t > Instant::now());
        r.insert((casella.into(), id.into()), Instant::now() + Duration::from_secs(600));
    }
    pub(super) fn riemerso(&self, casella: &str, id: &str) -> bool { b(&self.riemersi).get(&(casella.to_string(), id.to_string())).is_some_and(|t| *t > Instant::now()) }

    pub async fn posticipa(&self, utente: &str, r: &Rif, uids: &[u32], fino: &str) -> Esito<EsitoAzione> {
        let fino = ora_futura(fino)?;
        let (dove, nuova) = self.posta.assicura(utente, &r.account_id, Uso::Snoozed).await?;
        let creata = nuova.then(|| dove.clone());
        let mut e = if r.folder == dove {
            self.posta.verifica_validita(utente, r).await?;
            self.db.posticipa(&r.account_id, &r.folder, &r.uid_validity, uids, fino)?;
            EsitoAzione::default()
        } else {
            let e = self.posta.azione(utente, r, uids, &Azione::Move { destination: dove.clone() }).await?;
            let u = e.undo.as_ref().ok_or_else(|| Errore::Server(tr!("Il server non ha detto dove sono finiti i messaggi in \"{0}\": non potranno tornare da soli, vanno rimessi a mano.", dove)))?;
            self.db.posticipa(&r.account_id, &u.folder, &u.uid_validity, &u.uids, fino)?;
            e
        };
        e.creata = creata;
        self.sveglia_posticipi.notify_one();
        Ok(e)
    }
    pub async fn ridesta(&self, utente: &str, r: &Rif, uids: &[u32]) -> Esito<EsitoAzione> {
        self.posta.verifica_validita(utente, r).await?;
        for &uid in uids {
            self.posta.riemergi(utente, &Rif { uid, ..r.clone() }, false, |id| self.aspetta_riemerso(&r.account_id, id)).await?;
            self.db.togli_posticipati(&r.account_id, &r.folder, &r.uid_validity, &[uid])?;
        }
        Ok(EsitoAzione::default())
    }
    pub(super) async fn giro_posticipi(self: &Arc<Self>) {
        let ora = adesso();
        let mut per: HashMap<String, Vec<Sospeso>> = HashMap::new();
        for s in self.db.posticipati_scaduti(ora).unwrap_or_default() { if b(&self.riprova).get(&s.account_id).is_none_or(|r| r.0 <= ora) { per.entry(s.account_id.clone()).or_default().push(s) } }
        futures::future::join_all(per.into_values().map(|l| self.sveglia_casella(l))).await;
        let ora = adesso();
        let mut fra = self.db.prossimo_posticipato().ok().flatten().map_or(60_000, |t| t - ora);
        if fra <= 0 { fra = b(&self.riprova).values().map(|r| r.0 - ora).filter(|t| *t > 0).min().unwrap_or(1000) }
        tokio::select! { _ = sleep(Duration::from_millis(fra.clamp(50, 60_000) as u64)) => {}, _ = self.sveglia_posticipi.notified() => {} }
    }
    pub(super) async fn sveglia_casella(self: &Arc<Self>, l: Vec<Sospeso>) {
        let (utente, casella) = (l[0].user_id.clone(), l[0].account_id.clone());
        let (mut tornati, mut cartelle) = (vec![], HashSet::from(["INBOX".to_string()]));
        let mut errore = None;
        for s in &l {
            let r = Rif { account_id: casella.clone(), folder: s.folder.clone(), uid: s.uid, uid_validity: s.uid_validity.clone() };
            match self.posta.riemergi(&utente, &r, true, |id| self.aspetta_riemerso(&casella, id)).await {
                Ok(m) => {
                    // If it's gone (moved or deleted elsewhere) just forget it.
                    let _ = self.db.togli_posticipati(&casella, &s.folder, &s.uid_validity, &[s.uid]);
                    cartelle.insert(s.folder.clone());
                    if let Some(m) = m { tornati.push(Novita { uid: m.uid, validita: m.validita.unwrap_or_default(), da: m.da, oggetto: m.oggetto, ..Default::default() }) }
                }
                Err(e) => { errore = Some(e); break }
            }
        }
        match errore {
            None => { b(&self.riprova).remove(&casella); }
            Some(e) => {
                // Folder deleted by the user elsewhere: don't retry forever.
                let c = self.posta.cartelle(&utente, &casella).await;
                if c.get("error").is_none() && let Some(f) = c["folders"].as_array() {
                    for s in l.iter().filter(|s| !f.iter().any(|f| f["path"] == s.folder.as_str())) { let _ = self.db.togli_posticipati(&casella, &s.folder, &s.uid_validity, &[s.uid]); }
                }
                let mut r = b(&self.riprova);
                let d = r.get(&casella).map_or(30_000, |r| (r.1 * 2).min(3_600_000));
                r.insert(casella.clone(), (adesso() + d, d));
                tracing::warn!(casella, errore = %e, "messaggi posticipati non ancora riportati, riprovo");
            }
        }
        if tornati.is_empty() { return }
        for c in cartelle { self.evento(&utente, json!({"type": "mailbox", "accountId": casella, "folder": c})) }
        for m in &tornati { self.evento(&utente, json!({"type": "snoozeEnded", "accountId": casella, "uid": m.uid, "uidValidity": m.validita, "from": m.da.as_ref().map_or("", |a| if a.name.is_empty() { &a.address } else { &a.name }), "subject": m.oggetto})) }
        self.avvisa(&utente, &casella, tornati, true).await;
    }
}
