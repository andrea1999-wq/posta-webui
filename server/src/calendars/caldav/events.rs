//! Reading events: of a period, kept ready for the next click, and by words.
use super::*;

impl Calendari {
    pub(super) fn b(&self) -> std::sync::MutexGuard<'_, HashMap<String, (Instant, Arc<String>)>> { self.abbonati.lock().unwrap_or_else(|e| e.into_inner()) }
    pub(super) async fn scarica(&self, u: &Url) -> Esito<Arc<String>> {
        let r = self.chiedi("GET", u, None, &[("accept", "text/calendar")], None).await?;
        if !r.stato.is_success() { return Err(Errore::Server(tr!("l'indirizzo iCal non funziona più ({0})", r.stato.as_u16()))) }
        if !r.testo.trim_start_matches('\u{feff}').trim_start().get(..15).is_some_and(|t| t.eq_ignore_ascii_case("BEGIN:VCALENDAR")) { return Err(Errore::Server(tr!("A questo indirizzo non c'è un calendario iCal"))) }
        Ok(Arc::new(r.testo))
    }
    pub(super) async fn di_uno(&self, c: &Calendario, f: &Fonte, da: i64, a: i64, tz: chrono_tz::Tz) -> Esito<Vec<Voce>> {
        let voce = |href: &str, etag: Option<String>, e: Evento| Voce { calendar_id: c.id.clone(), href: href.into(), etag, editable: c.scrive, evento: e };
        let u = self.indirizzo(&c.url)?;
        if f.tipo == "ics" {
            let pronto = self.b().get(&c.id).filter(|x| x.0.elapsed() < FRESCO).map(|x| x.1.clone());
            let t = match pronto { Some(t) => t, None => { let t = self.scarica(&u).await?; let mut m = self.b(); m.retain(|_, x| x.0.elapsed() < FRESCO); m.insert(c.id.clone(), (Instant::now(), t.clone())); t } };
            return Ok(espandi(t, da, a, tz).await?.into_iter().map(|e| voce("", None, e)).collect());
        }
        let z = |s: i64| chrono::DateTime::from_timestamp(s, 0).unwrap_or_default().format("%Y%m%dT%H%M%SZ").to_string();
        // One extra day on each side: all-day events have no time zone.
        let corpo = format!(r#"<?xml version="1.0" encoding="utf-8"?><c:calendar-query xmlns:d="DAV:" xmlns:c="{CAL}"><d:prop><d:getetag/><c:calendar-data/></d:prop><c:filter><c:comp-filter name="VCALENDAR"><c:comp-filter name="VEVENT"><c:time-range start="{}" end="{}"/></c:comp-filter></c:comp-filter></c:filter></c:calendar-query>"#, z(da - 86_400), z(a + 86_400));
        let r = self.chiedi("REPORT", &u, Some(&self.entra(f).await?), &[("depth", "1"), ("content-type", "application/xml; charset=utf-8")], Some(corpo)).await?;
        if r.stato != 207 { return Err(rifiuto_google(&r).filter(|_| f.tipo == "google").unwrap_or_else(|| Errore::Server(tr!("il calendario ha risposto con un errore ({0})", r.stato.as_u16())))) }
        let trovati: Vec<(String, Option<String>, String)> = {
            let d = xml(&r.testo)?;
            risposte(&d).into_iter().filter_map(|(href, p)| {
                let t = |ns: &str, n: &str| p.iter().find(|x| x.has_tag_name((ns, n))).map(|x| x.children().filter_map(|c| c.text()).collect::<String>());
                Some((r.url.join(&href).ok()?.path().to_string(), t(DAV, "getetag"), t(CAL, "calendar-data").filter(|t| !t.is_empty())?))
            }).collect()
        };
        let mut out = vec![];
        let grezzi = crate::language::fuori(move || trovati.into_iter().map(|(h, e, t)| (h, e, ical::espandi(&t, da, a, tz))).collect::<Vec<_>>()).await.map_err(|_| Errore::Server(tr!("un evento non si riesce a leggere")))?;
        for (h, etag, e) in grezzi { match e { Ok(l) => out.extend(l.into_iter().map(|x| voce(&h, etag.clone(), x))), Err(e) => tracing::debug!(errore = %e, "evento saltato") } }
        Ok(out)
    }
    /// The events of all calendars (or one). If one doesn't answer the others are shown all the same.
    pub(super) fn p(&self) -> std::sync::MutexGuard<'_, HashMap<String, Pronto>> { self.pronti.lock().unwrap_or_else(|e| e.into_inner()) }
    /// Which calendars are shown is part of the name: turning one off or removing it leaves the old copy unused.
    pub(super) fn chiave(&self, utente: &str, da: i64, a: i64, tz: &str) -> Esito<String> {
        let c: Vec<String> = self.db.calendari(utente)?.into_iter().filter(|c| c.0.visibile).map(|c| c.0.id).collect();
        Ok(format!("{utente}\0{da}\0{a}\0{tz}\0{}", c.join(",")))
    }
    /// What is already known of a period, without waiting for anyone: whoever gets it asks again for the current one.
    pub fn eventi_pronti(&self, utente: &str, da: i64, a: i64, tz: &str) -> Esito<Option<Value>> {
        let k = self.chiave(utente, da, a, tz)?;
        Ok(self.p().get_mut(&k).map(|p| { p.chiesto = Instant::now(); let mut v = p.dati.clone(); v["stale"] = true.into(); v }))
    }
    /// As `eventi`, and keeps them for next time. Not if a calendar didn't answer.
    pub async fn eventi_tenuti(&self, utente: &str, da: i64, a: i64, tz: &str) -> Esito<Value> {
        let k = self.chiave(utente, da, a, tz)?;
        let v = self.eventi(utente, None, da, a, tz).await?;
        if v["errors"].as_array().is_some_and(|e| e.is_empty()) {
            let mut p = self.p();
            let ora = Instant::now();
            p.insert(k, Pronto { utente: utente.into(), da, a, tz: tz.into(), fatto: ora, chiesto: ora, dati: v.clone() });
            while p.values().filter(|x| x.utente == utente).count() > MAX_PERIODI {
                let Some(via) = p.iter().filter(|(_, x)| x.utente == utente).min_by_key(|(_, x)| x.chiesto).map(|(k, _)| k.clone()) else { break };
                p.remove(&via);
            }
        }
        Ok(v)
    }
    /// Refreshes the periods this user looks at, one at a time.
    pub async fn ripassa(&self, utente: &str) {
        let l: Vec<(String, i64, i64, String)> = {
            let mut p = self.p();
            p.retain(|_, x| x.chiesto.elapsed() < LASCIATO);
            p.iter().filter(|(_, x)| x.utente == utente && x.fatto.elapsed() >= DA_RIFARE).map(|(k, x)| (k.clone(), x.da, x.a, x.tz.clone())).collect()
        };
        for (k, da, a, tz) in l {
            // Calendars changed meanwhile: that copy can't be asked for any more.
            if self.chiave(utente, da, a, &tz).ok().as_ref() != Some(&k) { self.p().remove(&k); continue }
            match self.eventi(utente, None, da, a, &tz).await {
                Ok(v) if v["errors"].as_array().is_some_and(|e| e.is_empty()) => if let Some(p) = self.p().get_mut(&k) { p.dati = v; p.fatto = Instant::now() },
                Ok(_) => tracing::info!("calendario non preparato: non risponde"),
                Err(e) => tracing::info!(errore = %e, "calendario non preparato"),
            }
        }
    }
    pub async fn eventi(&self, utente: &str, solo: Option<&str>, da: i64, a: i64, tz: &str) -> Esito<Value> {
        if a <= da || a - da > 400 * 86_400 { return no(&tr!("Il periodo può essere al massimo di un anno")) }
        let tz = ical::fuso(tz)?;
        let l: Vec<_> = self.db.calendari(utente)?.into_iter().filter(|c| solo.map_or(c.0.visibile, |s| s == c.0.id)).collect();
        if solo.is_some() && l.is_empty() { return Err(Errore::Assente(tr!("Calendario non trovato"))) }
        let esiti = futures::future::join_all(l.iter().map(|(c, f)| async move { tokio::time::timeout(Duration::from_secs(25), self.di_uno(c, f, da, a, tz)).await.unwrap_or_else(|_| Err(Errore::Tempo(tr!("il calendario impiega troppo a rispondere")))) })).await;
        let (mut eventi, mut errori) = (vec![], vec![]);
        for ((c, _), e) in l.iter().zip(esiti) { match e { Ok(x) => eventi.extend(x), Err(e) => errori.push(json!({"calendarId": c.id, "name": c.nome, "error": if let Errore::Interno(m) = &e { tracing::error!(errore = %m, "calendario"); tr!("errore interno") } else { e.to_string() }})) } }
        eventi.sort_by(|x, y| x.evento.start.cmp(&y.evento.start));
        Ok(json!({"events": eventi, "errors": errori}))
    }
    pub fn mosso(&self, utente: &str) { self.mossi.lock().unwrap_or_else(|e| e.into_inner()).insert(utente.into()); }
    pub fn mossi(&self) -> HashSet<String> { std::mem::take(&mut *self.mossi.lock().unwrap_or_else(|e| e.into_inner())) }
    /// Everything with these words, from a year ago to a year from now. Of a series only the next time, or the last one.
    pub async fn cerca(&self, utente: &str, q: &str, tz: &str) -> Esito<Value> {
        const ANNO: i64 = 366 * 86_400;
        let parole: Vec<String> = piano(q).split_whitespace().take(10).map(String::from).collect();
        if parole.is_empty() { return Ok(json!({"events": [], "errors": []})) }
        let ora = crate::types::adesso() / 1000;
        let (p, f) = tokio::join!(self.eventi(utente, None, ora - ANNO, ora, tz), self.eventi(utente, None, ora, ora + ANNO, tz));
        let (p, mut f) = (p?, f?);
        let testo = |e: &Value| piano(&["title", "location", "description"].iter().filter_map(|k| e[*k].as_str().map(String::from)).chain(e["guests"].as_array().into_iter().flatten().flat_map(|g| [g["name"].as_str().unwrap_or("").to_string(), g["address"].as_str().unwrap_or("").to_string()])).collect::<Vec<_>>().join(" "));
        let mut visti = HashSet::new();
        let mut prendi = |l: Vec<Value>| l.into_iter().filter(|e| { let t = testo(e); parole.iter().all(|p| t.contains(p)) }).filter(|e| visti.insert(if e["recurring"] == true { format!("{}", e["uid"]) } else { format!("{} {}", e["uid"], e["start"]) })).take(100).collect::<Vec<_>>();
        let lista = |v: &Value| v["events"].as_array().cloned().unwrap_or_default();
        let dopo = prendi(lista(&f));
        let mut tutti = prendi(lista(&p).into_iter().rev().collect());
        tutti.reverse();
        tutti.extend(dopo);
        Ok(json!({"events": tutti, "errors": f["errors"].take()}))
    }
}
/// Without accents or capitals, for searching.
pub(super) fn piano(s: &str) -> String { use unicode_normalization::UnicodeNormalization; s.nfd().filter(|c| !unicode_normalization::char::is_combining_mark(*c)).collect::<String>().to_lowercase() }
pub(super) async fn espandi(t: Arc<String>, da: i64, a: i64, tz: chrono_tz::Tz) -> Esito<Vec<Evento>> {
    crate::language::fuori(move || ical::espandi(&t, da, a, tz)).await.map_err(|_| Errore::Server(tr!("il calendario non si riesce a leggere")))?
}
