//! Il formato iCalendar: legge gli eventi, apre le ricorrenze, crea e modifica. Qui non c'è rete.
//! Le modifiche toccano solo ciò che è cambiato: il resto dell'evento resta come l'ha scritto l'altro programma.
use crate::{cifra, errore::{Errore, Esito}, tipi::*};
use calcard::{Entry, Parser, common::{PartialDateTime, timezone::Tz}, icalendar::{ICalendar, ICalendarComponent, ICalendarComponentType as Tipo, ICalendarEntry, ICalendarFrequency, ICalendarProperty as P, ICalendarStatus, ICalendarValue as V, dates::TimeOrDelta}};
use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, TimeDelta, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, time::{Duration, Instant}};

/// Quante volte al massimo si ripete un evento prima di smettere di contare (più di cinquant'anni, ogni giorno).
const MAX_RIPETIZIONI: usize = 20_000;
pub const MAX_EVENTI: usize = 5000;
const TEMPO: Duration = Duration::from_secs(8);

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evento {
    pub uid: String, pub title: String,
    /// Ora ISO in UTC, oppure solo la data se dura tutto il giorno (la fine è il giorno dopo l'ultimo).
    pub start: String, pub end: String, pub all_day: bool,
    pub location: String, pub description: String, pub tentative: bool,
    /// Fa parte di una serie che si ripete.
    pub recurring: bool,
    /// Ogni quanto, se è una delle ripetizioni che si possono scegliere qui; altrimenti "custom".
    pub repeat: Option<&'static str>, pub repeat_until: Option<String>,
    /// È una ripetizione cambiata a mano: dice quale era in origine.
    pub recurrence_id: Option<String>,
    pub organizer: Option<String>, pub attendees: Vec<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ripeti { Daily, Weekly, Monthly, Yearly }
impl Ripeti { fn nome(self) -> &'static str { match self { Self::Daily => "daily", Self::Weekly => "weekly", Self::Monthly => "monthly", Self::Yearly => "yearly" } } }
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Nuovo {
    pub title: String, pub start: String, pub end: String, #[serde(default)] pub all_day: bool,
    /// Fuso di chi scrive ("Europe/Berlin").
    pub tz: String,
    #[serde(default)] pub location: String, #[serde(default)] pub description: String,
    pub repeat: Option<Ripeti>, /** Ultimo giorno della ripetizione. */ pub repeat_until: Option<String>,
    /// Modificando un evento che c'è già: vale la ripetizione scritta qui, anche "mai". Senza, resta quella che ha.
    #[serde(default)] pub change_repeat: bool,
}

fn no<T>(m: &str) -> Esito<T> { Err(Errore::Dati(m.into())) }
pub fn fuso(s: &str) -> Esito<chrono_tz::Tz> { s.parse().map_err(|_| Errore::Dati(tr!("Fuso orario non valido"))) }
fn data(s: &str) -> Esito<NaiveDate> { NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().filter(|d| (1900..2200).contains(&d.year())).ok_or_else(|| Errore::Dati(tr!("Data non valida"))) }
fn istante(s: &str) -> Esito<DateTime<chrono::Utc>> { da_iso(s).and_then(DateTime::from_timestamp_millis).filter(|d| (1900..2200).contains(&d.year())).ok_or_else(|| Errore::Dati(tr!("Data e ora non valide"))) }
/// Un momento detto dal browser: "2026-12-22" oppure un'ora ISO.
fn momento(s: &str, tz: Tz) -> Esito<NaiveDateTime> { if s.len() == 10 { Ok(data(s)?.and_hms_opt(0, 0, 0).expect("mezzanotte")) } else { Ok(istante(s)?.with_timezone(&tz).naive_local()) } }

fn leggi(testo: &str) -> Esito<Vec<ICalendar>> {
    let (mut p, mut l, mut storte) = (Parser::new(testo), vec![], 0);
    loop {
        match p.entry() {
            Entry::ICalendar(c) => l.push(c),
            Entry::Eof => break,
            _ => { storte += 1; if storte > 1000 { break } }
        }
    }
    if l.is_empty() { return Err(Errore::Server(tr!("non è un calendario"))) }
    Ok(l)
}
fn testo(c: &ICalendarComponent, p: P) -> String { c.property(&p).and_then(|e| e.values.first()).and_then(|v| v.as_text()).unwrap_or_default().trim().chars().filter(|c| !c.is_control() || *c == '\n').collect() }
fn quando(c: &ICalendarComponent, p: P) -> Option<(&PartialDateTime, Option<&str>)> { let e = c.property(&p)?; Some((e.values.first()?.as_partial_date_time()?, e.tz_id())) }
fn tutto_il_giorno(c: &ICalendarComponent) -> bool { quando(c, P::Dtstart).is_some_and(|(d, _)| d.hour.is_none()) }
fn parziale(d: NaiveDateTime) -> PartialDateTime {
    PartialDateTime { year: Some(d.year() as u16), month: Some(d.month() as u8), day: Some(d.day() as u8), hour: Some(d.hour() as u8), minute: Some(d.minute() as u8), second: Some(d.second() as u8), tz_hour: None, tz_minute: None, tz_minus: false }
}
/// Il fuso in cui è scritta un'ora: quello indicato, UTC se finisce con Z, altrimenti quello di chi guarda.
fn fuso_di(cal: &ICalendar, q: Option<(&PartialDateTime, Option<&str>)>, serie: Tz) -> Tz {
    let Some((d, z)) = q else { return serie };
    if let Some(t) = d.to_date_time().and_then(|d| d.tz()) { return t }
    cal.build_tz_resolver().with_default(serie).resolve_or_default(z)
}
fn scrivi_quando(d: NaiveDateTime, giorno: bool, tz: Tz) -> String {
    if giorno { return d.date().format("%Y-%m-%d").to_string() }
    let u = tz.from_local_datetime(&d).earliest().map_or_else(|| d.and_utc().timestamp_millis(), |x| x.timestamp_millis());
    iso(u)
}
fn persona(e: &ICalendarEntry) -> Option<String> {
    let i = e.calendar_address()?.trim().to_string();
    Some(i.chars().filter(|c| !c.is_control()).take(320).collect::<String>()).filter(|s| !s.is_empty())
}

/// Quando finisce la serie, nell'ora dell'evento: la fine è scritta in UTC o come solo giorno.
fn ultimo(u: &PartialDateTime, tz: Tz) -> Option<NaiveDateTime> {
    if u.hour.is_none() { u.to_date_time().map(|d| d.date_time + TimeDelta::seconds(86_399)) } else { u.to_date_time_with_tz(tz).map(|d| d.with_timezone(&tz).naive_local()) }
}
/// Come si ripete la serie (vedi `Evento::repeat`) e l'ultimo giorno.
fn regola(c: &ICalendarComponent, tz: Tz) -> (&'static str, Option<NaiveDate>) {
    let l: Vec<&V> = c.properties(&P::Rrule).flat_map(|e| &e.values).collect();
    let [V::RecurrenceRule(r)] = l.as_slice() else { return ("custom", None) };
    // Molti programmi scrivono "ogni settimana, di lunedì" anche quando l'evento è già di lunedì: è la stessa cosa.
    let suo_giorno = || quando(c, P::Dtstart).and_then(|q| q.0.to_date_time()).is_some_and(|d| matches!(r.byday.as_slice(), [g] if g.ordwk.is_none() && g.weekday as u32 == d.date_time.weekday().num_days_from_sunday()));
    let semplice = r.count.is_none() && r.interval.unwrap_or(1) == 1 && r.bysecond.is_empty() && r.byminute.is_empty() && r.byhour.is_empty() && r.bymonthday.is_empty() && r.byyearday.is_empty() && r.byweekno.is_empty() && r.bymonth.is_empty() && r.bysetpos.is_empty()
        && (r.byday.is_empty() || r.freq == ICalendarFrequency::Weekly && suo_giorno()) && !c.has_property(&P::Rdate);
    let nome = match r.freq { _ if !semplice => "custom", ICalendarFrequency::Daily => "daily", ICalendarFrequency::Weekly => "weekly", ICalendarFrequency::Monthly => "monthly", ICalendarFrequency::Yearly => "yearly", _ => "custom" };
    (nome, r.until.as_ref().and_then(|u| ultimo(u, tz)).map(|d| d.date()))
}
/// Gli eventi fra `da` e `a` (secondi), ricorrenze comprese. `serie` è il fuso di chi guarda.
pub fn espandi(contenuto: &str, da: i64, a: i64, serie: chrono_tz::Tz) -> Esito<Vec<Evento>> {
    let inizio = Instant::now();
    let base: Tz = serie.into();
    let mut out = vec![];
    for cal in leggi(contenuto)? {
        let fusi: Vec<ICalendarComponent> = cal.timezones().cloned().collect();
        let mut gruppi: HashMap<&str, Vec<&ICalendarComponent>> = HashMap::new();
        for c in cal.components.iter().filter(|c| c.component_type == Tipo::VEvent) { gruppi.entry(c.uid().unwrap_or("")).or_default().push(c) }
        // Un evento per volta: le eccezioni di una serie non devono finire in un'altra alla stessa ora.
        for (uid, parti) in gruppi {
            if inizio.elapsed() > TEMPO { return Err(Errore::Server(tr!("il calendario è troppo grande"))) }
            let mut uno = ICalendar { components: fusi.clone() };
            // Una serie in UTC si conta in UTC, non nel fuso di chi guarda.
            let (mut sua, mut ripete) = (base, None);
            for c in parti {
                let mut c = c.clone();
                c.component_ids.clear();
                // Le eccezioni valgono anche con un numero di versione diverso da quello della serie.
                c.entries.retain(|e| e.name != P::Sequence);
                let tz = fuso_di(&cal, quando(&c, P::Dtstart), base);
                if c.is_recurrent() && quando(&c, P::Dtstart).is_some_and(|q| q.1.is_none()) { sua = tz }
                if c.is_recurrent() { ripete = Some(regola(&c, tz)) }
                let fine = DateTime::from_timestamp(a, 0).unwrap_or_default().with_timezone(&tz).naive_local();
                for v in c.entries.iter_mut().filter(|e| e.name == P::Rrule).flat_map(|e| e.values.iter_mut()) {
                    let V::RecurrenceRule(r) = v else { continue };
                    // La fine della serie, detta in UTC, va letta nell'ora dell'evento; dopo la finestra non serve contare.
                    let ultimo = r.until.as_ref().and_then(|u| ultimo(u, tz));
                    r.until = Some(parziale(ultimo.map_or(fine, |u| u.min(fine))));
                }
                uno.components.push(c);
            }
            for e in uno.expand_dates(sua, MAX_RIPETIZIONI).events {
                let Some(c) = uno.components.get(e.comp_id as usize) else { continue };
                if c.status() == Some(&ICalendarStatus::Cancelled) { continue }
                let giorno = tutto_il_giorno(c);
                let da_qui = e.start.naive_local();
                let (i, f) = (e.start.timestamp(), match &e.end { TimeOrDelta::Time(t) => t.timestamp(), TimeOrDelta::Delta(d) => e.start.timestamp() + d.num_seconds() });
                // Senza una fine scritta un appuntamento finisce quando comincia.
                let f = if !giorno && !c.has_property(&P::Dtend) && !c.has_property(&P::Duration) { i } else { f.max(i) };
                if i >= a || (f <= da && !(i == f && i >= da)) { continue }
                if out.len() >= MAX_EVENTI { return Err(Errore::Server(tr!("più di {0} eventi in questo periodo", MAX_EVENTI))) }
                let (start, end) = if giorno {
                    // Con i giorni interi si contano i giorni, non le ore: al cambio dell'ora non sono 24.
                    let g = match &e.end { TimeOrDelta::Time(t) => (t.naive_local().date() - da_qui.date()).num_days(), TimeOrDelta::Delta(d) => d.num_days() }.max(1);
                    (da_qui.date().to_string(), (da_qui.date() + TimeDelta::days(g)).to_string())
                } else { (iso(i * 1000), iso(f * 1000)) };
                out.push(Evento {
                    uid: uid.into(), title: testo(c, P::Summary), start, end, all_day: giorno, location: testo(c, P::Location), description: testo(c, P::Description).chars().take(20_000).collect(),
                    tentative: c.status() == Some(&ICalendarStatus::Tentative), recurring: c.is_recurrent_or_override(),
                    repeat: ripete.map(|r| r.0), repeat_until: ripete.and_then(|r| r.1).map(|d| d.to_string()),
                    recurrence_id: quando(c, P::RecurrenceId).and_then(|q| { let t = fuso_di(&cal, Some(q), base); Some(scrivi_quando(q.0.to_date_time_with_tz(t)?.with_timezone(&t).naive_local(), q.0.hour.is_none(), t)) }),
                    organizer: c.property(&P::Organizer).and_then(persona), attendees: c.properties(&P::Attendee).filter_map(persona).take(100).collect(),
                });
            }
        }
    }
    out.sort_by(|x, y| (&x.start, &x.title).cmp(&(&y.start, &y.title)));
    Ok(out)
}

// ---- scrittura --------------------------------------------------------------------------------------

fn scappa(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.replace("\r\n", "\n").chars() {
        match c { '\\' | ';' | ',' => { o.push('\\'); o.push(c) } '\n' => o.push_str("\\n"), c if c.is_control() => {} c => o.push(c) }
    }
    o
}
fn riga_quando(nome: &str, d: NaiveDateTime, giorno: bool, tz: &str) -> String {
    if giorno { format!("{nome};VALUE=DATE:{}\r\n", d.format("%Y%m%d")) } else if tz == "UTC" { format!("{nome}:{}Z\r\n", d.format("%Y%m%dT%H%M%S")) } else { format!("{nome};TZID={tz}:{}\r\n", d.format("%Y%m%dT%H%M%S")) }
}
fn ora_utc() -> String { DateTime::from_timestamp_millis(adesso()).unwrap_or_default().format("%Y%m%dT%H%M%SZ").to_string() }
fn controlla(n: &Nuovo) -> Esito<(chrono_tz::Tz, NaiveDateTime, NaiveDateTime)> {
    if n.title.trim().is_empty() || n.title.chars().count() > 500 { return no(&tr!("Scrivi un titolo")) }
    if n.location.chars().count() > 1000 || n.description.chars().count() > 20_000 { return no(&tr!("Il testo è troppo lungo")) }
    let tz = fuso(&n.tz)?;
    if n.all_day != (n.start.len() == 10) || n.all_day != (n.end.len() == 10) { return no(&tr!("Data non valida")) }
    let (i, f) = (momento(&n.start, tz.into())?, momento(&n.end, tz.into())?);
    if f < i || n.all_day && f == i { return no(&tr!("La fine viene prima dell'inizio")) }
    if f - i > TimeDelta::days(3660) { return no(&tr!("L'evento è troppo lungo")) }
    Ok((tz, i, f))
}
/// Le proprietà come le leggerebbe chiunque: scritte come testo e rilette, così il formato è uno solo.
fn proprieta(righe: &str) -> Esito<Vec<ICalendarEntry>> {
    let c = leggi(&format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\n{righe}END:VEVENT\r\nEND:VCALENDAR\r\n"))?;
    c.into_iter().flat_map(|c| c.components).find(|c| c.component_type == Tipo::VEvent).map(|c| c.entries).ok_or_else(|| Errore::Interno("evento non leggibile".into()))
}
fn metti(c: &mut ICalendarComponent, togli: &[P], righe: &str) -> Esito<()> {
    c.entries.retain(|e| !togli.contains(&e.name));
    c.entries.extend(proprieta(righe)?);
    Ok(())
}
fn testi(n: &Nuovo) -> String {
    let mut r = format!("SUMMARY:{}\r\n", scappa(n.title.trim()));
    for (k, v) in [("LOCATION", &n.location), ("DESCRIPTION", &n.description)] { if !v.trim().is_empty() { r += &format!("{k}:{}\r\n", scappa(v.trim())) } }
    r
}
fn finisci(mut c: ICalendar) -> String { c.add_missing_timezones(); c.to_string() }

fn riga_regola(x: Ripeti, fino: Option<&str>, inizio: NaiveDateTime, giorno: bool, tz: Tz) -> Esito<String> {
    let mut r = format!("RRULE:FREQ={}", x.nome().to_uppercase());
    if let Some(u) = fino {
        let u = data(u)?;
        if u < inizio.date() { return no(&tr!("La ripetizione finisce prima di cominciare")) }
        r += &if giorno { format!(";UNTIL={}", u.format("%Y%m%d")) } else {
            let fine = u.and_hms_opt(23, 59, 59).expect("ora");
            format!(";UNTIL={}Z", tz.from_local_datetime(&fine).latest().map_or(fine, |x| x.naive_utc()).format("%Y%m%dT%H%M%S"))
        };
    }
    Ok(r + "\r\n")
}
/// (uid, contenuto)
pub fn crea(n: &Nuovo) -> Esito<(String, String)> {
    let (tz, i, f) = controlla(n)?;
    let uid = cifra::nuovo_id();
    let mut r = format!("UID:{uid}\r\nDTSTAMP:{0}\r\nCREATED:{0}\r\nSEQUENCE:0\r\n{1}{2}{3}", ora_utc(), testi(n), riga_quando("DTSTART", i, n.all_day, tz.name()), riga_quando("DTEND", f, n.all_day, tz.name()));
    if let Some(x) = n.repeat { r += &riga_regola(x, n.repeat_until.as_deref(), i, n.all_day, tz.into())? }
    let c = leggi(&format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Posta//IT\r\nBEGIN:VEVENT\r\n{r}END:VEVENT\r\nEND:VCALENDAR\r\n"))?.remove(0);
    Ok((uid, finisci(c)))
}
/// L'evento principale, oppure la ripetizione cambiata a mano indicata da `rid`.
fn trova(cal: &ICalendar, rid: Option<&str>, serie: Tz) -> Esito<usize> {
    let cerca = rid.map(|r| if r.len() == 10 { data(r).map(|_| r.to_string()) } else { istante(r).map(|x| iso(x.timestamp_millis())) }).transpose()?;
    cal.components.iter().position(|c| c.component_type == Tipo::VEvent && match (&cerca, quando(c, P::RecurrenceId)) {
        (None, None) => true,
        (Some(r), Some(q)) => { let (t, d) = (fuso_di(cal, Some(q), serie), q.0); d.to_date_time_with_tz(t).is_some_and(|x| scrivi_quando(x.with_timezone(&t).naive_local(), d.hour.is_none(), t) == *r) }
        _ => false,
    }).ok_or_else(|| Errore::Assente(tr!("L'evento non c'è più")))
}
fn apri(contenuto: &str) -> Esito<ICalendar> { let mut l = leggi(contenuto)?; if l.len() == 1 { Ok(l.remove(0)) } else { Err(Errore::Server(tr!("evento in un formato non previsto"))) } }
fn versione(c: &ICalendarComponent) -> String {
    let s = c.property(&P::Sequence).and_then(|e| e.values.first()).and_then(|v| v.as_integer()).unwrap_or(0).clamp(0, 1_000_000);
    format!("SEQUENCE:{}\r\nDTSTAMP:{1}\r\nLAST-MODIFIED:{1}\r\n", s + 1, ora_utc())
}
const VERSIONE: [P; 3] = [P::Sequence, P::Dtstamp, P::LastModified];

/// `occorrenza`: l'inizio della ripetizione da cui si è partiti; in una serie si spostano tutte allo stesso modo.
pub fn modifica(contenuto: &str, rid: Option<&str>, occorrenza: &str, n: &Nuovo) -> Esito<String> {
    let (tz, i, f) = controlla(n)?;
    let mut cal = apri(contenuto)?;
    let k = trova(&cal, rid, tz.into())?;
    let c = &cal.components[k];
    let cambia = n.change_repeat && rid.is_none();
    let eccezioni = c.has_property(&P::Exdate) || c.has_property(&P::Rdate) || cal.components.iter().any(|x| x.component_type == Tipo::VEvent && x.has_property(&P::RecurrenceId));
    // Se cambia solo la fine, i giorni cambiati a mano restano al loro posto; con un'altra regola non si saprebbe dove metterli.
    let solo_fine = cambia && c.is_recurrent() && n.repeat.is_some_and(|r| regola(c, tz.into()).0 == r.nome());
    if cambia && c.is_recurrent() && !solo_fine && eccezioni { return no(&tr!("Questa serie ha giorni cambiati a mano: per ripeterla in un altro modo creane una nuova")) }
    let mut via = vec![P::Summary, P::Location, P::Description, P::Dtstart, P::Dtend, P::Duration];
    let mut oltre = vec![];
    if cambia { via.push(P::Rrule) }
    // Chi sceglie "mai" tiene la volta che stava guardando.
    let righe = if c.is_recurrent() && !(cambia && n.repeat.is_none()) {
        let (d, z) = quando(c, P::Dtstart).ok_or_else(|| Errore::Server(tr!("evento senza inizio")))?;
        let suo = fuso_di(&cal, Some((d, z)), tz.into());
        let giorno = d.hour.is_none();
        if giorno != n.all_day { return no(&tr!("Per una serie non si può passare da giorno intero a orario: creane una nuova")) }
        let (prima, dopo) = (momento(occorrenza, suo)?, momento(&n.start, suo)?);
        let sposta = dopo - prima;
        let durata = if giorno { f - i } else { istante(&n.end)? - istante(&n.start)? };
        if sposta != TimeDelta::zero() {
            if eccezioni { return no(&tr!("Questa serie ha giorni cambiati a mano: per spostarla usa il calendario in cui è nata")) }
            let fissa = c.properties(&P::Rrule).flat_map(|e| &e.values).any(|v| matches!(v, V::RecurrenceRule(r) if !r.byday.is_empty() || !r.bymonthday.is_empty() || !r.bymonth.is_empty() || !r.byhour.is_empty() || !r.byminute.is_empty()));
            if fissa && !cambia && prima.date() != dopo.date() { return no(&tr!("Questa serie ha giorni fissi: puoi cambiarne l'ora, non il giorno")) }
        }
        let inizio = d.to_date_time_with_tz(suo).ok_or_else(|| Errore::Server(tr!("evento senza inizio")))?.with_timezone(&suo).naive_local() + sposta;
        // Un fuso scritto a modo suo dall'altro programma resta quello: la sua definizione è già nel file.
        let nome = if suo == Tz::UTC { "UTC".to_string() } else { z.map_or(tz.name().to_string(), |z| if z.contains([':', ';', ',', ' ']) { format!("\"{}\"", z.replace('"', "")) } else { z.into() }) };
        let mut r = riga_quando("DTSTART", inizio, giorno, &nome) + &riga_quando("DTEND", inizio + durata, giorno, &nome);
        if let Some(x) = n.repeat.filter(|_| cambia) { r += &riga_regola(x, n.repeat_until.as_deref(), inizio, giorno, suo)? }
        // Le volte cambiate a mano dopo la nuova fine non fanno più parte della serie.
        if let Some(u) = n.repeat_until.as_deref().filter(|_| solo_fine) {
            let u = data(u)?;
            oltre = cal.components.iter().enumerate().filter(|(_, x)| x.component_type == Tipo::VEvent && quando(x, P::RecurrenceId).and_then(|q| { let t = fuso_di(&cal, Some(q), suo); q.0.to_date_time_with_tz(t).map(|d| d.with_timezone(&suo).date_naive()) }).is_some_and(|d| d > u)).map(|(k, _)| k).collect();
        }
        r
    } else {
        let mut r = riga_quando("DTSTART", i, n.all_day, tz.name()) + &riga_quando("DTEND", f, n.all_day, tz.name());
        if let Some(x) = n.repeat.filter(|_| cambia) { r += &riga_regola(x, n.repeat_until.as_deref(), i, n.all_day, tz.into())? }
        r
    };
    let righe = format!("{}{}{righe}", testi(n), versione(c));
    via.extend(VERSIONE);
    metti(&mut cal.components[k], &via, &righe)?;
    for k in oltre { leva(&mut cal, k) }
    Ok(finisci(cal))
}
/// Il posto resta, così gli altri numeri di componente non cambiano; chi scrive non lo vede più.
fn leva(cal: &mut ICalendar, k: usize) {
    for c in &mut cal.components { c.component_ids.retain(|x| *x as usize != k) }
    cal.components[k] = ICalendarComponent { component_type: Tipo::VJournal, entries: vec![], component_ids: vec![] };
}
/// Toglie una sola ripetizione. Per togliere tutto l'evento si cancella il file.
pub fn togli_una(contenuto: &str, rid: Option<&str>, occorrenza: &str, serie: &str) -> Esito<String> {
    let base: Tz = fuso(serie)?.into();
    let mut cal = apri(contenuto)?;
    if rid.is_some() {
        let k = trova(&cal, rid, base)?;
        leva(&mut cal, k);
    }
    let k = trova(&cal, None, base)?;
    let c = &cal.components[k];
    if !c.is_recurrent() { return no(&tr!("L'evento non si ripete")) }
    let (d, z) = quando(c, P::Dtstart).ok_or_else(|| Errore::Server(tr!("evento senza inizio")))?;
    let suo = fuso_di(&cal, Some((d, z)), base);
    let q = momento(rid.unwrap_or(occorrenza), suo)?;
    let riga = if d.hour.is_none() { riga_quando("EXDATE", q, true, "") } else { riga_quando("EXDATE", suo.from_local_datetime(&q).earliest().map_or(q, |x| x.naive_utc()), false, "UTC") };
    let righe = format!("{}{riga}", versione(c));
    metti(&mut cal.components[k], &VERSIONE, &righe)?;
    Ok(finisci(cal))
}

#[cfg(test)]
mod prove {
    use super::*;
    const TZ: chrono_tz::Tz = chrono_tz::Europe::Berlin;
    fn t(s: &str) -> i64 { da_iso(s).unwrap() / 1000 }
    fn cal(eventi: &str) -> String { format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:x\r\n{}END:VCALENDAR\r\n", eventi.trim_start().lines().map(|l| format!("{}\r\n", l.trim())).collect::<String>()) }
    fn anno(s: &str) -> Vec<(String, String)> { espandi(s, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ).unwrap().into_iter().map(|e| (e.start, e.title)).collect() }
    fn nuovo(start: &str, end: &str) -> Nuovo { Nuovo { title: "Città, a; b\\c".into(), start: start.into(), end: end.into(), all_day: start.len() == 10, tz: "Europe/Berlin".into(), location: String::new(), description: "uno\ndue".into(), repeat: None, repeat_until: None, change_repeat: false } }

    #[test]
    fn eccezioni_fine_serie_e_ora_legale() {
        // Settimanale alle 10 di Berlino a cavallo dell'ora legale, con un giorno tolto, uno spostato con un'altra
        // versione e la fine detta in UTC all'ora esatta dell'ultima volta.
        let s = cal("BEGIN:VEVENT\nUID:a\nSEQUENCE:0\nSUMMARY:Riunione\nDTSTART;TZID=Europe/Berlin:20260316T100000\nDTEND;TZID=Europe/Berlin:20260316T110000\nRRULE:FREQ=WEEKLY;UNTIL=20260413T080000Z\nEXDATE;TZID=Europe/Berlin:20260323T100000\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nSEQUENCE:3\nSUMMARY:Spostata\nRECURRENCE-ID;TZID=Europe/Berlin:20260406T100000\nDTSTART;TZID=Europe/Berlin:20260407T150000\nDTEND;TZID=Europe/Berlin:20260407T160000\nEND:VEVENT\nBEGIN:VEVENT\nUID:b\nSUMMARY:Altra\nDTSTART;TZID=Europe/Berlin:20260406T100000\nRRULE:FREQ=WEEKLY;COUNT=1\nEND:VEVENT");
        let x: Vec<_> = anno(&s);
        let r = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(x, [r("2026-03-16T09:00:00.000Z", "Riunione"), r("2026-03-30T08:00:00.000Z", "Riunione"), r("2026-04-06T08:00:00.000Z", "Altra"), r("2026-04-07T13:00:00.000Z", "Spostata"), r("2026-04-13T08:00:00.000Z", "Riunione")]);
    }
    #[test]
    fn giorni_interi_annullati_e_senza_fine() {
        let s = cal("BEGIN:VEVENT\nUID:a\nSUMMARY:Ferie\nDTSTART;VALUE=DATE:20261024\nDTEND;VALUE=DATE:20261027\nEND:VEVENT\nBEGIN:VEVENT\nUID:b\nSUMMARY:Cambio ora\nDTSTART;VALUE=DATE:20261025\nEND:VEVENT\nBEGIN:VEVENT\nUID:c\nSUMMARY:No\nSTATUS:CANCELLED\nDTSTART:20261025T100000Z\nEND:VEVENT\nBEGIN:VEVENT\nUID:d\nSUMMARY:Promemoria\nDTSTART:20261026T100000Z\nEND:VEVENT\nBEGIN:VEVENT\nUID:e\nSUMMARY:Compleanno\nDTSTART;VALUE=DATE:19600229\nRRULE:FREQ=YEARLY\nEND:VEVENT");
        let e = espandi(&s, t("2026-10-01T00:00:00Z"), t("2026-11-01T00:00:00Z"), TZ).unwrap();
        assert_eq!(e.iter().map(|e| (e.start.as_str(), e.end.as_str())).collect::<Vec<_>>(), [("2026-10-24", "2026-10-27"), ("2026-10-25", "2026-10-26"), ("2026-10-26T10:00:00.000Z", "2026-10-26T10:00:00.000Z")]);
    }
    #[test]
    fn ostili() {
        for r in ["FREQ=SECONDLY", "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=31", "FREQ=DAILY;INTERVAL=0", "FREQ=MINUTELY;BYSECOND=0,1,2,3", "FREQ=WEEKLY;COUNT=4294967295", "FREQ=BOH"] {
            let p = Instant::now();
            let _ = espandi(&cal(&format!("BEGIN:VEVENT\nUID:a\nDTSTART:19700101T000000Z\nRRULE:{r}\nEND:VEVENT")), t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ);
            assert!(p.elapsed() < Duration::from_secs(20), "{r}: {:?}", p.elapsed());
        }
        for s in ["", "<html>", "BEGIN:VCALENDAR", "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART:99999999T999999\r\nEND:VEVENT\r\nEND:VCALENDAR"] { let _ = espandi(s, 0, 1, TZ); }
        // Un campo non può aprirne un altro.
        let (_, s) = crea(&Nuovo { title: "x\r\nATTENDEE:mailto:ladro@x.it".into(), ..nuovo("2026-05-01", "2026-05-02") }).unwrap();
        assert!(espandi(&s, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ).unwrap()[0].attendees.is_empty());
    }
    #[test]
    fn crea_modifica_toglie() {
        let mut n = nuovo("2026-03-02T09:00:00Z", "2026-03-02T10:30:00Z");
        n.repeat = Some(Ripeti::Weekly);
        n.repeat_until = Some("2026-04-06".into());
        let (_, s) = crea(&n).unwrap();
        assert!(s.contains("BEGIN:VTIMEZONE") && s.contains("DTSTART;TZID=Europe/Berlin:20260302T100000"), "{s}");
        let e = espandi(&s, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ).unwrap();
        assert_eq!((e.len(), e[0].title.as_str(), e[0].description.as_str()), (6, "Città, a; b\\c", "uno\ndue"));
        assert_eq!(e[5].start, "2026-04-06T08:00:00.000Z"); // le dieci anche dopo il cambio dell'ora
        // Tutta la serie un'ora dopo, partendo da una ripetizione in ora legale; le proprietà altrui restano.
        let s = s.replace("BEGIN:VEVENT\r\n", "BEGIN:VEVENT\r\nX-ALTRO:resta\r\n");
        let m = modifica(&s, None, "2026-04-06T08:00:00Z", &Nuovo { title: "Nuovo".into(), repeat: None, ..nuovo("2026-04-06T09:00:00Z", "2026-04-06T09:30:00Z") }).unwrap();
        assert!(m.contains("X-ALTRO:resta") && m.contains("SEQUENCE:1") && m.matches("BEGIN:VTIMEZONE").count() == 1, "{m}");
        let e = espandi(&m, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ).unwrap();
        assert_eq!((e.len(), e[0].start.as_str(), e[0].end.as_str(), e[5].start.as_str()), (6, "2026-03-02T10:00:00.000Z", "2026-03-02T10:30:00.000Z", "2026-04-06T09:00:00.000Z"));
        // Una sola in meno, due volte.
        let u = togli_una(&m, None, "2026-04-06T09:00:00Z", "Europe/Berlin").unwrap();
        let u = togli_una(&u, None, "2026-03-09T10:00:00Z", "Europe/Berlin").unwrap();
        assert_eq!(espandi(&u, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ).unwrap().len(), 4, "{u}");
        assert!(modifica(&u, None, "2026-03-02T10:00:00Z", &nuovo("2026-03-02T12:00:00Z", "2026-03-02T13:00:00Z")).is_err());
        // Il giorno intero.
        let (_, g) = crea(&nuovo("2026-10-25", "2026-10-26")).unwrap();
        let g = modifica(&g, None, "2026-10-25", &nuovo("2026-10-26", "2026-10-28")).unwrap();
        let e = espandi(&g, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ).unwrap();
        assert_eq!((e[0].start.as_str(), e[0].end.as_str()), ("2026-10-26", "2026-10-28"));
        for (a, b) in [("2026-10-26", "2026-10-26"), ("2026-10-26T10:00:00Z", "2026-10-26T09:00:00Z"), ("2026-13-01", "2026-13-02"), ("2026-10-26", "2026-10-27T10:00:00Z")] { assert!(crea(&nuovo(a, b)).is_err(), "{a}") }
    }
    #[test]
    fn cambia_la_ripetizione() {
        let come = |r: Option<Ripeti>, fino: Option<&str>, i: &str, f: &str| Nuovo { repeat: r, repeat_until: fino.map(String::from), change_repeat: true, ..nuovo(i, f) };
        let volte = |s: &str| espandi(s, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ).unwrap();
        // Da una volta sola a ogni settimana, poi con una fine, poi ogni giorno, poi di nuovo una volta sola.
        let (_, s) = crea(&nuovo("2026-03-02T09:00:00Z", "2026-03-02T10:00:00Z")).unwrap();
        assert_eq!((volte(&s)[0].repeat, volte(&s)[0].recurring), (None, false));
        let s = modifica(&s, None, "2026-03-02T09:00:00Z", &come(Some(Ripeti::Weekly), None, "2026-03-02T09:00:00Z", "2026-03-02T10:00:00Z")).unwrap();
        let e = volte(&s);
        assert_eq!((e.len(), e[0].repeat, e[0].repeat_until.as_deref()), (44, Some("weekly"), None), "{s}");
        let s = modifica(&s, None, &e[2].start, &come(Some(Ripeti::Weekly), Some("2026-03-30"), &e[2].start, "2026-03-16T10:00:00Z")).unwrap();
        let e = volte(&s);
        assert_eq!((e.len(), e[4].start.as_str(), e[4].repeat_until.as_deref(), s.matches("FREQ=WEEKLY").count()), (5, "2026-03-30T08:00:00.000Z", Some("2026-03-30"), 1), "{s}");
        let s = modifica(&s, None, &e[1].start, &come(Some(Ripeti::Daily), Some("2026-03-05"), &e[1].start, "2026-03-09T10:00:00Z")).unwrap();
        assert_eq!((volte(&s).len(), volte(&s)[0].repeat), (4, Some("daily")), "{s}");
        assert!(modifica(&s, None, "2026-03-02T09:00:00Z", &come(Some(Ripeti::Daily), Some("2026-03-01"), "2026-03-02T09:00:00Z", "2026-03-02T10:00:00Z")).is_err());
        let s = modifica(&s, None, "2026-03-04T09:00:00Z", &come(None, None, "2026-03-04T09:00:00Z", "2026-03-04T10:00:00Z")).unwrap();
        assert!(!s.contains("FREQ=DAILY") && volte(&s).len() == 1 && volte(&s)[0].start == "2026-03-04T09:00:00.000Z", "{s}");
        // Senza chiederlo la regola non si tocca, nemmeno una che qui non si può scegliere.
        let sua = cal("BEGIN:VEVENT\nUID:a\nSUMMARY:x\nDTSTART:20260302T100000Z\nDTEND:20260302T110000Z\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH\nEND:VEVENT");
        assert_eq!(volte(&sua)[0].repeat, Some("custom"));
        assert!(modifica(&sua, None, "2026-03-02T10:00:00Z", &nuovo("2026-03-02T10:00:00Z", "2026-03-02T11:00:00Z")).unwrap().contains("INTERVAL=2"));
        assert_eq!(volte(&sua.replace("INTERVAL=2;BYDAY=MO,TH", "BYDAY=MO"))[0].repeat, Some("weekly"));
        assert_eq!(volte(&sua.replace("INTERVAL=2;BYDAY=MO,TH", "BYDAY=TU"))[0].repeat, Some("custom"));
        // Con giorni cambiati a mano si può solo accorciare o allungare; quelli oltre la fine se ne vanno.
        let s = cal("BEGIN:VEVENT\nUID:a\nSUMMARY:Serie\nDTSTART:20260302T100000Z\nDTEND:20260302T110000Z\nRRULE:FREQ=WEEKLY\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nSUMMARY:Presto\nRECURRENCE-ID:20260309T100000Z\nDTSTART:20260309T120000Z\nDTEND:20260309T130000Z\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nSUMMARY:Tardi\nRECURRENCE-ID:20260406T100000Z\nDTSTART:20260406T120000Z\nDTEND:20260406T130000Z\nEND:VEVENT");
        let chiedi = |r| modifica(&s, None, "2026-03-02T10:00:00Z", &come(r, Some("2026-03-23"), "2026-03-02T10:00:00Z", "2026-03-02T11:00:00Z"));
        assert!(chiedi(Some(Ripeti::Daily)).is_err() && chiedi(None).is_err());
        let m = chiedi(Some(Ripeti::Weekly)).unwrap();
        assert!(volte(&m).len() == 4 && m.contains("Presto") && !m.contains("Tardi") && !m.contains("JOURNAL"), "{m}");
    }
    #[test]
    fn ripetizione_cambiata_a_mano() {
        let s = cal("BEGIN:VEVENT\nUID:a\nSUMMARY:Serie\nDTSTART:20260302T100000Z\nDTEND:20260302T110000Z\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nSUMMARY:Cambiata\nRECURRENCE-ID:20260309T100000Z\nDTSTART:20260309T120000Z\nDTEND:20260309T130000Z\nEND:VEVENT");
        let e = espandi(&s, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ).unwrap();
        assert_eq!((e.len(), e[1].recurrence_id.as_deref()), (3, Some("2026-03-09T10:00:00.000Z")));
        let m = modifica(&s, Some("2026-03-09T10:00:00.000Z"), "", &nuovo("2026-03-10T12:00:00Z", "2026-03-10T13:00:00Z")).unwrap();
        let x = anno(&m);
        assert!(x.len() == 3 && x[1].0 == "2026-03-10T12:00:00.000Z" && x[0].1 == "Serie", "{x:?}");
        let u = togli_una(&s, Some("2026-03-09T10:00:00.000Z"), "", "Europe/Berlin").unwrap();
        assert_eq!(anno(&u).len(), 2, "{u}");
        assert!(!u.contains("JOURNAL") && !u.contains("Cambiata"));
    }
}
