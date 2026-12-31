//! Folders where mail was imported, listed by date.
use super::*;

impl Mail {
    /// A page of a folder where mail was imported: old messages have the highest UIDs there, so the order comes
    /// from the dates. The mail server isn't asked to sort: many, Gmail among them, can't.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn by_date(
        &self,
        mut i: Lease,
        a: Open,
        mut p: Page,
        source: &ListSource,
        cursor: Option<&Position>,
        limit: usize,
        filter: &Filter,
    ) -> Outcome<Page> {
        p.by_date = true;
        let k = (source.mailbox.clone(), source.folder.clone());
        let mut dates =
            lock(&self.dates).get(&k).filter(|d| d.0 == a.validity).map(|d| d.1.clone()).unwrap_or_default();
        // Only what arrived since last time. "n:*" always returns the last message, even if already known.
        let last = dates.iter().map(|d| d.1).max().unwrap_or(0);
        let fresh = i.fetch(&format!("{}:*", last.saturating_add(1)), "UID INTERNALDATE", true).await?;
        dates.extend(fresh.into_iter().filter(|m| m.uid > last).map(|m| (m.arrival.unwrap_or(0), m.uid)));
        if dates.len() != a.exist as usize {
            let alive: HashSet<u32> = i.search(&[P::C("ALL")], true).await?.into_iter().collect();
            dates.retain(|d| alive.contains(&d.1));
        }
        dates.sort_unstable();
        lock(&self.dates).insert(k, (a.validity, dates.clone()));

        if !filter.text.is_empty() || filter.unread_count || source.star {
            let star = source.star.then(|| star_criterion(&i, &source.folder));
            let matches: HashSet<u32> =
                search_with_fallbacks(&mut i, filter, star.unwrap_or_default(), None).await?.into_iter().collect();
            dates.retain(|d| matches.contains(&d.1));
        }
        if let Some(c) = cursor.filter(|c| c.before_uid != u32::MAX) {
            // A bookmark from before the import has no date: the one of that message, or of the closest before it.
            let when = c
                .before_arrived
                .or_else(|| dates.iter().filter(|d| d.1 <= c.before_uid).max_by_key(|d| d.1).map(|d| d.0));
            dates.retain(|d| when.is_some_and(|q| *d < (q, c.before_uid)));
        }
        p.exhausted = dates.len() <= limit;
        let mut uid: Vec<u32> = dates[dates.len().saturating_sub(limit)..].iter().map(|d| d.1).collect();
        if uid.is_empty() {
            return Ok(p);
        }
        uid.sort_unstable();
        p.items = i
            .fetch(&compact_set(&uid), "UID FLAGS INTERNALDATE", true)
            .await?
            .into_iter()
            .map(|m| Entry { s: p.s, uid: m.uid, arrival: m.arrival.unwrap_or(0), flag: m.flag })
            .collect();
        p.items.sort_by_key(|v| std::cmp::Reverse((v.arrival, v.uid)));
        p.items.dedup_by_key(|v| v.uid);
        Ok(p)
    }
}
