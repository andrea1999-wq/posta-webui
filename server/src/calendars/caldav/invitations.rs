//! Invitations received by mail: whether they are in a calendar already, and putting or removing them.
use super::*;

impl Calendars {
    /// Where the events of an .ics already are, in the calendars that can be changed. Looked for by time, not by
    /// identifier: not every service knows how to search that way. The second value: whether all of them answered.
    pub(super) async fn find_invites(
        &self,
        user: &str,
        l: &[ical::ReceivedInvite],
        tz: chrono_tz::Tz,
    ) -> Outcome<(HashMap<String, (Entry, String)>, bool)> {
        const DAY: i64 = 86_400;
        let now = crate::types::right_now() / 1000;
        let starts: Vec<i64> = l
            .iter()
            .filter_map(|i| {
                crate::types::from_iso(&if i.event.all_day {
                    format!("{}T00:00:00Z", i.event.start)
                } else {
                    i.event.start.clone()
                })
            })
            .map(|t| t / 1000)
            .chain([now])
            .collect();
        let from = (starts.iter().min().unwrap_or(&now) - 60 * DAY).max(now - 800 * DAY);
        let a = (starts.iter().max().unwrap_or(&now) + 370 * DAY).min(now + 1100 * DAY);
        let calendars: Vec<_> =
            self.db.calendars(user)?.into_iter().filter(|(c, f)| c.writes && f.kind != "ics").collect();
        let outcomes = futures::future::join_all(
            calendars
                .iter()
                .map(|(c, f)| tokio::time::timeout(Duration::from_secs(25), self.events_of(c, f, from, a, tz))),
        )
        .await;
        let (mut matches, mut everyone) = (HashMap::new(), true);
        for ((c, _), e) in calendars.iter().zip(outcomes) {
            match e {
                Ok(Ok(v)) => {
                    for x in v {
                        if l.iter().any(|i| i.event.uid == x.event.uid) {
                            // Of a series the first time, unless it's one changed by hand.
                            let better = matches.get(&x.event.uid).is_none_or(|(y, _): &(Entry, String)| {
                                y.calendar_id == x.calendar_id
                                    && y.event.recurrence_id.is_some()
                                    && x.event.recurrence_id.is_none()
                            });
                            if better {
                                matches.insert(x.event.uid.clone(), (x, c.name.clone()));
                            }
                        }
                    }
                }
                _ => everyone = false,
            }
        }
        Ok((matches, everyone))
    }
    /// What an .ics received by mail contains; with `search` also whether it's already in a calendar.
    pub async fn invites(&self, user: &str, content: String, tz: &str, search: bool) -> Outcome<Value> {
        let (l, zone) = (read_invites(content, tz).await?, ical::zone(tz)?);
        let (matches, everyone) = if search { self.find_invites(user, &l, zone).await? } else { Default::default() };
        let own_addresses: HashSet<String> =
            self.db.mailboxes(user)?.into_iter().map(|c| c.email.to_lowercase()).collect();
        Ok(json!({"checked": search && everyone, "events": l.iter().map(|i| {
            let mut v = json!(i);
            // One's own invitation, seen among the sent ones: there's nobody to answer.
            if i.event.organizer.as_ref().is_some_and(|o| own_addresses.contains(&o.to_lowercase())) { v["asks"] = json!(false) }
            v["answer"] = json!(self.db.given_reply(user, &i.event.uid).unwrap_or_default().unwrap_or_default());
            v["saved"] = matches.get(&i.event.uid).map_or(Value::Null, |(x, name)| {
                let (s, n) = (&x.event, &i.event);
                if let Some(r) = &i.reply { return json!({
                    "calendarId": x.calendar_id,
                    "calendar": name,
                    "start": s.start,
                    "end": s.end,
                    "allDay": s.all_day,
                    "same": !s.guests.iter().any(|g| g.address == r.address && g.state != r.state),
                }) }
                // Of a series we may be looking at another occurrence: only the time of day would say little, so it isn't compared.
                let is_equal = s.title == n.title && s.location == n.location && s.all_day == n.all_day && (n.recurring || s.recurring || s.start == n.start && s.end == n.end);
                json!({
                    "calendarId": x.calendar_id,
                    "calendar": name,
                    "start": s.start,
                    "end": s.end,
                    "allDay": s.all_day,
                    "same": is_equal,
                })
            });
            v
        }).collect::<Vec<_>>()}))
    }
    /// Puts the events of the .ics in the calendar. Those already in one are updated there; cancelled ones go away.
    pub async fn accept(&self, user: &str, content: String, calendar: &str, tz: &str, maybe: bool) -> Outcome<Value> {
        let (l, zone) = (read_invites(content.clone(), tz).await?, ical::zone(tz)?);
        let (matches, everyone) = self.find_invites(user, &l, zone).await?;
        // Adding without knowing could make a second copy.
        if !everyone {
            return Err(AppError::Server(tr!("un calendario non risponde: riprova fra poco")));
        }
        let content = Arc::new(content);
        let prepare = |uid: &str, before: Option<String>| {
            let (c, u, z) = (content.clone(), uid.to_string(), tz.to_string());
            async move {
                crate::language::spawn_blocking(move || ical::accept(&c, &u, before.as_deref(), &z, maybe))
                    .await
                    .map_err(|_| AppError::Server(tr!("un evento non si riesce a leggere")))?
            }
        };
        let (mut added, mut updated, mut removed) = (0, 0, 0);
        for i in &l {
            let uid = &i.event.uid;
            // Someone's answer: it's only written next to their name, and only if they were invited.
            if let Some(who) = &i.reply {
                let Some((x, _)) = matches.get(uid) else { continue };
                let (_, f, base) = self.writable(user, &x.calendar_id)?;
                let u = self.address_inside(&base, &x.href)?;
                let (t, e) = self.read(&f, &u, None).await?;
                if let Some(t) = ical::mark_reply(&t, who)? {
                    self.put(&f, &u, &[("if-match", &e)], Some(t)).await?;
                    updated += 1
                }
                continue;
            }
            if let Some((x, _)) = matches.get(uid) {
                let (_, f, base) = self.writable(user, &x.calendar_id)?;
                let u = self.address_inside(&base, &x.href)?;
                let (t, e) = self.read(&f, &u, None).await?;
                match prepare(uid, Some(t)).await? {
                    Some(t) => {
                        self.put(&f, &u, &[("if-match", &e)], Some(t)).await?;
                        updated += 1
                    }
                    // Whoever cancelled already knows: no answer to them.
                    None => {
                        self.put(&f, &u, &[("if-match", &e), ("schedule-reply", "F")], None).await?;
                        removed += 1
                    }
                }
                continue;
            }
            let Some(t) = prepare(uid, None).await? else { continue };
            let (_, f, mut u) = self.writable(user, calendar)?;
            u.path_segments_mut()
                .map_err(|_| AppError::Data(tr!("Evento non valido")))?
                .pop_if_empty()
                .push(&ical::file_name(uid));
            self.put(&f, &u, if f.kind == "google" { &[] } else { &NEW }, Some(t)).await?;
            added += 1;
        }
        self.moved(user);
        Ok(json!({"added": added, "updated": updated, "removed": removed}))
    }
    /// They won't go: if it was in a calendar it goes away.
    pub async fn decline(&self, user: &str, content: String, tz: &str) -> Outcome<Value> {
        let l = read_invites(content, tz).await?;
        let (matches, everyone) = self.find_invites(user, &l, ical::zone(tz)?).await?;
        if !everyone {
            return Err(AppError::Server(tr!("un calendario non risponde: riprova fra poco")));
        }
        for (x, _) in matches.values() {
            let (_, f, base) = self.writable(user, &x.calendar_id)?;
            let u = self.address_inside(&base, &x.href)?;
            let (_, e) = self.read(&f, &u, None).await?;
            // The answer is sent by us, not by the calendar service.
            self.put(&f, &u, &[("if-match", &e), ("schedule-reply", "F")], None).await?;
        }
        self.moved(user);
        Ok(json!({"added": 0, "updated": 0, "removed": matches.len()}))
    }
}
pub(super) async fn read_invites(content: String, tz: &str) -> Outcome<Vec<ical::ReceivedInvite>> {
    let tz = tz.to_string();
    crate::language::spawn_blocking(move || ical::invites(&content, &tz))
        .await
        .map_err(|_| AppError::Data(tr!("In questo allegato non c'è un appuntamento")))?
}
