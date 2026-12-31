//! Creating, changing and removing an event, and telling its guests by mail (iMIP).
use super::*;

impl Hub {
    /// Who invites whom. Google writes to the guests by itself, from the calendar's own address.
    fn invite(&self, user: &str, calendar: &str, n: &New) -> Outcome<Option<Invite>> {
        let Some(l) = &n.guests else { return Ok(None) };
        let mut a = compose::recipients(&l.join(", "))?;
        let (_, f) = self
            .db
            .calendars(user)?
            .into_iter()
            .find(|c| c.0.id == calendar)
            .ok_or_else(|| AppError::Missing(tr!("Calendario non trovato")))?;
        let from = if f.kind == "google" {
            MailAddress { name: String::new(), address: f.user.clone() }
        } else {
            let mailboxes = self.db.mailboxes(user)?;
            let c = n
                .from
                .as_deref()
                .filter(|x| !x.is_empty())
                .map_or_else(|| mailboxes.first(), |x| mailboxes.iter().find(|c| c.id == x));
            match c {
                Some(c) => MailAddress { name: c.display_name.clone(), address: c.email.clone() },
                None if a.is_empty() => return Ok(None),
                None => return Err(AppError::Data(tr!("Per invitare qualcuno collega prima una casella"))),
            }
        };
        let mut seen: HashSet<String> = [from.address.to_lowercase()].into();
        a.retain(|x| seen.insert(x.address.to_lowercase()));
        Ok(Some(Invite { from, a, our_own: f.kind != "google" }))
    }
    pub async fn create_event(&self, user: &str, calendar: &str, mut n: New) -> Outcome<String> {
        n.invite = self.invite(user, calendar, &n)?;
        let (uid, t) = self.calendars.create(user, calendar, &n).await?;
        self.notify_guests(user, None, Some(&t))?;
        Ok(uid)
    }
    pub async fn change_event(&self, user: &str, q: &caldav::EventRef, mut n: New) -> Outcome<()> {
        n.invite = self.invite(user, &q.calendar_id, &n)?;
        let own_addresses: Vec<String> = self.db.mailboxes(user)?.into_iter().map(|c| c.email.to_lowercase()).collect();
        let (before, after) = self.calendars.modify(user, q, &n, &own_addresses).await?;
        self.notify_guests(user, Some(&before), Some(&after))
    }
    pub async fn remove_event(&self, user: &str, q: &caldav::EventRef, one: bool, tz: &str) -> Outcome<()> {
        let (before, after) = self.calendars.delete(user, q, one, tz).await?;
        self.notify_guests(user, Some(&before), after.as_deref())
    }
    /// Writes to the guests what changed for them. Only for events Posta itself sent the invitations of.
    fn notify_guests(&self, user: &str, before: Option<&str>, after: Option<&str>) -> Outcome<()> {
        let read = |t: Option<&str>| t.map(calendar::our_guests).transpose().map(Option::flatten);
        let (old, fresh) = (read(before)?, read(after)?);
        let Some(from) = fresh.as_ref().or(old.as_ref()).map(|x| x.0.clone()) else { return Ok(()) };
        // Someone else's event, or the mailbox is no longer connected: there's nobody to write as.
        let Some(mailbox) = self.db.mailboxes(user)?.into_iter().find(|c| c.email.eq_ignore_ascii_case(&from)) else {
            return Ok(());
        };
        let (old, fresh) = (old.map(|x| x.1).unwrap_or_default(), fresh.map(|x| x.1).unwrap_or_default());
        let removed: Vec<&String> = old.iter().filter(|x| !fresh.contains(x)).collect();
        if let (false, Some(p)) = (removed.is_empty(), before) {
            self.write_invite(user, &mailbox, &removed, &calendar::by_invite(p, true)?, true, false)?
        }
        let Some(d) = after.filter(|_| !fresh.is_empty()) else { return Ok(()) };
        let now = calendar::by_invite(d, false)?;
        // Numbers and dates of the version, and the answers, change at every save: they aren't news.
        let substance = |t: &str| {
            let (t, mut zones) = (t.replace("\r\n ", ""), false);
            let mut l: Vec<String> = t
                .lines()
                .filter(|r| {
                    if *r == "BEGIN:VTIMEZONE" {
                        zones = true
                    }
                    let yes = !zones
                        && !["SEQUENCE", "DTSTAMP", "CREATED", "LAST-MODIFIED", "ATTENDEE", "PRODID"]
                            .iter()
                            .any(|p| r.starts_with(p));
                    if *r == "END:VTIMEZONE" {
                        zones = false
                    }
                    yes
                })
                .map(String::from)
                .collect();
            // Saving moves the lines around.
            l.sort_unstable();
            l
        };
        let is_equal = before
            .map(|p| calendar::by_invite(p, false))
            .transpose()?
            .is_some_and(|p| substance(&p) == substance(&now));
        for (who, already) in [
            (fresh.iter().filter(|x| !old.contains(x)).collect::<Vec<_>>(), false),
            (fresh.iter().filter(|x| old.contains(x)).collect(), true),
        ] {
            if !who.is_empty() && !(already && is_equal) {
                self.write_invite(user, &mailbox, &who, &now, false, already)?
            }
        }
        Ok(())
    }
    fn write_invite(
        &self,
        user: &str,
        mailbox: &Account,
        a: &[&String],
        ics: &str,
        cancelled: bool,
        already: bool,
    ) -> Outcome<()> {
        let tz = self.db.zone_of(user)?;
        let Some(e) = calendar::invites(ics, tz.name())?.into_iter().next().map(|i| i.event) else { return Ok(()) };
        let subject = if cancelled {
            tr!("Annullato: {0}", e.title)
        } else if already {
            tr!("Aggiornato: {0}", e.title)
        } else {
            tr!("Invito: {0}", e.title)
        };
        let mut rows = vec![
            format!("<b>{}</b>", escape_text(&e.title)),
            escape_text(&format!("{} ({})", describe_period(&e.start, &e.end, tz), tz.name())),
        ];
        if !e.location.is_empty() {
            rows.push(escape_text(&e.location))
        }
        if let Some(j) = &e.join {
            rows.push(format!("<a href=\"{0}\">{0}</a>", escape_text(j).replace('"', "%22")))
        }
        let mut html = format!("<p>{}</p>", rows.join("<br>"));
        if !cancelled && !e.description.is_empty() {
            html += &format!("<p>{}</p>", escape_text(&e.description).replace('\n', "<br>"))
        }
        self.send_ics(
            user,
            mailbox,
            &a.iter().map(|x| x.as_str()).collect::<Vec<_>>().join(", "),
            subject,
            html,
            ics,
            if cancelled { "CANCEL" } else { "REQUEST" },
        )
    }
    /// Through the outbox: if the mail server doesn't answer it tries again, and what doesn't leave is seen there.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn send_ics(
        &self,
        user: &str,
        mailbox: &Account,
        a: &str,
        subject: String,
        html: String,
        ics: &str,
        method: &str,
    ) -> Outcome<()> {
        let b = Draft {
            account_id: mailbox.id.clone(),
            to: a.into(),
            cc: String::new(),
            bcc: String::new(),
            subject,
            html: html.clone(),
            in_reply_to: None,
            references: vec![],
            forward_from: None,
            replace_draft: None,
            answering: None,
            send_at: None,
            undo_seconds: 0,
            autosave: None,
            track: false,
            track_notice: false,
            await_until: None,
        };
        let text = crate::sanitize::text_from_html(&html);
        let (p, _) = compose::compose(
            mailbox,
            &b,
            (html, text),
            &[compose::File {
                name: "invite.ics".into(),
                kind: format!("text/calendar; method={method}"),
                data: ics.as_bytes().to_vec(),
            }],
        )?;
        self.enqueue(
            user,
            &mailbox.id,
            right_now(),
            false,
            &Envelope { raw: crypto::b64(&p.raw), answering: None, assistant: None },
        )
        .map(drop)
    }
}
