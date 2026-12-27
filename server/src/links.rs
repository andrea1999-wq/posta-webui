//! Which category each message is in: one small row per message (`topic_links`) that says where it is and nothing about what
//! it says. Categories and senders are keyed fingerprints. Lists, numbers and "all from this sender" come from here; the
//! messages themselves are always asked of the mail servers. What the categories learned is one encrypted piece per user.
use crate::{crypto, db::Archivio, error::Esito};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use rusqlite::{Connection, OptionalExtension, params};
use std::{collections::{HashMap, HashSet}, io::{Read, Write}};

/// Why a message is in its category, from the weakest reason to the strongest.
pub const NIENTE: u8 = 0;
/// The model, or few clues: worth another look when more has been learned.
pub const IPOTESI: u8 = 1;
pub const INDIZI: u8 = 2;
pub const NOME: u8 = 3;
/// The user spoke about the sender.
pub const MITTENTE: u8 = 4;
pub const REGOLA: u8 = 5;
/// The user spoke about this very message.
pub const DETTO: u8 = 6;
/// Written by the user: never in a category.
pub const MIO: u8 = 7;

/// What was learned can't unpack to more than this, whatever is written in the file.
const MAX_APERTO: u64 = 16 * 1024 * 1024;
const DEL_PADRONE: &str = "place IN (SELECT p.place FROM topic_places p JOIN accounts a ON a.id = p.account_id WHERE a.user_id = ?1)";

/// A row to write. `topic` 0: in none.
pub struct Nuovo { pub uid: u32, pub arrivo: i64, pub letto: bool, pub topic: i64, pub mittente: i64, pub come: u8 }
/// What is known of a message already there; `ancora`: to be looked at again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Noto { pub topic: i64, pub come: u8, pub letto: bool, pub ancora: bool }
/// Where a message is.
#[derive(Clone, Debug, PartialEq)]
pub struct Legame { pub luogo: i64, pub casella: String, pub cartella: String, pub validita: String, pub uid: u32, pub arrivo: i64 }
/// The last one shown: arrival, place, UID.
pub type Segno = (i64, i64, u32);

fn luogo_in(db: &Connection, casella: &str, cartella: &str) -> rusqlite::Result<Option<(i64, String)>> {
    db.prepare_cached("SELECT place, validity FROM topic_places WHERE account_id = ? AND folder = ?")?.query_row([casella, cartella], |r| Ok((r.get(0)?, r.get(1)?))).optional()
}
fn legame(r: &rusqlite::Row) -> rusqlite::Result<Legame> { Ok(Legame { luogo: r.get(0)?, casella: r.get(1)?, cartella: r.get(2)?, validita: r.get(3)?, uid: r.get(4)?, arrivo: r.get(5)? }) }

