//! Moving between this server and vinciraia99's. The two databases come from the same one, and since then have had as many changes in a
//! different order: the same number means two different shapes. One from there is told by what it lacks, and converted when it's opened,
//! after setting a copy aside. The way back is `mail copy <file> vinciraia99`.
use super::*;
use std::collections::BTreeSet;

/// After this many changes the two hold the same things, a few tables aside (1.28 on that side).
const SAME: usize = 32;
/// Up to here the changes are the very same.
const EQUAL: usize = 12;
/// In clear, there or up to 0.35 here: `recents.rs` takes them away as soon as the database is open.
const TRANSIENT: [&str; 3] = ["contacts_plain", "contact_state", "recent_recipients"];
/// Only here: they come and go with the conversion.
const OURS: &str =
    "CREATE TABLE recents (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, data BLOB NOT NULL);
ALTER TABLE outbox ADD COLUMN recipients INTEGER NOT NULL DEFAULT 0;";
const THEIR_TABLE: &str = "CREATE TABLE recent_recipients (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, address TEXT NOT NULL, name TEXT NOT NULL,
  last_used INTEGER NOT NULL, uses INTEGER NOT NULL DEFAULT 1, PRIMARY KEY (user_id, address));";

type Shape = BTreeSet<(String, String)>;
fn shape(c: &Connection) -> Outcome<Shape> {
    let mut s = c.prepare("SELECT m.name, p.name FROM sqlite_master m JOIN pragma_table_info(m.name) p WHERE m.type = 'table' AND m.name NOT LIKE 'sqlite_%'")?;
    let r = s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.collect::<Result<Shape, _>>()?;
    Ok(r.into_iter().filter(|(t, _)| !TRANSIENT.contains(&t.as_str())).collect())
}
/// What a database of ours has after `version` changes.
fn expected_shape(version: usize) -> Outcome<Shape> {
    let c = Connection::open_in_memory()?;
    for m in &MIGRATIONS[..version] {
        c.execute_batch(m)?
    }
    shape(&c)
}
#[derive(Debug, PartialEq)]
enum Origin {
    Here,
    Same,
    Other,
}
fn from_where(c: &Connection, version: usize) -> Outcome<Origin> {
    if version <= EQUAL || version > MIGRATIONS.len() {
        return Ok(Origin::Here);
    }
    // One of ours never lacks anything; what it may have in excess doesn't matter.
    let has = shape(c)?;
    let lacks: Vec<_> = expected_shape(version)?.difference(&has).cloned().collect();
    if lacks.is_empty() {
        return Ok(Origin::Here);
    }
    let these_only = lacks.iter().all(|(t, k)| t == "recents" || (t == "outbox" && k == "recipients"));
    Ok(if version == SAME && these_only { Origin::Same } else { Origin::Other })
}
/// Called while opening, before the changes: nothing to do for a database of ours.
pub(super) fn adopt(c: &mut Connection, file: &Path, version: usize) -> Outcome<()> {
    match from_where(c, version)? {
        Origin::Here => return Ok(()),
        Origin::Other => {
            return Err(AppError::Internal(format!(
                "il database {} viene dal server di vinciraia99, ma da una versione che questa non sa convertire (schema {version}): prima porta quel server alla 1.28, poi riprova",
                file.display()
            )));
        }
        Origin::Same => {}
    }
    // The copies being checked or restored are copies already.
    if file.file_name().is_some_and(|n| n == "posta.db") {
        let before = file.with_file_name(format!("posta.db.vinciraia99-{}", right_now()));
        copies::copy(file, &before).map_err(AppError::Internal)?;
        tracing::info!("dati del server di vinciraia99: li converto, quelli di prima restano in {}", before.display());
    }
    let t = c.transaction()?;
    t.execute_batch(OURS)?;
    // The one change of ours that touches what was already saved.
    t.execute_batch(MIGRATIONS[SAME - 1])?;
    t.commit()?;
    Ok(())
}
/// Turns a copy of ours into a database that vinciraia99's server opens as its own. `file` is only ever a copy.
pub fn for_vinciraia99(file: &Path, keys: Arc<Keys>) -> Result<(), String> {
    let a = Database::open(file, keys).map_err(|e| e.to_string())?;
    // With the wrong key the recipients would silently get lost.
    a.content().map_err(|e| format!("i dati non si leggono con questa chiave: {e}"))?;
    let perform = || -> Outcome<()> {
        let users = a.listing("SELECT id FROM users", [], |r| r.get::<_, String>(0))?;
        let recent = users.into_iter().map(|u| Ok((a.recent(&u)?, u))).collect::<Outcome<Vec<_>>>()?;
        let superfluous = {
            let here = shape(&a.db())?;
            let same = expected_shape(SAME)?;
            let t = |f: &Shape| f.iter().map(|x| x.0.clone()).collect::<BTreeSet<_>>();
            t(&here).difference(&t(&same)).cloned().collect::<Vec<_>>()
        };
        let mut db = a.db();
        let t = db.transaction()?;
        t.execute_batch(THEIR_TABLE)?;
        for (l, u) in recent {
            for r in l {
                t.execute(
                    "INSERT INTO recent_recipients VALUES (?,?,?,?,?)",
                    params![u, r.address, r.name, r.last, r.uses],
                )?;
            }
        }
        for x in superfluous {
            t.execute_batch(&format!("DROP TABLE \"{x}\";"))?;
        }
        t.execute_batch(&format!(
            "DROP TABLE recents; ALTER TABLE outbox DROP COLUMN recipients; PRAGMA user_version = {SAME};"
        ))?;
        t.commit()?;
        // A single file, with no side files to carry along.
        db.query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(()))?;
        Ok(())
    };
    perform().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: &str = "0123456789012345678901234567890123";
    fn keys() -> Arc<Keys> {
        Arc::new(Keys::new(KEY))
    }
    fn folder() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("posta-prova-{}", crypto::new_id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn who(l: &[MailAddress]) -> Vec<(&str, &str)> {
        l.iter().map(|x| (x.name.as_str(), x.address.as_str())).collect()
    }

    #[test]
    fn round_trip_between_the_two_servers() {
        let d = folder();
        let (ours, theirs) = (d.join("posta.db"), d.join("suo.db"));
        let a = Database::open(&ours, keys()).unwrap();
        let u = a.create_user("anna", None).unwrap().unwrap();
        a.remember_recipients(&u, &[MailAddress { name: "Marco".into(), address: "marco@example.com".into() }])
            .unwrap();
        a.db().execute("INSERT INTO accounts (id, user_id, name, display_name, email, color, imap, imap_password, smtp, smtp_password, append_sent, position, created_at) VALUES ('c', ?1, '', '', 'a@example.com', '', '', x'', '', x'', 1, 0, 1)", [&u]).unwrap();
        a.db().execute("INSERT INTO outbox (id, account_id, due, state, scheduled, sealed, created_at, recipients) VALUES ('o', 'c', 1, 'failed', 0, x'', 1, 3)", []).unwrap();
        drop(a);
        copies::copy(&ours, &theirs).unwrap();
        // The mailbox above can't be deciphered: what is checked here is the shape and the recipients.
        assert!(for_vinciraia99(&theirs, keys()).is_err());
        let c = Connection::open(&theirs).unwrap();
        c.execute_batch("DELETE FROM outbox; DELETE FROM accounts;").unwrap();
        drop(c);
        for_vinciraia99(&theirs, keys()).unwrap();
        let mut c = Connection::open(&theirs).unwrap();
        assert_eq!(c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 32);
        assert_eq!(
            c.query_row("SELECT name || address || uses FROM recent_recipients", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "Marcomarco@example.com1"
        );
        assert_eq!(from_where(&c, SAME).unwrap(), Origin::Same);
        // One that lacks something else is from another version of theirs: it isn't touched.
        c.execute_batch("DROP TABLE signatures;").unwrap();
        assert_eq!(from_where(&c, SAME).unwrap(), Origin::Other);
        assert!(adopt(&mut c, &theirs, SAME).is_err());
        drop(c);

        // And back, by simply opening it as the database of this server.
        std::fs::remove_file(&theirs).unwrap();
        copies::copy(&ours, &theirs).unwrap();
        let c = Connection::open(&theirs).unwrap();
        c.execute_batch("DELETE FROM outbox; DELETE FROM accounts;").unwrap();
        drop(c);
        for_vinciraia99(&theirs, keys()).unwrap();
        for f in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(copies::with_suffix(&ours, f));
        }
        std::fs::rename(&theirs, &ours).unwrap();
        let a = Database::open(&ours, keys()).unwrap();
        assert_eq!(who(&a.search_recipients(&u, "mar").unwrap()), [("Marco", "marco@example.com")]);
        assert_eq!(from_where(&a.db(), MIGRATIONS.len()).unwrap(), Origin::Here);
        assert_eq!(
            a.db()
                .query_row("SELECT count(*) FROM sqlite_master WHERE name = 'recent_recipients'", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0,
            "in chiaro non resta niente"
        );
        drop(a);
        assert_eq!(
            std::fs::read_dir(&d)
                .unwrap()
                .filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().starts_with("posta.db.vinciraia99-"))
                .count(),
            1,
            "la copia di prima"
        );
        // Opened again there is nothing left to convert.
        drop(Database::open(&ours, keys()).unwrap());
        assert_eq!(
            std::fs::read_dir(&d)
                .unwrap()
                .filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().starts_with("posta.db.vinciraia99-"))
                .count(),
            1
        );
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn ours_are_never_swapped() {
        for v in 0..=MIGRATIONS.len() {
            let c = Connection::open_in_memory().unwrap();
            for m in &MIGRATIONS[..v] {
                c.execute_batch(m).unwrap()
            }
            assert_eq!(from_where(&c, v).unwrap(), Origin::Here, "schema {v}");
        }
    }
}
