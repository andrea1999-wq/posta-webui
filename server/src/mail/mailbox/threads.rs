//! Cursors, merging the pages of several mailboxes, and which messages belong together.
use super::*;

pub(super) fn renumber(mut p: Page, s: usize) -> Page {
    p.s = s;
    for v in &mut p.items {
        v.s = s
    }
    p
}

pub fn read_cursor(s: Option<&str>) -> Cursor {
    s.and_then(|s| URL_SAFE_NO_PAD.decode(s).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
pub(super) fn write_cursor(c: &Cursor) -> String {
    URL_SAFE_NO_PAD.encode(serde_json::to_vec(c).unwrap_or_default())
}

/// Merges the pages by date. Each source is always consumed from the highest to the lowest UID, so the
/// lowest consumed UID is an exact bookmark even if dates and UIDs disagree. Folders listed by date go from the
/// highest to the lowest (arrival, UID), and there the bookmark is both.
pub(super) fn merge_into(
    pages: Vec<Page>,
    list_sources: &[ListSource],
    limit: usize,
    before: &Cursor,
) -> (Vec<Entry>, Cursor, bool) {
    let mut code: Vec<_> = pages
        .into_iter()
        .map(|p| {
            let by_date = p.by_date;
            let first = p.items.first().map(|v| (v.uid.saturating_add(1), by_date.then_some(v.arrival)));
            (
                p.s,
                p.validity,
                p.exhausted,
                p.reset,
                first,
                p.items.into_iter().peekable(),
                None::<(u32, Option<i64>)>,
                by_date,
            )
        })
        .collect();
    let mut choices = vec![];
    while choices.len() < limit {
        let mut better: Option<(usize, i64)> = None;
        for (i, c) in code.iter_mut().enumerate() {
            if let Some(v) = c.5.peek()
                && better.is_none_or(|m| v.arrival > m.1)
            {
                better = Some((i, v.arrival))
            }
        }
        let Some((i, _)) = better else { break };
        let v = code[i].5.next().expect("appena vista");
        code[i].6 = Some((v.uid, code[i].7.then_some(v.arrival)));
        choices.push(v);
    }
    let (mut cursor, mut other) = (Cursor::new(), false);
    for (s, uid_validity, exhausted, reset, first, mut rest, last, _) in code {
        let k = list_sources[s].key();
        let old = before.get(&k).filter(|_| !reset).map(|p| (p.before_uid, p.before_arrived));
        let late = before.get(&k).is_some_and(|p| p.late);
        let done = rest.peek().is_none() && exhausted;
        other |= !done;
        let (before_uid, before_arrived) = last.or(old).or(first).unwrap_or((u32::MAX, None));
        cursor.insert(k, Position { uid_validity, before_uid, before_arrived, done, late });
    }
    (choices, cursor, other)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Field {
    References,
    InReplyTo,
    Id,
}
pub(super) type SearchTerm = (Field, String);
pub(super) fn terms(f: &Thread) -> Vec<SearchTerm> {
    let root = f.references.first().or(f.in_reply_to.as_ref()).or(f.message_id.as_ref());
    let mut t = vec![];
    if let Some(r) = root {
        t.push((Field::References, r.clone()));
        t.push((Field::Id, r.clone()))
    }
    if let Some(m) = &f.message_id {
        t.push((Field::InReplyTo, m.clone()))
    }
    if let Some(p) = &f.in_reply_to
        && Some(p) != root
    {
        t.push((Field::Id, p.clone()))
    }
    t.retain(|(_, i)| {
        i.len() <= 250 && i.starts_with('<') && i.ends_with('>') && i.bytes().all(|c| c.is_ascii_graphic())
    });
    t
}
/// Does this message belong to one of the conversations sought?
pub(super) fn touches(t: &HashSet<SearchTerm>, f: &Thread) -> bool {
    f.message_id.as_ref().is_some_and(|x| t.contains(&(Field::Id, x.clone())))
        || f.in_reply_to.as_ref().is_some_and(|x| t.contains(&(Field::InReplyTo, x.clone())))
        || f.references.iter().any(|x| t.contains(&(Field::References, x.clone())))
}
/// IMAP search only looks at whether the text is contained: here it's really checked.
pub(super) fn matches_term((c, id): &SearchTerm, f: &Thread) -> bool {
    match c {
        Field::Id => f.message_id.as_ref() == Some(id),
        Field::InReplyTo => f.in_reply_to.as_ref() == Some(id),
        Field::References => f.references.contains(id),
    }
}
