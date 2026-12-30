//! Creating, changing and removing an event, and telling its guests by mail (iMIP).
use super::*;

impl Centro {
    /// Who invites whom. Google writes to the guests by itself, from the calendar's own address.
    fn invito(&self, utente: &str, calendario: &str, n: &Nuovo) -> Esito<Option<Invito>> {
        let Some(l) = &n.guests else { return Ok(None) };
        let mut a = compose::destinatari(&l.join(", "))?;
        let (_, f) = self.db.calendari(utente)?.into_iter().find(|c| c.0.id == calendario).ok_or_else(|| Errore::Assente(tr!("Calendario non trovato")))?;
        let da = if f.tipo == "google" { Indirizzo { name: String::new(), address: f.utente.clone() } } else {
            let caselle = self.db.caselle(utente)?;
            let c = n.from.as_deref().filter(|x| !x.is_empty()).map_or_else(|| caselle.first(), |x| caselle.iter().find(|c| c.id == x));
            match c { Some(c) => Indirizzo { name: c.display_name.clone(), address: c.email.clone() }, None if a.is_empty() => return Ok(None), None => return Err(Errore::Dati(tr!("Per invitare qualcuno collega prima una casella"))) }
        };
        let mut visti: HashSet<String> = [da.address.to_lowercase()].into();
        a.retain(|x| visti.insert(x.address.to_lowercase()));
        Ok(Some(Invito { da, a, nostro: f.tipo != "google" }))
    }
    pub async fn crea_evento(&self, utente: &str, calendario: &str, mut n: Nuovo) -> Esito<String> {
        n.invito = self.invito(utente, calendario, &n)?;
        let (uid, t) = self.calendari.crea(utente, calendario, &n).await?;
        self.avvisa_invitati(utente, None, Some(&t))?;
        Ok(uid)
    }
    pub async fn cambia_evento(&self, utente: &str, q: &caldav::Quale, mut n: Nuovo) -> Esito<()> {
        n.invito = self.invito(utente, &q.calendar_id, &n)?;
        let mie: Vec<String> = self.db.caselle(utente)?.into_iter().map(|c| c.email.to_lowercase()).collect();
        let (prima, dopo) = self.calendari.modifica(utente, q, &n, &mie).await?;
        self.avvisa_invitati(utente, Some(&prima), Some(&dopo))
    }
    pub async fn togli_evento(&self, utente: &str, q: &caldav::Quale, una: bool, tz: &str) -> Esito<()> {
        let (prima, dopo) = self.calendari.elimina(utente, q, una, tz).await?;
        self.avvisa_invitati(utente, Some(&prima), dopo.as_deref())
    }
    /// Writes to the guests what changed for them. Only for events Posta itself sent the invitations of.
    fn avvisa_invitati(&self, utente: &str, prima: Option<&str>, dopo: Option<&str>) -> Esito<()> {
        let leggi = |t: Option<&str>| t.map(calendar::invitati_nostri).transpose().map(Option::flatten);
        let (vecchi, nuovi) = (leggi(prima)?, leggi(dopo)?);
        let Some(da) = nuovi.as_ref().or(vecchi.as_ref()).map(|x| x.0.clone()) else { return Ok(()) };
        // Someone else's event, or the mailbox is no longer connected: there's nobody to write as.
        let Some(casella) = self.db.caselle(utente)?.into_iter().find(|c| c.email.eq_ignore_ascii_case(&da)) else { return Ok(()) };
        let (vecchi, nuovi) = (vecchi.map(|x| x.1).unwrap_or_default(), nuovi.map(|x| x.1).unwrap_or_default());
        let via: Vec<&String> = vecchi.iter().filter(|x| !nuovi.contains(x)).collect();
        if let (false, Some(p)) = (via.is_empty(), prima) { self.scrivi_invito(utente, &casella, &via, &calendar::per_invito(p, true)?, true, false)? }
        let Some(d) = dopo.filter(|_| !nuovi.is_empty()) else { return Ok(()) };
        let ora = calendar::per_invito(d, false)?;
        // Numbers and dates of the version, and the answers, change at every save: they aren't news.
        let sostanza = |t: &str| {
            let (t, mut fusi) = (t.replace("\r\n ", ""), false);
            let mut l: Vec<String> = t.lines().filter(|r| { if *r == "BEGIN:VTIMEZONE" { fusi = true } let si = !fusi && !["SEQUENCE", "DTSTAMP", "CREATED", "LAST-MODIFIED", "ATTENDEE", "PRODID"].iter().any(|p| r.starts_with(p)); if *r == "END:VTIMEZONE" { fusi = false } si }).map(String::from).collect();
            // Saving moves the lines around.
            l.sort_unstable();
            l
        };
        let uguale = prima.map(|p| calendar::per_invito(p, false)).transpose()?.is_some_and(|p| sostanza(&p) == sostanza(&ora));
        for (chi, gia) in [(nuovi.iter().filter(|x| !vecchi.contains(x)).collect::<Vec<_>>(), false), (nuovi.iter().filter(|x| vecchi.contains(x)).collect(), true)] {
            if !chi.is_empty() && !(gia && uguale) { self.scrivi_invito(utente, &casella, &chi, &ora, false, gia)? }
        }
        Ok(())
    }
    fn scrivi_invito(&self, utente: &str, casella: &Account, a: &[&String], ics: &str, annullato: bool, gia: bool) -> Esito<()> {
        let tz = self.db.fuso_di(utente)?;
        let Some(e) = calendar::inviti(ics, tz.name())?.into_iter().next().map(|i| i.evento) else { return Ok(()) };
        let oggetto = if annullato { tr!("Annullato: {0}", e.title) } else if gia { tr!("Aggiornato: {0}", e.title) } else { tr!("Invito: {0}", e.title) };
        let mut righe = vec![format!("<b>{}</b>", scappa(&e.title)), scappa(&format!("{} ({})", quando(&e.start, &e.end, tz), tz.name()))];
        if !e.location.is_empty() { righe.push(scappa(&e.location)) }
        if let Some(j) = &e.join { righe.push(format!("<a href=\"{0}\">{0}</a>", scappa(j).replace('"', "%22"))) }
        let mut html = format!("<p>{}</p>", righe.join("<br>"));
        if !annullato && !e.description.is_empty() { html += &format!("<p>{}</p>", scappa(&e.description).replace('\n', "<br>")) }
        self.manda_ics(utente, casella, &a.iter().map(|x| x.as_str()).collect::<Vec<_>>().join(", "), oggetto, html, ics, if annullato { "CANCEL" } else { "REQUEST" })
    }
    /// Through the outbox: if the mail server doesn't answer it tries again, and what doesn't leave is seen there.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn manda_ics(&self, utente: &str, casella: &Account, a: &str, oggetto: String, html: String, ics: &str, metodo: &str) -> Esito<()> {
        let b = Bozza { account_id: casella.id.clone(), to: a.into(), cc: String::new(), bcc: String::new(), subject: oggetto, html: html.clone(), in_reply_to: None, references: vec![], forward_from: None, replace_draft: None, answering: None, send_at: None, undo_seconds: 0, autosave: None, track: false, track_notice: false, await_until: None };
        let testo = crate::sanitize::testo_da_html(&html);
        let (p, _) = compose::componi(casella, &b, (html, testo), &[compose::File { nome: "invite.ics".into(), tipo: format!("text/calendar; method={metodo}"), dati: ics.as_bytes().to_vec() }])?;
        self.accoda(utente, &casella.id, adesso(), false, &Busta { crudo: crypto::b64(&p.crudo), answering: None, assistente: None }).map(drop)
    }
}
