//! Connected browsers and devices: who is there, and who is looking.
use super::*;

impl Centro {
    pub fn entra(self: &Arc<Self>, utente: &str, sessione: &str) -> (u64, mpsc::Receiver<Spinta>) {
        let (invia, ricevi) = mpsc::channel(256);
        let n = self.n.fetch_add(1, Ordering::Relaxed);
        b(&self.presenti).entry(utente.into()).or_default().insert(n, Presente { invia, sessione: sessione.into(), attivo: false, dispositivo: false, reminders: false });
        self.guardie(utente);
        (n, ricevi)
    }
    /// Connects an app: it immediately gets the alerts after number `da`, then the new ones; those of the appointments only
    /// with `reminders`, because older apps have no way to turn them off.
    pub fn entra_dispositivo(self: &Arc<Self>, utente: &str, sessione: &str, da: Option<i64>, reminders: bool) -> Esito<(u64, mpsc::Receiver<Spinta>)> {
        // First connection ever: starts from now, no alerts for mail that already arrived.
        if da.is_none() && !self.con_push(utente) { self.db.dimentica_segni(utente)? }
        let (invia, ricevi) = mpsc::channel(256);
        let n = self.n.fetch_add(1, Ordering::Relaxed);
        {
            // With both lists locked no alert is lost or arrives twice.
            let mut p = b(&self.presenti);
            let r = b(&self.recenti);
            let l = p.entry(utente.into()).or_default();
            if l.values().filter(|p| p.dispositivo).count() >= MAX_DISPOSITIVI { return Err(Errore::Codice(429, tr!("Troppi dispositivi collegati"))) }
            if let Some(da) = da { for (id, v) in r.get(utente).into_iter().flatten().filter(|x| x.0 > da && (reminders || x.1["event"] != true)) { let _ = invia.try_send(Spinta::Evento(json!({"id": id, "data": v}))); } }
            l.insert(n, Presente { invia, sessione: sessione.into(), attivo: false, dispositivo: true, reminders });
        }
        // From now on there is someone to tell: the calendars are read at once, not at the next round.
        if reminders && b(&self.reminder_apps).insert(utente.into()) { self.calendari.mosso(utente) }
        // If the watcher was running with nobody to alert, it restarts: it announces what arrived meanwhile.
        let g: Vec<String> = b(&self.guardie).keys().filter(|k| k.0 == utente).map(|k| k.1.clone()).collect();
        for c in g { if self.da_annunciare(utente) == 1 { self.casella_cambiata(utente, &c) } }
        self.guardie(utente);
        Ok((n, ricevi))
    }
    /// How many receive alerts: browser subscriptions and connected apps.
    pub(super) fn da_annunciare(&self, utente: &str) -> usize {
        self.db.iscrizioni(utente).map_or(0, |l| l.len()) + b(&self.presenti).get(utente).map_or(0, |l| l.values().filter(|p| p.dispositivo).count())
    }
    /// Someone to tell about an appointment: an app that shows them, a subscribed browser, or an open page.
    pub fn hears_reminders(&self, utente: &str) -> bool {
        b(&self.reminder_apps).contains(utente) || self.db.iscrizioni(utente).is_ok_and(|l| !l.is_empty()) || b(&self.presenti).get(utente).is_some_and(|l| l.values().any(|p| !p.dispositivo))
    }
    pub fn esce(self: &Arc<Self>, utente: &str, n: u64) {
        let mut p = b(&self.presenti);
        if let Some(l) = p.get_mut(utente) { l.remove(&n); if l.is_empty() { p.remove(utente); } }
        drop(p);
        // Reloading the page must not restart all the connections.
        let (c, u) = (self.clone(), utente.to_string());
        tokio::spawn(async move { sleep(Duration::from_secs(20)).await; c.guardie(&u) });
    }
    pub fn presenza(&self, utente: &str, n: u64, attivo: bool) {
        if let Some(p) = b(&self.presenti).get_mut(utente).and_then(|l| l.get_mut(&n)) { p.attivo = attivo }
    }
    /// The user no longer exists: nor do their latest alerts.
    pub fn scorda_utente(&self, utente: &str) { b(&self.presenti).remove(utente); b(&self.mostrate).remove(utente); b(&self.recenti).remove(utente); b(&self.reminder_apps).remove(utente); }
    pub(super) fn davanti(&self, utente: &str) -> bool { b(&self.presenti).get(utente).is_some_and(|l| l.values().any(|p| p.attivo)) }
    pub fn evento(&self, utente: &str, v: Value) {
        for p in b(&self.presenti).get(utente).into_iter().flat_map(|l| l.values()).filter(|p| !p.dispositivo) { let _ = p.invia.try_send(Spinta::Evento(v.clone())); }
    }
    /// Immediately detaches the browsers of closed sessions.
    pub fn stacca(self: &Arc<Self>, utente: &str, quali: impl Fn(&str) -> bool) {
        if let Some(l) = b(&self.presenti).get_mut(utente) { l.retain(|_, p| { let via = quali(&p.sessione); if via { let _ = p.invia.try_send(Spinta::Chiudi); } !via }) }
        self.guardie(utente);
    }
}
