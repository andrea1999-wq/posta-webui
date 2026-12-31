//! Connected calendars and where they come from.
use super::*;

impl Database {
    pub(super) fn close_cal(&self, user: &str, id: &str, kind: &str, v: &str) -> Vec<u8> {
        crypto::encrypt(&self.keys.credentials, v.as_bytes(), &format!("calendario:{user}:{id}:{kind}"))
    }
    pub(super) fn open_cal(&self, user: &str, id: &str, kind: &str, v: &[u8]) -> Outcome<String> {
        Ok(String::from_utf8_lossy(&crypto::decrypt(
            &self.keys.credentials,
            v,
            &format!("calendario:{user}:{id}:{kind}"),
        )?)
        .into_owned())
    }
    pub fn sources(&self, user: &str) -> Outcome<Vec<CalendarSource>> {
        self.listing("SELECT id, kind, name, url, username, password FROM calendar_sources WHERE user_id = ? ORDER BY created_at", [user], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get::<_, Vec<u8>>(3)?,
                r.get(4)?,
                r.get::<_, Vec<u8>>(5)?,
            ))
        })?
        .into_iter()
        .map(|(id, kind, name, u, n, p)| {
            Ok(CalendarSource {
                url: self.open_cal(user, &id, "url", &u)?,
                password: self.open_cal(user, &id, "password", &p)?,
                id,
                kind,
                name,
                user: n,
            })
        })
        .collect()
    }
    pub fn source(&self, user: &str, id: &str) -> Outcome<CalendarSource> {
        self.sources(user)?
            .into_iter()
            .find(|f| f.id == id)
            .ok_or_else(|| AppError::Missing(tr!("Calendario non trovato")))
    }
    pub fn calendars(&self, user: &str) -> Outcome<Vec<(Calendar, CalendarSource)>> {
        let sources = self.sources(user)?;
        let l = self.listing("SELECT c.id, c.source_id, c.url, c.name, c.color, c.visible, c.writable FROM calendars c JOIN calendar_sources s ON s.id = c.source_id WHERE s.user_id = ? ORDER BY s.created_at, c.position", [user], |r| {
            Ok((
                Calendar {
                    id: r.get(0)?,
                    source: r.get(1)?,
                    url: String::new(),
                    name: r.get(3)?,
                    color: r.get(4)?,
                    visible: r.get(5)?,
                    writes: r.get(6)?,
                },
                r.get::<_, Vec<u8>>(2)?,
            ))
        })?;
        l.into_iter()
            .filter_map(|(c, u)| {
                let f = sources.iter().find(|f| f.id == c.source)?.clone();
                Some(self.open_cal(user, &c.id, "url", &u).map(|url| (Calendar { url, ..c }, f)))
            })
            .collect()
    }
    pub(super) fn add_calendars(
        &self,
        t: &rusqlite::Transaction,
        user: &str,
        source: &str,
        l: &[Calendar],
        from: usize,
    ) -> Outcome<()> {
        for (i, c) in l.iter().enumerate() {
            let id = crypto::new_id();
            t.run(
                "INSERT INTO calendars (id, source_id, url, name, color, visible, writable, position) VALUES (?,?,?,?,?,?,?,?)",
                params![
                    id,
                    source,
                    self.close_cal(user, &id, "url", &c.url),
                    c.name,
                    c.color,
                    c.visible,
                    c.writes,
                    (from + i) as i64
                ],
            )?;
        }
        Ok(())
    }
    pub fn save_source(&self, user: &str, f: &CalendarSource, l: &[Calendar]) -> Outcome<()> {
        let id = crypto::new_id();
        let mut db = self.db();
        let t = db.transaction()?;
        t.run(
            "INSERT INTO calendar_sources (id, user_id, kind, name, url, username, password, created_at) VALUES (?,?,?,?,?,?,?,?)",
            params![
                id,
                user,
                f.kind,
                f.name,
                self.close_cal(user, &id, "url", &f.url),
                f.user,
                self.close_cal(user, &id, "password", &f.password),
                right_now()
            ],
        )?;
        self.add_calendars(&t, user, &id, l, 0)?;
        Ok(t.commit()?)
    }
    /// A new sign-in to a service already connected.
    pub fn change_source_password(&self, user: &str, id: &str, password: &str) -> Outcome<()> {
        self.execute(
            "UPDATE calendar_sources SET password = ? WHERE id = ? AND user_id = ?",
            params![self.close_cal(user, id, "password", password), id, user],
        )?;
        Ok(())
    }
    /// Aligns the list with the service's, keeping names and colours chosen here.
    pub fn update_source(&self, user: &str, id: &str, l: &[Calendar]) -> Outcome<()> {
        let mine: Vec<Calendar> = self.calendars(user)?.into_iter().map(|c| c.0).filter(|c| c.source == id).collect();
        let fresh: Vec<Calendar> = l.iter().filter(|c| !mine.iter().any(|m| m.url == c.url)).cloned().collect();
        let mut db = self.db();
        let t = db.transaction()?;
        for m in &mine {
            match l.iter().find(|c| c.url == m.url) {
                Some(c) => t.run("UPDATE calendars SET writable = ? WHERE id = ?", params![c.writes, m.id])?,
                None => t.run("DELETE FROM calendars WHERE id = ?", [&m.id])?,
            };
        }
        self.add_calendars(&t, user, id, &fresh, mine.len())?;
        Ok(t.commit()?)
    }
    pub fn delete_source(&self, user: &str, id: &str) -> Outcome<bool> {
        Ok(self.execute("DELETE FROM calendar_sources WHERE user_id = ? AND id = ?", [user, id])? > 0)
    }
    pub fn change_calendar(&self, user: &str, id: &str, name: &str, color: &str, visible: bool) -> Outcome<bool> {
        Ok(self.execute("UPDATE calendars SET name = ?, color = ?, visible = ? WHERE id = ? AND source_id IN (SELECT id FROM calendar_sources WHERE user_id = ?)", params![name, color, visible, id, user])?
            > 0)
    }

    // ---- notices and invitations -----------------------------------------------------------------------

    /// The time zone of the last place where they looked at the calendar: all-day events and notices follow it.
    pub fn mark_zone(&self, user: &str, tz: &str) -> Outcome<()> {
        crate::calendar::zone(tz)?;
        self.execute("UPDATE users SET tz = ?2 WHERE id = ?1 AND tz <> ?2", [user, tz]).map(drop)
    }
    pub fn zone_of(&self, user: &str) -> Outcome<chrono_tz::Tz> {
        let s: String = self.db().one("SELECT tz FROM users WHERE id = ?", [user], |r| r.get(0))?;
        Ok(s.parse().unwrap_or(chrono_tz::Europe::Rome))
    }
    pub fn with_calendars(&self) -> Outcome<Vec<String>> {
        self.listing("SELECT DISTINCT user_id FROM calendar_sources", [], |r| r.get(0))
    }
    /// Up to when the notices were given: after a restart they aren't repeated.
    pub fn last_reminder(&self) -> Outcome<i64> {
        let s: Option<String> =
            self.db().one("SELECT value FROM server_settings WHERE name = 'reminders'", [], |r| r.get(0)).optional()?;
        Ok(s.and_then(|s| s.parse().ok()).unwrap_or(0))
    }
    pub fn mark_reminder(&self, t: i64) -> Outcome<()> {
        self.execute(
            "INSERT INTO server_settings VALUES ('reminders', ?1) ON CONFLICT(name) DO UPDATE SET value = ?1",
            [t.to_string()],
        )
        .map(drop)
    }
    /// Of an invitation only a fingerprint is kept: which event it was can't be told from here.
    pub fn mark_invite_reply(&self, user: &str, uid: &str, how: &str) -> Outcome<()> {
        self.execute(
            "INSERT INTO invite_answers VALUES (?1, ?2, ?3, ?4) ON CONFLICT(user_id, event) DO UPDATE SET answer = ?3, at = ?4",
            params![user, event_fingerprint(uid), how, right_now()],
        )?;
        self.execute("DELETE FROM invite_answers WHERE at < ?", [right_now() - 400 * 86_400_000]).map(drop)
    }
    pub fn given_reply(&self, user: &str, uid: &str) -> Outcome<Option<String>> {
        Ok(self
            .db()
            .one(
                "SELECT answer FROM invite_answers WHERE user_id = ? AND event = ?",
                [user, &event_fingerprint(uid)],
                |r| r.get(0),
            )
            .optional()?)
    }
}
pub fn event_fingerprint(uid: &str) -> String {
    crypto::sha256_hex(uid.as_bytes())[..32].into()
}
