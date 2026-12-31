//! Connecting a service: finding its calendars, and reading their list again.
use super::*;

impl Calendars {
    /// From the service address to the user's calendars (RFC 6764 and 4791).
    pub(super) async fn find(&self, base: &Url, who: &SignInRequest) -> Outcome<Vec<Calendar>> {
        let mut from = vec![base.clone()];
        if let Ok(w) = base.join("/.well-known/caldav") {
            from.push(w)
        }
        let mut last = AppError::Server(tr!("Qui non c'è un calendario CalDAV: controlla l'indirizzo"));
        for u in from {
            let r = match self
                .propfind(&u, who, "0", "<d:resourcetype/><d:current-user-principal/><c:calendar-home-set/>")
                .await
            {
                Ok(r) => r,
                Err(e @ AppError::Server(_)) => return Err(e),
                Err(e) => {
                    last = e;
                    continue;
                }
            };
            if r.state != 207 {
                continue;
            }
            let (home, primary, calendar) = {
                let d = xml(&r.text)?;
                let p: Vec<_> = responses(&d).into_iter().flat_map(|x| x.1).collect();
                let href = |ns: &str, n: &str| {
                    p.iter()
                        .find(|x| x.has_tag_name((ns, n)))
                        .and_then(|x| child(*x, DAV, "href"))
                        .and_then(|h| h.text())
                        .and_then(|h| r.url.join(h.trim()).ok())
                };
                (
                    href(CAL, "calendar-home-set"),
                    href(DAV, "current-user-principal"),
                    p.iter().any(|x| x.has_tag_name((DAV, "resourcetype")) && child(*x, CAL, "calendar").is_some()),
                )
            };
            let home = if calendar {
                Some(r.url.clone())
            } else if home.is_some() {
                home
            } else if let Some(p) = primary {
                self.check_same_service(&r.url, &p)?;
                let r = self.propfind(&p, who, "0", "<c:calendar-home-set/>").await?;
                let d = xml(&r.text)?;
                responses(&d)
                    .into_iter()
                    .flat_map(|x| x.1)
                    .find(|x| x.has_tag_name((CAL, "calendar-home-set")))
                    .and_then(|x| child(x, DAV, "href"))
                    .and_then(|h| h.text())
                    .and_then(|h| r.url.join(h.trim()).ok())
            } else {
                None
            };
            let Some(home) = home else { continue };
            self.check_same_service(&r.url, &home)?;
            return self.list_all(&home, who, if calendar { "0" } else { "1" }).await;
        }
        Err(last)
    }
    pub(super) fn check_same_service(&self, a: &Url, b: &Url) -> Outcome<()> {
        if same_service(a, b) {
            Ok(())
        } else {
            Err(AppError::Server(tr!("il calendario rimanda a un altro servizio")))
        }
    }
    pub(super) async fn list_all(&self, home: &Url, who: &SignInRequest, deep: &str) -> Outcome<Vec<Calendar>> {
        let r = self.propfind(home, who, deep, "<d:resourcetype/><d:displayname/><d:current-user-privilege-set/><c:supported-calendar-component-set/><a:calendar-color/>").await?;
        if r.state != 207 {
            return Err(AppError::Server(tr!("il servizio non dà l'elenco dei calendari")));
        }
        let d = xml(&r.text)?;
        let mut l = vec![];
        for (href, p) in responses(&d) {
            let t = |ns: &str, n: &str| p.iter().find(|x| x.has_tag_name((ns, n))).copied();
            if !t(DAV, "resourcetype").is_some_and(|x| child(x, CAL, "calendar").is_some()) {
                continue;
            }
            // To-do lists are calendars without events.
            if t(CAL, "supported-calendar-component-set").is_some_and(|s| {
                let mut c = s.children().filter(|c| c.is_element()).peekable();
                c.peek().is_some() && !c.any(|c| c.attribute("name") == Some("VEVENT"))
            }) {
                continue;
            }
            let url = r.url.join(&href).map_err(|_| AppError::Server(tr!("indirizzo di calendario non valido")))?;
            self.check_same_service(&r.url, &url)?;
            let writes = t(DAV, "current-user-privilege-set").is_none_or(|s| {
                s.descendants().any(|n| ["write", "write-content", "all"].iter().any(|k| n.has_tag_name((DAV, *k))))
            });
            let n = name(t(DAV, "displayname").and_then(|x| x.text()).unwrap_or(""));
            let col = p
                .iter()
                .find(|x| x.tag_name().name() == "calendar-color")
                .and_then(|x| x.text())
                .and_then(color)
                .unwrap_or_else(|| COLORS[l.len() % COLORS.len()].into());
            l.push(Calendar {
                id: String::new(),
                source: String::new(),
                url: url.into(),
                name: if n.is_empty() { tr!("Calendario") } else { n },
                color: col,
                visible: true,
                writes,
            });
            if l.len() >= 100 {
                break;
            }
        }
        if l.is_empty() {
            return Err(AppError::Server(tr!("Accesso riuscito, ma non c'è nessun calendario")));
        }
        Ok(l)
    }
    pub async fn connect(
        &self,
        user: &str,
        kind: &str,
        title: &str,
        url: &str,
        user_name: &str,
        password: &str,
    ) -> Outcome<()> {
        if self.db.sources(user)?.len() >= 20 {
            return no(&tr!("Al massimo 20 servizi di calendario"));
        }
        let u = self.address(url)?;
        let title = name(title);
        let title =
            if title.is_empty() { u.host_str().map_or_else(|| tr!("Calendario"), str::to_string) } else { title };
        let mut f = CalendarSource {
            id: String::new(),
            kind: kind.into(),
            name: title.clone(),
            url: u.to_string(),
            user: user_name.trim().into(),
            password: password.into(),
        };
        let l = match kind {
            "caldav" => {
                if f.user.is_empty()
                    || password.is_empty()
                    || f.user.len() > 320
                    || password.len() > 1024
                    || f.user.contains(':')
                {
                    return no(&tr!("Servono nome utente e password"));
                }
                self.find(&u, &SignInRequest::Password(f.user.clone(), password.into())).await?
            }
            "ics" => {
                (f.user, f.password) = Default::default();
                let t = self.download(&u).await?;
                expand(t, 0, 0, chrono_tz::UTC).await?;
                vec![Calendar {
                    id: String::new(),
                    source: String::new(),
                    url: u.into(),
                    name: title,
                    color: COLORS[self.db.calendars(user)?.len() % COLORS.len()].into(),
                    visible: true,
                    writes: false,
                }]
            }
            _ => return no(&tr!("Tipo di calendario non valido")),
        };
        self.db.save_source(user, &f, &l)
    }
    /// With the permission just granted. The same account already connected keeps names and colours: only the access changes.
    pub async fn connect_google(&self, user: &str, email: &str, renewal: &str) -> Outcome<()> {
        let sources = self.db.sources(user)?;
        let old = sources.iter().find(|f| f.kind == "google" && f.user.eq_ignore_ascii_case(email));
        if old.is_none() && sources.len() >= 20 {
            return no(&tr!("Al massimo 20 servizi di calendario"));
        }
        let c = self.db.client(Provider::Google)?.for_purpose(Purpose::Calendar);
        oauth::forget(&c, email);
        let f = CalendarSource {
            id: String::new(),
            kind: "google".into(),
            name: "Google".into(),
            url: oauth::calendars(&c).1.into(),
            user: old.map_or(email, |v| &v.user).into(),
            password: renewal.into(),
        };
        let l = self.list_google(&f).await?;
        let Some(v) = old else { return self.db.save_source(user, &f, &l) };
        self.db.change_source_password(user, &v.id, renewal)?;
        self.db.update_source(user, &v.id, &l)
    }
    pub(super) async fn sign_in(&self, f: &CalendarSource) -> Outcome<SignInRequest> {
        if f.kind != "google" {
            return Ok(SignInRequest::Password(f.user.clone(), f.password.clone()));
        }
        let c = self.db.client(Provider::Google)?.for_purpose(Purpose::Calendar);
        let token = oauth::token(&c, &f.user, &f.password).await?;
        Ok(SignInRequest::Token { c, user: f.user.clone(), token })
    }
    /// Google's API knows names, colours and permissions; events go through CalDAV, and calendars missing there are left out.
    pub(super) async fn list_google(&self, f: &CalendarSource) -> Outcome<Vec<Calendar>> {
        let (who, (api, root)) = (self.sign_in(f).await?, oauth::calendars(&self.db.client(Provider::Google)?));
        let refused = |r: &ApiResult| {
            google_refusal(r).unwrap_or_else(|| {
                AppError::Server(tr!("il calendario ha risposto con un errore ({0})", r.state.as_u16()))
            })
        };
        let (mut items, mut page): (Vec<Value>, _) = (vec![], String::new());
        for _ in 0..5 {
            let mut u = api.clone();
            u.query_pairs_mut().append_pair("maxResults", "250");
            if !page.is_empty() {
                u.query_pairs_mut().append_pair("pageToken", &page);
            }
            let r = self.ask("GET", &u, Some(&who), &[("accept", "application/json")], None).await?;
            if r.state != 200 {
                return Err(refused(&r));
            }
            let v: Value = serde_json::from_str(&r.text)
                .map_err(|_| AppError::Server(tr!("il calendario ha dato una risposta che non si capisce")))?;
            // Some calendars of other people only show whether the person is busy: useless here.
            items.extend(
                v["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|x| x["id"].is_string() && x["deleted"] != true && x["accessRole"] != "freeBusyReader")
                    .cloned(),
            );
            match v["nextPageToken"].as_str() {
                Some(p) if items.len() < 100 => page = p.into(),
                _ => break,
            }
        }
        items.sort_by_key(|x| x["primary"] != true);
        items.truncate(100);
        let single = |(i, x): (usize, &Value)| {
            let (who, mut u, x) = (&who, root.clone(), x.clone());
            async move {
                let t = |k: &str| x[k].as_str().unwrap_or_default();
                u.path_segments_mut().expect("indirizzo").pop_if_empty().extend([t("id"), "events"]);
                let r = self.propfind(&u, who, "0", "<d:resourcetype/>").await?;
                if let Some(e) = google_refusal(&r) {
                    return Err(e);
                }
                if r.state != 207 {
                    return Ok(None);
                }
                // The address as Google writes it: it's the one found again in the events.
                let Some(url) = responses(&xml(&r.text)?)
                    .into_iter()
                    .next()
                    .and_then(|x| r.url.join(&x.0).ok())
                    .filter(|n| n.origin() == u.origin())
                else {
                    return Ok(None);
                };
                let n = [t("summaryOverride"), t("summary")]
                    .map(name)
                    .into_iter()
                    .find(|n| !n.is_empty())
                    .unwrap_or_else(|| tr!("Calendario"));
                Ok(Some(Calendar {
                    id: String::new(),
                    source: String::new(),
                    url: url.into(),
                    name: n,
                    color: color(t("backgroundColor")).unwrap_or_else(|| COLORS[i % COLORS.len()].into()),
                    visible: x["selected"] == true || x["primary"] == true,
                    writes: t("accessRole") == "owner" || t("accessRole").starts_with("writer"),
                }))
            }
        };
        let matches: Vec<Outcome<Option<Calendar>>> =
            futures::stream::iter(items.iter().enumerate().map(single)).buffered(6).collect().await;
        let l: Vec<Calendar> = matches.into_iter().collect::<Outcome<Vec<_>>>()?.into_iter().flatten().collect();
        if l.is_empty() {
            return Err(AppError::Server(tr!("Accesso riuscito, ma non c'è nessun calendario")));
        }
        Ok(l)
    }
    /// Reads the list again: calendars added and removed on the service.
    pub async fn update(&self, user: &str, id: &str) -> Outcome<()> {
        let f = self.db.source(user, id)?;
        if f.kind == "ics" {
            for c in self.db.calendars(user)?.iter().filter(|c| c.0.source == f.id) {
                self.subscriber_cache().remove(&c.0.id);
            }
            return Ok(());
        }
        let l = if f.kind == "google" {
            self.list_google(&f).await?
        } else {
            self.find(&self.address(&f.url)?, &self.sign_in(&f).await?).await?
        };
        self.db.update_source(user, id, &l)
    }
}
