//! Posta: personal webmail. A single program that speaks IMAP and SMTP with the user's mailboxes.
// First: the others use its `tr!` macro.
// Each folder is a component, explained in its README. Modules are declared here one by one, so that inside the code a module
// is still `crate::auth` and not `crate::access::auth`: the original project has them all in one place, and its changes merge here.
#[macro_use]
#[path = "base/language.rs"]
mod language;
#[path = "http/api/mod.rs"]
mod api;
#[path = "access/attempts.rs"]
mod attempts;
#[path = "access/auth.rs"]
mod auth;
#[path = "mail/away.rs"]
mod away;
#[path = "storage/cache.rs"]
mod cache;
#[path = "calendars/caldav/mod.rs"]
mod caldav;
#[path = "calendars/format/mod.rs"]
mod calendar;
#[path = "calendars/calendar_alerts.rs"]
mod calendar_alerts;
#[path = "content/check/mod.rs"]
mod check;
#[path = "mail/clicks.rs"]
mod clicks;
#[path = "content/codes.rs"]
mod codes;
#[path = "mail/compose.rs"]
mod compose;
#[path = "base/config.rs"]
mod config;
#[path = "mail/contacts.rs"]
mod contacts;
#[path = "sorting/corrections.rs"]
mod corrections;
#[path = "storage/crypto.rs"]
mod crypto;
#[path = "content/css.rs"]
mod css;
#[path = "storage/db/mod.rs"]
mod db;
#[path = "mail/discover.rs"]
mod discover;
#[path = "mail/drives.rs"]
mod drives;
#[path = "base/error.rs"]
mod error;
#[path = "sorting/habits.rs"]
mod habits;
#[path = "alerts/hub/mod.rs"]
mod hub;
#[path = "content/icons.rs"]
mod icons;
#[path = "content/images.rs"]
mod images;
#[path = "mail/imap/mod.rs"]
mod imap;
#[path = "content/invoices/mod.rs"]
mod invoices;
#[path = "sorting/links.rs"]
mod links;
#[path = "mail/mailbox/mod.rs"]
mod mailbox;
#[path = "http/mcp/mod.rs"]
mod mcp;
#[path = "mail/message/mod.rs"]
mod message;
#[path = "base/network.rs"]
mod network;
#[path = "access/oauth.rs"]
mod oauth;
#[path = "mail/office.rs"]
mod office;
#[path = "mail/openings.rs"]
mod openings;
#[path = "http/pages.rs"]
mod pages;
#[path = "access/passkey.rs"]
mod passkey;
#[path = "calendars/places.rs"]
mod places;
#[path = "alerts/push.rs"]
mod push;
#[path = "mail/query.rs"]
mod query;
#[path = "mail/replies.rs"]
mod replies;
#[path = "sorting/rules.rs"]
mod rules;
#[path = "content/sanitize/mod.rs"]
mod sanitize;
#[path = "calendars/scheduling/mod.rs"]
mod scheduling;
#[path = "mail/signatures.rs"]
mod signatures;
#[path = "alerts/sounds.rs"]
mod sounds;
#[path = "sorting/spam.rs"]
mod spam;
#[path = "sorting/subscriptions.rs"]
mod subscriptions;
#[path = "calendars/suggest.rs"]
mod suggest;
#[path = "sorting/topics/mod.rs"]
mod topics;
#[path = "content/trackers.rs"]
mod trackers;
#[path = "transfer/mod.rs"]
mod transfer;
#[path = "base/types.rs"]
mod types;
#[path = "http/updates.rs"]
mod updates;
#[path = "access/users.rs"]
mod users;
#[path = "content/virus/mod.rs"]
mod virus;
#[path = "mail/zip.rs"]
mod zip;

use std::{net::SocketAddr, process::ExitCode};

fn prepare() -> Result<config::Config, String> {
    config::Config::from_environment(|n| std::env::var(n).ok())
}

