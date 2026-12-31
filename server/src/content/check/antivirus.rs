//! The antivirus: ClamAV if there is one, and the built-in lists.
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Virus {
    Cleaned,
    Match(String),
    Broken,
}

/// Talks to clamd on its socket: data goes through memory, no temporary file of ours.
pub(super) async fn ask(socket: &Path, command: &[u8], data: Option<&[u8]>) -> std::io::Result<String> {
    let mut s = UnixStream::connect(socket).await?;
    s.write_all(command).await?;
    if let Some(d) = data {
        let mut send_out = async || -> std::io::Result<()> {
            for p in d.chunks(256 * 1024) {
                s.write_u32(p.len() as u32).await?;
                s.write_all(p).await?;
            }
            s.write_u32(0).await
        };
        // If it stops listening (too large) it still wrote why: read the answer.
        let _ = send_out().await;
    }
    let mut r = vec![];
    s.take(4096).read_to_end(&mut r).await?;
    Ok(String::from_utf8_lossy(&r).trim_end_matches(['\0', '\n']).to_string())
}
pub(super) fn response(r: &str) -> Virus {
    let r = r.strip_prefix("stream: ").unwrap_or(r);
    match r.strip_suffix(" FOUND") {
        Some(v) => Virus::Match(v.trim().into()),
        None if r == "OK" => Virus::Cleaned,
        None => Virus::Broken,
    }
}
pub async fn antivirus(socket: &Path, data: &[u8]) -> Virus {
    match tokio::time::timeout(Duration::from_secs(60), ask(socket, b"zINSTREAM\0", Some(data))).await {
        Ok(Ok(r)) => {
            let v = response(&r);
            if v == Virus::Broken {
                tracing::warn!(response = %r, "antivirus")
            }
            v
        }
        Ok(Err(e)) => {
            tracing::warn!(error = %e, "antivirus");
            Virus::Broken
        }
        Err(_) => {
            tracing::warn!("antivirus: tempo scaduto");
            Virus::Broken
        }
    }
}
/// How many days old the virus signatures are ("ClamAV 1.4.6/27500/Tue Dec 22 10:21:03 2026").
pub(super) fn signatures_age(r: &str, now: i64) -> Option<i64> {
    let t = chrono::NaiveDateTime::parse_from_str(r.rsplit('/').next()?.trim(), "%a %b %e %H:%M:%S %Y").ok()?;
    Some((now - t.and_utc().timestamp_millis()) / 86_400_000)
}
/// Reports that aren't known viruses but things the antivirus can't judge.
pub(super) fn virus_note(v: &str, target: &str) -> Note {
    if !v.starts_with("Heuristics.") {
        return n(Danger, tr!("Virus trovato in {0}: {1}. Non aprirlo.", target, v));
    }
    if v.contains("Encrypted") {
        return n(Warning, tr!("{0} è protetto da password: l'antivirus non può guardarci dentro.", target));
    }
    if v.contains("Macros") {
        return n(
            Warning,
            tr!("{0} contiene macro, cioè piccoli programmi: aprilo solo se lo aspettavi e non attivarle.", target),
        );
    }
    if v.contains("Limits") {
        return n(Warning, tr!("{0} è troppo grande o troppo annidato: l'antivirus non lo ha guardato tutto.", target));
    }
    if v.contains("Phishing") {
        return n(Warning, tr!("L'antivirus riconosce i tratti di una truffa in {0}.", target));
    }
    n(Warning, tr!("L'antivirus trova qualcosa di strano in {0}: {1}.", target, v))
}
/// What the built-in antivirus found. True if it's certain enough that the attachment shouldn't be opened.
pub(super) fn match_note(c: &What, target: &str) -> (Note, bool) {
    match c {
        What::Virus(v) => (n(Danger, tr!("Virus trovato in {0}: {1}. Non aprirlo.", target, short(v))), true),
        What::SelfStartingMacro => (
            n(
                Danger,
                tr!(
                    "{0} contiene macro che partono da sole e avviano altri programmi: è così che si infetta un computer. Non aprirlo.",
                    target
                ),
            ),
            true,
        ),
        What::PdfLaunches => {
            (n(Danger, tr!("{0} prova ad avviare un programma quando lo apri. Non aprirlo.", target)), true)
        }
        What::Program => (
            n(Danger, tr!("{0} è un programma o può avviarne uno: aprilo solo se sai per certo cos'è.", target)),
            false,
        ),
        What::Suspicion(v) => (
            n(
                Warning,
                tr!("{0} somiglia a un file pericoloso ({1}): aprilo solo se sai per certo cos'è.", target, short(v)),
            ),
            false,
        ),
        What::Macro => (
            n(
                Warning,
                tr!("{0} contiene macro, cioè piccoli programmi: aprilo solo se lo aspettavi e non attivarle.", target),
            ),
            false,
        ),
        What::SelfStartingPdf => {
            (n(Warning, tr!("{0} esegue uno script appena lo apri: aprilo solo se lo aspettavi.", target)), false)
        }
    }
}
/// What it says, by the name of the rule or of the sign.
fn name_of(c: &What) -> (String, bool) {
    match c {
        What::Virus(v) => (v.clone(), true),
        What::Suspicion(v) => (v.clone(), false),
        c => (format!("{c:?}"), false),
    }
}
/// The one built in and, if there is one, clamd. False if one of them couldn't answer.
pub(super) async fn virus(
    socket: Option<&Path>,
    lists: Option<&Lists>,
    raw: &[u8],
    m: &Read,
    out: &mut Vec<Note>,
    blocked: &mut Vec<String>,
) -> bool {
    if socket.is_none() && lists.is_none() {
        out.push(n(Info, tr!("Su questo server non c'è un antivirus: ho fatto solo gli altri controlli.")));
        return true;
    }
    let name =
        |i: usize| m.attachments.get(i).map_or(String::new(), |a| msg::attachment_name(a.name.as_deref(), &a.kind, i));
    let (mut matches, mut names, mut broken, mut days) = (vec![], HashSet::new(), false, None);
    let regarding = |i: Option<usize>, what: String, certain: bool| {
        Some(About {
            area: "virus".into(),
            what,
            file: i.map(name),
            print: i.and_then(|i| Some(crate::crypto::sha256_hex(&m.attachments.get(i)?.data))),
            certain,
        })
    };
    let mut block = |i: usize| {
        let x = name(i);
        if !blocked.contains(&x) {
            blocked.push(x)
        }
    };
    // First the attachments one by one, to tell which; then the whole message, for what isn't an attachment.
    // A message built on purpose can have thousands: past the first ones checking the whole message is enough.
    if let Some(e) = lists {
        let file: Vec<(String, &[u8])> =
            m.attachments.iter().enumerate().take(30).map(|(i, a)| (name(i), &a.data[..])).collect();
        match e.look_at(&file).await {
            Ok(l) => {
                for t in l {
                    let outside = tr!("«{0}»", short(&name(t.file)));
                    let (mut x, serious) = match_note(
                        &t.what,
                        &t.inside.map_or(outside.clone(), |d| tr!("«{0}», dentro {1}", short(&d), outside)),
                    );
                    let (what, certain) = name_of(&t.what);
                    x.about = regarding(Some(t.file), what, certain);
                    matches.push(x);
                    if serious {
                        block(t.file)
                    }
                }
            }
            Err(e) => {
                tracing::warn!(error = %e, "antivirus");
                broken = true
            }
        }
        days = e.age();
    }
    if let Some(socket) = socket {
        for (i, a) in m.attachments.iter().enumerate().take(30) {
            match antivirus(socket, &a.data).await {
                Virus::Match(v) => {
                    let mut x = virus_note(&v, &tr!("«{0}»", short(&name(i))));
                    x.about = regarding(Some(i), v.clone(), x.level == Danger);
                    if x.level == Danger {
                        block(i)
                    }
                    matches.push(x);
                    names.insert(v);
                }
                Virus::Broken => {
                    broken = true;
                    break;
                }
                Virus::Cleaned => {}
            }
        }
        if !broken {
            match antivirus(socket, raw).await {
                Virus::Match(v) if !names.contains(&v) => {
                    let mut x = virus_note(&v, &tr!("questo messaggio"));
                    x.about = regarding(None, v, x.level == Danger);
                    matches.push(x)
                }
                Virus::Broken => broken = true,
                _ => {}
            }
        }
        let v = tokio::time::timeout(Duration::from_secs(5), ask(socket, b"zVERSION\0", None)).await;
        if !broken && let Ok(Ok(r)) = v {
            days = days.max(signatures_age(&r, crate::types::right_now()))
        }
    }
    if broken {
        out.push(n(Warning, tr!("L'antivirus non risponde: gli allegati non sono stati controllati del tutto.")))
    } else {
        if matches.is_empty() {
            out.push(n(
                Good,
                match m.attachments.len() {
                    0 => tr!("Nessun virus noto nel messaggio."),
                    1 => tr!("Nessun virus noto nel messaggio e nell'allegato."),
                    k => tr!("Nessun virus noto nel messaggio e nei {0} allegati.", k),
                },
            ))
        }
        if let Some(g) = days.filter(|g| *g > 7) {
            out.push(n(Warning, tr!("L'elenco dei virus noti è fermo da {0} giorni: il controllo vale meno.", g)))
        }
    }
    out.append(&mut matches);
    !broken
}
