//! Creating, changing and removing events in the calendar they live in.
use super::*;

impl Calendari {
    pub(super) fn scrivibile(&self, utente: &str, id: &str) -> Esito<(Calendario, Fonte, Url)> {
        let (c, f) = self.db.calendari(utente)?.into_iter().find(|c| c.0.id == id).ok_or_else(|| Errore::Assente(tr!("Calendario non trovato")))?;
        if !c.scrive || f.tipo == "ics" { return no(&tr!("Questo calendario si può solo leggere")) }
        let u = self.indirizzo(&c.url)?;
        Ok((c, f, u))
    }
    /// The event address comes from the browser: it must be right inside the given calendar.
    pub(super) fn dentro(&self, base: &Url, href: &str) -> Esito<Url> {
        let u = base.join(href).map_err(|_| Errore::Dati(tr!("Evento non valido")))?;
        // Google writes the at sign of addresses sometimes as is and sometimes as "%40": it's the same place.
        let piano = |p: &str| p.replace("%40", "@");
        let dir = format!("{}/", piano(base.path()).trim_end_matches('/'));
        // "%2e%2e" is already resolved by the address parser; a hidden slash isn't.
        let ok = href.starts_with('/') && u.origin() == base.origin() && u.query().is_none() && u.fragment().is_none() && piano(u.path()).strip_prefix(&dir).is_some_and(|r| !r.is_empty() && !r.contains('/') && !r.to_lowercase().contains("%2f"));
        if ok { Ok(u) } else { no(&tr!("Evento non valido")) }
    }
    pub(super) async fn metti(&self, f: &Fonte, u: &Url, condizione: &[(&str, &str)], contenuto: Option<String>) -> Esito<()> {
        let m = if contenuto.is_some() { "PUT" } else { "DELETE" };
        let i: Vec<_> = condizione.iter().copied().chain([("content-type", "text/calendar; charset=utf-8")]).collect();
        let r = self.chiedi(m, u, Some(&self.entra(f).await?), &i, contenuto).await?;
        if f.tipo == "google" && let Some(e) = rifiuto_google(&r) { return Err(e) }
        match r.stato.as_u16() {
            200..=299 => Ok(()),
            412 => Err(Errore::Codice(409, tr!("L'evento è cambiato nel frattempo: ricarica e riprova"))),
            404 | 410 => Err(Errore::Assente(tr!("L'evento non c'è più"))),
            403 => no(&tr!("Il servizio non permette di cambiare questo calendario")),
            s => Err(Errore::Server(tr!("il calendario non ha accettato la modifica ({0})", s))),
        }
    }
    pub(super) async fn leggi(&self, f: &Fonte, u: &Url, etag: Option<&str>) -> Esito<(String, String)> {
        let r = self.chiedi("GET", u, Some(&self.entra(f).await?), &[("accept", "text/calendar")], None).await?;
        if f.tipo == "google" && let Some(e) = rifiuto_google(&r) { return Err(e) }
        if !r.stato.is_success() { return Err(Errore::Assente(tr!("L'evento non c'è più"))) }
        // The person editing is looking at a given version: if it changed meanwhile nothing is touched.
        let debole = |s: &str| s.trim_start_matches("W/").trim().to_string();
        if let (Some(a), Some(b)) = (etag, &r.etag) && debole(a) != debole(b) { return Err(Errore::Codice(409, tr!("L'evento è cambiato nel frattempo: ricarica e riprova"))) }
        Ok((r.testo, r.etag.or(etag.map(String::from)).unwrap_or("*".into())))
    }
    /// (uid, content)
    pub async fn crea(&self, utente: &str, calendario: &str, n: &Nuovo) -> Esito<(String, String)> {
        let (_, f, base) = self.scrivibile(utente, calendario)?;
        let (uid, t) = ical::crea(n)?;
        let mut u = base;
        let p = format!("{}/{uid}.ics", u.path().trim_end_matches('/'));
        u.set_path(&p);
        // Google only accepts "if-match"; the name is new every time anyway.
        self.metti(&f, &u, if f.tipo == "google" { &[] } else { &NUOVO }, Some(t.clone())).await?;
        self.mosso(utente);
        Ok((uid, t))
    }
    /// An assistant doesn't touch what other people were invited to: they would have to be written to, and only the user decides that.
    pub async fn senza_invitati(&self, utente: &str, q: &Quale) -> Esito<()> {
        let (_, f, base) = self.scrivibile(utente, &q.calendar_id)?;
        let (t, _) = self.leggi(&f, &self.dentro(&base, &q.href)?, None).await?;
        if ical::invitati_nostri(&t)?.is_some_and(|x| !x.1.is_empty()) { return no(&tr!("Questo appuntamento ha degli invitati: si cambia solo da Posta")) }
        Ok(())
    }
    /// Before and after. `mie`: the user's own addresses; only whoever organises an event decides who is invited.
    pub async fn modifica(&self, utente: &str, q: &Quale, n: &Nuovo, mie: &[String]) -> Esito<(String, String)> {
        let (_, f, base) = self.scrivibile(utente, &q.calendar_id)?;
        let u = self.dentro(&base, &q.href)?;
        let (t, e) = self.leggi(&f, &u, q.etag.as_deref()).await?;
        let mut n = n.clone();
        if let Some(i) = &mut n.invito && let Some(o) = ical::organizza(&t)? {
            if mie.contains(&o) { if !i.da.address.eq_ignore_ascii_case(&o) { i.da = crate::types::Indirizzo { name: String::new(), address: o } } }
            else if !(f.tipo == "google" && o == f.utente.to_lowercase()) { return no(&tr!("Gli invitati li cambia solo chi ha organizzato l'appuntamento")) }
        }
        // Guests not mentioned stay, but to a new time they have to answer again.
        if n.guests.is_none() && let Some((da, a)) = ical::invitati_nostri(&t)?.filter(|x| !x.1.is_empty()) {
            let i = |address| crate::types::Indirizzo { name: String::new(), address };
            n.invito = Some(ical::Invito { da: i(da), a: a.into_iter().map(i).collect(), nostro: true });
        }
        let dopo = ical::modifica(&t, q.recurrence_id.as_deref(), &q.occurrence, &n)?;
        self.metti(&f, &u, &[("if-match", &e)], Some(dopo.clone())).await?;
        self.mosso(utente);
        Ok((t, dopo))
    }
    /// `una`: only that occurrence, the others stay.
    pub async fn elimina(&self, utente: &str, q: &Quale, una: bool, tz: &str) -> Esito<(String, Option<String>)> {
        let (_, f, base) = self.scrivibile(utente, &q.calendar_id)?;
        let u = self.dentro(&base, &q.href)?;
        let (t, e) = self.leggi(&f, &u, q.etag.as_deref()).await?;
        let dopo = if una { Some(ical::togli_una(&t, q.recurrence_id.as_deref(), &q.occurrence, tz)?) } else { None };
        self.metti(&f, &u, &[("if-match", &e)], dopo.clone()).await?;
        self.mosso(utente);
        Ok((t, dopo))
    }
}