/// More than the processors: on a small server a slow disk would otherwise stop two threads and, with them, every answer.
const LANES: usize = 8;

/// `mail copy <file>`: full copy of the database, even with the server running.
fn copy(target: &str) -> Result<(), String> {
    let data = std::path::PathBuf::from(config::setting("POSTA_DATA").unwrap_or("./dati".into()));
    db::copy(&data.join("posta.db"), std::path::Path::new(target))?;
    println!("Copia pronta: {target}\nDa sola non basta a leggere le password: conserva la chiave in un altro posto.");
    Ok(())
}
/// `mail copy <file> vinciraia99`: the same, in the shape vinciraia99's server opens. The data here stays as it is.
fn copy_for_user(target: &str) -> Result<(), String> {
    let (c, k, f) = archive(target)?;
    db::copy(&c.data.join("posta.db"), &f)?;
    // A copy left halfway must not look like a good one.
    db::for_vinciraia99(&f, k).inspect_err(|_| {
        let _ = std::fs::remove_file(&f);
    })?;
    println!(
        "Copia pronta per il server di vinciraia99 (dalla 1.28): {target}\nServe la stessa chiave. Le firme decise da chi gestisce là non ci sono, quindi restano fuori."
    );
    Ok(())
}
fn archive(copy: &str) -> Result<(config::Config, std::sync::Arc<crypto::Keys>, std::path::PathBuf), String> {
    let c = prepare()?;
    let k = std::sync::Arc::new(crypto::Keys::new(&c.key));
    Ok((c, k, copy.into()))
}
fn describe_content(c: &db::Content) -> String {
    let n = |n: usize, single: &str, many: &str| format!("{n} {}", if n == 1 { single } else { many });
    format!(
        "{}, {}, {}, {} in uscita, {} a metà",
        n(c.users, "utente", "utenti"),
        n(c.mailboxes, "casella", "caselle"),
        n(c.calendars, "calendario collegato", "calendari collegati"),
        n(c.outgoing, "messaggio", "messaggi"),
        c.half_done
    )
}
/// `mail verify <file>`: tries to open a copy with the current key, touching neither the copy nor the data.
fn verify(copy: &str) -> Result<(), String> {
    let (c, k, f) = archive(copy)?;
    let x = db::verify(&c.data, &f, k)?;
    println!("La copia è buona e si apre con questa chiave: {}.", describe_content(&x));
    if x.mailboxes + x.calendars + x.outgoing == 0 {
        println!("Non c'era niente di cifrato: che la chiave sia quella giusta non si può dire.")
    }
    Ok(())
}
/// `mail restore <file>`: with the server stopped, puts back the data of a copy.
fn restore(copy: &str) -> Result<(), String> {
    let (c, k, f) = archive(copy)?;
    let (x, stopped, before) = db::restore(&c.data, &f, k)?;
    println!("Dati ripristinati: {}.", describe_content(&x));
    if stopped > 0 {
        println!(
            "{stopped} in attesa di partire: possono essere già partiti dopo la copia, quindi non ripartono da soli. Sono in \"In uscita\"."
        )
    }
    if let Some(p) = before {
        println!("Quelli di prima sono in {}: quando è tutto a posto si può eliminare.", p.display())
    }
    Ok(())
}
/// `mail reset <user>`: new random password and no second factor, for whoever is locked out.
fn reset(name: &str) -> Result<(), String> {
    let c = prepare()?;
    let db = db::Database::open(&c.data.join("posta.db"), std::sync::Arc::new(crypto::Keys::new(&c.key)))
        .map_err(|e| e.to_string())?;
    let (id, _) = db.user_by_name(&name.to_lowercase()).map_err(|e| e.to_string())?.ok_or("utente non trovato")?;
    let new = crypto::b64u(&crypto::random::<15>());
    db.change_password(&id, &crypto::hash_password(&new))
        .and_then(|_| db.disable_totp(&id))
        .and_then(|_| db.remove_tokens(&id))
        .and_then(|_| db.remove_all_passkeys(&id))
        .and_then(|_| db.close_others(&id, ""))
        .and_then(|_| db.mark(&id, "reset", false, "", "", ""))
        .map_err(|e| e.to_string())?;
    println!(
        "Nuova password di {name}: {new}\nLa verifica in due passaggi è disattivata, le passkey sono state tolte e tutti i dispositivi e gli assistenti sono stati scollegati."
    );
    Ok(())
}
async fn serve() -> Result<(), String> {
    // Whoever managed to control another process of the same user must not be able to read the keys from this one.
    let _ = rustix::process::set_dumpable_behavior(rustix::process::DumpableBehavior::NotDumpable);
    let c = prepare()?;
    if let Err(e) = sanitize::outgoing_apart("<p>prova</p>").await {
        tracing::error!(error = %e, "il processo isolato che legge i messaggi non parte: i messaggi HTML non si vedranno")
    }
    let listening = c.listening;
    let hub = hub::Hub::new(c).map_err(|e| e.to_string())?;
    let app = api::state(hub.clone()).map_err(|e| e.to_string())?;
    hub.start_up().map_err(|e| e.to_string())?;
    let port = tokio::net::TcpListener::bind(listening).await.map_err(|e| format!("{listening}: {e}"))?;
    tracing::info!("in ascolto su {}", port.local_addr().map_err(|e| e.to_string())?);
    let end = async {
        let mut t = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("segnali");
        tokio::select! { _ = t.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
    };
    let (done, finished) = tokio::sync::oneshot::channel();
    let s = std::future::IntoFuture::into_future(
        axum::serve(port, api::routes(app).into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(
            async move {
                end.await;
                // Open channels don't end by themselves: after a few seconds we close anyway.
                tokio::spawn(async move {
                    let _ = tokio::time::timeout(std::time::Duration::from_secs(20), hub.stop()).await;
                    let _ = done.send(());
                    tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                    std::process::exit(0)
                });
            },
        ),
    );
    s.await.map_err(|e| e.to_string())?;
    let _ = finished.await;
    Ok(())
}
/// The commands had Italian names up to 1.34: whoever has them in a script of their own changes nothing.
fn command_of_today(c: &str) -> &str {
    match c {
        "reimposta" => "reset",
        "copia" => "copy",
        "verifica" => "verify",
        "ripristina" => "restore",
        "pulisci" => "clean",
        "esamina" => "examine",
        "regole" => "rules",
        c => c,
    }
}
fn main() -> ExitCode {
    // The log goes to stderr: in the sanitizing process stdout carries only the result, and one extra line breaks it.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_target(false)
        .with_ansi(false)
        .with_max_level(if config::setting("POSTA_LOG").is_some_and(|v| v == "debug") {
            tracing::Level::DEBUG
        } else {
            tracing::Level::INFO
        })
        .init();
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    if let Some(c) = a.first_mut() {
        *c = command_of_today(c).into()
    }
    let r = match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => tokio::runtime::Builder::new_multi_thread()
            .worker_threads(LANES)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())
            .and_then(|r| r.block_on(serve())),
        // Internal use: see sanitize/.
        ["clean"] => sanitize::child(),
        // The same for virus.rs.
        ["examine", dir] => virus::child(dir),
        ["rules", source, ready] => virus::prepare(source, ready),
        ["reset", name] => reset(name),
        ["copy", target] => copy(target),
        ["copy", target, "vinciraia99"] => copy_for_user(target),
        ["verify", file] => verify(file),
        ["restore", file] => restore(file),
        _ => Err("uso: posta [reset <utente> | copy <file> [vinciraia99] | verify <file> | restore <file>]".into()),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("posta: {e}");
            ExitCode::FAILURE
        }
    }
}
