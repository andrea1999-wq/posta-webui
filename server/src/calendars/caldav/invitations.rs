//! Invitations received by mail: whether they are in a calendar already, and putting or removing them.
use super::*;

/// Pauses, in milliseconds, when the service refuses because of too many changes: all together, for one .ics.
const WAITS: [u64; 4] = [1000, 2000, 4000, 8000];
/// Refusals one after the other after which the rest isn't tried.
const GIVE_UP: usize = 3;
/// What is being put in the calendar, for whom and where.
struct Keep<'a> {
    user: &'a str,
    content: Arc<String>,
    calendar: &'a str,
    tz: &'a str,
    maybe: bool,
}
#[derive(Clone, Copy)]
enum Done {
    Added,
    Updated,
    Removed,
    Nothing,
}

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
    /// One that is refused doesn't stop the others.
    pub async fn accept(&self, user: &str, content: String, calendar: &str, tz: &str, maybe: bool) -> Outcome<Value> {
        let (l, zone) = (read_invites(content.clone(), tz).await?, ical::zone(tz)?);
        let (matches, everyone) = self.find_invites(user, &l, zone).await?;
        // Adding without knowing could make a second copy.
        if !everyone {
            return Err(AppError::Server(tr!("un calendario non risponde: riprova fra poco")));
        }
        let keep = Keep { user, content: Arc::new(content), calendar, tz, maybe };
        let (mut done, mut refused, mut in_a_row) = ([0; 4], None, 0);
        let mut waits = WAITS.iter();
        for i in &l {
            let found = matches.get(&i.event.uid).map(|(x, _)| x);
            let outcome = loop {
                match self.keep_one(&keep, i, found).await {
                    // Too many changes close together: the service wants a pause, then goes on.
                    Err(AppError::Code(403 | 429, _)) if waits.len() > 0 => {
                        tokio::time::sleep(Duration::from_millis(*waits.next().unwrap_or(&0))).await
                    }
                    r => break r,
                }
            };
            match outcome {
                Ok(d) => {
                    done[d as usize] += 1;
                    in_a_row = 0
                }
                Err(e) => {
                    refused.get_or_insert(e);
                    in_a_row += 1;
                    if in_a_row == GIVE_UP {
                        break;
                    }
                }
            }
        }
        let [added, updated, removed, nothing] = done;
        if added + updated + removed > 0 {
            self.moved(user)
        }
        let Some(e) = refused else {
            return Ok(json!({"added": added, "updated": updated, "removed": removed}));
        };
        let went = added + updated + removed + nothing;
        if went == 0 {
            return Err(e);
        }
        Err(AppError::Server(tr!(
            "{0} eventi su {1} sono a posto, gli altri no: {2}. Se riprovi si aggiungono solo quelli che mancano.",
            went,
            l.len(),
            e
        )))
    }
    async fn keep_one(&self, k: &Keep<'_>, i: &ical::ReceivedInvite, found: Option<&Entry>) -> Outcome<Done> {
        let uid = &i.event.uid;
        let prepare = |before: Option<String>| {
            let (c, u, z, maybe) = (k.content.clone(), uid.to_string(), k.tz.to_string(), k.maybe);
            async move {
                crate::language::spawn_blocking(move || {
                    let after = ical::accept(&c, &u, before.as_deref(), &z, maybe)?;
                    let same = matches!((&before, &after), (Some(b), Some(a)) if ical::same_content(b, a));
                    Ok::<_, AppError>((after, same))
                })
                .await
                .map_err(|_| AppError::Server(tr!("un evento non si riesce a leggere")))?
            }
        };
        let Some(x) = found else {
            // Someone's answer to an event that isn't there.
            if i.reply.is_some() {
                return Ok(Done::Nothing);
            }
            let (Some(t), _) = prepare(None).await? else { return Ok(Done::Nothing) };
            let (_, f, mut u) = self.writable(k.user, k.calendar)?;
            u.path_segments_mut()
                .map_err(|_| AppError::Data(tr!("Evento non valido")))?
                .pop_if_empty()
                .push(&ical::file_name(uid));
            self.put(&f, &u, if f.kind == "google" { &[] } else { &NEW }, Some(t)).await?;
            return Ok(Done::Added);
        };
        let (_, f, base) = self.writable(k.user, &x.calendar_id)?;
        let u = self.address_inside(&base, &x.href)?;
        let (t, e) = self.read(&f, &u, None).await?;
        // Someone's answer: it's only written next to their name, and only if they were invited.
        if let Some(who) = &i.reply {
            let Some(t) = ical::mark_reply(&t, who)? else { return Ok(Done::Nothing) };
            self.put(&f, &u, &[("if-match", &e)], Some(t)).await?;
            return Ok(Done::Updated);
        }
        match prepare(Some(t)).await? {
            // Already as it should be: nothing to write.
            (Some(_), true) => Ok(Done::Updated),
            (Some(t), _) => {
                self.put(&f, &u, &[("if-match", &e)], Some(t)).await?;
                Ok(Done::Updated)
            }
            // Whoever cancelled already knows: no answer to them.
            (None, _) => {
                self.put(&f, &u, &[("if-match", &e), ("schedule-reply", "F")], None).await?;
                Ok(Done::Removed)
            }
        }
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
        .map_err(|_| AppError::Data(tr!("In questo file non c'è un appuntamento")))?
}
