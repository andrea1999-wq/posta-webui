//! Posta: personal webmail. A single program that speaks IMAP and SMTP with the user's mailboxes.
// First: the others use its `tr!` macro.
// Each folder is a component, explained in its README. Modules are declared here one by one, so that inside the code a module
// is still `crate::auth` and not `crate::access::auth`: the original project has them all in one place, and its changes merge here.
#[macro_use]
#[path = "base/language.rs"]
mod language;
#[path = "http/api/mod.rs"]
mod api;
#[path = "http/mcp.rs"]
mod mcp;
#[path = "http/pages.rs"]
mod pages;
#[path = "http/updates.rs"]
mod updates;
#[path = "access/auth.rs"]
mod auth;
#[path = "access/passkey.rs"]
mod passkey;
#[path = "access/users.rs"]
mod users;
#[path = "access/oauth.rs"]
mod oauth;
#[path = "mail/mailbox/mod.rs"]
mod mailbox;
#[path = "mail/message/mod.rs"]
mod message;
#[path = "mail/compose.rs"]
mod compose;
#[path = "mail/signatures.rs"]
mod signatures;
#[path = "mail/office.rs"]
mod office;
#[path = "mail/replies.rs"]
mod replies;
#[path = "mail/away.rs"]
mod away;
#[path = "mail/clicks.rs"]
mod clicks;
#[path = "mail/query.rs"]
mod query;
#[path = "mail/contacts.rs"]
mod contacts;
#[path = "mail/openings.rs"]
mod openings;
#[path = "mail/drives.rs"]
mod drives;
#[path = "mail/discover.rs"]
mod discover;
#[path = "mail/zip.rs"]
mod zip;
#[path = "mail/imap/mod.rs"]
mod imap;
#[path = "sorting/topics/mod.rs"]
mod topics;
#[path = "sorting/links.rs"]
mod links;
#[path = "sorting/rules.rs"]
mod rules;
#[path = "sorting/spam.rs"]
mod spam;
#[path = "sorting/subscriptions.rs"]
mod subscriptions;
#[path = "sorting/habits.rs"]
mod habits;
#[path = "content/sanitize/mod.rs"]
mod sanitize;
#[path = "content/css.rs"]
mod css;
#[path = "content/images.rs"]
mod images;
#[path = "content/icons.rs"]
mod icons;
#[path = "content/trackers.rs"]
mod trackers;
#[path = "content/check/mod.rs"]
mod check;
#[path = "content/virus.rs"]
mod virus;
#[path = "content/codes.rs"]
mod codes;
#[path = "content/invoices/mod.rs"]
mod invoices;
#[path = "calendars/format/mod.rs"]
mod calendar;
#[path = "calendars/caldav/mod.rs"]
mod caldav;
#[path = "calendars/calendar_alerts.rs"]
mod calendar_alerts;
#[path = "calendars/scheduling/mod.rs"]
mod scheduling;
#[path = "calendars/suggest.rs"]
mod suggest;
#[path = "calendars/places.rs"]
mod places;
#[path = "alerts/sounds.rs"]
mod sounds;
#[path = "transfer/mod.rs"]
mod transfer;
#[path = "alerts/hub/mod.rs"]
mod hub;
#[path = "alerts/push.rs"]
mod push;
#[path = "storage/db/mod.rs"]
mod db;
#[path = "storage/cache.rs"]
mod cache;
#[path = "storage/crypto.rs"]
mod crypto;
#[path = "base/config.rs"]
mod config;
#[path = "base/network.rs"]
mod network;
#[path = "base/types.rs"]
mod types;
#[path = "base/error.rs"]
mod error;

use std::{net::SocketAddr, process::ExitCode};

fn prepara() -> Result<config::Config, String> { config::Config::da_ambiente(|n| std::env::var(n).ok()) }

/// More than the processors: on a small server a slow disk would otherwise stop two threads and, with them, every answer.
const CORSIE: usize = 8;