impl Archivio {
    /// The folder, if its messages are being sorted and it's still the same one.
    pub fn luogo(&self, casella: &str, cartella: &str, validita: &str) -> Esito<Option<i64>> {
        Ok(luogo_in(&self.db(), casella, cartella)?.filter(|x| x.1 == validita).map(|x| x.0))
    }
    /// As above, but from now on it is. Made again on the server, the old numbers are worth nothing: its rows go.
    pub fn apri_luogo(&self, casella: &str, cartella: &str, validita: &str) -> Esito<i64> {
        let mut db = self.db();
        let t = db.transaction()?;
        let n = match luogo_in(&t, casella, cartella)? {
            Some((n, v)) if v == validita => n,
            Some((n, _)) => { t.execute("DELETE FROM topic_links WHERE place = ?", [n])?; t.execute("UPDATE topic_places SET validity = ? WHERE place = ?", params![validita, n])?; n }
            None => t.query_row("INSERT INTO topic_places (account_id, folder, validity) VALUES (?,?,?) RETURNING place", [casella, cartella, validita], |r| r.get(0))?,
        };
        t.commit()?;
        Ok(n)
    }
    /// Folders that no longer exist, or no longer to be sorted.
    pub fn solo_luoghi(&self, casella: &str, cartelle: &HashSet<String>) -> Esito<()> {
        let db = self.db();
        let l: Vec<(i64, String)> = db.prepare_cached("SELECT place, folder FROM topic_places WHERE account_id = ?")?.query_map([casella], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<Result<_, _>>()?;
        for (n, _) in l.iter().filter(|x| !cartelle.contains(&x.1)) { db.execute("DELETE FROM topic_places WHERE place = ?", [n])?; }
        Ok(())
    }
    /// Everything known about a folder.
    pub fn legami_in(&self, luogo: i64) -> Esito<HashMap<u32, Noto>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT uid, topic, how, seen, again FROM topic_links WHERE place = ?")?;
        Ok(q.query_map([luogo], |r| Ok((r.get(0)?, Noto { topic: r.get(1)?, come: r.get(2)?, letto: r.get(3)?, ancora: r.get(4)? })))?.collect::<Result<_, _>>()?)
    }
    pub fn legami(&self, luogo: i64, uids: &[u32]) -> Esito<HashMap<u32, Noto>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT topic, how, seen, again FROM topic_links WHERE place = ? AND uid = ?")?;
        let mut o = HashMap::new();
        for u in uids { if let Some(x) = q.query_row(params![luogo, u], |r| Ok(Noto { topic: r.get(0)?, come: r.get(1)?, letto: r.get(2)?, ancora: r.get(3)? })).optional()? { o.insert(*u, x); } }
        Ok(o)
    }
    pub fn metti_legami(&self, luogo: i64, l: &[Nuovo]) -> Esito<()> {
        if l.is_empty() { return Ok(()) }
        let mut db = self.db();
        let t = db.transaction()?;
        // The place may have gone in the meantime, with its mailbox.
        if t.query_row("SELECT 1 FROM topic_places WHERE place = ?", [luogo], |_| Ok(())).optional()?.is_none() { return Ok(()) }
        {
            let mut q = t.prepare_cached("INSERT INTO topic_links (place, uid, arrived, seen, topic, sender, how) VALUES (?1,?2,?3,?4,?5,?6,?7)
                ON CONFLICT DO UPDATE SET topic = ?5, sender = ?6, how = ?7, again = 0")?;
            for x in l { q.execute(params![luogo, x.uid, x.arrivo, x.letto, x.topic, x.mittente, x.come])?; }
        }
        Ok(t.commit()?)
    }
    pub fn legami_letti(&self, luogo: i64, l: &[(u32, bool)]) -> Esito<()> {
        if l.is_empty() { return Ok(()) }
        let mut db = self.db();
        let t = db.transaction()?;
        { let mut q = t.prepare_cached("UPDATE topic_links SET seen = ?3 WHERE place = ?1 AND uid = ?2 AND seen <> ?3")?; for (u, v) in l { q.execute(params![luogo, u, v])?; } }
        Ok(t.commit()?)
    }
    pub fn togli_legami(&self, luogo: i64, uids: &[u32]) -> Esito<()> {
        if uids.is_empty() { return Ok(()) }
        let mut db = self.db();
        let t = db.transaction()?;
        { let mut q = t.prepare_cached("DELETE FROM topic_links WHERE place = ? AND uid = ?")?; for u in uids { q.execute(params![luogo, u])?; } }
        Ok(t.commit()?)
    }
    /// Read or gone (`None`) from here: by mailbox and folder.
    pub fn correggi_legami(&self, casella: &str, cartella: &str, uids: &[u32], letto: Option<bool>) -> Esito<()> {
        let Some((n, _)) = luogo_in(&self.db(), casella, cartella)? else { return Ok(()) };
        match letto { Some(v) => self.legami_letti(n, &uids.iter().map(|u| (*u, v)).collect::<Vec<_>>()), None => self.togli_legami(n, uids) }
    }
    /// How many messages in a category, and how many to read.
    pub fn conta_legami(&self, topic: i64) -> Esito<(usize, usize)> {
        Ok(self.db().prepare_cached("SELECT COUNT(*), COALESCE(SUM(seen = 0), 0) FROM topic_links INDEXED BY topic_links_topic WHERE topic = ?1 AND topic <> 0")?
            .query_row([topic], |r| Ok((r.get::<_, i64>(0)? as usize, r.get::<_, i64>(1)? as usize)))?)
    }
    /// The messages of a category after `dopo`, newest first.
    pub fn pagina_legami(&self, topic: i64, dopo: Option<Segno>, quanti: usize, non_letti: bool) -> Esito<Vec<Legame>> {
        let (a, p, u) = dopo.unwrap_or((i64::MAX, i64::MAX, u32::MAX));
        let db = self.db();
        let mut q = db.prepare_cached("SELECT l.place, p.account_id, p.folder, p.validity, l.uid, l.arrived FROM topic_links l INDEXED BY topic_links_topic CROSS JOIN topic_places p ON p.place = l.place
            WHERE l.topic = ?1 AND l.topic <> 0 AND (l.arrived, l.place, l.uid) < (?2, ?3, ?4) AND (NOT ?5 OR l.seen = 0) ORDER BY l.arrived DESC, l.place DESC, l.uid DESC LIMIT ?6")?;
        Ok(q.query_map(params![topic, a, p, u, non_letti, quanti as i64], legame)?.collect::<Result<_, _>>()?)
    }
    /// The folders where a category has messages.
    pub fn luoghi_di(&self, topic: i64) -> Esito<Vec<Legame>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT place, account_id, folder, validity, 0, 0 FROM topic_places WHERE place IN (SELECT place FROM topic_links WHERE topic = ?1 AND topic <> 0)")?;
        Ok(q.query_map([topic], legame)?.collect::<Result<_, _>>()?)
    }
    /// Everything from a sender goes there, except what a rule or the user decided one by one.
    pub fn legami_del_mittente(&self, utente: &str, mittente: i64, topic: i64) -> Esito<()> {
        self.esegui(&format!("UPDATE topic_links SET topic = ?3, how = {MITTENTE}, again = 0 WHERE sender = ?2 AND how <= {MITTENTE} AND {DEL_PADRONE}"), params![utente, mittente, topic]).map(drop)
    }
    /// To be looked at again when there is time: chosen for a reason between these two.
    pub fn riguarda(&self, utente: &str, da: u8, a: u8) -> Esito<()> {
        self.esegui(&format!("UPDATE topic_links SET again = 1 WHERE how BETWEEN ?2 AND ?3 AND again = 0 AND {DEL_PADRONE}"), params![utente, da, a]).map(drop)
    }
    /// A category is gone: what was in it for a reason from `da` up has none, until it's looked at again.
    pub fn sciogli(&self, utente: &str, topic: i64, da: u8) -> Esito<()> {
        self.esegui(&format!("UPDATE topic_links SET topic = 0, how = {NIENTE}, again = 1 WHERE topic = ?2 AND topic <> 0 AND how >= ?3 AND {DEL_PADRONE}"), params![utente, topic, da]).map(drop)
    }
    /// The newest of those to be looked at again.
    pub fn da_riguardare(&self, utente: &str, quanti: usize) -> Esito<Vec<Legame>> {
        let db = self.db();
        let mut q = db.prepare_cached("SELECT l.place, p.account_id, p.folder, p.validity, l.uid, l.arrived FROM topic_links l JOIN topic_places p ON p.place = l.place JOIN accounts a ON a.id = p.account_id
            WHERE a.user_id = ?1 AND l.again = 1 ORDER BY l.arrived DESC, l.uid DESC LIMIT ?2")?;
        Ok(q.query_map(params![utente, quanti as i64], legame)?.collect::<Result<_, _>>()?)
    }
    pub fn padrone(&self, casella: &str) -> Esito<Option<String>> { Ok(self.db().query_row("SELECT user_id FROM accounts WHERE id = ?", [casella], |r| r.get(0)).optional()?) }
    /// What the categories learned. Lost or unreadable, they learn again.
    pub fn appreso<T: serde::de::DeserializeOwned>(&self, utente: &str) -> Option<T> {
        let b: Vec<u8> = self.db().query_row("SELECT data FROM topic_learned WHERE user_id = ?", [utente], |r| r.get(0)).ok()?;
        let mut o = vec![];
        DeflateDecoder::new(&crypto::decifra(&self.chiavi().archivio, &b, &format!("appreso:{utente}")).ok()?[..]).take(MAX_APERTO).read_to_end(&mut o).ok()?;
        serde_json::from_slice(&o).ok()
    }
    pub fn salva_appreso(&self, utente: &str, v: &impl serde::Serialize) -> Esito<()> {
        let guasto = |e: String| crate::error::Errore::Interno(e);
        let mut z = DeflateEncoder::new(vec![], Compression::fast());
        z.write_all(&serde_json::to_vec(v).map_err(|e| guasto(e.to_string()))?).map_err(|e| guasto(e.to_string()))?;
        let b = crypto::cifra(&self.chiavi().archivio, &z.finish().map_err(|e| guasto(e.to_string()))?, &format!("appreso:{utente}"));
        self.esegui("INSERT INTO topic_learned VALUES (?,?) ON CONFLICT (user_id) DO UPDATE SET data = excluded.data", params![utente, b]).map(drop)
    }
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::crypto::Chiavi;
    use std::{path::Path, sync::Arc};

    /// Two users, each with a mailbox called after them.
    fn archivio() -> (Archivio, String, String) {
        let db = Archivio::apri(Path::new(":memory:"), Arc::new(Chiavi::nuove(&"k".repeat(40)))).unwrap();
        let (u, v) = (db.crea_utente("anna", None).unwrap().unwrap(), db.crea_utente("bruno", None).unwrap().unwrap());
        for (c, u) in [("ca", &u), ("cb", &v)] {
            db.esegui("INSERT INTO accounts (id, user_id, name, display_name, email, color, imap, imap_password, smtp, smtp_password, append_sent, position, created_at) VALUES (?,?,'','','','','',x'','',x'',0,0,0)", [c, u.as_str()]).unwrap();
        }
        (db, u, v)
    }
    fn n(uid: u32, topic: i64, mittente: i64, come: u8) -> Nuovo { Nuovo { uid, arrivo: 1000 + uid as i64 / 2, letto: uid % 2 == 0, topic, mittente, come } }
    fn uid(l: &[Legame]) -> Vec<u32> { l.iter().map(|x| x.uid).collect() }

    #[test]
    fn pagine_e_numeri() {
        let (db, ..) = archivio();
        let (a, b) = (db.apri_luogo("ca", "INBOX", "1").unwrap(), db.apri_luogo("ca", "Archivio", "1").unwrap());
        db.metti_legami(a, &(1..=6).map(|i| n(i, 7, 1, INDIZI)).collect::<Vec<_>>()).unwrap();
        db.metti_legami(b, &[n(3, 7, 1, INDIZI), n(4, 9, 1, INDIZI), n(5, 0, 1, NIENTE)]).unwrap();
        assert_eq!((db.conta_legami(7).unwrap(), db.conta_legami(9).unwrap(), db.conta_legami(0).unwrap()), ((7, 4), (1, 0), (0, 0)));
        // Page by page nothing is lost or repeated, even with the same arrival.
        let (mut visti, mut dopo) = (vec![], None);
        loop {
            let p = db.pagina_legami(7, dopo, 2, false).unwrap();
            let Some(x) = p.last() else { break };
            dopo = Some((x.arrivo, x.luogo, x.uid));
            visti.extend(p.iter().map(|x| (x.arrivo, x.cartella.clone(), x.uid)));
        }
        assert!(visti.len() == 7 && visti.is_sorted_by(|a, b| a.0 >= b.0) && visti.iter().collect::<HashSet<_>>().len() == 7);
        assert_eq!(db.pagina_legami(7, None, 50, true).unwrap().len(), 4);
        assert_eq!(db.luoghi_di(7).unwrap().len(), 2);
        db.correggi_legami("ca", "INBOX", &[1, 3, 5], Some(true)).unwrap();
        db.correggi_legami("ca", "INBOX", &[2], None).unwrap();
        db.correggi_legami("ca", "Mai vista", &[2], None).unwrap();
        assert_eq!(db.conta_legami(7).unwrap(), (6, 1));
    }
    #[test]
    fn una_cartella_rifatta_o_sparita_non_lascia_niente() {
        let (db, ..) = archivio();
        let a = db.apri_luogo("ca", "INBOX", "1").unwrap();
        db.metti_legami(a, &[n(1, 7, 1, INDIZI)]).unwrap();
        assert_eq!((db.apri_luogo("ca", "INBOX", "1").unwrap(), db.legami_in(a).unwrap().len()), (a, 1));
        assert_eq!((db.apri_luogo("ca", "INBOX", "2").unwrap(), db.legami_in(a).unwrap().len()), (a, 0));
        assert_eq!((db.luogo("ca", "INBOX", "1").unwrap(), db.luogo("ca", "INBOX", "2").unwrap()), (None, Some(a)));
        db.metti_legami(a, &[n(1, 7, 1, INDIZI)]).unwrap();
        db.solo_luoghi("ca", &HashSet::from(["Altra".into()])).unwrap();
        assert_eq!(db.conta_legami(7).unwrap(), (0, 0));
        // Late work for a folder that is gone does nothing.
        db.metti_legami(a, &[n(1, 7, 1, INDIZI)]).unwrap();
        assert_eq!(db.conta_legami(7).unwrap(), (0, 0));
        // Nor does a deleted mailbox leave anything.
        let a = db.apri_luogo("ca", "INBOX", "1").unwrap();
        db.metti_legami(a, &[n(1, 7, 1, INDIZI)]).unwrap();
        db.esegui("DELETE FROM accounts WHERE id = 'ca'", []).unwrap();
        assert_eq!(db.conta_legami(7).unwrap(), (0, 0));
    }
    #[test]
    fn il_mittente_non_scavalca_regole_e_scelte_ne_gli_altri_utenti() {
        let (db, u, v) = archivio();
        let (a, b) = (db.apri_luogo("ca", "INBOX", "1").unwrap(), db.apri_luogo("cb", "INBOX", "1").unwrap());
        db.metti_legami(a, &[n(1, 0, 5, NIENTE), n(2, 7, 5, INDIZI), n(3, 7, 5, REGOLA), n(4, 7, 5, DETTO), n(5, 0, 5, MIO), n(6, 7, 6, INDIZI)]).unwrap();
        db.metti_legami(b, &[n(1, 7, 5, INDIZI)]).unwrap();
        db.legami_del_mittente(&u, 5, 9).unwrap();
        assert_eq!(uid(&db.pagina_legami(9, None, 9, false).unwrap()), [2, 1]);
        assert_eq!(db.legami_in(b).unwrap()[&1].topic, 7);
        db.riguarda(&u, NIENTE, REGOLA).unwrap();
        assert_eq!(uid(&db.da_riguardare(&u, 9).unwrap()), [6, 3, 2, 1]);
        assert!(db.da_riguardare(&v, 9).unwrap().is_empty());
        // Looked at again.
        db.metti_legami(a, &[n(6, 9, 6, INDIZI)]).unwrap();
        assert!(!db.legami(a, &[6]).unwrap()[&6].ancora);
        db.sciogli(&u, 7, NOME).unwrap();
        assert_eq!(db.legami(a, &[3, 4]).unwrap().values().map(|x| (x.topic, x.ancora)).collect::<Vec<_>>(), [(0, true), (0, true)]);
        assert_eq!(db.legami_in(b).unwrap()[&1].topic, 7);
    }
    #[test]
    fn quello_che_ha_imparato_e_cifrato() {
        let (db, u, v) = archivio();
        assert!(db.appreso::<Vec<String>>(&u).is_none());
        db.salva_appreso(&u, &vec!["negozio.example"; 40]).unwrap();
        assert_eq!(db.appreso::<Vec<String>>(&u).unwrap().len(), 40);
        let b: Vec<u8> = db.db().query_row("SELECT data FROM topic_learned", [], |r| r.get(0)).unwrap();
        assert!(!b.windows(7).any(|w| w == b"negozio"));
        // Someone else's can't be put in its place.
        db.esegui("INSERT INTO topic_learned SELECT ?1, data FROM topic_learned", [&v]).unwrap();
        assert!(db.appreso::<Vec<String>>(&v).is_none());
    }
    #[test]
    fn quanto_spazio_prende() {
        let (db, ..) = archivio();
        let a = db.apri_luogo("ca", "INBOX", "1").unwrap();
        let pagine = |db: &Archivio| db.db().query_row("PRAGMA page_count", [], |r| r.get::<_, i64>(0)).unwrap() * 4096;
        let prima = pagine(&db);
        let l: Vec<Nuovo> = (1..=20_000).map(|i| Nuovo { uid: i, arrivo: 1_700_000_000_000 + i as i64 * 1000, letto: true, topic: if i % 3 == 0 { 0 } else { i64::MAX - (i % 9) as i64 }, mittente: i64::MAX - i as i64, come: INDIZI }).collect();
        db.metti_legami(a, &l).unwrap();
        assert!((pagine(&db) - prima) / 20_000 < 110, "{} byte l'uno", (pagine(&db) - prima) / 20_000);
    }
}
