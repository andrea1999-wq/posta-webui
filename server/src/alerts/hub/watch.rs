//! Watching the mailboxes for new mail.
use super::*;

impl Centro {
    pub(super) fn con_push(&self, utente: &str) -> bool { self.da_annunciare(utente) > 0 }
    /// Starts or stops watching: needed while there's an open browser or a phone to alert.
    pub fn guardie(self: &Arc<Self>, utente: &str) {
        let serve = b(&self.presenti).get(utente).is_some_and(|l| !l.is_empty()) || self.con_push(utente) || self.away_on(utente);
        let caselle: Vec<String> = if serve { self.db.caselle(utente).unwrap_or_default().into_iter().map(|a| a.id).collect() } else { vec![] };
        let mut g = b(&self.guardie);
        g.retain(|(u, c), h| { let resta = u != utente || caselle.contains(c); if !resta { h.abort() } resta && !h.is_finished() });
        for c in caselle {
            g.entry((utente.into(), c.clone())).or_insert_with(|| { let (s, u) = (self.clone(), utente.to_string()); tokio::spawn(async move { s.guardia(u, c).await }).abort_handle() });
        }
    }
    /// The mailbox changed (password, server) or was deleted.
    pub fn casella_cambiata(self: &Arc<Self>, utente: &str, casella: &str) {
        self.posta.dimentica(casella);
        if let Some(h) = b(&self.guardie).remove(&(utente.to_string(), casella.to_string())) { h.abort() }
        self.guardie(utente);
    }
    /// Keeps the list ready for the next opening. With an open page the page takes care of it.
    pub(super) fn prepara(self: &Arc<Self>, utente: &str) {
        if !b(&self.da_preparare).insert(utente.into()) { return }
        let (c, u) = (self.clone(), utente.to_string());
        tokio::spawn(async move {
            sleep(Duration::from_secs(2)).await;
            b(&c.da_preparare).remove(&u);
            let aperta = b(&c.presenti).get(&u).is_some_and(|l| l.values().any(|p| !p.dispositivo));
            let (Ok(Some(io)), Ok(l)) = (c.db.utente(&u), c.db.caselle(&u)) else { return };
            let ids: Vec<String> = l.into_iter().map(|a| a.id).collect();
            if ids.is_empty() { return }
            let s: Vec<Sorgente> = ids.iter().map(|c| Sorgente::nuova(c, "INBOX")).collect();
            if !aperta && let Err(e) = c.posta.elenca(&u, &s, None, io.preferenze.page_size as usize, &Filtro::default(), true, false).await { tracing::info!(errore = %e, "elenco non preparato") }
            // Before the lists, for whoever is already looking, and after, for what has just arrived.
            let letture = || async { if let Err(e) = c.posta.prepara_letture(&u).await { tracing::info!(errore = %e, "messaggi non preparati") } };
            letture().await;
            c.posta.scalda(&u, &ids, io.preferenze.page_size as usize, true).await;
            letture().await;
            c.posta.prepara_immagini(&u, io.preferenze.always_show_images, io.preferenze.block_trackers, &c.immagini).await;
            if io.preferenze.contact_photos { c.immagini.prepara_foto(&u, c.posta.mittenti(&u)).await }
            // The other lists even with the page open, which only watches its own. One running and at most one waiting.
            static FILA: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
            if !b(&c.da_scaldare).insert(u.clone()) { return }
            let _f = FILA.lock().await;
            b(&c.da_scaldare).remove(&u);
            c.posta.scalda(&u, &ids, io.preferenze.page_size as usize, false).await;
        });
    }
    pub(super) async fn guardia(self: Arc<Self>, utente: String, casella: String) {
        let (mut validita, mut attesa) = (None, 5);
        loop {
            match self.guarda(&utente, &casella, &mut validita, &mut attesa).await {
                Err(Errore::Assente(_)) => return,
                Err(e) => tracing::info!(casella, errore = %e, "sorveglianza interrotta, riprovo"),
                Ok(()) => {}
            }
            sleep(Duration::from_secs(attesa)).await;
            attesa = (attesa * 2).min(300);
        }
    }
    pub(super) async fn guarda(self: &Arc<Self>, utente: &str, casella: &str, validita: &mut Option<String>, attesa: &mut u64) -> Esito<()> {
        let a = self.db.casella(utente, casella)?;
        let mut i = Imap::collega(&a.imap, self.cfg.host_interni).await?;
        let ap = i.apri("INBOX").await?;
        let ev = |tipo: &str| self.evento(utente, json!({"type": tipo, "accountId": casella, "folder": "INBOX"}));
        self.prepara(utente);
        // Nobody was watching until now.
        self.posta.iscrizioni.arrivata(casella);
        if let Some(v) = validita.as_ref() {
            if *v != ap.validita { self.posta.scorda_pronti(casella) }
            ev(if *v == ap.validita { "mailbox" } else { "reset" });
            self.arrivo_cambiato(utente, casella);
        }
        *validita = Some(ap.validita);
        self.posta_nuova(utente, &a, &mut i).await?;
        self.away_arrivals(utente, &a, &mut i).await?;
        if self.regole_arrivi(utente, casella, &mut i).await? > 0 { ev("mailbox") }
        self.awaited_arrivals(utente, casella, &mut i).await?;
        // Only now: a server refusing what we ask must be tried less and less often, since every attempt makes the open pages reload.
        *attesa = 5;
        let mut visti = ap.esistono;
        loop {
            // What arrived while running other commands no longer comes through IDLE.
            // Some servers only tell that a message was read elsewhere once we stop waiting:
            // while a notification is visible we ask more often.
            let ora = i.aperta.as_ref().map_or(0, |a| a.esistono);
            let n = if ora != visti { Some((ora > visti, ora < visti)) } else { i.attendi(Duration::from_secs(if self.mostra(utente, casella) { 30 } else { 9 * 60 })).await?.map(|n| (n.arrivi, n.cambi)) };
            visti = i.aperta.as_ref().map_or(0, |a| a.esistono);
            let Some((arrivi, cambi)) = n else { continue };
            // One notice per imported message would make every open page reload without pause.
            if self.importa_adesso(casella) { for _ in 0..20 { sleep(Duration::from_secs(1)).await; if !self.importa_adesso(casella) { break } } i.noop().await?; visti = i.aperta.as_ref().map_or(0, |a| a.esistono) }
            // Our own changes, one notice per message: the page is told once, at the end.
            if !arrivi && self.posta.segna_in_corso(casella) { continue }
            ev("mailbox");
            self.prepara(utente);
            if arrivi {
                self.posta.iscrizioni.arrivata(casella);
                self.posta_nuova(utente, &a, &mut i).await?;
                self.away_arrivals(utente, &a, &mut i).await?;
                self.awaited_arrivals(utente, casella, &mut i).await?;
                if self.regole_arrivi(utente, casella, &mut i).await? > 0 { ev("mailbox"); self.prepara(utente) }
            }
            if cambi { self.arrivo_cambiato(utente, casella) }
        }
    }
    /// Alerts about messages past the last one announced. The first time it only sets the mark.
    pub(super) async fn posta_nuova(self: &Arc<Self>, utente: &str, a: &Account, i: &mut Imap) -> Esito<()> {
        if !self.con_push(utente) { return Ok(()) }
        let ap = i.aperta.clone().ok_or_else(|| Errore::Interno("nessuna cartella aperta".into()))?;
        let segno = self.db.segno_arrivi(&a.id)?.filter(|s| s.0 == ap.validita);
        let Some((_, ultimo)) = segno else {
            let u = if ap.esistono > 0 { i.ultimo_uid().await? } else { ap.prossimo.saturating_sub(1) };
            return self.db.imposta_segno(&a.id, &ap.validita, u);
        };
        if ap.esistono == 0 { return Ok(()) }
        let Some(u) = self.db.utente(utente)? else { return Ok(()) };
        let (con_testo, minima) = (u.preferenze.notification_content == "preview", u.preferenze.notification_content == "minimal");
        let m: Vec<_> = i.prendi(&format!("{}:*", ultimo + 1), &format!("UID FLAGS INTERNALDATE {}{}", if minima { "" } else { "BODYSTRUCTURE " }, msg::INTESTAZIONI), true).await?.into_iter().filter(|m| m.uid > ultimo).collect();
        let Some(max) = m.iter().map(|m| m.uid).max() else { return Ok(()) };
        self.db.imposta_segno(&a.id, &ap.validita, max)?;
        let mut parti: HashMap<u32, msg::Parte> = m.iter().filter_map(|m| Some((m.uid, msg::parte_anteprima(m.struttura.as_ref()?)?))).collect();
        let corrette = self.db.categorie(utente)?;
        let mut nuovi: Vec<Novita> = m.into_iter().filter(|m| !m.flag.contains("\\seen")).filter_map(|m| {
            let r = msg::riepilogo(m.sezioni.first()?, m.arrivo, 0, None);
            if r.filo.message_id.as_ref().is_some_and(|id| self.riemerso(&a.id, id) || self.e_importato(&a.id, id)) { return None }
            let c = r.from.first().and_then(|f| corrette.get(&f.address.to_lowercase())).copied().unwrap_or(r.category);
            if u.preferenze.notify_people_only && c != Categoria::Person { return None }
            Some(Novita { uid: Some(m.uid), validita: ap.validita.clone(), da: r.from.into_iter().next(), oggetto: r.subject, ..Default::default() })
        }).collect();
        nuovi.sort_by_key(|n| std::cmp::Reverse(n.uid));
        // The text gives the preview and the one-time code. Past a certain number there's a single notification, without
        // either. If it can't be read we alert all the same.
        if nuovi.len() <= MAX_SINGOLE { for n in &mut nuovi {
            // In an HTML message the styles come first, and a plain one may be mostly addresses: a few KB wouldn't reach the words.
            if let Some((u, p)) = n.uid.and_then(|u| parti.remove_entry(&u))
                && let Ok(t) = i.prendi(&u.to_string(), &format!("UID BODY.PEEK[{}]<0.{}>", p.numero, if p.tipo == "text/html" { 32_768 } else { 16_384 }), true).await
                && let Some(b) = t.iter().find(|t| t.uid == u).and_then(|t| t.sezioni.first()) {
                let testo = msg::testo_di(b, &p);
                n.codice = crate::codes::trova(&n.oggetto, &testo);
                if con_testo { n.anteprima = msg::senza_citazione(&msg::solo_parole(&testo)).chars().take(ANTEPRIMA + 1).collect() }
            }
        } }
        if !nuovi.is_empty() { let (s, u, a) = (self.clone(), u, a.clone()); tokio::spawn(async move { s.avvisa(&u.id, &a.id, nuovi, false).await }); }
        Ok(())
    }
}
