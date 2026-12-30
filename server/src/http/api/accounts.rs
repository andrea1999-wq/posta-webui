//! Mailboxes, and signing in to them with Google and Microsoft.
use super::*;

pub(super) static COLORE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^#[0-9a-fA-F]{6}$").unwrap());
pub(super) fn controlla_casella(a: &mut Account) -> Esito<()> {
    static HOST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9.\-:\[\]]{1,253}$").unwrap());
    let no = |m: &str| Err(Errore::Dati(m.into()));
    for s in [&mut a.name, &mut a.display_name, &mut a.email, &mut a.imap.host, &mut a.smtp.host] { *s = s.trim().to_string() }
    if a.name.is_empty() || a.name.chars().count() > 100 { return no(&tr!("Dai un nome alla casella")) }
    if a.display_name.chars().count() > 200 || a.display_name.chars().any(char::is_control) { return no(&tr!("Nome del mittente non valido")) }
    if !compose::indirizzo_valido(&a.email) && !a.email.ends_with("@localhost") { return no(&tr!("Indirizzo email non valido")) }
    if !COLORE.is_match(&a.color) { return no(&tr!("Colore non valido")) }
    for s in [&a.imap, &a.smtp] {
        if !HOST.is_match(&s.host) { return no(&tr!("Nome del server non valido")) }
        if s.port == 0 || s.user.len() > 320 || s.password.len() > 1024 { return no(&tr!("Dati del server non validi")) }
    }
    Ok(())
}
pub(super) async fn verifica(a: &App, n: &mut Account, vecchia: Option<&Account>) -> Esito<()> {
    controlla_casella(n)?;
    if n.imap.password.is_empty() { n.imap.password = vecchia.map_or(String::new(), |v| v.imap.password.clone()) }
    if n.smtp.password.is_empty() { n.smtp.password = vecchia.map_or(n.imap.password.clone(), |v| v.smtp.password.clone()) }
    if n.imap.password.is_empty() { return Err(Errore::Dati(tr!("Serve la password IMAP"))) }
    // A saved password must not end up on a server other than the one it was given for.
    Imap::collega(&n.imap, a.c.cfg.host_interni).await?.esci().await;
    // With Microsoft the company may have turned sending off: the connection reports it, it must not block the rest.
    if n.oauth == Some(Chi::Microsoft) { return Ok(()) }
    compose::prova_smtp(&n.smtp, a.c.cfg.host_interni).await
}
/// With Google and Microsoft you sign in on their site: server and user stay those.
pub(super) fn tieni_oauth(n: &mut Account, v: &Account) {
    if v.oauth.is_some() { (n.oauth, n.imap, n.smtp) = (v.oauth, v.imap.clone(), v.smtp.clone()) }
}
/// The saved password is reused only towards the same server: otherwise it must be typed again.
pub(super) fn stessa_destinazione(n: &Account, v: &Account) -> Esito<()> {
    for (n, v) in [(&n.imap, &v.imap), (&n.smtp, &v.smtp)] {
        if n.password.is_empty() && !n.host.trim().eq_ignore_ascii_case(&v.host) { return Err(Errore::Dati(tr!("Hai cambiato server: scrivi di nuovo la password"))) }
        if n.password.is_empty() && v.tls != Tls::None && n.tls == Tls::None { return Err(Errore::Dati(tr!("Senza cifratura la password va scritta di nuovo"))) }
    }
    Ok(())
}
pub(super) async fn caselle(State(a): State<App>, io: Io) -> Esito<Json<Vec<Account>>> { Ok(Json(a.c.db.caselle(&io.u.id)?)) }
#[derive(Deserialize)]
pub(super) struct Prova { account: Account, id: Option<String> }
pub(super) async fn prova_casella(State(a): State<App>, io: Io, Corpo(mut p): Corpo<Prova>) -> Risposta {
    let v = p.id.as_ref().map(|i| a.c.db.casella(&io.u.id, i)).transpose()?;
    if let Some(v) = &v { tieni_oauth(&mut p.account, v); stessa_destinazione(&p.account, v)? }
    verifica(&a, &mut p.account, v.as_ref()).await?;
    Ok(Json(json!({"ok": true})))
}
#[derive(Deserialize)]
pub(super) struct DaCercare { email: String }
/// Finds the servers from the address alone. The limit keeps our server from probing others.
pub(super) async fn cerca_casella(State(a): State<App>, io: Io, Corpo(d): Corpo<DaCercare>) -> Risposta {
    if !compose::indirizzo_valido(d.email.trim()) || d.email.len() > 320 { return Err(Errore::Dati(tr!("Indirizzo email non valido"))) }
    a.limiti.prova(&[(&format!("cerca:{}", io.u.id), 40)]).map_err(|_| Errore::Codice(429, tr!("Troppe ricerche. Riprova fra qualche minuto o scrivi i server a mano.")))?;
    Ok(Json(json!({"found": crate::discover::cerca(&d.email, a.c.cfg.ricerca_finta.as_ref()).await?})))
}
pub(super) async fn crea_casella(State(a): State<App>, io: Io, Corpo(mut n): Corpo<Account>) -> Esito<Json<Account>> {
    a.c.db.posto_per_casella(&io.u.id)?;
    verifica(&a, &mut n, None).await?;
    let n = a.c.db.salva_casella(&io.u.id, &n)?;
    a.c.guardie(&io.u.id);
    Ok(Json(n))
}
pub(super) async fn cambia_casella(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(mut n): Corpo<Account>) -> Esito<Json<Account>> {
    let v = a.c.db.casella(&io.u.id, &id)?;
    tieni_oauth(&mut n, &v);
    stessa_destinazione(&n, &v)?;
    verifica(&a, &mut n, Some(&v)).await?;
    n.id = id;
    let n = a.c.db.salva_casella(&io.u.id, &n)?;
    // Another mailbox under the same name: what was kept isn't its mail.
    if (&n.imap.host, &n.imap.user) != (&v.imap.host, &v.imap.user) { a.c.posta.svuota_casella(&n.id) }
    a.c.casella_cambiata(&io.u.id, &n.id);
    Ok(Json(n))
}

