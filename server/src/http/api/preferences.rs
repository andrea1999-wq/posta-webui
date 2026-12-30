//! The description of the API, who I am, preferences, searches, rules, categories, notifications, trusted domains.
use super::*;

#[derive(Deserialize)]
pub(super) struct InLingua { lang: Option<String> }
/// This list of routes, explained (OpenAPI). Written by server/api-docs, which has only two languages: German reads the English one.
pub(super) async fn descrizione(_: Io, Domanda(d): Domanda<InLingua>) -> Response {
    let l = d.lang.as_deref().and_then(Lingua::da).unwrap_or_else(language::adesso);
    let testo = if l == Lingua::It { include_str!("../openapi/it.json") } else { include_str!("../openapi/en.json") };
    ([(header::CONTENT_TYPE, "application/json")], testo.replacen("\"version\": \"latest\"", concat!("\"version\": \"", env!("CARGO_PKG_VERSION"), "\""), 1)).into_response()
}

pub(super) async fn io(State(a): State<App>, io: Io, h: HeaderMap) -> Risposta {
    // Alerts speak the language of the last device Posta was opened on.
    if let Some(l) = Lingua::detta(&h).filter(|l| *l != io.u.lingua) { a.c.db.salva_lingua(&io.u.id, l)?; }
    let (accesi, ruolo) = (a.c.db.accesi(), a.c.db.ruolo(&io.u.id)?);
    let s = |porta: u16, tls: &str| json!({"host": "", "port": porta, "tls": tls, "user": ""});
    Ok(Json(json!({"id": io.u.id, "name": io.u.username, "email": "", "preferences": io.u.preferenze, "hasPassword": a.c.db.hash_utente(&io.u.id)?.is_some(), "twoFactor": io.u.totp, "version": env!("CARGO_PKG_VERSION"),
        "oauth": Vec::from_iter([Chi::Google, Chi::Microsoft].into_iter().filter(|c| accesi.contains_key(c))), "manager": ruolo >= crate::users::Ruolo::Manager, "role": ruolo,
        "accountDefaults": {"name": "", "displayName": "", "email": "", "imap": s(993, "tls"), "smtp": s(465, "tls"), "password": false}})))
}
/// Preferences that stay as they were when missing: the apps older than them don't send them.
const RESTANO: [&str; 7] = ["mailAlerts", "calendarAlerts", "inviteTarget", "signatureUse", "accountSounds", "assistantDirect", "imagesEverywhere"];
pub(super) async fn preferenze(State(a): State<App>, io: Io, Corpo(mut nuove): Corpo<serde_json::Map<String, Value>>) -> Esito<Json<Preferenze>> {
    let prima = json!(io.u.preferenze);
    let knows_signatures = nuove.get("signatureUse").is_some_and(|x| !x.is_null());
    for nome in RESTANO { if nuove.get(nome).is_none_or(Value::is_null) { nuove.insert(nome.into(), prima[nome].clone()); } }
    let mut p: Preferenze = serde_json::from_value(Value::Object(nuove)).ok().filter(Preferenze::valide).ok_or_else(|| Errore::Dati(tr!("Preferenze non valide")))?;
    if knows_signatures { signatures::fill_texts(&a, &io.u.id, &mut p)? } else { signatures::from_app(&a, &io.u.id, &io.u.preferenze, &mut p)? }
    a.c.db.salva_preferenze(&io.u.id, &p)?;
    if p.calendar_alerts != io.u.preferenze.calendar_alerts { a.c.calendari.mosso(&io.u.id) }
    Ok(Json(p))
}
#[derive(Deserialize)]
pub(super) struct Sound { /** Empty: the one of the device. */ sound: String }
/// On its own, and not with all the preferences: it is also asked for by whoever has just added the mailbox.
pub(super) async fn account_sound(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(x): Corpo<Sound>) -> Esito<Json<Preferenze>> {
    a.c.db.possiede(&io.u.id, &id)?;
    let mut p = io.u.preferenze.clone();
    if !crate::sounds::choose(&mut p.account_sounds, &id, &x.sound) { return Err(Errore::Dati(tr!("Suono non valido"))) }
    a.c.db.salva_preferenze(&io.u.id, &p)?;
    a.c.evento(&io.u.id, json!({"type": "settings"}));
    Ok(Json(p))
}
#[derive(Deserialize)]
pub(super) struct Correzione { address: String, category: Option<Categoria> }
pub(super) async fn categoria(State(a): State<App>, io: Io, Corpo(c): Corpo<Correzione>) -> Risposta {
    if !compose::indirizzo_valido(&c.address) { return Err(Errore::Dati(tr!("Indirizzo non valido"))) }
    a.c.db.imposta_categoria(&io.u.id, &c.address.to_lowercase(), c.category)?;
    Ok(Json(json!({"ok": true})))
}

