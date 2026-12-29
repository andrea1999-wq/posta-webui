//! Folders and what each is for.
use super::*;

pub(super) fn nome_corto(v: &VoceLista) -> &str {
    if v.delim.is_empty() { &v.path } else { v.path.rsplit(v.delim.as_str()).next().unwrap_or(&v.path) }
}
pub(super) fn dichiarato(v: &VoceLista) -> Option<Uso> {
    if v.path == "INBOX" { return Some(Uso::Inbox) }
    [("\\sent", Uso::Sent), ("\\drafts", Uso::Drafts), ("\\trash", Uso::Trash), ("\\archive", Uso::Archive), ("\\junk", Uso::Junk), ("\\all", Uso::All), ("\\flagged", Uso::Flagged), ("\\snoozed", Uso::Snoozed)]
        .into_iter().find(|(a, _)| v.attr.contains(*a)).map(|x| x.1)
}
pub(super) fn per_nome(v: &VoceLista) -> Option<Uso> { uso_del_nome(nome_corto(v)) }
pub fn uso_del_nome(nome: &str) -> Option<Uso> {
    Some(match nome.to_lowercase().as_str() {
        "sent" | "sent items" | "sent mail" | "sent messages" | "inviati" | "inviata" | "posta inviata" | "gesendet" | "gesendete objekte" | "gesendete elemente" | "envoyés" => Uso::Sent,
        "draft" | "drafts" | "bozze" | "entwürfe" | "brouillons" => Uso::Drafts,
        "trash" | "deleted" | "deleted items" | "deleted messages" | "bin" | "cestino" | "posta eliminata" | "papierkorb" | "gelöschte objekte" | "gelöschte elemente" | "corbeille" => Uso::Trash,
        "archive" | "archives" | "archivio" | "archiv" => Uso::Archive,
        "junk" | "spam" | "junk e-mail" | "junk email" | "bulk mail" | "posta indesiderata" | "indesiderata" => Uso::Junk,
        "snoozed" | "posticipati" | "zurückgestellt" => Uso::Snoozed,
        _ => return None,
    })
}
/// One use, one folder: the name counts only if the server doesn't already declare another (Archive and Archivio together).
pub fn uso_di(l: &[VoceLista], v: &VoceLista) -> Option<Uso> {
    dichiarato(v).or_else(|| per_nome(v).filter(|u| cartella_per(l, *u).is_some_and(|x| x.path == v.path)))
}
pub fn cartella_per(l: &[VoceLista], uso: Uso) -> Option<&VoceLista> {
    l.iter().find(|v| dichiarato(v) == Some(uso)).or_else(|| l.iter().find(|v| apribile(v) && dichiarato(v).is_none() && per_nome(v) == Some(uso)))
}
/// Spam and trash, including their subfolders and duplicates recognised only by name. `None`: unknown folder.
pub(super) fn sospetta(l: &[VoceLista], cartella: &str) -> Option<bool> {
    l.iter().any(|v| v.path == cartella).then(|| l.iter().any(|v| {
        matches!(dichiarato(v).or_else(|| per_nome(v)), Some(Uso::Junk | Uso::Trash))
            && cartella.strip_prefix(v.path.as_str()).is_some_and(|r| r.is_empty() || !v.delim.is_empty() && r.starts_with(v.delim.as_str()))
    }))
}
pub fn apribile(v: &VoceLista) -> bool { !v.attr.contains("\\noselect") && !v.attr.contains("\\nonexistent") }
/// Some servers refuse complicated searches: try simpler and simpler ones.
/// The folders searched for starred messages. Gmail's "All mail" has everything the labels have.
pub(super) fn con_stelle(l: &[VoceLista]) -> Vec<String> {
    if let Some(t) = l.iter().find(|x| apribile(x) && uso_di(l, x) == Some(Uso::All) && gmail_tutti(&x.path)) { return vec!["INBOX".into(), t.path.clone()] }
    let mut v: Vec<(bool, &str)> = l.iter().filter(|x| apribile(x) && x.path != "INBOX" && sospetta(l, &x.path) != Some(true)).filter_map(|x| {
        let u = uso_di(l, x);
        (!matches!(u, Some(Uso::All | Uso::Flagged | Uso::Drafts))).then_some((u.is_none(), x.path.as_str()))
    }).collect();
    v.sort_unstable();
    std::iter::once("INBOX".to_string()).chain(v.into_iter().take(MAX_SCALDATE).map(|x| x.1.to_string())).collect()
}

