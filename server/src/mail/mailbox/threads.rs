//! Cursors, merging the pages of several mailboxes, and which messages belong together.
use super::*;

pub(super) fn rinumera(mut p: Pagina, s: usize) -> Pagina { p.s = s; for v in &mut p.voci { v.s = s } p }

pub fn leggi_cursore(s: Option<&str>) -> Cursore {
    s.and_then(|s| URL_SAFE_NO_PAD.decode(s).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
pub(super) fn scrivi_cursore(c: &Cursore) -> String { URL_SAFE_NO_PAD.encode(serde_json::to_vec(c).unwrap_or_default()) }

/// Merges the pages by date. Each source is always consumed from the highest to the lowest UID, so the
/// lowest consumed UID is an exact bookmark even if dates and UIDs disagree. Folders listed by date go from the
/// highest to the lowest (arrival, UID), and there the bookmark is both.
pub(super) fn fondi(pagine: Vec<Pagina>, sorgenti: &[Sorgente], limite: usize, prima: &Cursore) -> (Vec<Voce>, Cursore, bool) {
    let mut code: Vec<_> = pagine.into_iter().map(|p| {
        let per_data = p.per_data;
        let primo = p.voci.first().map(|v| (v.uid.saturating_add(1), per_data.then_some(v.arrivo)));
        (p.s, p.validita, p.esaurita, p.azzerata, primo, p.voci.into_iter().peekable(), None::<(u32, Option<i64>)>, per_data)
    }).collect();
    let mut scelte = vec![];
    while scelte.len() < limite {
        let mut meglio: Option<(usize, i64)> = None;
        for (i, c) in code.iter_mut().enumerate() {
            if let Some(v) = c.5.peek() && meglio.is_none_or(|m| v.arrivo > m.1) { meglio = Some((i, v.arrivo)) }
        }
        let Some((i, _)) = meglio else { break };
        let v = code[i].5.next().expect("appena vista");
        code[i].6 = Some((v.uid, code[i].7.then_some(v.arrivo)));
        scelte.push(v);
    }
    let (mut cursore, mut altro) = (Cursore::new(), false);
    for (s, uid_validity, esaurita, azzerata, primo, mut resto, ultimo, _) in code {
        let k = sorgenti[s].chiave();
        let vecchio = prima.get(&k).filter(|_| !azzerata).map(|p| (p.before_uid, p.before_arrived));
        let tardi = prima.get(&k).is_some_and(|p| p.tardi);
        let done = resto.peek().is_none() && esaurita;
        altro |= !done;
        let (before_uid, before_arrived) = ultimo.or(vecchio).or(primo).unwrap_or((u32::MAX, None));
        cursore.insert(k, Posizione { uid_validity, before_uid, before_arrived, done, tardi });
    }
    (scelte, cursore, altro)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Campo { Riferimenti, Risposta, Id }
pub(super) type Termine = (Campo, String);
pub(super) fn termini(f: &Filo) -> Vec<Termine> {
    let radice = f.references.first().or(f.in_reply_to.as_ref()).or(f.message_id.as_ref());
    let mut t = vec![];
    if let Some(r) = radice { t.push((Campo::Riferimenti, r.clone())); t.push((Campo::Id, r.clone())) }
    if let Some(m) = &f.message_id { t.push((Campo::Risposta, m.clone())) }
    if let Some(p) = &f.in_reply_to && Some(p) != radice { t.push((Campo::Id, p.clone())) }
    t.retain(|(_, i)| i.len() <= 250 && i.starts_with('<') && i.ends_with('>') && i.bytes().all(|c| c.is_ascii_graphic()));
    t
}
/// Does this message belong to one of the conversations sought?
pub(super) fn tocca(t: &HashSet<Termine>, f: &Filo) -> bool {
    f.message_id.as_ref().is_some_and(|x| t.contains(&(Campo::Id, x.clone()))) || f.in_reply_to.as_ref().is_some_and(|x| t.contains(&(Campo::Risposta, x.clone()))) || f.references.iter().any(|x| t.contains(&(Campo::Riferimenti, x.clone())))
}
/// IMAP search only looks at whether the text is contained: here it's really checked.
pub(super) fn corrisponde((c, id): &Termine, f: &Filo) -> bool {
    match c { Campo::Id => f.message_id.as_ref() == Some(id), Campo::Risposta => f.in_reply_to.as_ref() == Some(id), Campo::Riferimenti => f.references.contains(id) }
}
