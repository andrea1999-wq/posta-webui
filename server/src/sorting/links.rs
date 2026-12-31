//! Which category each message is in: one small row per message (`topic_links`) that says where it is and nothing about what
//! it says. Categories and senders are keyed fingerprints. Lists, numbers and "all from this sender" come from here; the
//! messages themselves are always asked of the mail servers. What the categories learned is one encrypted piece per user.
use crate::{
    crypto,
    db::{Database, Prepared},
    error::Outcome,
};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Write},
};

/// Why a message is in its category, from the weakest reason to the strongest.
pub const NOTHING: u8 = 0;
/// The model, or few clues: worth another look when more has been learned.
pub const GUESSES: u8 = 1;
pub const HINTS: u8 = 2;
pub const NAME: u8 = 3;
/// The user spoke about the sender.
pub const SENDER: u8 = 4;
pub const RULE: u8 = 5;
/// The user spoke about this very message.
pub const TOLD: u8 = 6;
/// Written by the user: never in a category.
pub const OWN: u8 = 7;

/// What was learned can't unpack to more than this, whatever is written in the file.
const MAX_OPEN: u64 = 16 * 1024 * 1024;
const OF_OWNER: &str =
    "place IN (SELECT p.place FROM topic_places p JOIN accounts a ON a.id = p.account_id WHERE a.user_id = ?1)";

/// A row to write. `topic` 0: in none.
pub struct New {
    pub uid: u32,
    pub arrival: i64,
    pub seen: bool,
    pub topic: i64,
    pub sender: i64,
    pub how: u8,
}
/// What is known of a message already there; `again`: to be looked at again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Known {
    pub topic: i64,
    pub how: u8,
    pub seen: bool,
    pub again: bool,
}
/// Where a message is.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub place: i64,
    pub mailbox: String,
    pub folder: String,
    pub validity: String,
    pub uid: u32,
    pub arrival: i64,
}
/// The last one shown: arrival, place, UID.
pub type Marker = (i64, i64, u32);