impl Posta {
    pub(super) async fn voci(&self, utente: &str, casella: &str, fresche: bool) -> Esito<Arc<Vec<VoceLista>>> {
        self.db.possiede(utente, casella)?;
        let l = self.linea(casella);
        if !fresche && let Some((t, v)) = &*blocca(&l.cartelle) && t.elapsed() < Duration::from_secs(600) { return Ok(v.clone()) }
        let v = Arc::new(self.presa_su(utente, casella, &linea_elenco(casella)).await?.elenco().await?);
        *blocca(&l.cartelle) = Some((Instant::now(), v.clone()));
        Ok(v)
    }
    pub async fn cartelle(&self, utente: &str, casella: &str) -> Value {
        match self.voci(utente, casella, true).await {
            Err(e) => json!({"accountId": casella, "folders": [], "error": e.to_string()}),
            Ok(l) => {
                let f: Vec<Cartella> = l.iter().map(|v| {
                    let n = nome_corto(v);
                    let su = v.path.strip_suffix(n).and_then(|p| p.strip_suffix(v.delim.as_str())).unwrap_or("");
                    Cartella { path: v.path.clone(), name: n.into(), delimiter: v.delim.clone(), parent_path: su.into(), special_use: uso_di(&l, v), selectable: apribile(v), unread: v.non_letti, total: v.totale }
                }).collect();
                json!({"accountId": casella, "folders": f})
            }
        }
    }
    /// A special folder: first the one declared by the server, then the one with the right name.
    pub async fn speciale(&self, utente: &str, casella: &str, uso: Uso) -> Esito<Option<String>> {
        let l = self.voci(utente, casella, false).await?;
        Ok(cartella_per(&l, uso).map(|v| v.path.clone()))
    }
    /// As above, but creates it if missing. True if it's new.
    pub async fn assicura(&self, utente: &str, casella: &str, uso: Uso) -> Esito<(String, bool)> {
        if let Some(p) = self.speciale(utente, casella, uso).await? { return Ok((p, false)) }
        // Gmail has no archive: archiving means leaving the message in "All mail".
        if uso == Uso::Archive && let Some(p) = self.speciale(utente, casella, Uso::All).await? { return Ok((p, false)) }
        let nome = if uso == Uso::Archive { "Archive" } else { "Snoozed" };
        let p = self.presa(utente, casella).await?.crea(nome).await.map_err(|e| Errore::Server(tr!("In questa casella manca la cartella {0} e non si è potuta creare: {1}", nome, e)))?;
        let _ = self.voci(utente, casella, true).await;
        Ok((p, true))
    }
    pub async fn uso(&self, utente: &str, casella: &str, cartella: &str) -> Option<Uso> {
        let l = self.voci(utente, casella, false).await.ok()?;
        l.iter().find(|v| v.path == cartella).and_then(|v| uso_di(&l, v))
    }
    /// The sent folder of each mailbox. A mailbox that doesn't answer stays in the list, so the error is visible.
    pub async fn inviati(&self, utente: &str, caselle: &[String]) -> Vec<Sorgente> { self.di_tutte(utente, caselle, Uso::Sent, "Sent").await }
    /// As above, for spam.
    pub async fn spam(&self, utente: &str, caselle: &[String]) -> Vec<Sorgente> { self.di_tutte(utente, caselle, Uso::Junk, "Junk").await }
    pub async fn cestino(&self, utente: &str, caselle: &[String]) -> Vec<Sorgente> { self.di_tutte(utente, caselle, Uso::Trash, "Trash").await }
    pub async fn bozze(&self, utente: &str, caselle: &[String]) -> Vec<Sorgente> { self.di_tutte(utente, caselle, Uso::Drafts, "Drafts").await }
    /// Every folder where a starred message may be, except spam, trash and drafts.
    pub async fn stellate(&self, utente: &str, caselle: &[String]) -> Vec<Sorgente> {
        futures::future::join_all(caselle.iter().map(|c| async move {
            let l = self.voci_note(utente, c).await;
            // A mailbox that doesn't answer stays in the list, so the error is visible.
            let cartelle = l.map_or_else(|_| vec!["INBOX".into()], |l| con_stelle(&l));
            cartelle.into_iter().map(|p| Sorgente { casella: c.clone(), cartella: p, stella: true }).collect::<Vec<_>>()
        })).await.into_iter().flatten().collect()
    }
    /// How many starred messages are still unread. A mailbox that doesn't answer isn't counted.
    pub async fn stelle_da_leggere(&self, utente: &str, caselle: &[String]) -> usize {
        futures::future::join_all(caselle.iter().map(|c| async move {
            let conta = async {
                let l = self.voci(utente, c, false).await?;
                let mut i = self.presa_su(utente, c, &linea_fili(c)).await?;
                let mut n = 0;
                // Where nothing is unread there's nothing to look for.
                for p in con_stelle(&l).into_iter().filter(|p| p == "INBOX" || l.iter().any(|v| v.path == *p && v.non_letti != Some(0))) {
                    if i.riapri(&p).await?.esistono == 0 { continue }
                    let s = criterio_stella(&i, &p);
                    n += cerca_con_ripieghi(&mut i, &Filtro { non_letti: true, ..Default::default() }, s, None).await?.len();
                }
                Ok::<_, Errore>(n)
            };
            timeout(Duration::from_secs(30), conta).await.ok().and_then(Result::ok).unwrap_or(0)
        })).await.into_iter().sum()
    }
    /// Folder names, even if not so recent: a click must not wait for the mail server to list them again.
    pub(super) async fn voci_note(&self, utente: &str, casella: &str) -> Esito<Arc<Vec<VoceLista>>> {
        self.db.possiede(utente, casella)?;
        let note = blocca(&self.linea(casella).cartelle).as_ref().map(|(_, v)| v.clone());
        match note { Some(v) => Ok(v), None => self.voci(utente, casella, false).await }
    }
    pub(super) async fn di_tutte(&self, utente: &str, caselle: &[String], uso: Uso, di_solito: &str) -> Vec<Sorgente> {
        futures::future::join_all(caselle.iter().map(|c| async move {
            let cartella = match self.voci_note(utente, c).await { Ok(l) => cartella_per(&l, uso)?.path.clone(), Err(_) => di_solito.into() };
            Some(Sorgente::nuova(c, cartella))
        })).await.into_iter().flatten().collect()
    }
}
