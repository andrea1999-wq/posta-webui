//! Whether somebody has answered a message of ours.
use super::*;

/// These headers answer `id`: written by someone else, and not by a program saying they are away. `mine`: our addresses, lowercase.
pub fn answers(head: &[u8], id: &str, mine: &HashSet<String>) -> bool {
    let r = msg::riepilogo(head, None, 0, None);
    if r.filo.in_reply_to.as_deref() != Some(id) && !r.filo.references.iter().any(|x| x == id) { return false }
    let program = String::from_utf8_lossy(head).to_lowercase().lines().any(|l| l.strip_prefix("auto-submitted:").is_some_and(|v| v.trim() != "no"));
    !program && r.from.iter().all(|a| !mine.contains(&a.address.to_lowercase()))
}
impl Posta {
    /// In every folder an answer may have ended up in: it may have been read, filed or thrown away since.
    pub async fn answered(&self, user: &str, account: &str, id: &str) -> Esito<bool> {
        let mine = self.db.miei_indirizzi(user)?;
        let mut i = self.presa_su(user, account, &linea_fondo(account)).await?;
        let l = i.elenco().await?;
        let mut folders: Vec<_> = l.iter().filter(|v| apribile(v)).map(|v| (uso_di(&l, v), v.path.clone())).filter(|x| !matches!(x.0, Some(Uso::Sent | Uso::Drafts | Uso::Junk | Uso::Flagged))).collect();
        folders.sort_by_key(|x| (x.0 != Some(Uso::Inbox), !matches!(x.0, Some(Uso::Archive | Uso::All))));
        for (_, f) in folders {
            match i.riapri(&f).await { Ok(a) if a.esistono > 0 => {} Ok(_) | Err(Errore::Server(_)) => continue, Err(e) => return Err(e) }
            let mut found = HashSet::new();
            // One at a time: not every server understands an OR.
            for k in ["HEADER IN-REPLY-TO ", "HEADER REFERENCES "] { match i.cerca(&[P::C(k), P::S(id)], true).await { Ok(l) => found.extend(l), Err(Errore::Server(_)) => {} Err(e) => return Err(e) } }
            let mut uids: Vec<u32> = found.into_iter().collect();
            if uids.is_empty() { continue }
            uids.sort_unstable();
            if i.prendi(&compatta(&uids[uids.len().saturating_sub(50)..]), &format!("UID {}", msg::INTESTAZIONI), true).await?.iter().filter_map(|m| m.sezioni.first()).any(|h| answers(h, id, &mine)) { return Ok(true) }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn who_answers() {
        let mine: HashSet<String> = ["anna@example.com".to_string()].into();
        let h = |x: &str| format!("Subject: Re: a\r\n{x}\r\n\r\n").into_bytes();
        let ok = |x: &str| answers(&h(x), "<1@example.com>", &mine);
        assert!(ok("From: b@altro.example\r\nIn-Reply-To: <1@example.com>") && ok("From: b@altro.example\r\nReferences: <0@x> <1@example.com>\r\nAuto-Submitted: no"));
        assert!(!ok("From: b@altro.example") && !ok("From: Anna <Anna@example.com>\r\nIn-Reply-To: <1@example.com>") && !ok("From: b@altro.example\r\nIn-Reply-To: <1@example.com>\r\nAuto-Submitted: auto-replied"));
    }
}
