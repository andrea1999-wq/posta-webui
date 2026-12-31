//! The notices before an event starts. When and which ones is decided in the preferences (`alerts.rs`).
//! Browsers get them, and the apps that say they can show them (`appointments=1` in `/api/notifications`).
use super::*;
use crate::calendar_alerts::{CalendarAlerts, Content};

const MINUTE: i64 = 60_000;
const DAY: i64 = 86_400;
/// The furthest notice is four weeks before, plus the time until the next reading.
const AHEAD: i64 = 29 * DAY;
/// Even with no delay allowed: the round doesn't pass exactly on the minute.
const MIN_LATE: i64 = 2 * MINUTE;
/// How often we look whether a notice is due.
const TICK: Duration = Duration::from_secs(20);

/// A notice to give: at what time (`at`, milliseconds) and what it says.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Notice {
    at: i64,
    minutes: i64,
    key: String,
    title: String,
    text: String,
    day: String,
    join: Option<String>,
}
/// What is known of a person's coming days, and what was already said.
#[derive(Default)]
struct Agenda {
    read: Option<Instant>,
    notices: Vec<Notice>,
    said: HashSet<(String, i64)>,
}

/// The notices of a list of events, as the calendars return it.
pub(super) fn notices(events: &[Value], alerts: &CalendarAlerts, tz: chrono_tz::Tz) -> Vec<Notice> {
    let mut out = vec![];
    for e in events {
        let s = |k: &str| e[k].as_str().unwrap_or("");
        let (from, to) = (s("start"), s("end"));
        let begins = if e["allDay"] == true {
            from.parse::<chrono::NaiveDate>()
                .ok()
                .and_then(|d| tz.from_local_datetime(&d.and_hms_opt(0, 0, 0)?).earliest())
                .map(|x| x.timestamp_millis())
        } else {
            from_iso(from)
        };
        let (Some(begins), Some(day)) = (begins, from.get(..10)) else { continue };
        let place: String = s("location").lines().next().unwrap_or("").chars().take(120).collect();
        let text = [describe_period(from, to, tz), place]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        for minutes in alerts.minutes(e) {
            out.push(Notice {
                at: begins - minutes * MINUTE,
                minutes,
                key: event_fingerprint(&format!("{} {from}", s("uid"))),
                title: s("title").into(),
                text: text.clone(),
                day: day.into(),
                join: e["join"].as_str().map(String::from),
            });
        }
    }
    out
}
/// "in 10 minutes"; empty when it's starting.
fn time_left(minutes: i64) -> String {
    match minutes {
        m if m <= 0 => String::new(),
        1 => tr!("fra un minuto"),
        60 => tr!("fra un'ora"),
        1440 => tr!("domani"),
        m if m % 1440 == 0 => tr!("fra {0} giorni", m / 1440),
        m if m % 60 == 0 => tr!("fra {0} ore", m / 60),
        m => tr!("fra {0} minuti", m),
    }
}
/// The notification, in the language in use.
pub(super) fn notification(n: &Notice, content: Content) -> Value {
    let left = time_left(n.minutes);
    let full = content == Content::Full;
    let title = match full {
        false => tr!("Appuntamento"),
        true if n.title.is_empty() => tr!("(senza titolo)"),
        true => n.title.chars().take(200).collect(),
    };
    let body = if full {
        [left, n.text.clone()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")
    } else {
        left
    };
    json!({
        "title": title,
        "body": body,
        "tag": format!("evento:{}", n.key),
        "url": format!("/calendar?day={}", n.day),
        "event": true,
        "join": if full { n.join.clone() } else { None },
    })
}

impl Agenda {
    /// What must be said now. `since`: up to there it was already said before the last restart.
    fn due(&mut self, now: i64, since: i64, late: i64) -> Vec<Notice> {
        self.said.retain(|x| x.1 > now - 2 * late);
        let from = since.max(now - late);
        let due: Vec<Notice> = self
            .notices
            .iter()
            .filter(|n| n.at <= now && n.at > from && !self.said.contains(&(n.key.clone(), n.at)))
            .cloned()
            .collect();
        self.said.extend(due.iter().map(|n| (n.key.clone(), n.at)));
        due
    }
}

impl Hub {
    pub(crate) async fn reminder_round(self: Arc<Self>) {
        let since = self.db.last_reminder().unwrap_or(0);
        let mut agendas: HashMap<String, Agenda> = HashMap::new();
        loop {
            let users = self.db.with_calendars().unwrap_or_default();
            agendas.retain(|u, _| users.contains(u));
            self.read_agendas(&users, &mut agendas).await;
            for (user, agenda) in &mut agendas {
                let Some((_, alerts)) = self.alerts_of(user) else { continue };
                for n in agenda.due(right_now(), since, (alerts.late_minutes * MINUTE).max(MIN_LATE)) {
                    self.remind(user, &n).await;
                    let _ = self.db.mark_reminder(n.at);
                }
            }
            tokio::time::sleep(if self.cfg.fake_push.is_some() { Duration::from_secs(1) } else { TICK }).await;
        }
    }
    fn alerts_of(&self, user: &str) -> Option<(Language, CalendarAlerts)> {
        let u = self.db.user(user).ok()??;
        Some((u.language, u.preferences.calendar_alerts.unwrap_or_default()))
    }
    /// Reads again what is old or was just changed. All together: someone's slow calendar must not delay somebody else's notice.
    async fn read_agendas(&self, users: &[String], agendas: &mut HashMap<String, Agenda>) {
        let moved = self.calendars.moved_users();
        let old = |u: &String| {
            let every = self.alerts_of(u).map_or(10, |x| x.1.refresh_minutes);
            moved.contains(u)
                || agendas
                    .get(u)
                    .and_then(|a| a.read)
                    .is_none_or(|t| t.elapsed() >= Duration::from_secs(every as u64 * 60))
        };
        let read = futures::future::join_all(
            users.iter().filter(|u| old(u)).map(|u| async move { (u.clone(), self.agenda(u).await) }),
        )
        .await;
        for (user, notices) in read {
            let a = agendas.entry(user).or_default();
            a.read = Some(Instant::now());
            // A calendar that doesn't answer isn't an empty one: what was known still applies.
            if let Some(n) = notices {
                a.notices = n
            }
        }
    }
    /// The notices of the coming days. `None`: not all calendars answered.
    async fn agenda(&self, user: &str) -> Option<Vec<Notice>> {
        let (language, alerts) = self.alerts_of(user)?;
        if !alerts.enabled || !self.hears_reminders(user) {
            return Some(vec![]);
        }
        let tz = self.db.zone_of(user).ok()?;
        let now = right_now() / 1000;
        let v = self.calendars.events(user, None, now - DAY, now + AHEAD, tz.name()).await.ok()?;
        if v["errors"].as_array().is_some_and(|e| !e.is_empty()) {
            return None;
        }
        Some(language::sync_scope(language, || notices(v["events"].as_array().map_or(&[], |l| l), &alerts, tz)))
    }
    /// Also with the page open: an appointment isn't something one has already in front.
    async fn remind(&self, user: &str, n: &Notice) {
        let Some((language, alerts)) = self.alerts_of(user) else { return };
        if !alerts.enabled {
            return;
        }
        let v = language::sync_scope(language, || notification(n, alerts.content));
        self.to_apps(user, &v);
        self.to_browsers(user, &v, 3600).await;
        self.event(
            user,
            json!({"type": "reminder", "title": v["title"], "body": v["body"], "url": v["url"], "join": v["join"]}),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const TZ: chrono_tz::Tz = chrono_tz::Europe::Rome;

    fn events() -> Vec<Value> {
        vec![
            json!({
                "uid": "1",
                "calendarId": "c",
                "title": "Dentista",
                "start": "2026-12-28T14:00:00.000Z",
                "end": "2026-12-28T15:00:00.000Z",
                "allDay": false,
                "location": "Via Roma 1\nMilano",
                "reminders": [30, 1440],
                "join": null,
            }),
            json!({
                "uid": "2",
                "calendarId": "c",
                "title": "Festa",
                "start": "2027-01-06",
                "end": "2027-01-07",
                "allDay": true,
                "location": "",
                "reminders": [900],
                "join": null,
            }),
        ]
    }
    #[test]
    fn at_the_right_time() {
        let l = notices(&events(), &CalendarAlerts::default(), TZ);
        let at = |s: &str| from_iso(s).unwrap();
        assert_eq!(
            l.iter().map(|n| n.at).collect::<Vec<_>>(),
            [at("2026-12-28T13:30:00Z"), at("2026-12-27T14:00:00Z"), at("2027-01-05T08:00:00Z")]
        );
        let mut a = Agenda { notices: l, ..Default::default() };
        let half_past = at("2026-12-28T13:30:00Z");
        assert!(a.due(half_past - 1, 0, 15 * MINUTE).is_empty(), "not before");
        assert_eq!(a.due(half_past + MINUTE, 0, 15 * MINUTE).len(), 1);
        assert!(a.due(half_past + 2 * MINUTE, 0, 15 * MINUTE).is_empty(), "only once");
        a.said.clear();
        assert!(a.due(half_past + MINUTE, half_past, 15 * MINUTE).is_empty(), "already said before a restart");
        assert!(a.due(half_past + 20 * MINUTE, 0, 15 * MINUTE).is_empty(), "too late to be useful");
        assert_eq!(a.due(half_past + 20 * MINUTE, 0, 60 * MINUTE).len(), 1, "unless they chose so");
    }
    #[test]
    fn what_it_says() {
        language::sync_scope(Language::It, || {
            let l = notices(&events(), &CalendarAlerts::default(), TZ);
            let v = notification(&l[0], Content::Full);
            assert_eq!(
                (v["title"].as_str(), v["body"].as_str()),
                (Some("Dentista"), Some("fra 30 minuti · 28 dic 2026, 15:00 – 16:00 · Via Roma 1"))
            );
            assert_eq!(v["url"], "/calendar?day=2026-12-28");
            let v = notification(&l[1], Content::Minimal);
            assert_eq!(
                (v["title"].as_str(), v["body"].as_str()),
                (Some("Appuntamento"), Some("domani")),
                "nothing of the event"
            );
        });
    }
}
