//! Mail being imported isn't new mail: no alerts, no rules, and the pages reload only at the end.
use super::*;

/// How long after the end it is still recognised.
const RICORDATA: Duration = Duration::from_secs(15 * 60);
#[derive(Default)]
pub(super) struct Importata { /** When it ended. */ fine: Option<Instant>, id: HashSet<String>, uid: HashSet<u32> }

impl Centro {
    pub fn importato(&self, casella: &str, crudo: &[u8]) {
        let id = msg::riepilogo(&crudo[..crudo.windows(4).position(|x| x == b"\r\n\r\n").map_or(crudo.len(), |i| i + 4)], None, 0, None).filo.message_id;
        let mut m = b(&self.importati);
        let x = m.entry(casella.into()).or_default();
        x.fine = None;
        x.id.extend(id);
    }
    pub fn importato_uid(&self, casella: &str, uid: u32) { b(&self.importati).entry(casella.into()).or_default().uid.insert(uid); }
    pub fn importazione_finita(&self, casella: &str) { if let Some(x) = b(&self.importati).get_mut(casella) { x.fine = Some(Instant::now()) } }
    pub(super) fn importa_adesso(&self, casella: &str) -> bool { b(&self.importati).get(casella).is_some_and(|x| x.fine.is_none()) }
    pub(super) fn e_importato(&self, casella: &str, id: &str) -> bool {
        let mut m = b(&self.importati);
        m.retain(|_, x| x.fine.is_none_or(|t| t.elapsed() < RICORDATA));
        m.get(casella).is_some_and(|x| x.id.contains(id))
    }
    /// Without those just imported.
    pub fn solo_arrivati(&self, casella: &str, uids: &mut Vec<u32>) { if let Some(x) = b(&self.importati).get(casella) { uids.retain(|u| !x.uid.contains(u)) } }
}
