//! Invitations received by mail: whether they are in a calendar already, and putting or removing them.
use super::*;

impl Calendari {
    /// Where the events of an .ics already are, in the calendars that can be changed. Looked for by time, not by
    /// identifier: not every service knows how to search that way. The second value: whether all of them answered.
    pub(super) async fn trova_inviti(&self, utente: &str, l: &[ical::Invitato], tz: chrono_tz::Tz) -> Esito<(HashMap<String, (Voce, String)>, bool)> {
        const GIORNO: i64 = 86_400;
        let ora = crate::types::adesso() / 1000;
        let inizi: Vec<i64> = l.iter().filter_map(|i| crate::types::da_iso(&if i.evento.all_day { format!("{}T00:00:00Z", i.evento.start) } else { i.evento.start.clone() })).map(|t| t / 1000).chain([ora]).collect();
        let da = (inizi.iter().min().unwrap_or(&ora) - 60 * GIORNO).max(ora - 800 * GIORNO);
        let a = (inizi.iter().max().unwrap_or(&ora) + 370 * GIORNO).min(ora + 1100 * GIORNO);
        let calendari: Vec<_> = self.db.calendari(utente)?.into_iter().filter(|(c, f)| c.scrive && f.tipo != "ics").collect();
        let esiti = futures::future::join_all(calendari.iter().map(|(c, f)| tokio::time::timeout(Duration::from_secs(25), self.di_uno(c, f, da, a, tz)))).await;
        let (mut trovati, mut tutti) = (HashMap::new(), true);
        for ((c, _), e) in calendari.iter().zip(esiti) {
            match e {
                Ok(Ok(v)) => for x in v { if l.iter().any(|i| i.evento.uid == x.evento.uid) {
                    // Of a series the first time, unless it's one changed by hand.
                    let meglio = trovati.get(&x.evento.uid).is_none_or(|(y, _): &(Voce, String)| y.calendar_id == x.calendar_id && y.evento.recurrence_id.is_some() && x.evento.recurrence_id.is_none());
                    if meglio { trovati.insert(x.evento.uid.clone(), (x, c.nome.clone())); }
                } },
                _ => tutti = false,
            }
        }
        Ok((trovati, tutti))
    }
    /// What an .ics received by mail contains; with `cerca` also whether it's already in a calendar.
    pub async fn inviti(&self, utente: &str, contenuto: String, tz: &str, cerca: bool) -> Esito<Value> {
        let (l, fuso) = (leggi_inviti(contenuto, tz).await?, ical::fuso(tz)?);
        let (trovati, tutti) = if cerca { self.trova_inviti(utente, &l, fuso).await? } else { Default::default() };
        let mie: HashSet<String> = self.db.caselle(utente)?.into_iter().map(|c| c.email.to_lowercase()).collect();
        Ok(json!({"checked": cerca && tutti, "events": l.iter().map(|i| {
            let mut v = json!(i);
            // One's own invitation, seen among the sent ones: there's nobody to answer.
            if i.evento.organizer.as_ref().is_some_and(|o| mie.contains(&o.to_lowercase())) { v["asks"] = json!(false) }
            v["answer"] = json!(self.db.risposta_data(utente, &i.evento.uid).unwrap_or_default().unwrap_or_default());
            v["saved"] = trovati.get(&i.evento.uid).map_or(Value::Null, |(x, nome)| {
                let (s, n) = (&x.evento, &i.evento);
                if let Some(r) = &i.reply { return json!({"calendarId": x.calendar_id, "calendar": nome, "start": s.start, "end": s.end, "allDay": s.all_day, "same": !s.guests.iter().any(|g| g.address == r.address && g.state != r.state)}) }
                // Of a series we may be looking at another occurrence: only the time of day would say little, so it isn't compared.
                let uguale = s.title == n.title && s.location == n.location && s.all_day == n.all_day && (n.recurring || s.recurring || s.start == n.start && s.end == n.end);
                json!({"calendarId": x.calendar_id, "calendar": nome, "start": s.start, "end": s.end, "allDay": s.all_day, "same": uguale})
            });
            v
        }).collect::<Vec<_>>()}))
    }
    /// Puts the events of the .ics in the calendar. Those already in one are updated there; cancelled ones go away.
    pub async fn accetta(&self, utente: &str, contenuto: String, calendario: &str, tz: &str, forse: bool) -> Esito<Value> {
        let (l, fuso) = (leggi_inviti(contenuto.clone(), tz).await?, ical::fuso(tz)?);
        let (trovati, tutti) = self.trova_inviti(utente, &l, fuso).await?;
        // Adding without knowing could make a second copy.
        if !tutti { return Err(Errore::Server(tr!("un calendario non risponde: riprova fra poco"))) }
        let contenuto = Arc::new(contenuto);
        let prepara = |uid: &str, prima: Option<String>| {
            let (c, u, z) = (contenuto.clone(), uid.to_string(), tz.to_string());
            async move { crate::language::fuori(move || ical::accetta(&c, &u, prima.as_deref(), &z, forse)).await.map_err(|_| Errore::Server(tr!("un evento non si riesce a leggere")))? }
        };
        let (mut aggiunti, mut aggiornati, mut tolti) = (0, 0, 0);
        for i in &l {
            let uid = &i.evento.uid;
            // Someone's answer: it's only written next to their name, and only if they were invited.
            if let Some(chi) = &i.reply {
                let Some((x, _)) = trovati.get(uid) else { continue };
                let (_, f, base) = self.scrivibile(utente, &x.calendar_id)?;
                let u = self.dentro(&base, &x.href)?;
                let (t, e) = self.leggi(&f, &u, None).await?;
                if let Some(t) = ical::segna_risposta(&t, chi)? { self.metti(&f, &u, &[("if-match", &e)], Some(t)).await?; aggiornati += 1 }
                continue;
            }
            if let Some((x, _)) = trovati.get(uid) {
                let (_, f, base) = self.scrivibile(utente, &x.calendar_id)?;
                let u = self.dentro(&base, &x.href)?;
                let (t, e) = self.leggi(&f, &u, None).await?;
                match prepara(uid, Some(t)).await? {
                    Some(t) => { self.metti(&f, &u, &[("if-match", &e)], Some(t)).await?; aggiornati += 1 }
                    // Whoever cancelled already knows: no answer to them.
                    None => { self.metti(&f, &u, &[("if-match", &e), ("schedule-reply", "F")], None).await?; tolti += 1 }
                }
                continue;
            }
            let Some(t) = prepara(uid, None).await? else { continue };
            let (_, f, mut u) = self.scrivibile(utente, calendario)?;
            u.path_segments_mut().map_err(|_| Errore::Dati(tr!("Evento non valido")))?.pop_if_empty().push(&ical::nome_file(uid));
            self.metti(&f, &u, if f.tipo == "google" { &[] } else { &NUOVO }, Some(t)).await?;
            aggiunti += 1;
        }
        self.mosso(utente);
        Ok(json!({"added": aggiunti, "updated": aggiornati, "removed": tolti}))
    }
    /// They won't go: if it was in a calendar it goes away.
    pub async fn rifiuta(&self, utente: &str, contenuto: String, tz: &str) -> Esito<Value> {
        let l = leggi_inviti(contenuto, tz).await?;
        let (trovati, tutti) = self.trova_inviti(utente, &l, ical::fuso(tz)?).await?;
        if !tutti { return Err(Errore::Server(tr!("un calendario non risponde: riprova fra poco"))) }
        for (x, _) in trovati.values() {
            let (_, f, base) = self.scrivibile(utente, &x.calendar_id)?;
            let u = self.dentro(&base, &x.href)?;
            let (_, e) = self.leggi(&f, &u, None).await?;
            // The answer is sent by us, not by the calendar service.
            self.metti(&f, &u, &[("if-match", &e), ("schedule-reply", "F")], None).await?;
        }
        self.mosso(utente);
        Ok(json!({"added": 0, "updated": 0, "removed": trovati.len()}))
    }
}
pub(super) async fn leggi_inviti(contenuto: String, tz: &str) -> Esito<Vec<ical::Invitato>> {
    let tz = tz.to_string();
    crate::language::fuori(move || ical::inviti(&contenuto, &tz)).await.map_err(|_| Errore::Dati(tr!("In questo allegato non c'è un appuntamento")))?
}