pub(super) fn servizio(s: &str) -> Esito<Chi> { Chi::da(s).ok_or_else(|| Errore::Assente(tr!("Non trovato"))) }
pub(super) fn indirizzo_ritorno(a: &App, chi: Chi) -> String { a.c.cfg.base.join(&format!("/auth/{}/ritorno", chi.sigla())).expect("indirizzo").into() }
/// Which apps are used to sign in with Google and Microsoft: only those who manage the server set them. The secret never comes back.
pub(super) async fn accessi_server(State(a): State<App>, io: Io) -> Risposta {
    crate::users::solo_gestore(&a, &io)?;
    let accesi = a.c.db.accesi();
    Ok(Json(json!([Chi::Google, Chi::Microsoft].map(|c| { let x = accesi.get(&c); json!({"provider": c, "clientId": x.map(|x| &x.0), "fixed": x.is_some_and(|x| x.1), "redirect": indirizzo_ritorno(&a, c)}) }))))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct NuovoAccesso { client_id: String, #[serde(default)] secret: String }
pub(super) async fn accendi_accesso(State(a): State<App>, io: Io, Path(chi): Path<String>, Corpo(d): Corpo<NuovoAccesso>) -> Risposta {
    crate::users::solo_gestore(&a, &io)?;
    let chi = servizio(&chi)?;
    let (mut id, segreto) = (d.client_id.trim().to_string(), d.secret.trim());
    if chi == Chi::Microsoft { id = id.to_lowercase() }
    if !chi.valida(&id, segreto) { return Err(Errore::Dati(match chi { Chi::Google => tr!("ID client o segreto non validi: prendili dal file JSON di un client \"Applicazione web\""), Chi::Microsoft => tr!("L'ID applicazione ha questa forma: 00000000-0000-0000-0000-000000000000") })) }
    a.c.db.imposta_accesso(chi, Some((&id, segreto)))?;
    tracing::info!("accesso con {} acceso dalle impostazioni", chi.nome());
    accessi_server(State(a), io).await
}
pub(super) async fn spegni_accesso(State(a): State<App>, io: Io, Path(chi): Path<String>) -> Risposta {
    crate::users::solo_gestore(&a, &io)?;
    a.c.db.imposta_accesso(servizio(&chi)?, None)?;
    accessi_server(State(a), io).await
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct InizioOauth { #[serde(default)] email: String, #[serde(default)] display_name: String, #[serde(default)] color: String, /** The calendars instead of the mail. */ #[serde(default)] calendar: bool, /** Drive or OneDrive. */ #[serde(default)] files: bool }
pub(super) async fn accesso_oauth(State(a): State<App>, io: Io, Path(chi): Path<String>, Corpo(d): Corpo<InizioOauth>) -> Risposta {
    let chi = servizio(&chi)?;
    let uso = if d.files { Scopo::File } else if d.calendar { Scopo::Calendario } else { Scopo::Posta };
    if d.calendar && chi != Chi::Google { return Err(Errore::Dati(tr!("Tipo di calendario non valido"))) }
    let c = a.c.db.cliente(chi)?.per(uso);
    if d.email.len() > 320 { return Err(Errore::Dati(tr!("Indirizzo email non valido"))) }
    if uso == Scopo::Posta && (d.display_name.len() > 400 || !COLORE.is_match(&d.color)) { return Err(Errore::Dati(tr!("Nome o colore non validi"))) }
    let (id, verifica) = if uso != Scopo::Posta { a.oauth.nuova(chi, uso, &io.u.id, "", "") } else { a.oauth.nuova(chi, uso, &io.u.id, &d.color, d.display_name.trim()) };
    Ok(Json(json!({"id": id, "url": oauth::indirizzo_accesso(&c, &indirizzo_ritorno(&a, chi), &id, &verifica, d.email.trim())})))
}
pub(super) async fn stato_oauth(State(a): State<App>, io: Io, Path((chi, id)): Path<(String, String)>) -> Risposta {
    Ok(Json(match a.oauth.stato(servizio(&chi)?, &id, &io.u.id) {
        Some(oauth::Stato::Attesa) => json!({"state": "wait"}),
        Some(oauth::Stato::Fatto(c, avviso)) => json!({"state": "done", "accountId": c, "warning": avviso}),
        Some(oauth::Stato::Errore(e)) => json!({"state": "error", "error": e}),
        None => json!({"state": "error", "error": tr!("È passato troppo tempo: ricomincia")}),
    }))
}
/// `corpo` is already HTML: text coming from outside must be escaped first.
pub(super) fn paginetta(titolo: &str, corpo: &str, codice: StatusCode) -> Response {
    (codice, axum::response::Html(format!("<!doctype html><html lang=\"{}\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><meta name=\"color-scheme\" content=\"light dark\"><title>Posta</title><body style=\"font:17px/1.5 system-ui;max-width:26em;margin:18vh auto;padding:0 1.5em\"><h1 style=\"font-size:1.5em\">{titolo}</h1>{corpo}</body></html>", language::adesso().sigla()))).into_response()
}
#[derive(Deserialize)]
pub(super) struct RitornoOauth { #[serde(default)] state: String, #[serde(default)] code: String, #[serde(default)] error: String, #[serde(default)] error_description: String }
/// The browser returns from Google or Microsoft. It may not be the browser running Posta (the apps open the system
/// one): `state` tells who started; it is random, tied to the user, valid once and for a few minutes.
/// `confermato`: already answered the question "whose Posta is this?".
pub(super) async fn ritorno(a: App, chi: Chi, ip: String, h: HeaderMap, d: RitornoOauth, confermato: bool) -> Response {
    let testo = |t: &str| format!("<p>{}</p>", crate::sanitize::scappa(t));
    let Some((utente, uso)) = a.oauth.di(chi, &d.state) else { return paginetta(&tr!("Accesso non valido"), &testo(&tr!("È scaduto o è già stato usato. Torna in Posta e ricomincia.")), StatusCode::BAD_REQUEST) };
    let qui = match auth::da_cookie(&a, &h, &ip) { Ok(q) => q.map(|q| q.1.id), Err(e) => return e.into_response() };
    // Another Posta user could have sent their link to someone to grab that person's mailbox. If the
    // browser doesn't say who it is, and the server has more than one person, we ask before using the code.
    if qui.is_none() && !confermato && d.error.is_empty() && !d.code.is_empty() {
        let nome = match a.c.db.quanti_utenti() { Ok(1) => None, Ok(_) => match a.c.db.utente(&utente) { Ok(u) => Some(u.map_or(String::new(), |u| u.username)), Err(e) => return e.into_response() }, Err(e) => return e.into_response() };
        if let Some(nome) = nome {
            let s = crate::sanitize::scappa;
            let di = format!("<b>{}</b>", s(&nome));
            let domanda = match uso { Scopo::Posta => tr!("Stai per dare la tua casella {0} alla Posta di {1}, che potrà leggere e inviare al posto tuo. Continua solo se sei tu.", chi.nome(), di), Scopo::Calendario => tr!("Stai per dare i tuoi calendari {0} alla Posta di {1}, che potrà leggerli e cambiarli al posto tuo. Continua solo se sei tu.", chi.nome(), di), Scopo::File => tr!("Stai per collegare il tuo {0} alla Posta di {1}, che potrà caricarci file al posto tuo. Continua solo se sei tu.", chi.disco(), di) };
            return paginetta(&tr!("Di chi è questa Posta?"), &format!("<p>{}</p><form method=\"post\" action=\"/auth/{}/ritorno\"><input type=\"hidden\" name=\"state\" value=\"{}\"><input type=\"hidden\" name=\"code\" value=\"{}\"><button style=\"font:inherit;padding:.6em 1.2em\">{}</button></form><p>{}</p>", domanda, chi.sigla(), s(&d.state), s(&d.code), tr!("Sono io, collega"), tr!("Se non sei tu, chiudi questa pagina.")), StatusCode::OK)
        }
    }
    let Some(r) = a.oauth.consuma(chi, &d.state) else { return paginetta(&tr!("Accesso non valido"), &testo(&tr!("È già stato usato. Torna in Posta e ricomincia.")), StatusCode::BAD_REQUEST) };
    let esito = async {
        if qui.is_some_and(|q| q != r.utente) { return Err(Errore::Dati(tr!("In questo browser è entrato un altro utente di Posta"))) }
        if !d.error.is_empty() || d.code.is_empty() || d.code.len() > 8192 { return Err(Errore::Dati(oauth::spiega(chi, uso, if d.error.is_empty() { "access_denied" } else { &d.error }, &d.error_description))) }
        match r.uso { Scopo::Posta => collega_oauth(&a, chi, &r, &d.code).await, Scopo::Calendario => collega_calendari(&a, chi, &r, &d.code).await,
            Scopo::File => crate::drives::collega(&a.c.db, &r.utente, chi, &d.code, &r.verifica, &indirizzo_ritorno(&a, chi)).await.map(|email| (String::new(), email, None)) }
    }.await;
    match esito {
        Ok((id, email, avviso)) => {
            let t = match &avviso { _ if uso == Scopo::File => tr!("{0} di {1} è collegato a Posta. Puoi chiudere questa pagina.", chi.disco(), email), _ if uso == Scopo::Calendario => tr!("I calendari di {0} sono in Posta. Puoi chiudere questa pagina.", email), None => tr!("{0} è in Posta. Puoi chiudere questa pagina.", email), Some(x) => tr!("{0} è in Posta. Puoi chiudere questa pagina. Attenzione: {1}.", email, x) };
            a.oauth.esito(&d.state, oauth::Stato::Fatto(id, avviso));
            paginetta(&if uso == Scopo::File { tr!("Spazio collegato") } else if uso == Scopo::Calendario { tr!("Calendari collegati") } else { tr!("Casella collegata") }, &testo(&t), StatusCode::OK)
        }
        Err(e) => {
            let m = if let Errore::Interno(m) = &e { tracing::error!(errore = %m, "accesso con {}", chi.nome()); tr!("Errore interno") } else { e.to_string() };
            a.oauth.esito(&d.state, oauth::Stato::Errore(m.clone()));
            paginetta(&tr!("Non è andata"), &testo(&tr!("{0}. Torna in Posta e riprova.", m)), StatusCode::BAD_REQUEST)
        }
    }
}
pub(super) async fn collega_calendari(a: &App, chi: Chi, r: &oauth::Ritorno, codice: &str) -> Esito<(String, String, Option<String>)> {
    let g = oauth::scambia(&a.c.db.cliente(chi)?.per(r.uso), codice, &r.verifica, &indirizzo_ritorno(a, chi)).await?;
    a.c.calendari.collega_google(&r.utente, &g.email, &g.rinnovo).await?;
    Ok((String::new(), g.email, None))
}
/// (mailbox, address, warning)
pub(super) async fn collega_oauth(a: &App, chi: Chi, r: &oauth::Ritorno, codice: &str) -> Esito<(String, String, Option<String>)> {
    let c = a.c.db.cliente(chi)?;
    let g = oauth::scambia(&c, codice, &r.verifica, &indirizzo_ritorno(a, chi)).await?;
    let (mut imap, mut smtp) = oauth::server(chi, &g.utente, g.personale, c.finto.as_ref());
    for s in [&mut imap, &mut smtp] { (s.password, s.oauth) = (g.rinnovo.clone(), Some(c.clone())) }
    oauth::scorda(&imap);
    let caselle = a.c.db.caselle(&r.utente)?;
    // The same mailbox already connected, even with a password, keeps name, colour and settings. The same address isn't
    // enough: a Microsoft account can be opened with a Gmail address, and those are two different mailboxes.
    let vecchia = caselle.iter().find(|x| x.oauth == Some(chi) && x.imap.user.eq_ignore_ascii_case(&g.utente))
        .or(caselle.iter().find(|x| x.oauth.is_none() && x.imap.host.eq_ignore_ascii_case(&imap.host) && [&g.email, &g.utente].iter().any(|e| x.email.eq_ignore_ascii_case(e)))).cloned();
    if vecchia.is_none() { a.c.db.posto_per_casella(&r.utente)? }
    let gia = vecchia.as_ref().is_some_and(|v| v.oauth == Some(chi));
    let prima = vecchia.as_ref().map(|v| (v.imap.host.clone(), v.imap.user.clone()));
    let mut n = vecchia.unwrap_or(Account { id: String::new(), name: g.email.clone(), display_name: r.nome.clone(), email: g.email.clone(), color: r.colore.clone(), imap: imap.clone(), smtp: smtp.clone(), append_sent: false, oauth: Some(chi) });
    // Gmail and Outlook.com put sent messages in Sent by themselves, Microsoft 365 doesn't.
    if !gia { n.append_sent = chi == Chi::Microsoft && !g.personale }
    (n.imap, n.smtp, n.oauth) = (imap, smtp, Some(chi));
    controlla_casella(&mut n)?;
    Imap::collega(&n.imap, a.c.cfg.host_interni).await?.esci().await;
    // In companies sending from mail programs is often off: the mailbox can be read all the same.
    let avviso = match compose::prova_smtp(&n.smtp, a.c.cfg.host_interni).await { Ok(()) => None, Err(e @ Errore::Interno(_)) => return Err(e), Err(e) => Some(tr!("per ora si può solo leggere, l'invio non funziona ({0})", e)) };
    let nuova = n.id.is_empty();
    let n = a.c.db.salva_casella(&r.utente, &n)?;
    if prima.is_some_and(|p| p != (n.imap.host.clone(), n.imap.user.clone())) { a.c.posta.svuota_casella(&n.id) }
    if nuova { a.c.guardie(&r.utente) } else { a.c.casella_cambiata(&r.utente, &n.id) }
    Ok((n.id, n.email, avviso))
}

pub(super) async fn elimina_casella(State(a): State<App>, io: Io, Path(id): Path<String>) -> Risposta {
    // If the server is no longer connected to Google the token can't be revoked: the mailbox is removed all the same.
    let v = a.c.db.casella(&io.u.id, &id).ok();
    if !a.c.db.elimina_casella(&io.u.id, &id)? {
        return Err(match a.c.db.quanti_in_uscita(&io.u.id, &id)? {
            0 => Errore::Assente(tr!("Casella non trovata")),
            n => Errore::Codice(409, if n == 1 { tr!("Questa casella ha ancora un messaggio in uscita. Apri \"In uscita\" e spedisci, riporta in Bozze o elimina, poi riprova.") } else { tr!("Questa casella ha ancora {0} messaggi in uscita. Apri \"In uscita\" e spedisci, riporta in Bozze o elimina, poi riprova.", n) }),
        })
    }
    a.c.casella_cambiata(&io.u.id, &id);
    a.c.posta.svuota_casella(&id);
    let mut p = io.u.preferenze.clone();
    if p.account_sounds.remove(&id).is_some() { a.c.db.salva_preferenze(&io.u.id, &p)? }
    // The permission must not outlive the mailbox. If Google doesn't answer it is removed on its site: the token is gone from here.
    if let Some((v, c)) = v.as_ref().and_then(|v| Some((v, v.imap.oauth.as_ref()?))) {
        oauth::scorda(&v.imap);
        if !a.c.db.stesso_accesso(&id, c.chi, &v.email)? { if let Err(e) = oauth::revoca(c, &v.imap.password).await { tracing::warn!(errore = %e, "accesso con {} non revocato", c.chi.nome()) } }
    }
    Ok(Json(json!({"ok": true})))
}
