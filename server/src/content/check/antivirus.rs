//! The antivirus: ClamAV if there is one, and the built-in lists.
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Virus { Pulito, Trovato(String), Guasto }

/// Talks to clamd on its socket: data goes through memory, no temporary file of ours.
pub(super) async fn chiedi(via: &Path, comando: &[u8], dati: Option<&[u8]>) -> std::io::Result<String> {
    let mut s = UnixStream::connect(via).await?;
    s.write_all(comando).await?;
    if let Some(d) = dati {
        let mut manda = async || -> std::io::Result<()> {
            for p in d.chunks(256 * 1024) { s.write_u32(p.len() as u32).await?; s.write_all(p).await?; }
            s.write_u32(0).await
        };
        // If it stops listening (too large) it still wrote why: read the answer.
        let _ = manda().await;
    }
    let mut r = vec![];
    s.take(4096).read_to_end(&mut r).await?;
    Ok(String::from_utf8_lossy(&r).trim_end_matches(['\0', '\n']).to_string())
}
pub(super) fn risposta(r: &str) -> Virus {
    let r = r.strip_prefix("stream: ").unwrap_or(r);
    match r.strip_suffix(" FOUND") { Some(v) => Virus::Trovato(v.trim().into()), None if r == "OK" => Virus::Pulito, None => Virus::Guasto }
}
pub async fn antivirus(via: &Path, dati: &[u8]) -> Virus {
    match tokio::time::timeout(Duration::from_secs(60), chiedi(via, b"zINSTREAM\0", Some(dati))).await {
        Ok(Ok(r)) => { let v = risposta(&r); if v == Virus::Guasto { tracing::warn!(risposta = %r, "antivirus") } v }
        Ok(Err(e)) => { tracing::warn!(errore = %e, "antivirus"); Virus::Guasto }
        Err(_) => { tracing::warn!("antivirus: tempo scaduto"); Virus::Guasto }
    }
}
/// How many days old the virus signatures are ("ClamAV 1.4.6/27500/Tue Dec 22 10:21:03 2026").
pub(super) fn eta_firme(r: &str, ora: i64) -> Option<i64> {
    let t = chrono::NaiveDateTime::parse_from_str(r.rsplit('/').next()?.trim(), "%a %b %e %H:%M:%S %Y").ok()?;
    Some((ora - t.and_utc().timestamp_millis()) / 86_400_000)
}
/// Reports that aren't known viruses but things the antivirus can't judge.
pub(super) fn nota_virus(v: &str, dove: &str) -> Nota {
    if !v.starts_with("Heuristics.") { return n(Danger, tr!("Virus trovato in {0}: {1}. Non aprirlo.", dove, v)) }
    if v.contains("Encrypted") { return n(Warning, tr!("{0} è protetto da password: l'antivirus non può guardarci dentro.", dove)) }
    if v.contains("Macros") { return n(Warning, tr!("{0} contiene macro, cioè piccoli programmi: aprilo solo se lo aspettavi e non attivarle.", dove)) }
    if v.contains("Limits") { return n(Warning, tr!("{0} è troppo grande o troppo annidato: l'antivirus non lo ha guardato tutto.", dove)) }
    if v.contains("Phishing") { return n(Warning, tr!("L'antivirus riconosce i tratti di una truffa in {0}.", dove)) }
    n(Warning, tr!("L'antivirus trova qualcosa di strano in {0}: {1}.", dove, v))
}
/// What the built-in antivirus found. True if it's certain enough that the attachment shouldn't be opened.
pub(super) fn nota_trovato(c: &Cosa, dove: &str) -> (Nota, bool) {
    match c {
        Cosa::Virus(v) => (n(Danger, tr!("Virus trovato in {0}: {1}. Non aprirlo.", dove, corto(v))), true),
        Cosa::MacroCheParte => (n(Danger, tr!("{0} contiene macro che partono da sole e avviano altri programmi: è così che si infetta un computer. Non aprirlo.", dove)), true),
        Cosa::PdfAvvia => (n(Danger, tr!("{0} prova ad avviare un programma quando lo apri. Non aprirlo.", dove)), true),
        Cosa::Programma => (n(Danger, tr!("{0} è un programma o può avviarne uno: aprilo solo se sai per certo cos'è.", dove)), false),
        Cosa::Sospetto(v) => (n(Warning, tr!("{0} somiglia a un file pericoloso ({1}): aprilo solo se sai per certo cos'è.", dove, corto(v))), false),
        Cosa::Macro => (n(Warning, tr!("{0} contiene macro, cioè piccoli programmi: aprilo solo se lo aspettavi e non attivarle.", dove)), false),
        Cosa::PdfCheParte => (n(Warning, tr!("{0} esegue uno script appena lo apri: aprilo solo se lo aspettavi.", dove)), false),
    }
}
/// The one built in and, if there is one, clamd. False if one of them couldn't answer.
pub(super) async fn virus(via: Option<&Path>, elenchi: Option<&Elenchi>, crudo: &[u8], m: &Letto, out: &mut Vec<Nota>, bloccati: &mut Vec<String>) -> bool {
    if via.is_none() && elenchi.is_none() { out.push(n(Info, tr!("Su questo server non c'è un antivirus: ho fatto solo gli altri controlli."))); return true }
    let nome = |i: usize| m.allegati.get(i).map_or(String::new(), |a| msg::nome_allegato(a.nome.as_deref(), &a.tipo, i));
    let (mut trovati, mut nomi, mut guasto, mut giorni) = (vec![], HashSet::new(), false, None);
    let mut blocca = |i: usize| { let x = nome(i); if !bloccati.contains(&x) { bloccati.push(x) } };
    // First the attachments one by one, to tell which; then the whole message, for what isn't an attachment.
    // A message built on purpose can have thousands: past the first ones checking the whole message is enough.
    if let Some(e) = elenchi {
        let file: Vec<(String, &[u8])> = m.allegati.iter().enumerate().take(30).map(|(i, a)| (nome(i), &a.dati[..])).collect();
        match e.guarda(&file).await {
            Ok(l) => for t in l {
                let fuori = tr!("«{0}»", corto(&nome(t.file)));
                let (x, grave) = nota_trovato(&t.cosa, &t.dentro.map_or(fuori.clone(), |d| tr!("«{0}», dentro {1}", corto(&d), fuori)));
                trovati.push(x);
                if grave { blocca(t.file) }
            },
            Err(e) => { tracing::warn!(errore = %e, "antivirus"); guasto = true }
        }
        giorni = e.eta();
    }
    if let Some(via) = via {
        for (i, a) in m.allegati.iter().enumerate().take(30) {
            match antivirus(via, &a.dati).await {
                Virus::Trovato(v) => { let x = nota_virus(&v, &tr!("«{0}»", corto(&nome(i)))); if x.level == Danger { blocca(i) } trovati.push(x); nomi.insert(v); }
                Virus::Guasto => { guasto = true; break }
                Virus::Pulito => {}
            }
        }
        if !guasto { match antivirus(via, crudo).await { Virus::Trovato(v) if !nomi.contains(&v) => trovati.push(nota_virus(&v, &tr!("questo messaggio"))), Virus::Guasto => guasto = true, _ => {} } }
        let v = tokio::time::timeout(Duration::from_secs(5), chiedi(via, b"zVERSION\0", None)).await;
        if !guasto && let Ok(Ok(r)) = v { giorni = giorni.max(eta_firme(&r, crate::types::adesso())) }
    }
    if guasto { out.push(n(Warning, tr!("L'antivirus non risponde: gli allegati non sono stati controllati del tutto."))) }
    else {
        if trovati.is_empty() { out.push(n(Bene, match m.allegati.len() { 0 => tr!("Nessun virus noto nel messaggio."), 1 => tr!("Nessun virus noto nel messaggio e nell'allegato."), k => tr!("Nessun virus noto nel messaggio e nei {0} allegati.", k) })) }
        if let Some(g) = giorni.filter(|g| *g > 7) { out.push(n(Warning, tr!("L'elenco dei virus noti è fermo da {0} giorni: il controllo vale meno.", g))) }
    }
    out.append(&mut trovati);
    !guasto
}
