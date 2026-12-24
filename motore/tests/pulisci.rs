//! Il processo di pulizia scrive su stdout solo il risultato, anche quando chi legge l'HTML ha qualcosa da segnalare.
use std::{io::Write, process::{Command, Stdio}};

#[test]
fn una_tabella_scritta_male_non_sporca_il_risultato() {
    // Testo direttamente dentro <table>: html5ever avvisa "foster parenting not implemented".
    let lavoro = serde_json::json!({ "Uscita": { "html": "<table><div>ciao</div></table>" } });
    let mut p = Command::new(env!("CARGO_BIN_EXE_posta")).arg("pulisci").env_clear().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    p.stdin.take().unwrap().write_all(&serde_json::to_vec(&lavoro).unwrap()).unwrap();
    let o = p.wait_with_output().unwrap();
    assert!(o.status.success());
    let r: (String, String) = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&o.stdout)));
    assert!(r.0.contains("ciao"), "{}", r.0);
}
