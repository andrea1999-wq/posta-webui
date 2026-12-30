//! Whom the user wrote to recently: one encrypted list per user, for the suggestions and for the spam filter.
use super::*;

const MAX_RECENTI: usize = 500;
const MAX_SUGGERITI: usize = 8;
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Recente { pub address: String, pub name: String, pub last: i64, pub uses: i64 }

impl Archivio {
    pub(super) fn recenti(&self, utente: &str) -> Esito<Vec<Recente>> {
        let b: Option<Vec<u8>> = self.db().query_row("SELECT data FROM recents WHERE user_id = ?", [utente], |r| r.get(0)).optional()?;
        Ok(b.and_then(|b| crypto::decifra(&self.chiavi.credenziali, &b, &format!("recenti:{utente}")).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default())
    }
    fn chiudi_recenti(&self, utente: &str, l: &[Recente]) -> Vec<u8> { crypto::cifra(&self.chiavi.credenziali, &serde_json::to_vec(l).unwrap_or_default(), &format!("recenti:{utente}")) }
    pub fn ricorda_destinatari(&self, utente: &str, nuovi: &[Indirizzo]) -> Esito<()> {
        // Two messages leaving together must not lose each other's people.
        static UNO: Mutex<()> = Mutex::new(());
        let _uno = UNO.lock().unwrap_or_else(|e| e.into_inner());
        let mut l = self.recenti(utente)?;
        for a in nuovi {
            let k = a.address.to_lowercase();
            match l.iter_mut().find(|r| r.address == k) {
                Some(r) => { if !a.name.is_empty() { r.name.clone_from(&a.name) } r.last = adesso(); r.uses += 1 }
                None => l.push(Recente { address: k, name: a.name.clone(), last: adesso(), uses: 1 }),
            }
        }
        l.sort_by_key(|r| std::cmp::Reverse(r.last));
        l.truncate(MAX_RECENTI);
        self.esegui("INSERT INTO recents SELECT id, ?2 FROM users WHERE id = ?1 ON CONFLICT(user_id) DO UPDATE SET data = excluded.data", params![utente, self.chiudi_recenti(utente, &l)]).map(drop)
    }
    pub fn cerca_destinatari(&self, utente: &str, q: &str) -> Esito<Vec<Indirizzo>> {
        let q = q.to_lowercase();
        let mut l = self.recenti(utente)?;
        l.retain(|r| r.address.contains(&q) || r.name.to_lowercase().contains(&q));
        l.sort_by_key(|r| std::cmp::Reverse((r.uses, r.last)));
        Ok(l.into_iter().take(MAX_SUGGERITI).map(|r| Indirizzo { name: r.name, address: r.address }).collect())
    }
    /// The addresses the user wrote to recently, lowercase.
    pub fn gia_scritti(&self, utente: &str) -> Esito<std::collections::HashSet<String>> { Ok(self.recenti(utente)?.into_iter().map(|r| r.address).collect()) }

    /// Up to 0.35 these lists were in clear. The recent ones are converted; the address book is read again from the mailboxes.
    pub(super) fn cifra_recenti(&self) -> Esito<()> {
        if !self.db().query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name = 'recent_recipients')", [], |r| r.get::<_, bool>(0))? { return Ok(()) }
        let mut per: HashMap<String, Vec<Recente>> = HashMap::new();
        for (u, r) in self.elenco("SELECT user_id, address, name, last_used, uses FROM recent_recipients", [], |r| Ok((r.get::<_, String>(0)?, Recente { address: r.get(1)?, name: r.get(2)?, last: r.get(3)?, uses: r.get(4)? })))? { per.entry(u).or_default().push(r) }
        let chiusi: Vec<_> = per.into_iter().map(|(u, l)| { let b = self.chiudi_recenti(&u, &l); (u, b) }).collect();
        let mut db = self.db();
        let t = db.transaction()?;
        for (u, b) in chiusi { t.execute("INSERT OR REPLACE INTO recents VALUES (?,?)", params![u, b])?; }
        t.execute_batch("DROP TABLE IF EXISTS contacts_plain; DROP TABLE IF EXISTS contact_state; DROP TABLE recent_recipients;")?;
        t.commit()?;
        // Nothing in clear stays in the write-ahead file either.
        let _ = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        Ok(())
    }
}
