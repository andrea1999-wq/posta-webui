//! Mail being imported isn't new mail: no alerts, no rules, and the pages reload only at the end.
use super::*;

/// How long after the end it is still recognised.
const REMEMBERED: Duration = Duration::from_secs(15 * 60);
#[derive(Default)]
pub(super) struct Imported {
    /** When it ended. */
    end: Option<Instant>,
    id: HashSet<String>,
    uid: HashSet<u32>,
}

impl Hub {
    pub fn imported(&self, mailbox: &str, raw: &[u8]) {
        let id = msg::summary(
            &raw[..raw.windows(4).position(|x| x == b"\r\n\r\n").map_or(raw.len(), |i| i + 4)],
            None,
            0,
            None,
        )
        .thread
        .message_id;
        let mut m = b(&self.imported);
        let x = m.entry(mailbox.into()).or_default();
        x.end = None;
        x.id.extend(id);
    }
    pub fn imported_uid(&self, mailbox: &str, uid: u32) {
        b(&self.imported).entry(mailbox.into()).or_default().uid.insert(uid);
    }
    pub fn import_finished(&self, mailbox: &str) {
        if let Some(x) = b(&self.imported).get_mut(mailbox) {
            x.end = Some(Instant::now())
        }
    }
    pub(super) fn import_now(&self, mailbox: &str) -> bool {
        b(&self.imported).get(mailbox).is_some_and(|x| x.end.is_none())
    }
    pub(super) fn is_imported(&self, mailbox: &str, id: &str) -> bool {
        let mut m = b(&self.imported);
        m.retain(|_, x| x.end.is_none_or(|t| t.elapsed() < REMEMBERED));
        m.get(mailbox).is_some_and(|x| x.id.contains(id))
    }
    /// Without those just imported.
    pub fn arrived_only(&self, mailbox: &str, uids: &mut Vec<u32>) {
        if let Some(x) = b(&self.imported).get(mailbox) {
            uids.retain(|u| !x.uid.contains(u))
        }
    }
}
