//! The rows of the lists kept in memory. There is one copy of each: this store, the lists kept ready and the
//! conversations all point to it.
use super::*;

/// Mailbox, folder and UIDVALIDITY.
pub(super) type FolderKey = (String, String, String);

pub(super) fn folder_key(s: &ListSource, validity: &str) -> FolderKey {
    (s.mailbox.clone(), s.folder.clone(), validity.to_string())
}

/// `round` grows at every request: rows not asked for in a long time are the first to go.
#[derive(Default)]
pub(super) struct KnownRows {
    folders: HashMap<FolderKey, HashMap<u32, (u64, Row)>>,
    round: u64,
}

impl KnownRows {
    pub(super) fn next_round(&mut self) {
        self.round += 1;
    }

    pub(super) fn missing(&self, folder: &FolderKey, uids: &[u32]) -> Vec<u32> {
        match self.folders.get(folder) {
            Some(rows) => uids.iter().copied().filter(|uid| !rows.contains_key(uid)).collect(),
            None => uids.to_vec(),
        }
    }

    pub(super) fn get(&self, folder: &FolderKey, uid: u32) -> Option<&Row> {
        self.folders.get(folder)?.get(&uid).map(|(_, row)| row)
    }

    /// Those there are among these, which count as just used.
    pub(super) fn get_many(&mut self, folder: &FolderKey, uids: &[u32]) -> HashMap<u32, Row> {
        let round = self.round;
        let Some(rows) = self.folders.get_mut(folder) else { return HashMap::new() };
        let mut found = HashMap::with_capacity(uids.len());
        for uid in uids {
            if let Some((used, row)) = rows.get_mut(uid) {
                *used = round;
                found.insert(*uid, row.clone());
            }
        }
        found
    }

    /// Back from the disk: what is already here is newer.
    pub(super) fn restore(&mut self, folder: FolderKey, rows: Vec<(u32, Row)>) {
        let round = self.round;
        let known = self.folders.entry(folder).or_default();
        for (uid, row) in rows {
            known.entry(uid).or_insert((round, row));
        }
    }

    pub(super) fn keep(&mut self, folder: &FolderKey, rows: impl IntoIterator<Item = Row>) {
        let round = self.round;
        if !self.folders.contains_key(folder) {
            self.folders.insert(folder.clone(), HashMap::new());
        }
        let known = self.folders.get_mut(folder).expect("just added");
        known.extend(rows.into_iter().map(|row| (row.uid, (round, row))));
    }

    /// Read or starred since: whoever asks next shares this copy, instead of correcting one of its own.
    pub(super) fn replace<'a>(&mut self, folder: &FolderKey, rows: impl Iterator<Item = &'a Row>) {
        let Some(known) = self.folders.get_mut(folder) else { return };
        for row in rows {
            if let Some((_, old)) = known.get_mut(&row.uid).filter(|(_, old)| !Arc::ptr_eq(old, row)) {
                *old = row.clone();
            }
        }
    }

    /// Past the maximum, the half not used for longest goes.
    pub(super) fn shrink(&mut self) {
        let mut rounds: Vec<u64> =
            self.folders.values().flat_map(|rows| rows.values().map(|(used, _)| *used)).collect();
        if rounds.len() <= MAX_SUMMARIES {
            return;
        }
        let middle = rounds.len() / 2;
        let threshold = *rounds.select_nth_unstable(middle).1;
        let current = self.round;
        for rows in self.folders.values_mut() {
            rows.retain(|_, (used, _)| *used > threshold || *used == current);
        }
        self.folders.retain(|_, rows| !rows.is_empty());
    }

    pub(super) fn forget_mailbox(&mut self, mailbox: &str) {
        self.folders.retain(|key, _| key.0 != mailbox);
    }

    /// These messages of a folder, whatever its UIDVALIDITY.
    pub(super) fn of_folder(&self, mailbox: &str, folder: &str, uids: &HashSet<u32>) -> Vec<Row> {
        let folders = self.folders.iter().filter(|(key, _)| key.0 == mailbox && key.1 == folder);
        folders.flat_map(|(_, rows)| uids.iter().filter_map(|uid| rows.get(uid))).map(|(_, row)| row.clone()).collect()
    }
}

/// The flags the mail server has just told. The row is copied only if something really changed.
pub(super) fn with_flag(row: &mut Row, flags: &HashSet<String>) {
    let [seen, flagged, answered, draft] = ["\\seen", "\\flagged", "\\answered", "\\draft"].map(|f| flags.contains(f));
    if (row.seen, row.flagged, row.answered, row.draft) != (seen, flagged, answered, draft) {
        let row = Arc::make_mut(row);
        (row.seen, row.flagged, row.answered, row.draft) = (seen, flagged, answered, draft);
    }
}

/// Would a page show the same thing?
pub(super) fn equal(a: &[Row], b: &[Row]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            Arc::ptr_eq(a, b)
                || (&a.folder, a.uid, a.seen, a.flagged, a.answered)
                    == (&b.folder, b.uid, b.seen, b.flagged, b.answered)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(uid: u32) -> Row {
        let mut row = msg::summary(b"Subject: a\r\n\r\n", Some(1), 10, None);
        (row.account_id, row.folder, row.uid_validity, row.uid) = ("a".into(), "INBOX".into(), "1".into(), uid);
        Arc::new(row)
    }

    #[test]
    fn one_copy_until_something_changes() {
        let key = folder_key(&ListSource::new("a", "INBOX"), "1");
        let mut known = KnownRows::default();
        known.keep(&key, [row(1), row(2)]);
        assert_eq!(known.missing(&key, &[1, 2, 3]), [3]);
        let mut taken = known.get_many(&key, &[1, 3]);
        assert_eq!(taken.len(), 1);
        let mine = taken.get_mut(&1).unwrap();
        with_flag(mine, &HashSet::new());
        assert!(Arc::ptr_eq(mine, known.get(&key, 1).unwrap()), "same flags, same copy");
        with_flag(mine, &HashSet::from(["\\seen".to_string()]));
        assert!(mine.seen && !known.get(&key, 1).unwrap().seen);
        assert!(!equal(std::slice::from_ref(mine), std::slice::from_ref(known.get(&key, 1).unwrap())));
        known.replace(&key, taken.values());
        assert!(known.get(&key, 1).unwrap().seen && !known.get(&key, 2).unwrap().seen);
        assert_eq!(known.of_folder("a", "INBOX", &HashSet::from([1, 9])).len(), 1);
        known.forget_mailbox("a");
        assert!(known.get(&key, 1).is_none());
    }

    #[test]
    fn the_unused_half_goes() {
        let key = folder_key(&ListSource::new("a", "INBOX"), "1");
        let mut known = KnownRows::default();
        let half = MAX_SUMMARIES as u32 / 2;
        known.keep(&key, (1..=half).map(row));
        known.next_round();
        known.keep(&key, (half + 1..=2 * half).map(row));
        known.shrink();
        assert!(known.get(&key, 1).is_some(), "there is still room");
        known.next_round();
        known.keep(&key, [row(2 * half + 1)]);
        known.shrink();
        assert!(known.get(&key, 1).is_none() && known.get(&key, 2 * half + 1).is_some());
    }
}
