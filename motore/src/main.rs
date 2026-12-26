//! Posta: webmail personale. Un solo programma che parla IMAP e SMTP con le caselle dell'utente.
// Per primo: gli altri usano la sua macro `tr!`.
#[macro_use]
mod lingua;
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
mod tracciatori;
mod iscrizioni;
mod letture;
mod mcp;
mod messaggio;
mod oauth;
mod pagine;
mod passkey;
mod posta;
mod pulizia;
mod push;
mod rete;
mod ricerca;
mod scrivi;
mod spam;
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
fn archivio(copia: &str) -> Result<(config::Config, std::sync::Arc<cifra::Chiavi>, std::path::PathBuf), String> {
    let c = prepara()?;
    let k = std::sync::Arc::new(cifra::Chiavi::nuove(&c.chiave));
    Ok((c, k, copia.into()))
}
fn dentro(c: &db::Contenuto) -> String {
    let n = |n: usize, uno: &str, tanti: &str| format!("{n} {}", if n == 1 { uno } else { tanti });
    format!("{}, {}, {}, {} in uscita, {} a metà", n(c.utenti, "utente", "utenti"), n(c.caselle, "casella", "caselle"), n(c.calendari, "calendario collegato", "calendari collegati"), n(c.uscita, "messaggio", "messaggi"), c.a_meta)
}
/// `posta verifica <file>`: prova a riaprire una copia con la chiave di adesso, senza toccare né la copia né i dati.
fn verifica(copia: &str) -> Result<(), String> {
    let (c, k, f) = archivio(copia)?;
    let x = db::verifica(&c.dati, &f, k)?;
    println!("La copia è buona e si apre con questa chiave: {}.", dentro(&x));
    if x.caselle + x.calendari + x.uscita == 0 { println!("Non c'era niente di cifrato: che la chiave sia quella giusta non si può dire.") }
    Ok(())
}
/// `posta ripristina <file>`: a server fermo, rimette i dati di una copia.
fn ripristina(copia: &str) -> Result<(), String> {
    let (c, k, f) = archivio(copia)?;
    let (x, fermi, prima) = db::ripristina(&c.dati, &f, k)?;
    println!("Dati ripristinati: {}.", dentro(&x));
    if fermi > 0 { println!("{fermi} in attesa di partire: possono essere già partiti dopo la copia, quindi non ripartono da soli. Sono in \"In uscita\".") }
    if let Some(p) = prima { println!("Quelli di prima sono in {}: quando è tutto a posto si può eliminare.", p.display()) }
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
    // Il registro va su stderr: nel processo di pulizia stdout porta solo il risultato, e una riga in più lo rovina.
    tracing_subscriber::fmt().with_writer(std::io::stderr).with_target(false).with_max_level(if std::env::var("POSTA_DIARIO").is_ok_and(|v| v == "debug") { tracing::Level::DEBUG } else { tracing::Level::INFO }).init();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r = match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => tokio::runtime::Runtime::new().map_err(|e| e.to_string()).and_then(|r| r.block_on(servi())),
        // Uso interno: vedi pulizia.rs.
        ["pulisci"] => pulizia::figlio(),
        ["reimposta", nome] => reimposta(nome),
        ["copia", dove] => copia(dove),
        ["verifica", file] => verifica(file),
        ["ripristina", file] => ripristina(file),
        _ => Err("uso: posta [reimposta <utente> | copia <file> | verifica <file> | ripristina <file>]".into()),
    };
    match r { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("posta: {e}"); ExitCode::FAILURE } }
}
