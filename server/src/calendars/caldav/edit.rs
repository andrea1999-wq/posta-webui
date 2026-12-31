//! Creating, changing and removing events in the calendar they live in.
use super::*;

impl Calendars {
    pub(super) fn writable(&self, user: &str, id: &str) -> Outcome<(Calendar, CalendarSource, Url)> {
        let (c, f) = self
            .db
            .calendars(user)?
            .into_iter()
            .find(|c| c.0.id == id)
            .ok_or_else(|| AppError::Missing(tr!("Calendario non trovato")))?;
        if !c.writes || f.kind == "ics" {
            return no(&tr!("Questo calendario si può solo leggere"));
        }
        let u = self.address(&c.url)?;
        Ok((c, f, u))
    }
    /// The event address comes from the browser: it must be right inside the given calendar.
    pub(super) fn address_inside(&self, base: &Url, href: &str) -> Outcome<Url> {
        let u = base.join(href).map_err(|_| AppError::Data(tr!("Evento non valido")))?;
        // Google writes the at sign of addresses sometimes as is and sometimes as "%40": it's the same place.
        let plan = |p: &str| p.replace("%40", "@");
        let dir = format!("{}/", plan(base.path()).trim_end_matches('/'));
        // "%2e%2e" is already resolved by the address parser; a hidden slash isn't.
        let ok = href.starts_with('/')
            && u.origin() == base.origin()
            && u.query().is_none()
            && u.fragment().is_none()
            && plan(u.path())
                .strip_prefix(&dir)
                .is_some_and(|r| !r.is_empty() && !r.contains('/') && !r.to_lowercase().contains("%2f"));
        if ok { Ok(u) } else { no(&tr!("Evento non valido")) }
    }
    pub(super) async fn put(
        &self,
        f: &CalendarSource,
        u: &Url,
        condition: &[(&str, &str)],
        content: Option<String>,
    ) -> Outcome<()> {
        let m = if content.is_some() { "PUT" } else { "DELETE" };
        let i: Vec<_> = condition.iter().copied().chain([("content-type", "text/calendar; charset=utf-8")]).collect();
        let r = self.ask(m, u, Some(&self.sign_in(f).await?), &i, content).await?;
        let (code, line) = if r.state.is_success() { Default::default() } else { reason(&r.text) };
        if !r.state.is_success() {
            tracing::warn!(state = r.state.as_u16(), kind = %f.kind, method = m, reason = %line, "modifica rifiutata dal calendario");
        }
        if f.kind == "google"
            && let Some(e) = google_refusal(&r)
        {
            return Err(e);
        }
        match r.state.as_u16() {
            200..=299 => Ok(()),
            412 => Err(AppError::Code(409, tr!("L'evento è cambiato nel frattempo: ricarica e riprova"))),
            404 | 410 => Err(AppError::Missing(tr!("L'evento non c'è più"))),
            // Google also says 403 when the calendar can be changed: only its own code tells why.
            403 if f.kind == "google" => Err(AppError::Code(
                403,
                tr!("il calendario non ha accettato la modifica ({0})", code.unwrap_or_else(|| "403".into())),
            )),
            429 => Err(AppError::Code(
                429,
                tr!(
                    "Troppe richieste a {0} in poco tempo: per ora non risponde. Riprova fra qualche minuto",
                    r.url.host_str().unwrap_or("")
                ),
            )),
            403 => no(&tr!("Il servizio non permette di cambiare questo calendario")),
            s => Err(AppError::Server(tr!("il calendario non ha accettato la modifica ({0})", s))),
        }
    }
    pub(super) async fn read(&self, f: &CalendarSource, u: &Url, etag: Option<&str>) -> Outcome<(String, String)> {
        let r = self.ask("GET", u, Some(&self.sign_in(f).await?), &[("accept", "text/calendar")], None).await?;
        if f.kind == "google"
            && let Some(e) = google_refusal(&r)
        {
            return Err(e);
        }
        if !r.state.is_success() {
            return Err(AppError::Missing(tr!("L'evento non c'è più")));
        }
        // The person editing is looking at a given version: if it changed meanwhile nothing is touched.
        let weak = |s: &str| s.trim_start_matches("W/").trim().to_string();
        if let (Some(a), Some(b)) = (etag, &r.etag)
            && weak(a) != weak(b)
        {
            return Err(AppError::Code(409, tr!("L'evento è cambiato nel frattempo: ricarica e riprova")));
        }
        Ok((r.text, r.etag.or(etag.map(String::from)).unwrap_or("*".into())))
    }
    /// (uid, content)
    pub async fn create(&self, user: &str, calendar: &str, n: &New) -> Outcome<(String, String)> {
        let (_, f, base) = self.writable(user, calendar)?;
        let (uid, t) = ical::create(n)?;
        let mut u = base;
        let p = format!("{}/{uid}.ics", u.path().trim_end_matches('/'));
        u.set_path(&p);
        // Google only accepts "if-match"; the name is new every time anyway.
        self.put(&f, &u, if f.kind == "google" { &[] } else { &NEW }, Some(t.clone())).await?;
        self.moved(user);
        Ok((uid, t))
    }
    /// An assistant doesn't touch what other people were invited to: they would have to be written to, and only the user decides that.
    pub async fn without_guests(&self, user: &str, q: &EventRef) -> Outcome<()> {
        let (_, f, base) = self.writable(user, &q.calendar_id)?;
        let (t, _) = self.read(&f, &self.address_inside(&base, &q.href)?, None).await?;
        if ical::our_guests(&t)?.is_some_and(|x| !x.1.is_empty()) {
            return no(&tr!("Questo appuntamento ha degli invitati: si cambia solo da Posta"));
        }
        Ok(())
    }
    /// Before and after. `own_addresses`: the user's own addresses; only whoever organises an event decides who is invited.
    pub async fn modify(
        &self,
        user: &str,
        q: &EventRef,
        n: &New,
        own_addresses: &[String],
    ) -> Outcome<(String, String)> {
        let (_, f, base) = self.writable(user, &q.calendar_id)?;
        let u = self.address_inside(&base, &q.href)?;
        let (t, e) = self.read(&f, &u, q.etag.as_deref()).await?;
        let mut n = n.clone();
        if let Some(i) = &mut n.invite
            && let Some(o) = ical::organizer(&t)?
        {
            if own_addresses.contains(&o) {
                if !i.from.address.eq_ignore_ascii_case(&o) {
                    i.from = crate::types::MailAddress { name: String::new(), address: o }
                }
            } else if !(f.kind == "google" && o == f.user.to_lowercase()) {
                return no(&tr!("Gli invitati li cambia solo chi ha organizzato l'appuntamento"));
            }
        }
        // Guests not mentioned stay, but to a new time they have to answer again.
        if n.guests.is_none()
            && let Some((from, a)) = ical::our_guests(&t)?.filter(|x| !x.1.is_empty())
        {
            let i = |address| crate::types::MailAddress { name: String::new(), address };
            n.invite = Some(ical::Invite { from: i(from), a: a.into_iter().map(i).collect(), our_own: true });
        }
        let after = ical::modify(&t, q.recurrence_id.as_deref(), &q.occurrence, &n)?;
        self.put(&f, &u, &[("if-match", &e)], Some(after.clone())).await?;
        self.moved(user);
        Ok((t, after))
    }
    /// `one`: only that occurrence, the others stay.
    pub async fn delete(&self, user: &str, q: &EventRef, one: bool, tz: &str) -> Outcome<(String, Option<String>)> {
        let (_, f, base) = self.writable(user, &q.calendar_id)?;
        let u = self.address_inside(&base, &q.href)?;
        let (t, e) = self.read(&f, &u, q.etag.as_deref()).await?;
        let after =
            if one { Some(ical::remove_single(&t, q.recurrence_id.as_deref(), &q.occurrence, tz)?) } else { None };
        self.put(&f, &u, &[("if-match", &e)], after.clone()).await?;
        self.moved(user);
        Ok((t, after))
    }
}
