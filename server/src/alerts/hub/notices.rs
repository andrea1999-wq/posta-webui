//! Notifications: what they say, and to whom they go.
use super::*;

pub(super) fn taglia(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > n { s.chars().take(n - 1).chain(['…']).collect() } else { s }
}
pub(super) fn mittente(a: &Option<Indirizzo>) -> String {
    let n = a.as_ref().map_or("", |a| if a.name.is_empty() { &a.address } else { &a.name });
    if n.is_empty() { tr!("Mittente sconosciuto") } else { taglia(n, 80) }
}
pub(super) fn oggetto(s: &str, n: usize) -> String { let t = taglia(s, n); if t.is_empty() { tr!("(senza oggetto)") } else { t } }

/// One notification per mailbox. With "minimal" content it never says who wrote or what.
pub(super) fn notifica(a: &Account, l: &[Novita], completa: bool, ritorno: bool) -> Value {
    let casella = taglia(&a.name, 80);
    if let [m] = l {
        let (tag, url) = m.uid.map_or((format!("{}:snooze", a.id), "/".into()), |u| (format!("{}:{u}", a.id), format!("/?open={}.{}.{u}", a.id, m.validita)));
        let (title, body) = match (ritorno, completa) {
            (true, c) => (tr!("Di nuovo in arrivo"), if c { format!("{}: {}", mittente(&m.da), oggetto(&m.oggetto, 150)) } else { casella }),
            // On two lines: the first is the subject, the second the start of the message.
            (false, true) if !m.anteprima.is_empty() => (mittente(&m.da), format!("{}\n{}", oggetto(&m.oggetto, 200), taglia(&m.anteprima, ANTEPRIMA))),
            (false, true) => (mittente(&m.da), oggetto(&m.oggetto, 200)),
            (false, false) => (tr!("Nuovo messaggio"), casella),
        };
        let mut v = json!({"title": title, "body": body, "tag": tag, "url": url});
        if completa && !ritorno && !m.anteprima.is_empty() { v["preview"] = true.into() }
        if let Some(c) = m.codice.as_ref().filter(|_| completa && !ritorno) { v["code"] = c.clone().into() }
        return v;
    }
    let n = l.len();
    let mut righe: Vec<String> = l.iter().take(5).map(|m| {
        let r = format!("{}: {}", mittente(&m.da), oggetto(&m.oggetto, 100));
        if m.anteprima.is_empty() { r } else { format!("{r} – {}", taglia(&m.anteprima, 90)) }
    }).collect();
    if n > 5 { righe.push(tr!("e altri {0}", n - 5)) }
    let title = match (ritorno, completa) { (true, _) => tr!("{0} messaggi di nuovo in arrivo", n), (_, true) => tr!("{0} nuovi messaggi in {1}", n, casella), _ => tr!("{0} nuovi messaggi", n) };
    json!({"title": title, "body": if completa { righe.join("\n") } else { casella }, "tag": format!("{}:{}", a.id, if ritorno { "snooze" } else { "batch" }), "url": "/"})
}
/// The apps show several messages one by one, grouped by mailbox: each gets its own notification. Browsers keep the single one.
pub(super) fn una_per_una(a: &Account, l: &[Novita], completa: bool, ritorno: bool) -> Vec<Value> {
    if !completa || ritorno || l.len() < 2 || l.len() > MAX_SINGOLE || l.iter().any(|n| n.uid.is_none()) { return vec![] }
    l.iter().map(|n| notifica(a, std::slice::from_ref(n), true, false)).collect()
}

