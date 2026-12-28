//! Connecting a service: finding its calendars, and reading their list again.
use super::*;

impl Calendari {
    /// From the service address to the user's calendars (RFC 6764 and 4791).
    pub(super) async fn trova(&self, base: &Url, chi: &Entra) -> Esito<Vec<Calendario>> {
        let mut da = vec![base.clone()];
        if let Ok(w) = base.join("/.well-known/caldav") { da.push(w) }
        let mut ultimo = Errore::Server(tr!("Qui non c'è un calendario CalDAV: controlla l'indirizzo"));
        for u in da {
            let r = match self.propfind(&u, chi, "0", "<d:resourcetype/><d:current-user-principal/><c:calendar-home-set/>").await { Ok(r) => r, Err(e @ Errore::Server(_)) => return Err(e), Err(e) => { ultimo = e; continue } };
            if r.stato != 207 { continue }
            let (casa, principale, calendario) = {
                let d = xml(&r.testo)?;
                let p: Vec<_> = risposte(&d).into_iter().flat_map(|x| x.1).collect();
                let href = |ns: &str, n: &str| p.iter().find(|x| x.has_tag_name((ns, n))).and_then(|x| figlio(*x, DAV, "href")).and_then(|h| h.text()).and_then(|h| r.url.join(h.trim()).ok());
                (href(CAL, "calendar-home-set"), href(DAV, "current-user-principal"), p.iter().any(|x| x.has_tag_name((DAV, "resourcetype")) && figlio(*x, CAL, "calendar").is_some()))
            };
            let casa = if calendario { Some(r.url.clone()) } else if casa.is_some() { casa } else if let Some(p) = principale {
                self.vicino(&r.url, &p)?;
                let r = self.propfind(&p, chi, "0", "<c:calendar-home-set/>").await?;
                let d = xml(&r.testo)?;
                risposte(&d).into_iter().flat_map(|x| x.1).find(|x| x.has_tag_name((CAL, "calendar-home-set"))).and_then(|x| figlio(x, DAV, "href")).and_then(|h| h.text()).and_then(|h| r.url.join(h.trim()).ok())
            } else { None };
            let Some(casa) = casa else { continue };
            self.vicino(&r.url, &casa)?;
            return self.elenca(&casa, chi, if calendario { "0" } else { "1" }).await;
        }
        Err(ultimo)
    }
    pub(super) fn vicino(&self, a: &Url, b: &Url) -> Esito<()> { if stesso_servizio(a, b) { Ok(()) } else { Err(Errore::Server(tr!("il calendario rimanda a un altro servizio"))) } }
    pub(super) async fn elenca(&self, casa: &Url, chi: &Entra, profondo: &str) -> Esito<Vec<Calendario>> {
        let r = self.propfind(casa, chi, profondo, "<d:resourcetype/><d:displayname/><d:current-user-privilege-set/><c:supported-calendar-component-set/><a:calendar-color/>").await?;
        if r.stato != 207 { return Err(Errore::Server(tr!("il servizio non dà l'elenco dei calendari"))) }
        let d = xml(&r.testo)?;
        let mut l = vec![];
        for (href, p) in risposte(&d) {
            let t = |ns: &str, n: &str| p.iter().find(|x| x.has_tag_name((ns, n))).copied();
            if !t(DAV, "resourcetype").is_some_and(|x| figlio(x, CAL, "calendar").is_some()) { continue }
            // To-do lists are calendars without events.
            if t(CAL, "supported-calendar-component-set").is_some_and(|s| { let mut c = s.children().filter(|c| c.is_element()).peekable(); c.peek().is_some() && !c.any(|c| c.attribute("name") == Some("VEVENT")) }) { continue }
            let url = r.url.join(&href).map_err(|_| Errore::Server(tr!("indirizzo di calendario non valido")))?;
            self.vicino(&r.url, &url)?;
            let scrive = t(DAV, "current-user-privilege-set").is_none_or(|s| s.descendants().any(|n| ["write", "write-content", "all"].iter().any(|k| n.has_tag_name((DAV, *k)))));
            let n = nome(t(DAV, "displayname").and_then(|x| x.text()).unwrap_or(""));
            let col = p.iter().find(|x| x.tag_name().name() == "calendar-color").and_then(|x| x.text()).and_then(colore).unwrap_or_else(|| COLORI[l.len() % COLORI.len()].into());
            l.push(Calendario { id: String::new(), fonte: String::new(), url: url.into(), nome: if n.is_empty() { tr!("Calendario") } else { n }, colore: col, visibile: true, scrive });
            if l.len() >= 100 { break }
        }
        if l.is_empty() { return Err(Errore::Server(tr!("Accesso riuscito, ma non c'è nessun calendario"))) }
        Ok(l)
    }
    pub async fn collega(&self, utente: &str, tipo: &str, titolo: &str, url: &str, nome_utente: &str, password: &str) -> Esito<()> {
        if self.db.fonti(utente)?.len() >= 20 { return no(&tr!("Al massimo 20 servizi di calendario")) }
        let u = self.indirizzo(url)?;
        let titolo = nome(titolo);
        let titolo = if titolo.is_empty() { u.host_str().map_or_else(|| tr!("Calendario"), str::to_string) } else { titolo };
        let mut f = Fonte { id: String::new(), tipo: tipo.into(), nome: titolo.clone(), url: u.to_string(), utente: nome_utente.trim().into(), password: password.into() };
        let l = match tipo {
            "caldav" => {
                if f.utente.is_empty() || password.is_empty() || f.utente.len() > 320 || password.len() > 1024 || f.utente.contains(':') { return no(&tr!("Servono nome utente e password")) }
                self.trova(&u, &Entra::Password(f.utente.clone(), password.into())).await?
            }
            "ics" => {
                (f.utente, f.password) = Default::default();
                let t = self.scarica(&u).await?;
                espandi(t, 0, 0, chrono_tz::UTC).await?;
                vec![Calendario { id: String::new(), fonte: String::new(), url: u.into(), nome: titolo, colore: COLORI[self.db.calendari(utente)?.len() % COLORI.len()].into(), visibile: true, scrive: false }]
            }
            _ => return no(&tr!("Tipo di calendario non valido")),
        };
        self.db.salva_fonte(utente, &f, &l)
    }
    /// With the permission just granted. The same account already connected keeps names and colours: only the access changes.
    pub async fn collega_google(&self, utente: &str, email: &str, rinnovo: &str) -> Esito<()> {
        let fonti = self.db.fonti(utente)?;
        let vecchia = fonti.iter().find(|f| f.tipo == "google" && f.utente.eq_ignore_ascii_case(email));
        if vecchia.is_none() && fonti.len() >= 20 { return no(&tr!("Al massimo 20 servizi di calendario")) }
        let c = self.db.cliente(Chi::Google)?.per(Scopo::Calendario);
        oauth::dimentica(&c, email);
        let f = Fonte { id: String::new(), tipo: "google".into(), nome: "Google".into(), url: oauth::calendari(&c).1.into(), utente: vecchia.map_or(email, |v| &v.utente).into(), password: rinnovo.into() };
        let l = self.elenca_google(&f).await?;
        let Some(v) = vecchia else { return self.db.salva_fonte(utente, &f, &l) };
        self.db.cambia_password_fonte(utente, &v.id, rinnovo)?;
        self.db.aggiorna_fonte(utente, &v.id, &l)
    }
    pub(super) async fn entra(&self, f: &Fonte) -> Esito<Entra> {
        if f.tipo != "google" { return Ok(Entra::Password(f.utente.clone(), f.password.clone())) }
        let c = self.db.cliente(Chi::Google)?.per(Scopo::Calendario);
        let gettone = oauth::gettone(&c, &f.utente, &f.password).await?;
        Ok(Entra::Gettone { c, utente: f.utente.clone(), gettone })
    }
    /// Google's API knows names, colours and permissions; events go through CalDAV, and calendars missing there are left out.
    pub(super) async fn elenca_google(&self, f: &Fonte) -> Esito<Vec<Calendario>> {
        let (chi, (api, radice)) = (self.entra(f).await?, oauth::calendari(&self.db.cliente(Chi::Google)?));
        let rifiutato = |r: &Risposta| rifiuto_google(r).unwrap_or_else(|| Errore::Server(tr!("il calendario ha risposto con un errore ({0})", r.stato.as_u16())));
        let (mut voci, mut pagina): (Vec<Value>, _) = (vec![], String::new());
        for _ in 0..5 {
            let mut u = api.clone();
            u.query_pairs_mut().append_pair("maxResults", "250");
            if !pagina.is_empty() { u.query_pairs_mut().append_pair("pageToken", &pagina); }
            let r = self.chiedi("GET", &u, Some(&chi), &[("accept", "application/json")], None).await?;
            if r.stato != 200 { return Err(rifiutato(&r)) }
            let v: Value = serde_json::from_str(&r.testo).map_err(|_| Errore::Server(tr!("il calendario ha dato una risposta che non si capisce")))?;
            // Some calendars of other people only show whether the person is busy: useless here.
            voci.extend(v["items"].as_array().into_iter().flatten().filter(|x| x["id"].is_string() && x["deleted"] != true && x["accessRole"] != "freeBusyReader").cloned());
            match v["nextPageToken"].as_str() { Some(p) if voci.len() < 100 => pagina = p.into(), _ => break }
        }
        voci.sort_by_key(|x| x["primary"] != true);
        voci.truncate(100);
        let uno = |(i, x): (usize, &Value)| {
            let (chi, mut u, x) = (&chi, radice.clone(), x.clone());
            async move {
                let t = |k: &str| x[k].as_str().unwrap_or_default();
                u.path_segments_mut().expect("indirizzo").pop_if_empty().extend([t("id"), "events"]);
                let r = self.propfind(&u, chi, "0", "<d:resourcetype/>").await?;
                if let Some(e) = rifiuto_google(&r) { return Err(e) }
                if r.stato != 207 { return Ok(None) }
                // The address as Google writes it: it's the one found again in the events.
                let Some(url) = risposte(&xml(&r.testo)?).into_iter().next().and_then(|x| r.url.join(&x.0).ok()).filter(|n| n.origin() == u.origin()) else { return Ok(None) };
                let n = [t("summaryOverride"), t("summary")].map(nome).into_iter().find(|n| !n.is_empty()).unwrap_or_else(|| tr!("Calendario"));
                Ok(Some(Calendario { id: String::new(), fonte: String::new(), url: url.into(), nome: n, colore: colore(t("backgroundColor")).unwrap_or_else(|| COLORI[i % COLORI.len()].into()), visibile: x["selected"] == true || x["primary"] == true, scrive: t("accessRole") == "owner" || t("accessRole").starts_with("writer") }))
            }
        };
        let trovati: Vec<Esito<Option<Calendario>>> = futures::stream::iter(voci.iter().enumerate().map(uno)).buffered(6).collect().await;
        let l: Vec<Calendario> = trovati.into_iter().collect::<Esito<Vec<_>>>()?.into_iter().flatten().collect();
        if l.is_empty() { return Err(Errore::Server(tr!("Accesso riuscito, ma non c'è nessun calendario"))) }
        Ok(l)
    }
    /// Reads the list again: calendars added and removed on the service.
    pub async fn aggiorna(&self, utente: &str, id: &str) -> Esito<()> {
        let f = self.db.fonte(utente, id)?;
        if f.tipo == "ics" { for c in self.db.calendari(utente)?.iter().filter(|c| c.0.fonte == f.id) { self.b().remove(&c.0.id); } return Ok(()) }
        let l = if f.tipo == "google" { self.elenca_google(&f).await? } else { self.trova(&self.indirizzo(&f.url)?, &self.entra(&f).await?).await? };
        self.db.aggiorna_fonte(utente, id, &l)
    }
}