/// `posta copia <file>`: full copy of the database, even with the server running.
fn copia(dove: &str) -> Result<(), String> {
    let dati = std::path::PathBuf::from(std::env::var("POSTA_DATI").unwrap_or("./dati".into()));
    db::copia(&dati.join("posta.db"), std::path::Path::new(dove))?;
    println!("Copia pronta: {dove}\nDa sola non basta a leggere le password: conserva la chiave in un altro posto.");
    Ok(())
}
/// `posta copia <file> vinciraia99`: the same, in the shape vinciraia99's server opens. The data here stays as it is.
fn copia_per_lui(dove: &str) -> Result<(), String> {
    let (c, k, f) = archivio(dove)?;
    db::copia(&c.dati.join("posta.db"), &f)?;
    // A copy left halfway must not look like a good one.
    db::per_vinciraia99(&f, k).inspect_err(|_| { let _ = std::fs::remove_file(&f); })?;
    println!("Copia pronta per il server di vinciraia99 (dalla 1.28): {dove}\nServe la stessa chiave. Le firme decise da chi gestisce là non ci sono, quindi restano fuori.");
    Ok(())
}
fn archivio(copia: &str) -> Result<(config::Config, std::sync::Arc<crypto::Chiavi>, std::path::PathBuf), String> {
    let c = prepara()?;
    let k = std::sync::Arc::new(crypto::Chiavi::nuove(&c.chiave));
    Ok((c, k, copia.into()))
}
fn dentro(c: &db::Contenuto) -> String {
    let n = |n: usize, uno: &str, tanti: &str| format!("{n} {}", if n == 1 { uno } else { tanti });
    format!("{}, {}, {}, {} in uscita, {} a metà", n(c.utenti, "utente", "utenti"), n(c.caselle, "casella", "caselle"), n(c.calendari, "calendario collegato", "calendari collegati"), n(c.uscita, "messaggio", "messaggi"), c.a_meta)
}
/// `posta verifica <file>`: tries to open a copy with the current key, touching neither the copy nor the data.
fn verifica(copia: &str) -> Result<(), String> {
    let (c, k, f) = archivio(copia)?;
    let x = db::verifica(&c.dati, &f, k)?;
    println!("La copia è buona e si apre con questa chiave: {}.", dentro(&x));
    if x.caselle + x.calendari + x.uscita == 0 { println!("Non c'era niente di cifrato: che la chiave sia quella giusta non si può dire.") }
    Ok(())
}
/// `posta ripristina <file>`: with the server stopped, puts back the data of a copy.
fn ripristina(copia: &str) -> Result<(), String> {
    let (c, k, f) = archivio(copia)?;
    let (x, fermi, prima) = db::ripristina(&c.dati, &f, k)?;
    println!("Dati ripristinati: {}.", dentro(&x));
    if fermi > 0 { println!("{fermi} in attesa di partire: possono essere già partiti dopo la copia, quindi non ripartono da soli. Sono in \"In uscita\".") }
    if let Some(p) = prima { println!("Quelli di prima sono in {}: quando è tutto a posto si può eliminare.", p.display()) }
    Ok(())
}
/// `posta reimposta <utente>`: new random password and no second factor, for whoever is locked out.
fn reimposta(nome: &str) -> Result<(), String> {
    let c = prepara()?;
    let db = db::Archivio::apri(&c.dati.join("posta.db"), std::sync::Arc::new(crypto::Chiavi::nuove(&c.chiave))).map_err(|e| e.to_string())?;
    let (id, _) = db.utente_per_nome(&nome.to_lowercase()).map_err(|e| e.to_string())?.ok_or("utente non trovato")?;
    let nuova = crypto::b64u(&crypto::casuali::<15>());
    db.cambia_password(&id, &crypto::hash_password(&nuova)).and_then(|_| db.disattiva_totp(&id)).and_then(|_| db.togli_gettoni(&id)).and_then(|_| db.togli_tutte_passkey(&id)).and_then(|_| db.chiudi_altre(&id, "")).and_then(|_| db.segna(&id, "reset", false, "", "", "")).map_err(|e| e.to_string())?;
    println!("Nuova password di {nome}: {nuova}\nLa verifica in due passaggi è disattivata, le passkey sono state tolte e tutti i dispositivi e gli assistenti sono stati scollegati.");
    Ok(())
}
async fn servi() -> Result<(), String> {
    // Whoever managed to control another process of the same user must not be able to read the keys from this one.
    let _ = rustix::process::set_dumpable_behavior(rustix::process::DumpableBehavior::NotDumpable);
    let c = prepara()?;
    if let Err(e) = sanitize::uscita_a_parte("<p>prova</p>").await { tracing::error!(errore = %e, "il processo isolato che legge i messaggi non parte: i messaggi HTML non si vedranno") }
    let ascolto = c.ascolto;
    let centro = hub::Centro::nuovo(c).map_err(|e| e.to_string())?;
    let app = api::stato(centro.clone()).map_err(|e| e.to_string())?;
    centro.avvia().map_err(|e| e.to_string())?;
    let porta = tokio::net::TcpListener::bind(ascolto).await.map_err(|e| format!("{ascolto}: {e}"))?;
    tracing::info!("in ascolto su {}", porta.local_addr().map_err(|e| e.to_string())?);
    let fine = async {
        let mut t = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("segnali");
        tokio::select! { _ = t.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
    };
    let (fatto, finito) = tokio::sync::oneshot::channel();
    let s = std::future::IntoFuture::into_future(axum::serve(porta, api::rotte(app).into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(async move {
        fine.await;
        // Open channels don't end by themselves: after a few seconds we close anyway.
        tokio::spawn(async move {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(20), centro.ferma()).await;
            let _ = fatto.send(());
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            std::process::exit(0)
        });
    }));
    s.await.map_err(|e| e.to_string())?;
    let _ = finito.await;
    Ok(())
}
fn main() -> ExitCode {
    // The log goes to stderr: in the sanitizing process stdout carries only the result, and one extra line breaks it.
    tracing_subscriber::fmt().with_writer(std::io::stderr).with_target(false).with_ansi(false).with_max_level(if std::env::var("POSTA_DIARIO").is_ok_and(|v| v == "debug") { tracing::Level::DEBUG } else { tracing::Level::INFO }).init();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r = match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => tokio::runtime::Builder::new_multi_thread().worker_threads(CORSIE).enable_all().build().map_err(|e| e.to_string()).and_then(|r| r.block_on(servi())),
        // Internal use: see sanitize/.
        ["pulisci"] => sanitize::figlio(),
        // The same for virus.rs.
        ["esamina", dir] => virus::figlio(dir),
        ["regole", fonte, pronte] => virus::prepara(fonte, pronte),
        ["reimposta", nome] => reimposta(nome),
        ["copia", dove] => copia(dove),
        ["copia", dove, "vinciraia99"] => copia_per_lui(dove),
        ["verifica", file] => verifica(file),
        ["ripristina", file] => ripristina(file),
        _ => Err("uso: posta [reimposta <utente> | copia <file> [vinciraia99] | verifica <file> | ripristina <file>]".into()),
    };
    match r { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("posta: {e}"); ExitCode::FAILURE } }
}