pub(super) async fn ricerche(State(a): State<App>, io: Io) -> Risposta { Ok(Json(json!(a.c.db.ricerche(&io.u.id)?))) }
#[derive(Deserialize)]
pub(super) struct Ricerca { #[serde(default)] q: Option<String> }
pub(super) async fn ricorda_ricerca(State(a): State<App>, io: Io, Corpo(x): Corpo<Ricerca>) -> Risposta { Ok(Json(json!(a.c.db.ricorda_ricerca(&io.u.id, x.q.as_deref().unwrap_or_default())?))) }
/// Without `q`, all of them.
pub(super) async fn togli_ricerca(State(a): State<App>, io: Io, Corpo(x): Corpo<Ricerca>) -> Risposta { Ok(Json(json!(a.c.db.togli_ricerca(&io.u.id, x.q.as_deref())?))) }
pub(super) async fn regole(State(a): State<App>, io: Io) -> Risposta { Ok(Json(json!(a.c.db.regole(&io.u.id)?))) }
#[derive(Deserialize)]
pub(super) struct RegolaNuova { #[serde(flatten)] regola: crate::rules::Regola, /** Also on the latest messages already there. */ #[serde(default)] existing: bool }
pub(super) async fn aggiungi_regola(State(a): State<App>, io: Io, Corpo(x): Corpo<RegolaNuova>) -> Risposta {
    let mut r = x.regola.pulita().ok_or_else(|| Errore::Dati(tr!("Scrivi da 1 a 10 parole o frasi, di almeno 2 lettere")))?;
    if a.c.db.regole(&io.u.id)?.len() >= crate::rules::MAX_REGOLE { return Err(Errore::Dati(tr!("Al massimo 100 regole"))) }
    r.id = crypto::nuovo_id();
    let (n, mute) = a.c.regola_nuova(&io.u.id, &r, x.existing).await?;
    Ok(Json(json!({"rules": a.c.db.regole(&io.u.id)?, "starred": n, "unreachable": mute})))
}
pub(super) async fn togli_regola(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    a.c.db.togli_regola(&io.u.id, &id)?;
    Ok(Json(json!(a.c.db.regole(&io.u.id)?)))
}
pub(super) async fn argomenti(State(a): State<App>, io: Io) -> Risposta { Ok(Json(a.c.posta.argomenti_di(&io.u.id).await?)) }
#[derive(Deserialize)]
pub(super) struct ArgomentoScritto { name: String, #[serde(default)] rules: Vec<crate::rules::Regola> }
pub(super) async fn argomento_nuovo(State(a): State<App>, io: Io, Corpo(x): Corpo<ArgomentoScritto>) -> Risposta { Ok(Json(a.c.posta.argomento_nuovo(&io.u.id, x.name, x.rules).await?)) }
pub(super) async fn argomento_cambiato(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(x): Corpo<ArgomentoScritto>) -> Risposta { Ok(Json(a.c.posta.argomento_cambiato(&io.u.id, &id, x.name, x.rules).await?)) }
pub(super) async fn argomento_via(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta { Ok(Json(a.c.posta.argomento_via(&io.u.id, &id).await?)) }
#[derive(Deserialize)]
pub(super) struct Accesi { on: bool }
/// `on`: whether the category shows in the menu.
pub(super) async fn argomento_nel_menu(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(x): Corpo<Accesi>) -> Risposta { Ok(Json(a.c.posta.argomento_nel_menu(&io.u.id, &id, x.on).await?)) }
pub(super) async fn argomenti_accesi(State(a): State<App>, io: Io, Corpo(x): Corpo<Accesi>) -> Risposta { Ok(Json(a.c.posta.argomenti_accesi(&io.u.id, x.on).await?)) }
pub(super) async fn argomenti_di_serie(State(a): State<App>, io: Io) -> Risposta { Ok(Json(a.c.posta.argomenti_di_serie(&io.u.id).await?)) }
#[derive(Deserialize)]
pub(super) struct Detto { messages: Vec<Rif>, topic: Option<String>, /** Everything from that sender, from now on. */ #[serde(default)] sender: bool }
pub(super) async fn argomento_detto(State(a): State<App>, io: Io, Corpo(x): Corpo<Detto>) -> Risposta { Ok(Json(a.c.posta.argomento_detto(&io.u.id, &x.messages, x.topic, x.sender).await?)) }
pub(super) async fn stelle_da_leggere(State(a): State<App>, io: Io) -> Risposta {
    let c: Vec<String> = a.c.db.caselle(&io.u.id)?.into_iter().map(|c| c.id).collect();
    Ok(Json(json!({"unread": a.c.posta.stelle_da_leggere(&io.u.id, &c).await})))
}

pub(super) async fn chiave_push(State(a): State<App>, _: Io) -> Json<Value> { Json(json!({"publicKey": a.c.push.pubblica})) }
pub(super) async fn iscrivi(State(a): State<App>, io: Io, Corpo(i): Corpo<Iscrizione>) -> Risposta {
    let u = push::indirizzo(&i.endpoint)?;
    if i.endpoint.len() > 2000 || !push::chiavi_valide(&i.keys) { return Err(Errore::Dati(tr!("Iscrizione alle notifiche non valida"))) }
    if a.c.cfg.push_finto.is_none() { crate::network::risolvi(u.host_str().unwrap_or(""), 443, false).await.map_err(|_| Errore::Dati(tr!("Servizio di notifiche non raggiungibile")))?; }
    // The first subscription starts from now: no alerts for mail that already arrived.
    if a.c.db.iscrizioni(&io.u.id)?.is_empty() { a.c.db.dimentica_segni(&io.u.id)? }
    a.c.db.aggiungi_iscrizione(&io.u.id, &io.sessione, &i)?;
    // Starting over: every watcher sets its mark right away.
    for c in a.c.db.caselle(&io.u.id)? { if a.c.db.segno_arrivi(&c.id)?.is_none() { a.c.casella_cambiata(&io.u.id, &c.id) } }
    Ok(Json(json!({"ok": true})))
}
#[derive(Deserialize)]
pub(super) struct Punto { endpoint: String }
pub(super) async fn disiscrivi(State(a): State<App>, io: Io, Corpo(p): Corpo<Punto>) -> Risposta {
    a.c.db.togli_iscrizione(&io.u.id, &p.endpoint)?;
    a.c.guardie(&io.u.id);
    Ok(Json(json!({"ok": true})))
}
pub(super) async fn prova_push(State(a): State<App>, io: Io) -> Json<Value> {
    Json(json!({"delivered": a.c.spingi(&io.u.id, &json!({"title": "Posta", "body": tr!("Le notifiche funzionano su questo dispositivo."), "tag": "test", "url": "/"}), 300, true).await}))
}

pub(super) fn elenco_domini(a: &App, u: &str) -> Risposta { Ok(Json(a.c.db.domini(u)?.iter().map(|d| msg::vista_dominio(d)).collect())) }
pub(super) fn dominio_buono(s: &str) -> Esito<String> { msg::norma_dominio(s).ok_or_else(|| Errore::Dati(tr!("Dominio non valido"))) }
pub(super) async fn domini(State(a): State<App>, io: Io) -> Risposta { elenco_domini(&a, &io.u.id) }
#[derive(Deserialize)]
pub(super) struct Dominio { domain: String }
pub(super) async fn aggiungi_dominio(State(a): State<App>, io: Io, Corpo(d): Corpo<Dominio>) -> Risposta {
    let d = dominio_buono(&d.domain)?;
    if a.c.db.domini(&io.u.id)?.len() >= 500 { return Err(Errore::Dati(tr!("Al massimo 500 domini"))) }
    a.c.db.aggiungi_dominio(&io.u.id, &d)?;
    elenco_domini(&a, &io.u.id)
}
pub(super) async fn togli_dominio(State(a): State<App>, io: Io, Path(d): Path<String>) -> Risposta {
    if !a.c.db.togli_dominio(&io.u.id, &dominio_buono(&d)?)? { return Err(Errore::Assente(tr!("Dominio non in elenco"))) }
    elenco_domini(&a, &io.u.id)
}
/// Who may know when their messages are opened: addresses or domains.
pub(super) fn elenco_pixel(a: &App, u: &str) -> Risposta { Ok(Json(a.c.db.pixel_permessi(u)?.into())) }
pub(super) fn mittente_buono(s: &str) -> Esito<String> { msg::norma_mittente(s).ok_or_else(|| Errore::Dati(tr!("Indirizzo o dominio non valido"))) }
pub(super) async fn pixel_permessi(State(a): State<App>, io: Io) -> Risposta { elenco_pixel(&a, &io.u.id) }
#[derive(Deserialize)]
pub(super) struct Chi1 { who: String }
pub(super) async fn permetti_pixel(State(a): State<App>, io: Io, Corpo(d): Corpo<Chi1>) -> Risposta {
    let chi = mittente_buono(&d.who)?;
    if a.c.db.pixel_permessi(&io.u.id)?.len() >= 500 { return Err(Errore::Dati(tr!("Al massimo 500 domini"))) }
    a.c.db.permetti_pixel(&io.u.id, &chi)?;
    elenco_pixel(&a, &io.u.id)
}
pub(super) async fn vieta_pixel(State(a): State<App>, io: Io, Path(d): Path<String>) -> Risposta {
    a.c.db.vieta_pixel(&io.u.id, &mittente_buono(&d)?)?;
    elenco_pixel(&a, &io.u.id)
}