impl Centro {
    pub(super) async fn avvisa(self: &Arc<Self>, utente: &str, casella: &str, l: Vec<Novita>, ritorno: bool) {
        if l.is_empty() { return }
        let (Ok(Some(u)), Ok(caselle)) = (self.db.utente(utente), self.db.caselle(utente)) else { return };
        if !u.preferenze.mail_alerts { return }
        let Some(a) = caselle.iter().find(|a| a.id == casella) else { return };
        let mut v = language::qui(u.lingua, || notifica(a, &l, u.preferenze.notification_content != "minimal", ritorno));
        v["account"] = a.email.clone().into();
        if let Some(s) = u.preferenze.account_sounds.get(casella) { v["sound"] = s.as_str().into() }
        let singole = una_per_una(a, &l, u.preferenze.notification_content != "minimal", ritorno);
        if !singole.is_empty() { v["items"] = singole.clone().into() }
        if let Some(n) = self.posta.da_leggere(utente).await { v["badge"] = n.into() }
        if self.spingi_altrove(utente, &v).await == 0 { return }
        let tag = v["tag"].as_str().unwrap_or("").to_string();
        let mut m = b(&self.mostrate);
        let per = m.entry(utente.into()).or_default();
        // A notification that also covers messages without a known UID can't close by itself.
        let scade = Instant::now() + Duration::from_secs(DURATA_NOTIFICA as u64);
        for (n, x) in l.iter().zip(&singole) {
            if let (Some(uid), Some(tag)) = (n.uid, x["tag"].as_str()) { per.insert(tag.into(), Mostrata { casella: casella.into(), validita: n.validita.clone(), uids: [uid].into(), scade, solo_app: true }); }
        }
        if l.iter().all(|n| n.uid.is_some()) {
            per.insert(tag, Mostrata { casella: casella.into(), validita: l[0].validita.clone(), uids: l.iter().filter_map(|n| n.uid).collect(), scade, solo_app: false });
        } else { per.remove(&tag); }
        drop(m);
        // Not all servers report what is read elsewhere: we check now and then.
        let k = (utente.to_string(), casella.to_string());
        if !b(&self.ricontrolli).insert(k.clone()) { return }
        let s = self.clone();
        tokio::spawn(async move {
            while s.mostra(&k.0, &k.1) { sleep(Duration::from_secs(120)).await; s.chiudi_lette(&k.0, &k.1).await }
            b(&s.ricontrolli).remove(&k);
        });
    }
    pub(super) fn mostra(&self, utente: &str, casella: &str) -> bool {
        let mut m = b(&self.mostrate);
        let Some(l) = m.get_mut(utente) else { return false };
        l.retain(|_, s| s.scade > Instant::now());
        l.values().any(|s| s.casella == casella)
    }
    /// Something in the inbox was read or removed: notifications no longer needed close shortly.
    pub fn arrivo_cambiato(self: &Arc<Self>, utente: &str, casella: &str) {
        let k = (utente.to_string(), casella.to_string());
        if !self.mostra(utente, casella) || !b(&self.controlli).insert(k.clone()) { return }
        let s = self.clone();
        tokio::spawn(async move { sleep(Duration::from_secs(2)).await; b(&s.controlli).remove(&k); s.chiudi_lette(&k.0, &k.1).await });
    }
    pub(super) async fn chiudi_lette(&self, utente: &str, casella: &str) {
        let l: Vec<(String, String, Vec<u32>)> = b(&self.mostrate).get(utente).into_iter().flatten().filter(|(_, s)| s.casella == casella).map(|(t, s)| (t.clone(), s.validita.clone(), s.uids.iter().copied().collect())).collect();
        let (mut finite, mut singole) = (vec![], vec![]);
        for (tag, validita, uids) in l {
            let Ok(ancora) = self.posta.ancora_da_leggere(utente, casella, &validita, &uids).await else { return };
            let mut m = b(&self.mostrate);
            let Some(per) = m.get_mut(utente) else { return };
            let Some(s) = per.get_mut(&tag) else { continue };
            // Meanwhile it may have been replaced by a newer notification: only the checked ones are removed.
            s.uids.retain(|u| ancora.contains(u) || !uids.contains(u));
            if s.uids.is_empty() { if per.remove(&tag).is_some_and(|s| s.solo_app) { singole.push(tag) } else { finite.push(tag) } }
        }
        // A push that shows nothing costs a browser's trust: what only the apps showed is closed only there.
        if !singole.is_empty() { self.alle_app(utente, &json!({"type": "clear", "tags": singole})); }
        if finite.is_empty() { return }
        finite.truncate(50);
        let mut v = json!({"type": "clear", "tags": finite});
        if let Some(n) = self.posta.da_leggere(utente).await { v["badge"] = n.into() }
        self.spingi(utente, &v, DURATA_NOTIFICA, false).await;
    }
    pub async fn spingi(&self, utente: &str, v: &Value, durata: u32, urgente: bool) -> usize { self.manda(utente, self.imbusta(utente, v), durata, urgente).await }
    /// Only to the browsers, not to the apps.
    pub async fn to_browsers(&self, utente: &str, v: &Value, durata: u32) -> usize {
        let l = self.db.iscrizioni(utente).unwrap_or_default();
        self.manda(utente, (v.clone(), l, 0), durata, true).await
    }
    /// With the page open in front of the user, browsers stay quiet: it's already there. The phone in a pocket doesn't
    /// know that, so the apps are always told; what gets read meanwhile closes by itself.
    pub(super) async fn spingi_altrove(&self, utente: &str, v: &Value) -> usize {
        let mut busta = self.imbusta(utente, v);
        if self.davanti(utente) { busta.1.clear() }
        self.manda(utente, busta, DURATA_NOTIFICA, true).await
    }
    /// First half of `spingi`: delivers to the apps and picks recipients right away, before the caller disconnects them.
    pub fn imbusta(&self, utente: &str, v: &Value) -> (Value, Vec<Iscrizione>, usize) {
        let mut v = v.clone();
        // Only the apps use them, and a push has little room.
        let singole = v.as_object_mut().and_then(|o| o.remove("items"));
        if v.to_string().len() > MAX_CONTENUTO && let Some(c) = v["body"].as_str() { v["body"] = c.chars().take(400).collect::<String>().into() }
        // Apple revokes senders of notifications that show nothing: closings aren't sent to it.
        let silenziosa = v["type"] == "clear";
        let l: Vec<Iscrizione> = self.db.iscrizioni(utente).unwrap_or_default().into_iter().filter(|i| !(silenziosa && i.endpoint.contains(".push.apple.com/"))).collect();
        let app = match singole { Some(s) => { let mut x = v.clone(); x["items"] = s; self.alle_app(utente, &x) } None => self.alle_app(utente, &v) };
        (v, l, app)
    }
    pub async fn manda(&self, utente: &str, (v, l, app): (Value, Vec<Iscrizione>, usize), durata: u32, urgente: bool) -> usize {
        let esiti = futures::future::join_all(l.iter().map(|i| self.push.consegna(i, &v, durata, urgente))).await;
        for (i, e) in l.iter().zip(&esiti) { if *e == Consegna::Sparita { let _ = self.db.togli_iscrizione(utente, &i.endpoint); } }
        app + esiti.iter().filter(|e| **e == Consegna::Fatta).count()
    }
    /// Delivers to connected apps and keeps a copy for those coming back shortly.
    pub fn alle_app(&self, utente: &str, v: &Value) -> usize {
        let p = b(&self.presenti);
        let mut r = b(&self.recenti);
        let l = r.entry(utente.into()).or_default();
        // The number is the time: it grows even after a server restart.
        let id = adesso().max(l.back().map_or(0, |x| x.0 + 1));
        l.retain(|x| x.0 > id - DURATA_NOTIFICA as i64 * 1000);
        // A notification already closed is no longer announced to whoever reconnects.
        if let Some(t) = v["tags"].as_array() { l.retain(|x| !t.contains(&x.1["tag"])) }
        l.push_back((id, v.clone()));
        while l.len() > MAX_RECENTI { l.pop_front(); }
        p.get(utente).into_iter().flat_map(|l| l.values()).filter(|p| p.dispositivo && (p.reminders || v["event"] != true) && p.invia.try_send(Spinta::Evento(json!({"id": id, "data": v}))).is_ok()).count()
    }
}
