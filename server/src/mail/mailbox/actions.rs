//! What is done to messages: read, star, move, delete, append.
use super::*;

impl Posta {
    /// Action on messages of the same folder. For moves it tells where they ended up, so it can be undone.
    pub async fn azione(&self, utente: &str, r: &Rif, uids: &[u32], azione: &Azione) -> Esito<EsitoAzione> {
        let mut e = EsitoAzione::default();
        let casella = &r.account_id;
        let dove = match azione {
            Azione::Seen { value } | Azione::Flagged { value } => {
                let mut i = self.presa(utente, casella).await?;
                apri_valida(&mut i, &r.folder, &r.uid_validity).await?;
                i.segna(uids, *value, if matches!(azione, Azione::Seen { .. }) { "\\Seen" } else { "\\Flagged" }).await?;
                self.corregge(casella, &r.folder, uids, if matches!(azione, Azione::Seen { .. }) { Cambio::Letto(*value) } else { Cambio::Stella(*value) });
                return Ok(e);
            }
            Azione::Move { destination } => destination.clone(),
            Azione::Archive => {
                let (p, nuova) = self.assicura(utente, casella, Uso::Archive).await?;
                e.creata = nuova.then(|| p.clone());
                p
            }
            Azione::Delete => {
                let c = self.speciale(utente, casella, Uso::Trash).await?.ok_or_else(|| Errore::Server(tr!("In questa casella non c'è un cestino")))?;
                // Only what is already in the trash is really deleted.
                if c == r.folder {
                    let mut i = self.presa(utente, casella).await?;
                    apri_valida(&mut i, &r.folder, &r.uid_validity).await?;
                    i.elimina(uids).await?;
                    self.corregge(casella, &r.folder, uids, Cambio::Via);
                    e.permanente = true;
                    return Ok(e);
                }
                c
            }
            Azione::Snooze { .. } | Azione::Unsnooze => return Err(Errore::Interno("il posticipo passa dal suo servizio".into())),
        };
        if dove == r.folder { return Ok(e) }
        let mut i = self.presa(utente, casella).await?;
        apri_valida(&mut i, &r.folder, &r.uid_validity).await?;
        // Without UIDPLUS the server doesn't tell the new UIDs: messages are found again by Message-ID.
        let ids: Vec<String> = if i.sa("UIDPLUS") { vec![] } else {
            i.prendi(&compatta(uids), "UID BODY.PEEK[HEADER.FIELDS (MESSAGE-ID)]", true).await?.iter().filter_map(|m| msg::riepilogo(m.sezioni.first()?, None, 0, None).filo.message_id).collect()
        };
        let nuovi = match i.sposta(uids, &dove).await? {
            Some(n) => n,
            None => {
                let a = i.apri(&dove).await?;
                let mut l = vec![];
                for id in &ids { l.extend(per_id(&mut i, id).await?) }
                (a.validita, l)
            }
        };
        self.corregge(casella, &r.folder, uids, Cambio::Via);
        if dove == "INBOX" { self.iscrizioni.invecchia(casella) }
        if !nuovi.1.is_empty() { e.undo = Some(Annulla { account_id: casella.clone(), folder: dove, uid_validity: nuovi.0, uids: nuovi.1, restore_to: r.folder.clone() }) }
        Ok(e)
    }
    /// Marks as read everything unread in the folder right now, and tells what it touched (to undo).
    pub async fn tutto_letto(&self, utente: &str, s: &Sorgente) -> Esito<(String, Vec<u32>)> {
        let (casella, cartella) = (s.casella.as_str(), s.cartella.as_str());
        // On a connection of its own: with tens of thousands of messages it takes minutes, and nobody must queue behind it,
        // not even the lists being prepared.
        let mut i = self.presa_su(utente, casella, &linea_letti(casella)).await?;
        let _segno = Segnando::nuovo(&self.segnando, casella);
        let a = i.apri(cartella).await?;
        let mut uids = i.cerca(&[P::C(if s.stella { "UNSEEN FLAGGED" } else { "UNSEEN" })], true).await?;
        uids.sort_unstable();
        // In pieces: a command with thousands of scattered numbers would be too long for some servers.
        for pezzo in uids.chunks(500) {
            i.segna(pezzo, true, "\\Seen").await?;
            self.corregge(casella, cartella, pezzo, Cambio::Letto(true));
        }
        Ok((a.validita, uids))
    }
    /// While everything is being marked as read the server reports each message: reloading every time would be pointless.
    pub fn segna_in_corso(&self, casella: &str) -> bool { blocca(&self.segnando).contains_key(casella) }
    pub async fn verifica_validita(&self, utente: &str, r: &Rif) -> Esito<()> {
        let mut i = self.presa(utente, &r.account_id).await?;
        apri_valida(&mut i, &r.folder, &r.uid_validity).await.map(drop)
    }
    /// Puts a message back in the inbox as if it had just arrived. `None` if it's gone.
    /// `prima` gets the Message-ID in advance, so it isn't announced as new mail.
    pub async fn riemergi(&self, utente: &str, r: &Rif, da_leggere: bool, prima: impl FnOnce(&str)) -> Esito<Option<Riemerso>> {
        let mut i = self.presa(utente, &r.account_id).await?;
        if i.apri(&r.folder).await?.validita != r.uid_validity { return Ok(None) }
        let m = match uno(&mut i, r.uid, "UID FLAGS RFC822.SIZE BODY.PEEK[HEADER.FIELDS (FROM SUBJECT MESSAGE-ID)]").await { Ok(m) => m, Err(Errore::Assente(_)) => return Ok(None), Err(e) => return Err(e) };
        let x = msg::riepilogo(m.sezioni.first().map_or(&[][..], |b| b), None, 0, None);
        let id = x.filo.message_id;
        if let Some(id) = &id { prima(id) }
        let mut out = Riemerso { uid: None, validita: None, da: x.from.into_iter().next(), oggetto: x.subject };
        let nuovo = if m.misura as usize <= self.max_messaggio {
            let b = sezione(&mut i, r.uid, "[]").await?;
            let f: Vec<&str> = m.flag.iter().map(String::as_str).filter(|f| !(["\\deleted", "\\recent"].contains(f) || da_leggere && *f == "\\seen")).collect();
            let n = i.aggiungi("INBOX", &f.join(" "), Some(adesso()), &b).await?;
            i.elimina(&[r.uid]).await?;
            n
        } else {
            if da_leggere { i.segna(&[r.uid], false, "\\Seen").await? }
            i.sposta(&[r.uid], "INBOX").await?.map(|n| (n.0, n.1[0]))
        };
        (out.validita, out.uid) = match (nuovo, id) {
            (Some((v, u)), _) => (Some(v), Some(u)),
            (None, Some(id)) => { let a = i.apri("INBOX").await?; (Some(a.validita), per_id(&mut i, &id).await?) }
            _ => (None, None),
        };
        self.corregge(&r.account_id, &r.folder, &[r.uid], Cambio::Via);
        Ok(Some(out))
    }
    /// Marks as answered: if it fails it doesn't matter.
    pub async fn risposto(&self, utente: &str, r: &Rif) {
        if let Ok(mut i) = self.presa(utente, &r.account_id).await && apri_valida(&mut i, &r.folder, &r.uid_validity).await.is_ok() { let _ = i.segna(&[r.uid], true, "\\Answered").await; }
        // A search just made would still show it as before.
        blocca(&self.cercate).retain(|_, x| x.1 != r.account_id);
    }
    pub async fn aggiungi(&self, utente: &str, casella: &str, cartella: &str, crudo: &[u8], flag: &str) -> Esito<Option<(String, u32)>> {
        self.presa(utente, casella).await?.aggiungi(cartella, flag, None, crudo).await
    }
    /// Whether that folder already has a message with this Message-ID.
    pub async fn contiene(&self, utente: &str, casella: &str, cartella: &str, id: &str) -> Esito<bool> {
        let mut i = self.presa(utente, casella).await?;
        i.apri(cartella).await?;
        Ok(per_id(&mut i, id).await?.is_some())
    }
    pub async fn togli_bozza(&self, utente: &str, r: &Rif) -> Esito<()> {
        let mut i = self.presa(utente, &r.account_id).await?;
        if i.apri(&r.folder).await?.validita == r.uid_validity { i.elimina(&[r.uid]).await? }
        Ok(())
    }
    /// How many unread messages in the inbox, across all mailboxes. `None` if one doesn't answer.
    pub async fn da_leggere(&self, utente: &str) -> Option<u32> {
        let mut n = 0;
        for a in self.db.caselle(utente).ok()? {
            let mut i = self.presa(utente, &a.id).await.ok()?;
            i.apri("INBOX").await.ok()?;
            n += i.cerca(&[P::C("UNSEEN")], true).await.ok()?.len() as u32;
        }
        Some(n)
    }
    /// Which of these messages are still unread in the inbox.
    pub async fn ancora_da_leggere(&self, utente: &str, casella: &str, validita: &str, uids: &[u32]) -> Esito<HashSet<u32>> {
        let mut i = self.presa(utente, casella).await?;
        if uids.is_empty() || i.apri("INBOX").await?.validita != validita { return Ok(HashSet::new()) }
        Ok(i.prendi(&compatta(uids), "UID FLAGS", true).await?.into_iter().filter(|m| !m.flag.contains("\\seen")).map(|m| m.uid).collect())
    }
}
