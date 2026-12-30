//! One message: from the cache or the server, with its images and attachments.
use super::*;

pub struct Riemerso { pub uid: Option<u32>, pub validita: Option<String>, pub da: Option<Indirizzo>, pub oggetto: String }

pub(super) async fn apri_valida(i: &mut Imap, cartella: &str, validita: &str) -> Esito<Aperta> {
    let a = i.apri(cartella).await?;
    if a.validita == validita { Ok(a) } else { Err(Errore::Scaduto) }
}
pub(super) async fn uno(i: &mut Imap, uid: u32, cosa: &str) -> Esito<Preso> {
    i.prendi(&uid.to_string(), cosa, true).await?.into_iter().find(|p| p.uid == uid).ok_or_else(|| Errore::Assente(tr!("Il messaggio non c'è più")))
}
pub(super) async fn sezione(i: &mut Imap, uid: u32, quale: &str) -> Esito<Vec<u8>> {
    uno(i, uid, &format!("UID BODY.PEEK{quale}")).await?.sezioni.into_iter().next().ok_or_else(|| Errore::Assente(tr!("Il messaggio non c'è più")))
}
pub(super) async fn per_id(i: &mut Imap, id: &str) -> Esito<Option<u32>> {
    Ok(i.cerca(&[P::C("HEADER MESSAGE-ID "), P::S(id)], true).await?.into_iter().max())
}