fn place_in(db: &Connection, mailbox: &str, folder: &str) -> rusqlite::Result<Option<(i64, String)>> {
    db.prepare_cached("SELECT place, validity FROM topic_places WHERE account_id = ? AND folder = ?")?
        .query_row([mailbox, folder], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
}
fn link(r: &rusqlite::Row) -> rusqlite::Result<Link> {
    Ok(Link {
        place: r.get(0)?,
        mailbox: r.get(1)?,
        folder: r.get(2)?,
        validity: r.get(3)?,
        uid: r.get(4)?,
        arrival: r.get(5)?,
    })
}

impl Database {
    /// The folder, if its messages are being sorted and it's still the same one.
    pub fn place(&self, mailbox: &str, folder: &str, validity: &str) -> Outcome<Option<i64>> {
        Ok(place_in(&self.db(), mailbox, folder)?.filter(|x| x.1 == validity).map(|x| x.0))
    }
    /// As above, but from now on it is. Made again on the server, the old numbers are worth nothing: its rows go.
    pub fn open_place(&self, mailbox: &str, folder: &str, validity: &str) -> Outcome<i64> {
        let mut db = self.db();
        let t = db.transaction()?;
        let n = match place_in(&t, mailbox, folder)? {
            Some((n, v)) if v == validity => n,
            Some((n, _)) => {
                t.run("DELETE FROM topic_links WHERE place = ?", [n])?;
                t.run("UPDATE topic_places SET validity = ? WHERE place = ?", params![validity, n])?;
                n
            }
            None => t.one(
                "INSERT INTO topic_places (account_id, folder, validity) VALUES (?,?,?) RETURNING place",
                [mailbox, folder, validity],
                |r| r.get(0),
            )?,
        };
        t.commit()?;
        Ok(n)
    }
    /// Folders that no longer exist, or no longer to be sorted.
    pub fn places_only(&self, mailbox: &str, folders: &HashSet<String>) -> Outcome<()> {
        let db = self.db();
        let l: Vec<(i64, String)> = db
            .prepare_cached("SELECT place, folder FROM topic_places WHERE account_id = ?")?
            .query_map([mailbox], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for (n, _) in l.iter().filter(|x| !folders.contains(&x.1)) {
            db.run("DELETE FROM topic_places WHERE place = ?", [n])?;
        }
        Ok(())
    }
    /// Everything known about a folder.
    pub fn links_in(&self, place: i64) -> Outcome<HashMap<u32, Known>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT uid, topic, how, seen, again FROM topic_links WHERE place = ?")?;
        Ok(q.query_map([place], |r| {
            Ok((r.get(0)?, Known { topic: r.get(1)?, how: r.get(2)?, seen: r.get(3)?, again: r.get(4)? }))
        })?
        .collect::<Result<_, _>>()?)
    }
    pub fn links(&self, place: i64, uids: &[u32]) -> Outcome<HashMap<u32, Known>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT topic, how, seen, again FROM topic_links WHERE place = ? AND uid = ?")?;
        let mut o = HashMap::new();
        for u in uids {
            if let Some(x) = q
                .query_row(params![place, u], |r| {
                    Ok(Known { topic: r.get(0)?, how: r.get(1)?, seen: r.get(2)?, again: r.get(3)? })
                })
                .optional()?
            {
                o.insert(*u, x);
            }
        }
        Ok(o)
    }
    pub fn put_links(&self, place: i64, l: &[New]) -> Outcome<()> {
        if l.is_empty() {
            return Ok(());
        }
        let mut db = self.db();
        let t = db.transaction()?;
        // The place may have gone in the meantime, with its mailbox.
        if t.one("SELECT 1 FROM topic_places WHERE place = ?", [place], |_| Ok(())).optional()?.is_none() {
            return Ok(());
        }
        {
            let mut q = t.prepare_cached(
                "INSERT INTO topic_links (place, uid, arrived, seen, topic, sender, how) VALUES (?1,?2,?3,?4,?5,?6,?7)
                ON CONFLICT DO UPDATE SET topic = ?5, sender = ?6, how = ?7, again = 0",
            )?;
            for x in l {
                q.execute(params![place, x.uid, x.arrival, x.seen, x.topic, x.sender, x.how])?;
            }
        }
        Ok(t.commit()?)
    }
    pub fn read_links(&self, place: i64, l: &[(u32, bool)]) -> Outcome<()> {
        if l.is_empty() {
            return Ok(());
        }
        let mut db = self.db();
        let t = db.transaction()?;
        {
            let mut q =
                t.prepare_cached("UPDATE topic_links SET seen = ?3 WHERE place = ?1 AND uid = ?2 AND seen <> ?3")?;
            for (u, v) in l {
                q.execute(params![place, u, v])?;
            }
        }
        Ok(t.commit()?)
    }
    pub fn remove_links(&self, place: i64, uids: &[u32]) -> Outcome<()> {
        if uids.is_empty() {
            return Ok(());
        }
        let mut db = self.db();
        let t = db.transaction()?;
        {
            let mut q = t.prepare_cached("DELETE FROM topic_links WHERE place = ? AND uid = ?")?;
            for u in uids {
                q.execute(params![place, u])?;
            }
        }
        Ok(t.commit()?)
    }
    /// Read or gone (`None`) from here: by mailbox and folder.
    pub fn fix_links(&self, mailbox: &str, folder: &str, uids: &[u32], seen: Option<bool>) -> Outcome<()> {
        let Some((n, _)) = place_in(&self.db(), mailbox, folder)? else { return Ok(()) };
        match seen {
            Some(v) => self.read_links(n, &uids.iter().map(|u| (*u, v)).collect::<Vec<_>>()),
            None => self.remove_links(n, uids),
        }
    }
    /// How many messages in a category, and how many to read.
    pub fn count_links(&self, topic: i64) -> Outcome<(usize, usize)> {
        Ok(self
            .db()
            .prepare_cached("SELECT COUNT(*), COALESCE(SUM(seen = 0), 0) FROM topic_links INDEXED BY topic_links_topic WHERE topic = ?1 AND topic <> 0")?
            .query_row([topic], |r| Ok((r.get::<_, i64>(0)? as usize, r.get::<_, i64>(1)? as usize)))?)
    }
    /// The messages of a category after `after`, newest first.
    pub fn links_page(
        &self,
        topic: i64,
        after: Option<Marker>,
        how_many: usize,
        unread_count: bool,
    ) -> Outcome<Vec<Link>> {
        let (to, p, u) = after.unwrap_or((i64::MAX, i64::MAX, u32::MAX));
        let db = self.db();
        let mut q = db.prepare_cached("SELECT l.place, p.account_id, p.folder, p.validity, l.uid, l.arrived FROM topic_links l INDEXED BY topic_links_topic CROSS JOIN topic_places p ON p.place = l.place
            WHERE l.topic = ?1 AND l.topic <> 0 AND (l.arrived, l.place, l.uid) < (?2, ?3, ?4) AND (NOT ?5 OR l.seen = 0) ORDER BY l.arrived DESC, l.place DESC, l.uid DESC LIMIT ?6")?;
        Ok(q.query_map(params![topic, to, p, u, unread_count, how_many as i64], link)?.collect::<Result<_, _>>()?)
    }
    /// The folders where a category has messages.
    pub fn links_of_topic(&self, topic: i64) -> Outcome<Vec<Link>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT place, account_id, folder, validity, 0, 0 FROM topic_places WHERE place IN (SELECT place FROM topic_links WHERE topic = ?1 AND topic <> 0)")?;
        Ok(q.query_map([topic], link)?.collect::<Result<_, _>>()?)
    }
    /// Everything from a sender goes there, except what a rule or the user decided one by one.
    pub fn links_of_sender(&self, user: &str, sender: i64, topic: i64) -> Outcome<()> {
        self.execute(&format!("UPDATE topic_links SET topic = ?3, how = {SENDER}, again = 0 WHERE sender = ?2 AND how <= {SENDER} AND {OF_OWNER}"), params![user, sender, topic])
            .map(drop)
    }
    /// To be looked at again when there is time: chosen for a reason between these two.
    pub fn mark_to_review(&self, user: &str, from: u8, to: u8) -> Outcome<()> {
        self.execute(
            &format!("UPDATE topic_links SET again = 1 WHERE how BETWEEN ?2 AND ?3 AND again = 0 AND {OF_OWNER}"),
            params![user, from, to],
        )
        .map(drop)
    }
    /// A category is gone: what was in it for a reason from `from` up has none, until it's looked at again.
    pub fn unlink_topic(&self, user: &str, topic: i64, from: u8) -> Outcome<()> {
        self.execute(&format!("UPDATE topic_links SET topic = 0, how = {NOTHING}, again = 1 WHERE topic = ?2 AND topic <> 0 AND how >= ?3 AND {OF_OWNER}"), params![user, topic, from]).map(drop)
    }
    /// The newest of those to be looked at again.
    pub fn to_review(&self, user: &str, how_many: usize) -> Outcome<Vec<Link>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT l.place, p.account_id, p.folder, p.validity, l.uid, l.arrived FROM topic_links l JOIN topic_places p ON p.place = l.place JOIN accounts a ON a.id = p.account_id
            WHERE a.user_id = ?1 AND l.again = 1 ORDER BY l.arrived DESC, l.uid DESC LIMIT ?2")?;
        Ok(q.query_map(params![user, how_many as i64], link)?.collect::<Result<_, _>>()?)
    }
    pub fn owner(&self, mailbox: &str) -> Outcome<Option<String>> {
        Ok(self.db().one("SELECT user_id FROM accounts WHERE id = ?", [mailbox], |r| r.get(0)).optional()?)
    }
    /// What the categories learned. Lost or unreadable, they learn again.
    pub fn learned<T: serde::de::DeserializeOwned>(&self, user: &str) -> Option<T> {
        let b: Vec<u8> =
            self.db().one("SELECT data FROM topic_learned WHERE user_id = ?", [user], |r| r.get(0)).ok()?;
        let mut o = vec![];
        DeflateDecoder::new(&crypto::decrypt(&self.keys().archive, &b, &format!("appreso:{user}")).ok()?[..])
            .take(MAX_OPEN)
            .read_to_end(&mut o)
            .ok()?;
        serde_json::from_slice(&o).ok()
    }
    pub fn save_learned(&self, user: &str, v: &impl serde::Serialize) -> Outcome<()> {
        let broken = |e: String| crate::error::AppError::Internal(e);
        let mut z = DeflateEncoder::new(vec![], Compression::fast());
        z.write_all(&serde_json::to_vec(v).map_err(|e| broken(e.to_string()))?).map_err(|e| broken(e.to_string()))?;
        let b = crypto::encrypt(
            &self.keys().archive,
            &z.finish().map_err(|e| broken(e.to_string()))?,
            &format!("appreso:{user}"),
        );
        self.execute(
            "INSERT INTO topic_learned VALUES (?,?) ON CONFLICT (user_id) DO UPDATE SET data = excluded.data",
            params![user, b],
        )
        .map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::Keys;
    use std::{path::Path, sync::Arc};

    /// Two users, each with a mailbox called after them.
    fn archive() -> (Database, String, String) {
        let db = Database::open(Path::new(":memory:"), Arc::new(Keys::new(&"k".repeat(40)))).unwrap();
        let (u, v) = (db.create_user("anna", None).unwrap().unwrap(), db.create_user("bruno", None).unwrap().unwrap());
        for (c, u) in [("ca", &u), ("cb", &v)] {
            db.execute("INSERT INTO accounts (id, user_id, name, display_name, email, color, imap, imap_password, smtp, smtp_password, append_sent, position, created_at) VALUES (?,?,'','','','','',x'','',x'',0,0,0)", [c, u.as_str()]).unwrap();
        }
        (db, u, v)
    }
    fn n(uid: u32, topic: i64, sender: i64, how: u8) -> New {
        New { uid, arrival: 1000 + uid as i64 / 2, seen: uid % 2 == 0, topic, sender, how }
    }
    fn uid(l: &[Link]) -> Vec<u32> {
        l.iter().map(|x| x.uid).collect()
    }

    #[test]
    fn pages_and_numbers() {
        let (db, ..) = archive();
        let (to, b) = (db.open_place("ca", "INBOX", "1").unwrap(), db.open_place("ca", "Archivio", "1").unwrap());
        db.put_links(to, &(1..=6).map(|i| n(i, 7, 1, HINTS)).collect::<Vec<_>>()).unwrap();
        db.put_links(b, &[n(3, 7, 1, HINTS), n(4, 9, 1, HINTS), n(5, 0, 1, NOTHING)]).unwrap();
        assert_eq!(
            (db.count_links(7).unwrap(), db.count_links(9).unwrap(), db.count_links(0).unwrap()),
            ((7, 4), (1, 0), (0, 0))
        );
        // Page by page nothing is lost or repeated, even with the same arrival.
        let (mut found, mut after) = (vec![], None);
        loop {
            let p = db.links_page(7, after, 2, false).unwrap();
            let Some(x) = p.last() else { break };
            after = Some((x.arrival, x.place, x.uid));
            found.extend(p.iter().map(|x| (x.arrival, x.folder.clone(), x.uid)));
        }
        assert!(
            found.len() == 7
                && found.is_sorted_by(|a, b| a.0 >= b.0)
                && found.iter().collect::<HashSet<_>>().len() == 7
        );
        assert_eq!(db.links_page(7, None, 50, true).unwrap().len(), 4);
        assert_eq!(db.links_of_topic(7).unwrap().len(), 2);
        db.fix_links("ca", "INBOX", &[1, 3, 5], Some(true)).unwrap();
        db.fix_links("ca", "INBOX", &[2], None).unwrap();
        db.fix_links("ca", "Mai vista", &[2], None).unwrap();
        assert_eq!(db.count_links(7).unwrap(), (6, 1));
    }
    #[test]
    fn a_rebuilt_or_gone_folder_leaves_nothing() {
        let (db, ..) = archive();
        let to = db.open_place("ca", "INBOX", "1").unwrap();
        db.put_links(to, &[n(1, 7, 1, HINTS)]).unwrap();
        assert_eq!((db.open_place("ca", "INBOX", "1").unwrap(), db.links_in(to).unwrap().len()), (to, 1));
        assert_eq!((db.open_place("ca", "INBOX", "2").unwrap(), db.links_in(to).unwrap().len()), (to, 0));
        assert_eq!((db.place("ca", "INBOX", "1").unwrap(), db.place("ca", "INBOX", "2").unwrap()), (None, Some(to)));
        db.put_links(to, &[n(1, 7, 1, HINTS)]).unwrap();
        db.places_only("ca", &HashSet::from(["Altra".into()])).unwrap();
        assert_eq!(db.count_links(7).unwrap(), (0, 0));
        // Late work for a folder that is gone does nothing.
        db.put_links(to, &[n(1, 7, 1, HINTS)]).unwrap();
        assert_eq!(db.count_links(7).unwrap(), (0, 0));
        // Nor does a deleted mailbox leave anything.
        let to = db.open_place("ca", "INBOX", "1").unwrap();
        db.put_links(to, &[n(1, 7, 1, HINTS)]).unwrap();
        db.execute("DELETE FROM accounts WHERE id = 'ca'", []).unwrap();
        assert_eq!(db.count_links(7).unwrap(), (0, 0));
    }
    #[test]
    fn the_sender_does_not_override_rules_choices_or_other_users() {
        let (db, u, v) = archive();
        let (to, b) = (db.open_place("ca", "INBOX", "1").unwrap(), db.open_place("cb", "INBOX", "1").unwrap());
        db.put_links(
            to,
            &[
                n(1, 0, 5, NOTHING),
                n(2, 7, 5, HINTS),
                n(3, 7, 5, RULE),
                n(4, 7, 5, TOLD),
                n(5, 0, 5, OWN),
                n(6, 7, 6, HINTS),
            ],
        )
        .unwrap();
        db.put_links(b, &[n(1, 7, 5, HINTS)]).unwrap();
        db.links_of_sender(&u, 5, 9).unwrap();
        assert_eq!(uid(&db.links_page(9, None, 9, false).unwrap()), [2, 1]);
        assert_eq!(db.links_in(b).unwrap()[&1].topic, 7);
        db.mark_to_review(&u, NOTHING, RULE).unwrap();
        assert_eq!(uid(&db.to_review(&u, 9).unwrap()), [6, 3, 2, 1]);
        assert!(db.to_review(&v, 9).unwrap().is_empty());
        // Looked at again.
        db.put_links(to, &[n(6, 9, 6, HINTS)]).unwrap();
        assert!(!db.links(to, &[6]).unwrap()[&6].again);
        db.unlink_topic(&u, 7, NAME).unwrap();
        assert_eq!(
            db.links(to, &[3, 4]).unwrap().values().map(|x| (x.topic, x.again)).collect::<Vec<_>>(),
            [(0, true), (0, true)]
        );
        assert_eq!(db.links_in(b).unwrap()[&1].topic, 7);
    }
    #[test]
    fn what_it_learned_is_encrypted() {
        let (db, u, v) = archive();
        assert!(db.learned::<Vec<String>>(&u).is_none());
        db.save_learned(&u, &vec!["negozio.example"; 40]).unwrap();
        assert_eq!(db.learned::<Vec<String>>(&u).unwrap().len(), 40);
        let b: Vec<u8> = db.db().query_row("SELECT data FROM topic_learned", [], |r| r.get(0)).unwrap();
        assert!(!b.windows(7).any(|w| w == b"negozio"));
        // Someone else's can't be put in its place.
        db.execute("INSERT INTO topic_learned SELECT ?1, data FROM topic_learned", [&v]).unwrap();
        assert!(db.learned::<Vec<String>>(&v).is_none());
    }
    #[test]
    fn how_much_space_it_takes() {
        let (db, ..) = archive();
        let to = db.open_place("ca", "INBOX", "1").unwrap();
        let pages = |db: &Database| db.db().query_row("PRAGMA page_count", [], |r| r.get::<_, i64>(0)).unwrap() * 4096;
        let before = pages(&db);
        let l: Vec<New> = (1..=20_000)
            .map(|i| New {
                uid: i,
                arrival: 1_700_000_000_000 + i as i64 * 1000,
                seen: true,
                topic: if i % 3 == 0 { 0 } else { i64::MAX - (i % 9) as i64 },
                sender: i64::MAX - i as i64,
                how: HINTS,
            })
            .collect();
        db.put_links(to, &l).unwrap();
        assert!((pages(&db) - before) / 20_000 < 110, "{} byte l'uno", (pages(&db) - before) / 20_000);
    }
}
