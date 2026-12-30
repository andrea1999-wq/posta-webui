//! What the pages and the apps ask: lists by category, and changes to them.
use super::*;

pub(super) fn cursore_di(l: &Legame) -> String { format!("{}:{}:{}", l.arrivo, l.luogo, l.uid) }
pub(super) fn leggi_cursore(c: &str) -> Option<links::Segno> { let mut p = c.split(':'); let o = (p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?); p.next().is_none().then_some(o) }
pub(super) fn nome_pulito(n: &str) -> Esito<String> {
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    if (1..=40).contains(&n.chars().count()) { Ok(n) } else { Err(Errore::Dati(tr!("Scrivi un nome, al massimo di 40 lettere"))) }
}
pub(super) fn regole_pulite(l: Vec<Regola>) -> Esito<Vec<Regola>> {
    if l.len() > 20 { return Err(Errore::Dati(tr!("Richiesta non valida"))) }
    l.into_iter().map(|r| r.pulita().ok_or_else(|| Errore::Dati(tr!("Scrivi da 1 a 10 parole o frasi, di almeno 2 lettere")))).collect()
}

impl Posta {
    pub async fn argomenti_di(&self, u: &str) -> Esito<Value> {
        self.argomenti.con(&self.db, u, |s| {
            let topics = s.scelte.topics.iter().map(|t| {
                let (tutti, nuovi) = if s.scelte.on { self.db.conta_legami(numero(self.db.chiavi(), u, &t.id))? } else { (0, 0) };
                Ok(json!({"id": t.id, "name": if t.name.is_empty() { nome_di(&t.id).unwrap_or_default() } else { t.name.clone() }, "builtin": nome_di(&t.id).is_some(), "hidden": t.hidden, "rules": t.rules, "total": tutti, "unread": nuovi}))
            }).collect::<Esito<Vec<Value>>>()?;
            let tolte = SERIE.iter().filter(|x| !s.ce(x.id)).count();
            Ok(json!({"on": s.scelte.on, "available": true, "topics": topics, "suggestions": if s.scelte.on { s.proposte() } else { vec![] }, "removed": tolte, "preparing": s.scelte.on && !s.appreso.completo}))
        })
    }
    /// The number of a category, if it's there and they are on.
    pub(super) fn numero_di(&self, u: &str, quale: &str) -> Esito<Option<i64>> { self.argomenti.con(&self.db, u, |s| Ok((s.scelte.on && s.ce(quale)).then(|| numero(self.db.chiavi(), u, quale)))) }
    /// The messages of a category, from all mailboxes, newest first: which ones is known here, the rows come from the mail servers.
    pub async fn di_argomento(&self, u: &str, quale: &str, cursore: Option<&str>, limite: usize, non_letti: bool, testo: &str, solo: Option<&HashSet<String>>) -> Esito<Value> {
        let mut dopo = match cursore { None => None, Some(c) => Some(leggi_cursore(c).ok_or_else(|| Errore::Dati(tr!("Richiesta non valida")))?) };
        let (mut m, mut errori, mut altri) = (vec![], vec![], None);
        let Some(n) = self.numero_di(u, quale)? else { return Ok(json!({"messages": [], "related": [], "cursor": null, "errors": [], "reset": false})) };
        // Searching, the mail servers say which messages match, folder by folder.
        let trovate = if testo.trim().is_empty() { None } else { let (t, e) = self.cerca_nei_luoghi(u, self.db.luoghi_di(n)?.into_iter().filter(|x| solo.is_none_or(|s| s.contains(&x.casella))).collect(), testo, non_letti).await; errori = e; Some(t) };
        // Deleted elsewhere, the messages of a whole page may be gone: then the next one is read.
        for _ in 0..5 {
            let mut l: Vec<Legame> = vec![];
            while l.len() <= limite {
                let quanti = if trovate.is_some() || solo.is_some() { 1000 } else { limite + 1 };
                let p = self.db.pagina_legami(n, dopo, quanti, non_letti)?;
                let ultima = p.len() < quanti;
                dopo = p.last().map(|x| (x.arrivo, x.luogo, x.uid)).or(dopo);
                l.extend(p.into_iter().filter(|x| solo.is_none_or(|s| s.contains(&x.casella)) && trovate.as_ref().is_none_or(|t| t.get(&x.luogo).is_some_and(|t| t.contains(&x.uid)))));
                if ultima || trovate.is_none() && solo.is_none() { break }
            }
            altri = l.get(limite).and_then(|_| l.get(limite - 1)).map(cursore_di);
            l.truncate(limite);
            dopo = altri.as_deref().and_then(leggi_cursore);
            let (righe, e) = self.righe_dei_legami(u, l).await;
            m = righe;
            for e in e { if !errori.contains(&e) { errori.push(e) } }
            if !m.is_empty() || altri.is_none() || !errori.is_empty() { break }
        }
        self.rifinisci(u, &mut m)?;
        Ok(json!({"messages": m, "related": [], "cursor": altri, "errors": errori, "reset": false}))
    }
    /// The unread messages of a category, the newest first.
    pub fn da_leggere_di(&self, u: &str, quale: &str) -> Esito<Vec<Rif>> {
        let Some(n) = self.numero_di(u, quale)? else { return Ok(vec![]) };
        Ok(self.db.pagina_legami(n, None, 1000, true)?.into_iter().map(|x| Rif { account_id: x.casella, folder: x.cartella, uid: x.uid, uid_validity: x.validita }).collect())
    }
    /// Changes the user's choices. What follows from them is seen at once for the latest messages; the others wait for a quiet moment.
    pub async fn cambia_argomenti(&self, u: &str, f: impl FnOnce(&mut Scelte) -> Esito<()>) -> Esito<Value> {
        let riguarda = self.argomenti.con(&self.db, u, |s| {
            let mut nuove = s.scelte.clone();
            f(&mut nuove)?;
            self.db.imposta_argomenti(u, &nuove)?;
            let prima = std::mem::replace(&mut s.scelte, nuove);
            s.detti = Stato::detti(&s.scelte);
            let guarda = |s: &Scelte| s.topics.iter().filter(|t| t.guarda()).map(|t| Argomento { hidden: false, ..t.clone() }).collect::<Vec<_>>();
            let mut riguarda = guarda(&prima) != guarda(&s.scelte);
            for t in prima.topics.iter().filter(|t| !s.scelte.topics.iter().any(|x| x.id == t.id)) {
                let serie = nome_di(&t.id).is_some();
                // What a built-in one took by its own clues stays its own, in case it comes back.
                self.db.sciogli(u, numero(self.db.chiavi(), u, &t.id), if serie { links::NOME } else { links::NIENTE })?;
                if !serie { s.appreso.modello.dimentica(&t.id); s.cambiato = true }
                riguarda = true;
            }
            if riguarda { self.db.riguarda(u, links::NIENTE, links::REGOLA)? }
            Ok(riguarda)
        })?;
        if riguarda {
            let righe = self.righe_note(&self.db.da_riguardare(u, SUBITO)?);
            self.argomenti.arrivate(&self.db, u, &righe)?;
        }
        self.argomenti_di(u).await
    }
    pub async fn argomento_nuovo(&self, u: &str, nome: String, regole: Vec<Regola>) -> Esito<Value> {
        self.cambia_argomenti(u, |s| {
            if s.topics.len() >= MASSIMO { return Err(Errore::Dati(tr!("Al massimo 40 categorie"))) }
            s.topics.push(Argomento { id: crate::crypto::nuovo_id(), name: nome_pulito(&nome)?, rules: regole_pulite(regole)?, hidden: false });
            Ok(())
        }).await
    }
    pub async fn argomento_cambiato(&self, u: &str, id: &str, nome: String, regole: Vec<Regola>) -> Esito<Value> {
        self.cambia_argomenti(u, |s| {
            let t = s.topics.iter_mut().find(|t| t.id == id).ok_or_else(|| Errore::Dati(tr!("Questa categoria non c'è più")))?;
            let nome = nome_pulito(&nome)?;
            // Unchanged, a built-in one keeps following the language.
            t.name = if nome_di(id).is_some_and(|n| n == nome) { String::new() } else { nome };
            t.rules = regole_pulite(regole)?;
            Ok(())
        }).await
    }
    /// In the menu or not: the mail goes on being sorted there.
    pub async fn argomento_nel_menu(&self, u: &str, id: &str, si: bool) -> Esito<Value> {
        self.cambia_argomenti(u, |s| { s.topics.iter_mut().find(|t| t.id == id).ok_or_else(|| Errore::Dati(tr!("Questa categoria non c'è più")))?.hidden = !si; Ok(()) }).await
    }
    pub async fn argomento_via(&self, u: &str, id: &str) -> Esito<Value> {
        self.cambia_argomenti(u, |s| { s.topics.retain(|t| t.id != id); s.said.retain(|x| x.1 != id); Ok(()) }).await
    }
    /// From another server. Those of the file come first, as they were there; the user's own ones that aren't in it stay, and so do the built-in ones they had changed.
    pub async fn take_topics(&self, u: &str, on: bool, l: Vec<Argomento>) -> Esito<usize> {
        let mut n = 0;
        self.cambia_argomenti(u, |s| {
            let mut mine = std::mem::take(&mut s.topics);
            for t in l {
                let builtin = nome_di(&t.id).is_some();
                let Ok(name) = (if builtin && t.name.is_empty() { Ok(String::new()) } else { nome_pulito(&t.name) }) else { continue };
                let Ok(rules) = regole_pulite(t.rules) else { continue };
                if s.topics.len() >= MASSIMO || s.topics.iter().any(|x| if builtin { x.id == t.id } else { x.name == name }) { continue }
                let id = match mine.iter().position(|x| if builtin { x.id == t.id } else { x.name == name }) { Some(i) => mine.remove(i).id, None if builtin => t.id, None => crate::crypto::nuovo_id() };
                s.topics.push(Argomento { id, name, rules, hidden: t.hidden });
                n += 1;
            }
            mine.retain(|t| nome_di(&t.id).is_none() || !t.name.is_empty() || !t.rules.is_empty() || t.hidden);
            s.topics.extend(mine);
            s.topics.truncate(MASSIMO);
            s.on = on;
            Ok(())
        }).await?;
        Ok(n)
    }
    pub async fn argomenti_accesi(&self, u: &str, si: bool) -> Esito<Value> { self.cambia_argomenti(u, |s| { s.on = si; Ok(()) }).await }
    pub async fn argomenti_di_serie(&self, u: &str) -> Esito<Value> { self.cambia_argomenti(u, |s| { s.rimetti(); Ok(()) }).await }
    /// The user says where a message goes; `mittente`: from now on everything from that address.
    pub async fn argomento_detto(&self, u: &str, l: &[Rif], quale: Option<String>, mittente: bool) -> Esito<Value> {
        let mut quali: HashMap<Cartella, Vec<u32>> = HashMap::new();
        for r in l.iter().take(200) {
            self.db.possiede(u, &r.account_id)?;
            quali.entry((r.account_id.clone(), r.folder.clone(), r.uid_validity.clone())).or_default().push(r.uid);
        }
        let mut righe = vec![];
        for ((c, f, v), uids) in quali { righe.extend(self.riepiloghi(u, &Rif { account_id: c, folder: f, uid: 0, uid_validity: v }, &uids).await?) }
        if righe.is_empty() { return Err(Errore::Assente(tr!("Il messaggio non c'è più"))) }
        let quale = quale.unwrap_or_default();
        self.argomenti.con(&self.db, u, |s| {
            if !quale.is_empty() && !s.ce(&quale) { return Err(Errore::Dati(tr!("Questa categoria non c'è più"))) }
            let k = self.db.chiavi();
            let voci: Vec<Voce> = righe.iter().map(|r| s.voce(&self.db, u, r)).collect();
            // What they had taught was wrong.
            for v in &voci { s.impara(v, -1.0) }
            let mut nuove = s.scelte.clone();
            for r in &righe {
                nuove.dice(esa(&spam::quale(k, u, r)), &quale);
                if mittente && let Some(m) = spam::mittente(k, u, r) { nuove.dice(esa(&m), &quale) }
            }
            self.db.imposta_argomenti(u, &nuove)?;
            (s.detti, s.scelte) = (Stato::detti(&nuove), nuove);
            for v in &voci {
                s.impara(v, 1.0);
                if mittente && v.mittente != 0 { self.db.legami_del_mittente(u, v.mittente as i64, numero(k, u, &quale))?; }
            }
            for ((c, f, val), righe) in per_cartella(righe.iter()) {
                let Some(n) = self.db.luogo(&c, &f, &val)? else { continue };
                let nuovi: Vec<Nuovo> = righe.iter().map(|r| { let v = s.voce(&self.db, u, r); let (t, come) = s.scegli(&v); Nuovo { uid: r.uid, arrivo: r.arrivo, letto: r.seen, topic: numero(k, u, t), mittente: v.mittente as i64, come } }).collect();
                self.db.metti_legami(n, &nuovi)?;
            }
            Ok(())
        })?;
        self.argomenti_di(u).await
    }
}
