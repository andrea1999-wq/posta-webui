//! Recipients, the address book, and what is known of each sender.
use super::*;

impl Archivio {
    pub fn ricorda_destinatari(&self, utente: &str, l: &[Indirizzo]) -> Esito<()> {
        for a in l {
            self.esegui("INSERT INTO recent_recipients (user_id, address, name, last_used) VALUES (?,?,?,?)
                ON CONFLICT (user_id, address) DO UPDATE SET name = CASE WHEN excluded.name <> '' THEN excluded.name ELSE name END, last_used = excluded.last_used, uses = uses + 1",
                params![utente, a.address.to_lowercase(), a.name, adesso()])?;
        }
        self.esegui("DELETE FROM recent_recipients WHERE user_id = ?1 AND address NOT IN (SELECT address FROM recent_recipients WHERE user_id = ?1 ORDER BY last_used DESC LIMIT 500)", [utente]).map(drop)
    }
    pub fn cerca_destinatari(&self, utente: &str, q: &str) -> Esito<Vec<Indirizzo>> {
        let like = format!("%{}%", q.to_lowercase().replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        self.elenco("SELECT name, address FROM recent_recipients WHERE user_id = ?1 AND (address LIKE ?2 ESCAPE '\\' OR lower(name) LIKE ?2 ESCAPE '\\') ORDER BY uses DESC, last_used DESC LIMIT 8",
            [utente, &like], |r| Ok(Indirizzo { name: r.get(0)?, address: r.get(1)? }))
    }

    pub fn rubrica(&self, casella: &str) -> Esito<Option<String>> {
        let s = self.elenco("SELECT data FROM contacts WHERE account_id = ?", [casella], |r| r.get::<_, Vec<u8>>(0))?.pop();
        Ok(s.and_then(|b| crypto::decifra(&self.chiavi.credenziali, &b, &format!("rubrica:{casella}")).ok()).and_then(|b| String::from_utf8(b).ok()))
    }
    pub fn rubriche(&self, utente: &str) -> Esito<Vec<String>> {
        let l = self.elenco("SELECT c.account_id FROM contacts c JOIN accounts a ON a.id = c.account_id WHERE a.user_id = ?", [utente], |r| r.get::<_, String>(0))?;
        l.iter().filter_map(|c| self.rubrica(c).transpose()).collect()
    }
    /// Nothing happens if the mailbox was removed meanwhile.
    pub fn salva_rubrica(&self, casella: &str, v: &str) -> Esito<()> {
        let s = crypto::cifra(&self.chiavi.credenziali, v.as_bytes(), &format!("rubrica:{casella}"));
        self.esegui("INSERT INTO contacts SELECT id, ?2 FROM accounts WHERE id = ?1 ON CONFLICT(account_id) DO UPDATE SET data = excluded.data", params![casella, s]).map(drop)
    }
    pub fn miei_indirizzi(&self, utente: &str) -> Esito<std::collections::HashSet<String>> {
        Ok(self.elenco("SELECT lower(email) FROM accounts WHERE user_id = ?", [utente], |r| r.get(0))?.into_iter().collect())
    }

    pub fn domini(&self, utente: &str) -> Esito<Vec<String>> {
        self.elenco("SELECT domain FROM image_domains WHERE user_id = ? ORDER BY domain", [utente], |r| r.get(0))
    }
    pub fn aggiungi_dominio(&self, utente: &str, d: &str) -> Esito<()> {
        self.esegui("INSERT INTO image_domains VALUES (?,?) ON CONFLICT DO NOTHING", [utente, d]).map(drop)
    }
    pub fn togli_dominio(&self, utente: &str, d: &str) -> Esito<bool> {
        Ok(self.esegui("DELETE FROM image_domains WHERE user_id = ? AND domain = ?", [utente, d])? > 0)
    }
    pub fn pixel_permessi(&self, utente: &str) -> Esito<Vec<String>> {
        self.elenco("SELECT who FROM pixel_allowed WHERE user_id = ? ORDER BY who", [utente], |r| r.get(0))
    }
    pub fn permetti_pixel(&self, utente: &str, chi: &str) -> Esito<()> {
        self.esegui("INSERT INTO pixel_allowed VALUES (?,?) ON CONFLICT DO NOTHING", [utente, chi]).map(drop)
    }
    pub fn vieta_pixel(&self, utente: &str, chi: &str) -> Esito<bool> {
        Ok(self.esegui("DELETE FROM pixel_allowed WHERE user_id = ? AND who = ?", [utente, chi])? > 0)
    }
    pub fn categorie(&self, utente: &str) -> Esito<HashMap<String, Categoria>> {
        Ok(self.elenco("SELECT address, category FROM sender_categories WHERE user_id = ?", [utente], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .into_iter().filter_map(|(a, c)| Some((a, serde_json::from_value(c.into()).ok()?))).collect())
    }
    pub fn imposta_categoria(&self, utente: &str, indirizzo: &str, c: Option<Categoria>) -> Esito<()> {
        let a = indirizzo.to_lowercase();
        match c {
            None => self.esegui("DELETE FROM sender_categories WHERE user_id = ? AND address = ?", [utente, &a]),
            Some(c) => self.esegui("INSERT INTO sender_categories VALUES (?,?,?) ON CONFLICT (user_id, address) DO UPDATE SET category = excluded.category",
                params![utente, a, serde_json::to_value(c).ok().and_then(|v| v.as_str().map(String::from))]),
        }.map(drop)
    }

    /// Accepted unsubscribe requests: (mailbox, sender) -> when.
    pub fn disdette(&self, utente: &str) -> Esito<HashMap<(String, String), i64>> {
        Ok(self.elenco("SELECT account_id, address, at FROM unsubscriptions WHERE user_id = ?", [utente], |r| Ok(((r.get(0)?, r.get(1)?), r.get(2)?)))?.into_iter().collect())
    }
}
