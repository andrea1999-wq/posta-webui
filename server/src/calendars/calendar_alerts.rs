//! What each person chose about the notices of their appointments: separate from those of the mail.
use crate::calendar;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Content {
    /// Title, time and place.
    Full,
    /// Only that there is an appointment, and when.
    Minimal,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CalendarAlerts {
    pub enabled: bool,
    pub content: Content,
    /// Usual reminders of a new event, in minutes before the start.
    pub timed: Vec<i64>,
    /// The same for whole days: counted from midnight, negative means during the day itself.
    pub all_day: Vec<i64>,
    /// The usual reminders also for events written elsewhere without any.
    pub for_all: bool,
    /// Calendars that never give notice.
    pub muted: Vec<String>,
    /// How late a notice can still be useful, if the server was off at the right time.
    pub late_minutes: i64,
    /// How often the calendars are read again.
    pub refresh_minutes: i64,
}
impl Default for CalendarAlerts {
    fn default() -> Self {
        CalendarAlerts {
            enabled: true,
            content: Content::Full,
            timed: vec![30],
            all_day: vec![900],
            for_all: false,
            muted: vec![],
            late_minutes: 15,
            refresh_minutes: 10,
        }
    }
}
impl CalendarAlerts {
    pub fn valid(&self) -> bool {
        [&self.timed, &self.all_day].iter().all(|l| calendar::valid_reminders(l))
            && self.muted.len() <= 200
            && self.muted.iter().all(|c| c.len() <= 64)
            && (0..=1440).contains(&self.late_minutes)
            && (5..=120).contains(&self.refresh_minutes)
    }
    /// Minutes before the start at which to give notice of an event, as the calendars return it.
    pub fn minutes(&self, event: &Value) -> Vec<i64> {
        if !self.enabled || self.muted.iter().any(|c| event["calendarId"] == c.as_str()) {
            return vec![];
        }
        let own: Vec<i64> = event["reminders"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
        if !own.is_empty() || !self.for_all {
            return own;
        }
        if event["allDay"] == true { self.all_day.clone() } else { self.timed.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn whose_reminders() {
        let mut a = CalendarAlerts::default();
        let own = json!({"calendarId": "c", "allDay": false, "reminders": [10]});
        let none = json!({"calendarId": "c", "allDay": false, "reminders": []});
        let day = json!({"calendarId": "c", "allDay": true, "reminders": []});
        assert_eq!((a.minutes(&own), a.minutes(&none)), (vec![10], vec![]));
        a.for_all = true;
        assert_eq!((a.minutes(&own), a.minutes(&none), a.minutes(&day)), (vec![10], vec![30], vec![900]));
        a.muted = vec!["c".into()];
        assert!(a.minutes(&own).is_empty(), "a muted calendar says nothing");
        a = CalendarAlerts { enabled: false, ..Default::default() };
        assert!(a.minutes(&own).is_empty());
    }
    #[test]
    fn limits() {
        let d = CalendarAlerts::default;
        assert!(d().valid());
        for x in [
            CalendarAlerts { timed: vec![50_000], ..d() },
            CalendarAlerts { all_day: vec![1, 2, 3, 4, 5, 6], ..d() },
            CalendarAlerts { late_minutes: -1, ..d() },
            CalendarAlerts { refresh_minutes: 1, ..d() },
        ] {
            assert!(!x.valid(), "{x:?}")
        }
        assert_eq!(serde_json::from_str::<CalendarAlerts>("{}").unwrap(), d());
    }
}
