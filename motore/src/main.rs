//! Posta: webmail personale. Un solo programma che parla IMAP e SMTP con le caselle dell'utente.
mod accesso;
mod api;
mod caldav;
mod calendario;
mod centro;
mod cifra;
mod config;
mod controllo;
mod css;
mod db;
mod errore;
mod imap;
mod immagini;
mod mcp;
mod messaggio;
mod microsoft;
mod passkey;
mod posta;
mod pulizia;
mod push;
mod rete;
mod ricerca;
mod scrivi;
mod tipi;

use std::{net::SocketAddr, process::ExitCode};

fn prepara() -> Result<config::Config, String> { config::Config::da_ambiente(|n| std::env::var(n).ok()) }

/// `posta copia <file>`: copia completa del database, anche con il server in funzione.
fn copia(dove: &str) -> Result<(), String> {
    let dati = std::path::PathBuf::from(std::env::var("POSTA_DATI").unwrap_or("./dati".into()));
    db::copia(&dati.join("posta.db"), std::path::Path::new(dove))?;
    println!("Copia pronta: {dove}\nDa sola non basta a leggere le password: conserva la chiave in un altro posto.");
    Ok(())
}
/// `posta reimposta <utente>`: nuova password casuale e niente doppio fattore, per chi resta chiuso fuori.
fn reimposta(nome: &str) -> Result<(), String> {
    let c = prepara()?;
    let db = db::Archivio::apri(&c.dati.join("posta.db"), std::sync::Arc::new(cifra::Chiavi::nuove(&c.chiave))).map_err(|e| e.to_string())?;
    let (id, _) = db.utente_per_nome(&nome.to_lowercase()).map_err(|e| e.to_string())?.ok_or("utente non trovato")?;
    let nuova = cifra::b64u(&cifra::casuali::<15>());
    db.cambia_password(&id, &cifra::hash_password(&nuova)).and_then(|_| db.disattiva_totp(&id)).and_then(|_| db.togli_gettoni(&id)).and_then(|_| db.togli_tutte_passkey(&id)).and_then(|_| db.chiudi_altre(&id, "")).and_then(|_| db.segna(&id, "reset", false, "", "", "")).map_err(|e| e.to_string())?;
    println!("Nuova password di {nome}: {nuova}\nLa verifica in due passaggi è disattivata, le passkey sono state tolte e tutti i dispositivi e gli assistenti sono stati scollegati.");
    Ok(())
}
async fn servi() -> Result<(), String> {
    // Chi riuscisse a comandare un altro processo dello stesso utente non deve poter leggere le chiavi da questo.
    let _ = rustix::process::set_dumpable_behavior(rustix::process::DumpableBehavior::NotDumpable);
    let c = prepara()?;
    if let Err(e) = pulizia::uscita_a_parte("<p>prova</p>").await { tracing::error!(errore = %e, "il processo isolato che legge i messaggi non parte: i messaggi HTML non si vedranno") }
    let ascolto = c.ascolto;
    let centro = centro::Centro::nuovo(c).map_err(|e| e.to_string())?;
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
        // I canali aperti non finiscono da soli: dopo pochi secondi si chiude comunque.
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
    tracing_subscriber::fmt().with_target(false).with_max_level(if std::env::var("POSTA_DIARIO").is_ok_and(|v| v == "debug") { tracing::Level::DEBUG } else { tracing::Level::INFO }).init();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r = match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => tokio::runtime::Runtime::new().map_err(|e| e.to_string()).and_then(|r| r.block_on(servi())),
        // Uso interno: vedi pulizia.rs.
        ["pulisci"] => pulizia::figlio(),
        ["reimposta", nome] => reimposta(nome),
        ["copia", dove] => copia(dove),
        _ => Err("uso: posta [reimposta <utente> | copia <file>]".into()),
    };
    match r { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("posta: {e}"); ExitCode::FAILURE } }
}