impl Posta {
    pub fn troppo_grande(&self, m: u64) -> Esito<()> {
        if m as usize > self.max_messaggio { return Err(Errore::Server(tr!("Il messaggio è troppo grande per essere mostrato ({0} MB)", m / 1048576))) }
        Ok(())
    }
    /// How to unsubscribe and from whom, read from the headers alone. Nothing if the sender turns out to be forged, unless whoever
    /// reads was told and goes on: then nobody is remembered as unsubscribed, because it isn't known who wrote.
    pub async fn disdetta(&self, utente: &str, r: &Rif, falso_lo_so: bool) -> Esito<Option<(msg::Disdetta, String)>> {
        let mut i = self.presa(utente, &r.account_id).await?;
        apri_valida(&mut i, &r.folder, &r.uid_validity).await?;
        let m = msg::leggi(&sezione(&mut i, r.uid, "[HEADER]").await?);
        let falso = msg::dominio_mittente(&m).is_some_and(|d| msg::dmarc_fallito(&m, &d));
        if falso && !falso_lo_so { return Ok(None) }
        let da = m.da.first().filter(|_| !falso).map(|a| a.address.to_lowercase()).unwrap_or_default();
        Ok(m.disdetta.map(|d| (d, da)))
    }
    pub async fn crudo(&self, utente: &str, r: &Rif) -> Esito<Vec<u8>> { self.crudo_su(utente, r, &r.account_id).await }
    /// On the connection of jobs that can wait: whoever opens the next message doesn't queue behind a large download.
    pub async fn crudo_con_calma(&self, utente: &str, r: &Rif) -> Esito<Vec<u8>> { self.crudo_su(utente, r, &linea_fili(&r.account_id)).await }
    pub(super) async fn crudo_su(&self, utente: &str, r: &Rif, linea: &str) -> Esito<Vec<u8>> {
        let mut i = self.presa_su(utente, &r.account_id, linea).await?;
        apri_valida(&mut i, &r.folder, &r.uid_validity).await?;
        self.troppo_grande(uno(&mut i, r.uid, "UID RFC822.SIZE").await?.misura)?;
        if let Some(b) = self.gia_letto(r) { return Ok(b) }
        let b = sezione(&mut i, r.uid, "[]").await?;
        drop(i);
        self.tieni_corpo(r, None, &b);
        Ok(b)
    }
    /// The inbox rows on the lists kept ready, once each, as they were last time.
    pub(super) fn in_arrivo(&self, utente: &str) -> Vec<Riepilogo> {
        let (inizio, p) = (format!("{utente}\0"), blocca(&self.pronti));
        let mut l: Vec<&Pronto> = p.iter().filter(|(k, _)| k.starts_with(&inizio)).map(|x| x.1).collect();
        l.sort_by_key(|p| std::cmp::Reverse(p.quando));
        let mut visti = HashSet::new();
        l.iter().flat_map(|p| &p.messaggi).filter(|m| m.folder == "INBOX" && visti.insert((&m.account_id, m.uid))).cloned().collect()
    }
    /// The row of a message in the inbox, if it is on a list: asking the server just for this isn't worth it.
    /// Nor is it trusted if the latest complete list, which should have it, doesn't: it was moved or deleted elsewhere.
    pub fn riga_nota(&self, utente: &str, r: &Rif) -> Option<Riepilogo> {
        let m = self.in_arrivo(utente).into_iter().find(|m| m.account_id == r.account_id && m.folder == r.folder && m.uid == r.uid && m.uid_validity == r.uid_validity)?;
        (self.nell_ultimo(utente, r, m.arrivo) == Some(true)).then_some(m)
    }
    /// Whether the latest complete list of its folder has it, or is too short to tell. Nothing if there is no such list.
    pub(super) fn nell_ultimo(&self, utente: &str, r: &Rif, arrivo: i64) -> Option<bool> {
        let (inizio, p) = (format!("{utente}\0"), blocca(&self.pronti));
        let ultimo = p.iter().filter(|(k, p)| k.starts_with(&inizio) && !p.non_letti && p.sorgenti.iter().any(|s| !s.stella && s.casella == r.account_id && s.cartella == r.folder)).map(|x| x.1).max_by_key(|p| p.quando)?;
        let suo = |x: &&Riepilogo| x.account_id == r.account_id && x.folder == r.folder;
        let manca = !ultimo.messaggi.iter().any(|x| suo(&x) && x.uid == r.uid) && (ultimo.cursore.is_none() || ultimo.messaggi.iter().any(|x| x.arrivo <= arrivo));
        Some(!manca)
    }
    /// Read and starred, if it was on a list a moment ago and the latest one doesn't say it left.
    pub(super) fn stato_noto(&self, utente: &str, r: &Rif) -> Option<(bool, bool)> {
        if let Some(m) = self.riga_nota(utente, r) { return Some((m.seen, m.flagged)) }
        let v = blocca(&self.viste).get(&(r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid)).copied().filter(|v| v.0.elapsed() < VISTA)?;
        (self.nell_ultimo(utente, r, v.3) != Some(false)).then_some((v.1, v.2))
    }
    /// Downloads the messages the user is most likely to open. Nothing is marked as read and no image is requested.
    pub async fn prepara_letture(&self, utente: &str) -> Esito<()> {
        let (mut righe, ora) = (self.in_arrivo(utente), adesso());
        crate::habits::impara_ignorati(&self.db, utente, &righe, ora)?;
        if let Err(e) = self.rifinisci(utente, &mut righe) { tracing::info!(errore = %e, "righe non rifinite") }
        let mut per_casella: HashMap<(String, String), Vec<u32>> = HashMap::new();
        // Whatever arrived in the last day goes to the disk, likely to be opened or not.
        if let Some(c) = &self.cache {
            for r in righe.iter().filter(|r| !r.draft && r.size <= crate::habits::MASSIMO && ora - r.arrivo < RECENTE).take(MAX_RECENTI) {
                if !c.ha(&(r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid)) { per_casella.entry((r.account_id.clone(), r.uid_validity.clone())).or_default().push(r.uid) }
            }
        }
        {
            let s = blocca(&self.scorta);
            for r in crate::habits::scegli(&self.db, utente, &righe, ora)? {
                if !s.ha(&(r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid)) { { let l = per_casella.entry((r.account_id.clone(), r.uid_validity.clone())).or_default(); if !l.contains(&r.uid) { l.push(r.uid) } } }
            }
        }
        // Already on disk: no need for the network.
        for ((casella, validita), uids) in &mut per_casella {
            uids.retain(|&uid| match self.corpo_dal_disco(&Rif { account_id: casella.clone(), folder: "INBOX".into(), uid, uid_validity: validita.clone() }) {
                Some(_) => false,
                None => true,
            });
        }
        per_casella.retain(|_, u| !u.is_empty());
        futures::future::join_all(per_casella.into_iter().map(|((casella, validita), uids)| async move {
            let scarica = async {
                // A few at a time, letting others pass in between.
                for uids in uids.chunks(5) {
                    let mut i = self.presa_su(utente, &casella, &linea_fondo(&casella)).await?;
                    apri_valida(&mut i, "INBOX", &validita).await?;
                    let presi = i.prendi(&compatta(uids), "UID INTERNALDATE BODY.PEEK[]", true).await?;
                    drop(i);
                    let mut su_disco = vec![];
                    {
                        let mut s = blocca(&self.scorta);
                        for m in presi { if let Some(b) = m.sezioni.into_iter().next().filter(|b| b.len() as u64 <= msg::LEGGERO) {
                            let k = (casella.clone(), "INBOX".to_string(), validita.clone(), m.uid);
                            if self.cache.is_some() { su_disco.push((k.clone(), m.arrivo, b.clone())) }
                            s.metti(k, b, m.arrivo)
                        } }
                    }
                    self.in_cache(su_disco);
                }
                Ok::<_, Errore>(())
            };
            match timeout(Duration::from_secs(60), scarica).await {
                Ok(Ok(())) => {}
                Ok(Err(e)) => tracing::info!(casella, errore = %e, "messaggi non preparati"),
                Err(_) => tracing::info!(casella, "messaggi non preparati: casella lenta"),
            }
        })).await;
        Ok(())
    }
    /// Already downloaded, if it's still on a list: the flags are those of the list, which is always up to date.
    pub(super) fn dalla_scorta(&self, utente: &str, r: &Rif) -> Esito<Option<(Letto, HashSet<String>, Option<i64>)>> {
        self.db.possiede(utente, &r.account_id)?;
        let Some((letta, stella)) = self.stato_noto(utente, r) else { return Ok(None) };
        let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid);
        let pronto = blocca(&self.scorta).prendi(&k);
        Ok(pronto.or_else(|| self.corpo_dal_disco(r)).map(|(b, arrivo)| {
            let flag = [(letta, "\\seen"), (stella, "\\flagged")].into_iter().filter(|x| x.0).map(|x| x.1.to_string()).collect();
            (msg::leggi(&b), flag, arrivo)
        }))
    }
    /// Message, flags, arrival date and, if large, the parts to download only when needed.
    pub(super) async fn carica(&self, utente: &str, r: &Rif) -> Esito<(Letto, HashSet<String>, Option<i64>, Option<Vec<Parte>>)> {
        if let Some((l, f, a)) = self.dalla_scorta(utente, r)? { return Ok((l, f, a, None)) }
        let mut i = self.presa(utente, &r.account_id).await?;
        apri_valida(&mut i, &r.folder, &r.uid_validity).await?;
        // Known from the list to be small: everything in one command, without asking first what is inside.
        let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid);
        let piccolo = blocca(&self.ricordi).voci.get(&k).is_some_and(|x| x.1.size > 0 && x.1.size <= msg::LEGGERO);
        if piccolo && self.gia_letto(r).is_none() {
            let m = uno(&mut i, r.uid, "UID FLAGS INTERNALDATE BODY.PEEK[]").await?;
            if let Some(b) = m.sezioni.into_iter().next().filter(|b| !b.is_empty() && b.len() as u64 <= msg::LEGGERO) {
                drop(i);
                self.tieni_corpo(r, m.arrivo, &b);
                return Ok((msg::leggi(&b), m.flag, m.arrivo, None));
            }
        }
        let m = uno(&mut i, r.uid, "UID FLAGS INTERNALDATE RFC822.SIZE BODYSTRUCTURE").await?;
        let Some(s) = m.struttura.as_ref().filter(|_| m.misura > msg::LEGGERO) else {
            self.troppo_grande(m.misura)?;
            let b = match self.gia_letto(r) { Some(b) => b, None => { let b = sezione(&mut i, r.uid, "[]").await?; self.tieni_corpo(r, m.arrivo, &b); b } };
            drop(i);
            return Ok((msg::leggi(&b), m.flag, m.arrivo, None));
        };
        let piano = msg::piano(s);
        let mut l = msg::leggi(&sezione(&mut i, r.uid, "[HEADER]").await?);
        let mut corpi = [None, None];
        for (c, parti) in corpi.iter_mut().zip([&piano.html, &piano.testo]) {
            let mut pezzi = vec![];
            for p in parti { pezzi.push(msg::testo(&msg::decodifica(&sezione(&mut i, r.uid, &format!("[{}]<0.{}>", p.numero, msg::MAX_CORPO)).await?, &p.codifica), &p.charset)) }
            if !pezzi.is_empty() { *c = Some(pezzi.join("\n")) }
        }
        [l.html, l.testo] = corpi;
        l.allegati.clear();
        Ok((l, m.flag, m.arrivo, Some(piano.allegati)))
    }
    /// When in doubt (list not readable, folder missing) the folder counts as spam.
    pub(super) async fn da_spam(&self, utente: &str, r: &Rif) -> bool {
        for fresche in [false, true] {
            match self.voci(utente, &r.account_id, fresche).await { Err(_) => return true, Ok(l) => if let Some(s) = sospetta(&l, &r.folder) { return s } }
        }
        true
    }
    /// The pictures of what arrived in the last day, before anyone opens it: the same rules as opening it (trusted senders,
    /// tracking pixels kept out), and nothing for what looks like spam, which would learn that the address is alive.
    pub async fn prepara_immagini(&self, utente: &str, sempre: Images, ferma_pixel: bool, immagini: &Immagini) {
        if self.cache.is_none() { return }
        // One at a time, for everybody: the server may be a small one.
        static UNO: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _uno = UNO.lock().await;
        let (mut righe, ora) = (self.in_arrivo(utente), adesso());
        // Without knowing what is spam, better not.
        if self.rifinisci(utente, &mut righe).is_err() { return }
        for r in righe.into_iter().filter(|r| !r.draft && r.spam.is_none() && r.size <= crate::habits::MASSIMO && ora - r.arrivo < RECENTE).take(MAX_RECENTI) {
            let k = (r.account_id.clone(), r.folder.clone(), r.uid_validity.clone(), r.uid);
            { let mut p = blocca(&self.pronte); if p.len() > MAX_PRONTE { p.clear() } if !p.insert(k) { continue } }
            let q = Rif { account_id: r.account_id, folder: r.folder, uid: r.uid, uid_validity: r.uid_validity };
            if let Ok(Err(e)) = timeout(Duration::from_secs(60), self.componi(utente, &q, None, sempre, ferma_pixel, false, immagini, true)).await { tracing::info!(errore = %e, "immagini non preparate") }
        }
    }
    /// `remoto`: true = load images, false = keep them blocked, absent = `sempre` and the list of trusted domains decide.
    /// `sempre`: from everyone; unless it says `All`, not in spam and trash, without a valid sender or if the sender is forged.
    /// `ferma_pixel`: tracking ones stay out even with images on.
    /// `pixel_ora`: but this time the user wants to let them through.
    #[allow(clippy::too_many_arguments)]
    pub async fn messaggio(&self, utente: &str, r: &Rif, remoto: Option<bool>, sempre: Images, ferma_pixel: bool, pixel_ora: bool, immagini: &Immagini) -> Esito<Value> { self.componi(utente, r, remoto, sempre, ferma_pixel, pixel_ora, immagini, false).await }
    /// `anticipo`: nobody has opened it yet.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn componi(&self, utente: &str, r: &Rif, remoto: Option<bool>, sempre: Images, ferma_pixel: bool, pixel_ora: bool, immagini: &Immagini, anticipo: bool) -> Esito<Value> {
        let ora = Instant::now();
        let (m, flag, arrivo, parti) = self.carica(utente, r).await?;
        let ms_carica = ora.elapsed().as_millis() as u64;
        let dominio = msg::dominio_mittente(&m);
        let permesso = match (&dominio, remoto) { (Some(d), None) => msg::dominio_permesso(d, &self.db.domini(utente)?), _ => None };
        let tutti = sempre != Images::Trusted && remoto.is_none() && permesso.is_none() && (sempre == Images::All || dominio.is_some() && !self.da_spam(utente, r).await);
        let falso = sempre != Images::All && (permesso.is_some() || tutti) && msg::dmarc_fallito(&m, dominio.as_deref().unwrap_or(""));
        let carica = remoto.unwrap_or((permesso.is_some() || tutti) && !falso);
        // Who is allowed to know when it's opened. A forged sender doesn't inherit it.
        let pixel_da = match (&dominio, m.da.first()) { (Some(d), Some(a)) if ferma_pixel && !msg::dmarc_fallito(&m, d) => msg::mittente_permesso(&a.address, &self.db.pixel_permessi(utente)?), _ => None };
        let ferma_pixel = ferma_pixel && !pixel_ora && pixel_da.is_none();
        // If the sender is forged, asking to leave the list only confirms the address is alive.
        let forged = dominio.as_deref().is_some_and(|d| msg::dmarc_fallito(&m, d));
        let disdetta = m.disdetta.clone();
        // It's offered only for newsletters: whoever writes about orders or accounts isn't a list, and the user has the last word.
        let categoria = match m.da.first() { Some(a) => self.db.categorie(utente)?.get(&a.address.to_lowercase()).copied(), None => None }.unwrap_or(m.categoria);
        let disdetta = disdetta.filter(|_| categoria == Categoria::Newsletter);
        // Already asked: the apps say so instead of offering it. Whoever still writes days later can be asked again.
        let gia = match m.da.first() { Some(a) if disdetta.is_some() && !forged => self.db.disdette(utente)?.get(&(r.account_id.clone(), a.address.to_lowercase())).copied(), _ => None }.filter(|t| crate::subscriptions::ha_smesso(Some(*t), arrivo.or(m.data).unwrap_or(0)));
        let codice = msg::codice(&m.oggetto, m.testo.as_deref(), m.html.as_deref());
        let mut scaricate = HashMap::new();
        // A message that can't be read the first time isn't tried again: each attempt may take up all the time allowed.
        let mut leggibile = true;
        // Expressly without pictures: that's how a message is asked for to be quoted. Nothing is downloaded, but those already seen stay.
        if (carica || remoto == Some(false)) && m.html.is_some() {
            let p = pulisci_a_parte(m.html.as_deref().unwrap_or(""), &Fonti { nostre: self.nostre.clone(), lascia_pixel: !ferma_pixel, ..msg::fonti(&m, parti.as_deref(), false, HashMap::new()) }).await;
            leggibile = p.is_some();
            let quali = p.map(|p| p.remote).unwrap_or_default();
            scaricate = if carica { immagini.scarica_tutte(utente, quali).await } else { immagini.gia_scaricate(utente, quali) };
        }
        let con_immagini = carica || !scaricate.is_empty();
        let p = match &m.html { Some(h) if leggibile => pulisci_a_parte(h, &Fonti { nostre: self.nostre.clone(), lascia_pixel: !ferma_pixel, ..msg::fonti(&m, parti.as_deref(), con_immagini, scaricate) }).await, _ => None };
        let allegati = msg::allegati(&m, parti.as_deref(), p.as_ref());
        // Without a readable version we say why, instead of showing an empty page.
        let testo = m.testo.or_else(|| (m.html.is_some() && p.is_none()).then(|| tr!("Questo messaggio non si può mostrare: è costruito in modo anomalo, forse apposta per bloccare i programmi di posta.")));
        let mut v = json!({
            "accountId": r.account_id, "folder": r.folder, "uid": r.uid, "uidValidity": r.uid_validity,
            "messageId": m.filo.message_id, "inReplyTo": m.filo.in_reply_to, "references": m.filo.references, "subject": m.oggetto,
            "from": m.da, "to": m.a, "cc": m.cc, "bcc": m.bcc, "replyTo": m.rispondi_a, "date": iso(m.data.or(arrivo).unwrap_or(0)),
            "seen": flag.contains("\\seen"), "flagged": flag.contains("\\flagged"), "text": testo,
            "html": p.as_ref().map(|p| &p.html), "css": p.as_ref().map_or("", |p| &p.css), "htmlStyle": p.as_ref().map(|p| if p.elaborato { "designed" } else { "simple" }),
            "remoteContentBlocked": p.as_ref().map_or(0, |p| p.bloccate), "remoteContentLoaded": carica,
            "senderDomain": dominio.as_deref().map(msg::vista_dominio), "imagesAllowedBy": permesso.as_deref().filter(|_| !falso).map(msg::vista_dominio),
            "allowlistSkipped": falso.then_some("dmarc-fail"), "attachments": allegati,
        });
        v["category"] = serde_json::to_value(categoria).unwrap_or_default();
        if let Some(p) = &m.pec { v["pec"] = serde_json::to_value(p).unwrap_or_default() }
        if let Some(c) = codice { v["code"] = c.into() }
        if parti.is_some() { v["partial"] = true.into() }
        if let Some(p) = p.as_ref().filter(|p| p.pixel + p.passati.len() > 0) { v["trackers"] = json!({ "count": p.pixel, "names": p.traccia, "blocked": ferma_pixel, "passed": p.passati, "allowedBy": pixel_da }) }
        if let Some(d) = &disdetta {
            v["unsubscribe"] = serde_json::to_value(d).unwrap_or_default();
            if forged { v["unsubscribeForged"] = true.into() }
            if let Some(t) = gia { v["unsubscribedAt"] = iso(t).into() }
        }
        if let Some(t) = self.db.posticipati(&r.account_id, &r.folder, &r.uid_validity)?.get(&r.uid) { v["snoozedUntil"] = iso(*t).into() }
        // `ms_carica`: from the mail server or from memory. The rest is cleaning it and downloading its pictures.
        tracing::info!(casella = r.account_id, uid = r.uid, ms = ora.elapsed().as_millis() as u64, ms_carica, immagini = carica, grande = parti.is_some(), anticipo, "messaggio aperto");
        Ok(v)
    }
    pub async fn allegato(&self, utente: &str, r: &Rif, indice: usize) -> Esito<crate::compose::File> {
        let a = msg::leggi(&self.crudo(utente, r).await?).allegati.into_iter().nth(indice).ok_or_else(|| Errore::Assente(tr!("Allegato non trovato")))?;
        Ok(crate::compose::File { nome: msg::nome_allegato(a.nome.as_deref(), &a.tipo, indice), tipo: a.tipo, dati: a.dati })
    }
    pub async fn allegato_parte(&self, utente: &str, r: &Rif, parte: &str) -> Esito<crate::compose::File> {
        let assente = || Errore::Assente(tr!("Allegato non trovato"));
        if !crate::sanitize::parte_valida(parte) { return Err(Errore::Dati(tr!("Allegato non valido"))) }
        let mut i = self.presa(utente, &r.account_id).await?;
        apri_valida(&mut i, &r.folder, &r.uid_validity).await?;
        let s = uno(&mut i, r.uid, "UID BODYSTRUCTURE").await?.struttura.ok_or_else(assente)?;
        let (n, p) = msg::parti(&s).into_iter().enumerate().find(|(_, p)| p.numero == parte).ok_or_else(assente)?;
        self.troppo_grande(p.misura)?;
        let b = sezione(&mut i, r.uid, &format!("[{parte}]<0.{}>", self.max_messaggio * 14 / 10 + 4096)).await?;
        Ok(crate::compose::File { nome: msg::nome_allegato(p.nome.as_deref(), &p.tipo, n), dati: msg::decodifica(&b, &p.codifica), tipo: p.tipo })
    }
    /// What there is to read in an attached message. No tracking pixels, ever, and nobody to trust: whoever attached it could have written anything.
    pub async fn messaggio_allegato(&self, utente: &str, crudo: &[u8], remoto: bool, immagini: &Immagini) -> Value {
        let m = msg::leggi(crudo);
        let fonti = |remoto, scaricate| Fonti { nostre: self.nostre.clone(), ..msg::fonti(&m, None, remoto, scaricate) };
        let mut p = match &m.html { Some(h) => pulisci_a_parte(h, &fonti(false, HashMap::new())).await, None => None };
        if remoto && let (Some(h), Some(prima)) = (&m.html, &p) {
            let scaricate = immagini.scarica_tutte(utente, prima.remote.clone()).await;
            p = pulisci_a_parte(h, &fonti(true, scaricate)).await;
        }
        let testo = m.testo.clone().or_else(|| (m.html.is_some() && p.is_none()).then(|| tr!("Questo messaggio non si può mostrare: è costruito in modo anomalo, forse apposta per bloccare i programmi di posta.")));
        json!({
            "subject": m.oggetto, "from": m.da, "to": m.a, "cc": m.cc, "date": m.data.map(iso), "text": testo,
            "html": p.as_ref().map(|p| &p.html), "css": p.as_ref().map_or("", |p| &p.css), "htmlStyle": p.as_ref().map(|p| if p.elaborato { "designed" } else { "simple" }),
            "remoteContentBlocked": p.as_ref().map_or(0, |p| p.bloccate), "remoteContentLoaded": remoto, "attachments": msg::allegati(&m, None, p.as_ref()),
        })
    }
}
