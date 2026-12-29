//! Outgoing messages, with their retries and the copy among the sent ones.
use super::*;

impl Centro {
    pub fn accoda(&self, utente: &str, casella: &str, quando: i64, programmato: bool, busta: &Busta) -> Esito<String> {
        let id = self.db.accoda(casella, quando, programmato, &serde_json::to_vec(busta).map_err(|e| Errore::Interno(e.to_string()))?, compose::destinatari_di(&crypto::da_b64(&busta.crudo).unwrap_or_default()).len())?.ok_or_else(|| Errore::Dati(tr!("Ci sono già troppi messaggi in attesa di partire")))?;
        self.sveglia_uscita.notify_one();
        self.evento(utente, json!({"type": "outbox"}));
        Ok(id)
    }
    pub fn busta(&self, u: &InUscita) -> Esito<(Vec<u8>, Busta)> {
        use base64::Engine;
        let x: Busta = serde_json::from_slice(&self.db.apri_uscita(u)?).map_err(|e| Errore::Interno(e.to_string()))?;
        Ok((base64::engine::general_purpose::STANDARD.decode(&x.crudo).map_err(|e| Errore::Interno(e.to_string()))?, x))
    }
    /// An assistant queued a message: the minute to stop it is only useful if the user knows.
    pub async fn avvisa_assistente(&self, utente: &str, id: &str, nome: &str, a: &str, oggetto_: &str, durata: u32) {
        self.evento(utente, json!({"type": "outbox", "assistant": nome}));
        let minima = self.db.utente(utente).ok().flatten().is_none_or(|u| u.preferenze.notification_content == "minimal");
        let che = if minima { String::new() } else { format!("\n{}", tr!("A {0}: {1}", taglia(a, 100), oggetto(oggetto_, 100))) };
        self.spingi(utente, &json!({"title": tr!("“{0}” sta per spedire un messaggio", nome), "body": tr!("Parte fra un minuto: apri per fermarlo.") + &che, "tag": format!("uscita:{id}"), "url": "/?outbox=1"}), durata, true).await;
    }
    /// The assistant's message no longer leaves: remove the alert.
    pub async fn togli_avviso_uscita(&self, utente: &str, id: &str) { self.spingi(utente, &json!({"type": "clear", "tags": [format!("uscita:{id}")]}), DURATA_NOTIFICA, false).await; }
    pub fn sveglia(&self) { self.sveglia_uscita.notify_one() }
    pub(super) async fn giro_uscita(self: &Arc<Self>) {
        let scaduti = self.db.uscita_scaduta(adesso()).unwrap_or_else(|e| { tracing::error!(errore = %e, "la posta in uscita non si legge"); vec![] });
        for id in scaduti {
            // First the slot, then the message: at most as many are in memory as are leaving.
            let posto = self.posto().await;
            let Ok(Some(u)) = self.db.una_uscita(&id) else { continue };
            // Whoever manages to change the state is the only one that sends, or saves the copy.
            let copia = u.state == "sent";
            let (da, a) = if copia { ("sent", "saving") } else { ("waiting", "sending") };
            if !self.db.stato_uscita(&id, da, a, None, None).unwrap_or(false) { continue }
            let s = self.clone();
            tokio::spawn(language::con(self.db.lingua(&u.user_id), async move { let _posto = posto; if copia { s.riprova_copia(u).await } else { s.spedisci_attesa(u).await } }));
        }
        let fra = self.db.prossima_uscita().ok().flatten().map_or(60_000, |t| (t - adesso()).clamp(20, 60_000));
        tokio::select! { _ = sleep(Duration::from_millis(fra as u64)) => {}, _ = self.sveglia_uscita.notified() => {} }
    }
    /// Permission to send: a few at a time, and none after `ferma`.
    pub(super) async fn posto(&self) -> tokio::sync::OwnedSemaphorePermit { self.invii.clone().acquire_owned().await.expect("mai chiuso") }
    /// The server is shutting down: nothing leaves any more and we wait for what is already leaving, so no send is left uncertain.
    pub async fn ferma(&self) { if let Ok(p) = self.invii.acquire_many(INVII_INSIEME).await { p.forget() } }
    /// The result of a send must be written: a full or busy disk usually passes. If it doesn't the row stays as is, and as is it doesn't leave again.
    pub(super) async fn insisti<T>(&self, f: impl Fn(&Archivio) -> Esito<T>) -> Esito<T> {
        let mut attese = [1, 5, 15].into_iter();
        loop {
            match (f(&self.db), attese.next()) {
                (Err(e), Some(s)) => { tracing::warn!(errore = %e, "esito di un invio non scritto, riprovo"); sleep(Duration::from_secs(s)).await }
                (Err(e), None) => { tracing::error!(errore = %e, "esito di un invio non scritto"); return Err(e) }
                (ok, _) => return ok,
            }
        }
    }
    /// Sends right away and tells how it went: copy saved and warning. The send completes even if the requester goes away; if
    /// it then fails, and there's nobody left to tell, the message stays in the queue.
    pub async fn spedisci_ora(self: &Arc<Self>, utente: &str, a: Account, busta: Busta, crudo: Vec<u8>) -> Esito<(bool, Option<String>)> {
        let (dillo, esito) = tokio::sync::oneshot::channel();
        let (c, utente) = (self.clone(), utente.to_string());
        language::avvia(async move {
            let _posto = c.posto().await;
            let id = match serde_json::to_vec(&busta).map_err(|e| Errore::Interno(e.to_string())).and_then(|x| c.db.accoda_subito(&a.id, &x, compose::destinatari_di(&crudo).len())).and_then(|x| x.ok_or_else(|| Errore::Assente(tr!("Casella non trovata")))) {
                Ok(id) => id,
                Err(e) => { let _ = dillo.send(Err(e)); return }
            };
            match compose::spedisci(&a, &crudo, adesso(), c.cfg.host_interni).await {
                Ok(via) => { let _ = dillo.send(Ok(c.dopo_invio(&utente, &a, &via, busta.answering.as_ref(), &id).await)); }
                Err(e) => {
                    let m = e.to_string();
                    if dillo.send(Err(e)).is_ok() { let _ = c.insisti(|db| db.ritira_uscita(&id)).await; }
                    else { let _ = c.insisti(|db| db.stato_uscita(&id, "sending", "failed", None, Some(&m))).await; }
                }
            }
            c.evento(&utente, json!({"type": "outbox"}));
        });
        esito.await.unwrap_or_else(|_| Err(Errore::Interno("invio interrotto".into())))
    }
    pub(super) async fn spedisci_attesa(self: Arc<Self>, u: InUscita) {
        let esito = async {
            let (crudo, busta) = self.busta(&u)?;
            let a = self.db.casella(&u.user_id, &u.account_id)?;
            let via = compose::spedisci(&a, &crudo, adesso(), self.cfg.host_interni).await?;
            Ok::<_, Errore>((a, via, busta))
        }.await;
        match esito {
            Ok((a, via, busta)) => {
                let (_, avviso) = self.dopo_invio(&u.user_id, &a, &via, busta.answering.as_ref(), &u.id).await;
                self.evento(&u.user_id, json!({"type": "outbox", "sent": u.id, "warning": avviso}));
                // Replaces the earlier alert: whoever wasn't there must know what left in their name.
                if let Some(n) = busta.assistente { self.spingi(&u.user_id, &json!({"title": tr!("“{0}” ha spedito un messaggio", n), "body": tr!("Lo trovi in Inviati."), "tag": format!("uscita:{}", u.id), "url": "/"}), DURATA_NOTIFICA, false).await; }
            }
            Err(Errore::Rete(m)) if u.attempts + 1 < MAX_TENTATIVI => {
                let fra = (30_000i64 << u.attempts).min(3_600_000);
                tracing::info!(casella = u.account_id, errore = m, fra, "invio rimandato");
                let _ = self.insisti(|db| db.stato_uscita(&u.id, "sending", "waiting", Some(adesso() + fra), Some(&m))).await;
                self.evento(&u.user_id, json!({"type": "outbox"}));
                self.sveglia_uscita.notify_one();
            }
            Err(e) => {
                let _ = self.insisti(|db| db.stato_uscita(&u.id, "sending", "failed", None, Some(&e.to_string()))).await;
                self.evento(&u.user_id, json!({"type": "outbox", "failed": u.id, "error": e.to_string()}));
                self.spingi_altrove(&u.user_id, &json!({"title": tr!("Messaggio non inviato"), "body": tr!("Apri Posta per vedere il motivo e riprovare."), "tag": format!("uscita:{}", u.id), "url": "/"})).await;
            }
        }
    }
    /// The message has left: from here on problems are warnings, not errors. The copy for Sent stays in the queue until
    /// it's saved; `id` is its row.
    pub async fn dopo_invio(&self, utente: &str, a: &Account, via: &[u8], answering: Option<&Rif>, id: &str) -> (bool, Option<String>) {
        let (mut salvato, mut avviso) = (false, None);
        // Whether it is followed or not: from now on somebody may open it.
        let letto = msg::leggi(via);
        if let Err(e) = self.posta.disdette_per_mail(utente, &a.id, &letto.a, &letto.oggetto) { tracing::warn!(errore = %e, "disiscrizione non segnata") }
        if let Some(m) = letto.filo.message_id && let Err(e) = self.db.partito(utente, &a.id, &m) { tracing::warn!(errore = %e, "partenza non segnata") }
        if a.append_sent {
            let busta = serde_json::to_vec(&Busta { crudo: crypto::b64(via), answering: None, assistente: None }).unwrap_or_default();
            let scritto = self.insisti(|db| db.spedito(id, &busta)).await;
            match self.salva_copia(utente, &a.id, via, false).await {
                Ok(c) => {
                    salvato = c;
                    if !c { avviso = Some(tr!("Questa casella non ha una cartella Inviati: la copia non c'è.")) }
                    let _ = self.insisti(|db| db.togli_uscita(id)).await;
                }
                Err(e) => avviso = Some(match scritto {
                    Ok(()) => { self.rimanda_copia(id, 1, &e).await; tr!("La copia in Inviati non è riuscita, ci riprovo da solo: {0}", e) }
                    Err(_) => tr!("La copia in Inviati non è riuscita: {0}", e),
                }),
            }
        } else { let _ = self.insisti(|db| db.togli_uscita(id)).await; }
        if let Some(r) = answering { self.posta.risposto(utente, r).await }
        (salvato, avviso)
    }
    /// False if the mailbox has no Sent folder. `forse`: an earlier attempt may have succeeded silently, so first we check whether the copy is already there.
    pub(super) async fn salva_copia(&self, utente: &str, casella: &str, via: &[u8], forse: bool) -> Esito<bool> {
        let Some(c) = self.posta.speciale(utente, casella, Uso::Sent).await? else { return Ok(false) };
        if forse && let Some(id) = msg::leggi(via).filo.message_id && self.posta.contiene(utente, casella, &c, &id).await? { return Ok(true) }
        self.posta.aggiungi(utente, casella, &c, via, "\\Seen").await?;
        self.evento(utente, json!({"type": "mailbox", "accountId": casella, "folder": c}));
        Ok(true)
    }
    pub(super) async fn rimanda_copia(&self, id: &str, tentativi: u32, e: &Errore) {
        let fra = (60_000i64 << tentativi.min(6)).min(3_600_000);
        let _ = self.insisti(|db| db.stato_uscita(id, "saving", "sent", Some(adesso() + fra), Some(&e.to_string()))).await;
        self.sveglia_uscita.notify_one();
    }
    pub(super) async fn riprova_copia(self: Arc<Self>, u: InUscita) {
        let esito = async { let (via, _) = self.busta(&u)?; self.salva_copia(&u.user_id, &u.account_id, &via, true).await }.await;
        match esito { Ok(_) => { let _ = self.insisti(|db| db.togli_uscita(&u.id)).await; } Err(e) => self.rimanda_copia(&u.id, u.attempts + 1, &e).await }
        self.evento(&u.user_id, json!({"type": "outbox"}));
    }
}
