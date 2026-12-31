//! Reading events: of a period, kept ready for the next click, and by words.
use super::*;

impl Calendars {
    pub(super) fn subscriber_cache(&self) -> std::sync::MutexGuard<'_, HashMap<String, (Instant, Arc<String>)>> {
        self.subscribers.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub(super) async fn download(&self, u: &Url) -> Outcome<Arc<String>> {
        let r = self.ask("GET", u, None, &[("accept", "text/calendar")], None).await?;
        if !r.state.is_success() {
            return Err(AppError::Server(tr!("l'indirizzo iCal non funziona più ({0})", r.state.as_u16())));
        }
        if !r
            .text
            .trim_start_matches('\u{feff}')
            .trim_start()
            .get(..15)
            .is_some_and(|t| t.eq_ignore_ascii_case("BEGIN:VCALENDAR"))
        {
            return Err(AppError::Server(tr!("A questo indirizzo non c'è un calendario iCal")));
        }
        Ok(Arc::new(r.text))
    }
    pub(super) async fn events_of(
        &self,
        c: &Calendar,
        f: &CalendarSource,
        from: i64,
        to: i64,
        tz: chrono_tz::Tz,
    ) -> Outcome<Vec<Entry>> {
        let item = |href: &str, etag: Option<String>, e: Event| Entry {
            calendar_id: c.id.clone(),
            href: href.into(),
            etag,
            editable: c.writes,
            event: e,
        };
        let u = self.address(&c.url)?;
        if f.kind == "ics" {
            let ready = self.subscriber_cache().get(&c.id).filter(|x| x.0.elapsed() < FRESH).map(|x| x.1.clone());
            let t = match ready {
                Some(t) => t,
                None => {
                    let t = self.download(&u).await?;
                    let mut m = self.subscriber_cache();
                    m.retain(|_, x| x.0.elapsed() < FRESH);
                    m.insert(c.id.clone(), (Instant::now(), t.clone()));
                    t
                }
            };
            return Ok(expand(t, from, to, tz).await?.into_iter().map(|e| item("", None, e)).collect());
        }
        let z =
            |s: i64| chrono::DateTime::from_timestamp(s, 0).unwrap_or_default().format("%Y%m%dT%H%M%SZ").to_string();
        // One extra day on each side: all-day events have no time zone.
        let body = format!(
            r#"<?xml version="1.0" encoding="utf-8"?><c:calendar-query xmlns:d="DAV:" xmlns:c="{CAL}"><d:prop><d:getetag/><c:calendar-data/></d:prop><c:filter><c:comp-filter name="VCALENDAR"><c:comp-filter name="VEVENT"><c:time-range start="{}" end="{}"/></c:comp-filter></c:comp-filter></c:filter></c:calendar-query>"#,
            z(from - 86_400),
            z(to + 86_400)
        );
        let r = self
            .ask(
                "REPORT",
                &u,
                Some(&self.sign_in(f).await?),
                &[("depth", "1"), ("content-type", "application/xml; charset=utf-8")],
                Some(body),
            )
            .await?;
        if r.state != 207 {
            return Err(google_refusal(&r).filter(|_| f.kind == "google").unwrap_or_else(|| {
                AppError::Server(tr!("il calendario ha risposto con un errore ({0})", r.state.as_u16()))
            }));
        }
        let matches: Vec<(String, Option<String>, String)> = {
            let d = xml(&r.text)?;
            responses(&d)
                .into_iter()
                .filter_map(|(href, p)| {
                    let t = |ns: &str, n: &str| {
                        p.iter()
                            .find(|x| x.has_tag_name((ns, n)))
                            .map(|x| x.children().filter_map(|c| c.text()).collect::<String>())
                    };
                    Some((
                        r.url.join(&href).ok()?.path().to_string(),
                        t(DAV, "getetag"),
                        t(CAL, "calendar-data").filter(|t| !t.is_empty())?,
                    ))
                })
                .collect()
        };
        let mut out = vec![];
        let raw = crate::language::spawn_blocking(move || {
            matches.into_iter().map(|(h, e, t)| (h, e, ical::expand(&t, from, to, tz))).collect::<Vec<_>>()
        })
        .await
        .map_err(|_| AppError::Server(tr!("un evento non si riesce a leggere")))?;
        for (h, etag, e) in raw {
            match e {
                Ok(l) => out.extend(l.into_iter().map(|x| item(&h, etag.clone(), x))),
                Err(e) => tracing::debug!(error = %e, "evento saltato"),
            }
        }
        Ok(out)
    }
    /// The events of all calendars (or one). If one doesn't answer the others are shown all the same.
    pub(super) fn ready_periods(&self) -> std::sync::MutexGuard<'_, HashMap<String, Ready>> {
        self.prepared.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Which calendars are shown is part of the name: turning one off or removing it leaves the old copy unused.
    pub(super) fn key(&self, user: &str, from: i64, to: i64, tz: &str) -> Outcome<String> {
        let c: Vec<String> = self.db.calendars(user)?.into_iter().filter(|c| c.0.visible).map(|c| c.0.id).collect();
        Ok(format!("{user}\0{from}\0{to}\0{tz}\0{}", c.join(",")))
    }
    /// What is already known of a period, without waiting for anyone: whoever gets it asks again for the current one.
    pub fn ready_events(&self, user: &str, from: i64, to: i64, tz: &str) -> Outcome<Option<Value>> {
        let k = self.key(user, from, to, tz)?;
        Ok(self.ready_periods().get_mut(&k).map(|p| {
            p.asked = Instant::now();
            let mut v = p.data.clone();
            v["stale"] = true.into();
            v
        }))
    }
    /// As `events`, and keeps them for next time. Not if a calendar didn't answer.
    pub async fn kept_events(&self, user: &str, from: i64, to: i64, tz: &str) -> Outcome<Value> {
        let k = self.key(user, from, to, tz)?;
        let v = self.events(user, None, from, to, tz).await?;
        if v["errors"].as_array().is_some_and(|e| e.is_empty()) {
            let mut p = self.ready_periods();
            let now = Instant::now();
            p.insert(k, Ready { user: user.into(), from, to, tz: tz.into(), done: now, asked: now, data: v.clone() });
            while p.values().filter(|x| x.user == user).count() > MAX_PERIODS {
                let Some(oldest) =
                    p.iter().filter(|(_, x)| x.user == user).min_by_key(|(_, x)| x.asked).map(|(k, _)| k.clone())
                else {
                    break;
                };
                p.remove(&oldest);
            }
        }
        Ok(v)
    }
    /// Refreshes the periods this user looks at, one at a time.
    pub async fn go_over(&self, user: &str) {
        let l: Vec<(String, i64, i64, String)> = {
            let mut p = self.ready_periods();
            p.retain(|_, x| x.asked.elapsed() < LEFT);
            p.iter()
                .filter(|(_, x)| x.user == user && x.done.elapsed() >= REFRESH_AFTER)
                .map(|(k, x)| (k.clone(), x.from, x.to, x.tz.clone()))
                .collect()
        };
        for (k, from, to, tz) in l {
            // Calendars changed meanwhile: that copy can't be asked for any more.
            if self.key(user, from, to, &tz).ok().as_ref() != Some(&k) {
                self.ready_periods().remove(&k);
                continue;
            }
            match self.events(user, None, from, to, &tz).await {
                Ok(v) if v["errors"].as_array().is_some_and(|e| e.is_empty()) => {
                    if let Some(p) = self.ready_periods().get_mut(&k) {
                        p.data = v;
                        p.done = Instant::now()
                    }
                }
                Ok(_) => tracing::info!("calendario non preparato: non risponde"),
                Err(e) => tracing::info!(error = %e, "calendario non preparato"),
            }
        }
    }
    pub async fn events(&self, user: &str, only: Option<&str>, from: i64, to: i64, tz: &str) -> Outcome<Value> {
        if to <= from || to - from > 400 * 86_400 {
            return no(&tr!("Il periodo può essere al massimo di un anno"));
        }
        let tz = ical::zone(tz)?;
        let l: Vec<_> =
            self.db.calendars(user)?.into_iter().filter(|c| only.map_or(c.0.visible, |s| s == c.0.id)).collect();
        if only.is_some() && l.is_empty() {
            return Err(AppError::Missing(tr!("Calendario non trovato")));
        }
        let outcomes = futures::future::join_all(l.iter().map(|(c, f)| async move {
            tokio::time::timeout(Duration::from_secs(25), self.events_of(c, f, from, to, tz))
                .await
                .unwrap_or_else(|_| Err(AppError::Time(tr!("il calendario impiega troppo a rispondere"))))
        }))
        .await;
        let (mut events, mut errors) = (vec![], vec![]);
        for ((c, _), e) in l.iter().zip(outcomes) {
            match e { Ok(x) => events.extend(x), Err(e) => errors.push(json!({
                "calendarId": c.id,
                "name": c.name,
                "error": if let AppError::Internal(m) = &e { tracing::error!(error = %m, "calendario"); tr!("errore interno") } else { e.to_string() },
            })) }
        }
        events.sort_by(|x, y| x.event.start.cmp(&y.event.start));
        Ok(json!({"events": events, "errors": errors}))
    }
    pub fn moved(&self, user: &str) {
        self.moved_users.lock().unwrap_or_else(|e| e.into_inner()).insert(user.into());
    }
    pub fn moved_users(&self) -> HashSet<String> {
        std::mem::take(&mut *self.moved_users.lock().unwrap_or_else(|e| e.into_inner()))
    }
    /// Everything with these words, from a year ago to a year from now. Of a series only the next time, or the last one.
    pub async fn search(&self, user: &str, q: &str, tz: &str) -> Outcome<Value> {
        const YEAR: i64 = 366 * 86_400;
        let words: Vec<String> = fold_accents(q).split_whitespace().take(10).map(String::from).collect();
        if words.is_empty() {
            return Ok(json!({"events": [], "errors": []}));
        }
        let now = crate::types::right_now() / 1000;
        let (p, f) =
            tokio::join!(self.events(user, None, now - YEAR, now, tz), self.events(user, None, now, now + YEAR, tz));
        let (p, mut f) = (p?, f?);
        let text = |e: &Value| {
            fold_accents(
                &["title", "location", "description"]
                    .iter()
                    .filter_map(|k| e[*k].as_str().map(String::from))
                    .chain(e["guests"].as_array().into_iter().flatten().flat_map(|g| {
                        [g["name"].as_str().unwrap_or("").to_string(), g["address"].as_str().unwrap_or("").to_string()]
                    }))
                    .collect::<Vec<_>>()
                    .join(" "),
            )
        };
        let mut seen = HashSet::new();
        let mut take = |l: Vec<Value>| {
            l.into_iter()
                .filter(|e| {
                    let t = text(e);
                    words.iter().all(|p| t.contains(p))
                })
                .filter(|e| {
                    seen.insert(if e["recurring"] == true {
                        format!("{}", e["uid"])
                    } else {
                        format!("{} {}", e["uid"], e["start"])
                    })
                })
                .take(100)
                .collect::<Vec<_>>()
        };
        let list = |v: &Value| v["events"].as_array().cloned().unwrap_or_default();
        let after = take(list(&f));
        let mut entries = take(list(&p).into_iter().rev().collect());
        entries.reverse();
        entries.extend(after);
        Ok(json!({"events": entries, "errors": f["errors"].take()}))
    }
}
/// Without accents or capitals, for searching.
pub(super) fn fold_accents(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    s.nfd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)).collect::<String>().to_lowercase()
}
pub(super) async fn expand(t: Arc<String>, from: i64, to: i64, tz: chrono_tz::Tz) -> Outcome<Vec<Event>> {
    crate::language::spawn_blocking(move || ical::expand(&t, from, to, tz))
        .await
        .map_err(|_| AppError::Server(tr!("il calendario non si riesce a leggere")))?
}
