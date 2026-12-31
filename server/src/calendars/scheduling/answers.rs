//! The answer to someone else's invitation.
use super::*;

impl Hub {
    /// Yes, no or maybe to an invitation. First the calendar, then the answer: if the calendar doesn't respond one can try again without writing twice.
    pub async fn reply_invite(
        &self,
        user: &str,
        mailbox: &str,
        ics: String,
        how: &str,
        calendar: Option<&str>,
        tz: &str,
    ) -> Outcome<Value> {
        if !calendar::valid_reply(how) {
            return Err(AppError::Data(tr!("Richiesta non valida")));
        }
        let c = self.db.mailbox(user, mailbox)?;
        let i = {
            let (t, z) = (ics.clone(), tz.to_string());
            language::spawn_blocking(move || calendar::invites(&t, &z))
                .await
                .map_err(|_| AppError::Data(tr!("In questo allegato non c'è un appuntamento")))??
        };
        let Some(e) = i.into_iter().find(|i| i.asks) else {
            return Err(AppError::Data(tr!("L'invito non dice a chi rispondere")));
        };
        let mailboxes: Vec<Account> = self.db.mailboxes(user)?;
        // Invited at another of one's own addresses: the answer leaves from that one, or it wouldn't be recognised.
        let invited = |a: &Account| e.event.guests.iter().any(|g| g.address.eq_ignore_ascii_case(&a.email));
        let c = if invited(&c) {
            c
        } else {
            match mailboxes.iter().find(|a| invited(a)) {
                Some(a) => self.db.mailbox(user, &a.id)?,
                None => c,
            }
        };
        let (org, title, body) =
            calendar::response(&ics, &MailAddress { name: c.display_name.clone(), address: c.email.clone() }, how)?;
        let outcome = match (how, calendar) {
            ("declined", _) => self.calendars.decline(user, ics, tz).await?,
            (_, Some(k)) => self.calendars.accept(user, ics, k, tz, how == "tentative").await?,
            _ => json!({"added": 0, "updated": 0, "removed": 0}),
        };
        let (subject, sentence) = match how {
            "accepted" => (tr!("Accettato: {0}", title), tr!("Ci sarò.")),
            "declined" => (tr!("Rifiutato: {0}", title), tr!("Non potrò esserci.")),
            _ => (tr!("Forse: {0}", title), tr!("Non so ancora se potrò esserci.")),
        };
        let html = format!(
            "<p>{}</p><p><b>{}</b><br>{}</p>",
            escape_text(&sentence),
            escape_text(&title),
            escape_text(&describe_period(&e.event.start, &e.event.end, calendar::zone(tz)?))
        );
        self.send_ics(user, &c, &org, subject, html, &body, "REPLY")?;
        self.db.mark_invite_reply(user, &e.event.uid, how)?;
        Ok(outcome)
    }
}
