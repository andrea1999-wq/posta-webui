//! Notifications, categories, latest searches, rules that star.
use super::*;

impl Archivio {
    /// The subscription belongs to the session: closing the session the device no longer gets anything.
    pub fn aggiungi_iscrizione(&self, utente: &str, sessione: &str, i: &Iscrizione) -> Esito<()> {
        self.esegui("INSERT INTO push_subscriptions VALUES (?,?,?,?,?) ON CONFLICT (endpoint) DO UPDATE SET session_id = excluded.session_id, p256dh = excluded.p256dh, auth = excluded.auth, created_at = excluded.created_at",
            params![i.endpoint, sessione, i.keys.p256dh, i.keys.auth, adesso()])?;
        self.esegui("DELETE FROM push_subscriptions WHERE session_id IN (SELECT id FROM sessions WHERE user_id = ?1) AND endpoint NOT IN
            (SELECT endpoint FROM push_subscriptions WHERE session_id IN (SELECT id FROM sessions WHERE user_id = ?1) ORDER BY created_at DESC LIMIT ?2)", params![utente, MAX_ISCRIZIONI]).map(drop)
    }
    pub fn iscrizioni(&self, utente: &str) -> Esito<Vec<Iscrizione>> {
        self.elenco("SELECT p.endpoint, p.p256dh, p.auth FROM push_subscriptions p JOIN sessions s ON s.id = p.session_id WHERE s.user_id = ? AND s.last_used >= ? AND s.created_at >= ? ORDER BY p.created_at",
            params![utente, adesso() - DURATA_SESSIONE, adesso() - DURATA_MASSIMA], |r| Ok(Iscrizione { endpoint: r.get(0)?, keys: ChiaviPush { p256dh: r.get(1)?, auth: r.get(2)? } }))
    }
    pub fn togli_iscrizione(&self, utente: &str, endpoint: &str) -> Esito<bool> {
        Ok(self.esegui("DELETE FROM push_subscriptions WHERE endpoint = ? AND session_id IN (SELECT id FROM sessions WHERE user_id = ?)", [endpoint, utente])? > 0)
    }
    pub fn utenti_con_push(&self) -> Esito<Vec<String>> {
        self.elenco("SELECT DISTINCT s.user_id FROM push_subscriptions p JOIN sessions s ON s.id = p.session_id", [], |r| r.get(0))
    }
    /// `None`: never touched, the initial ones apply.
    pub fn argomenti(&self, utente: &str) -> Esito<Option<crate::topics::Scelte>> {
        let b: Option<Vec<u8>> = self.db().query_row("SELECT data FROM topics WHERE user_id = ?", [utente], |r| r.get(0)).optional()?;
        Ok(b.and_then(|b| serde_json::from_slice(&crypto::decifra(&self.chiavi.credenziali, &b, &format!("categorie:{utente}")).ok()?).ok()))
    }
    pub fn imposta_argomenti(&self, utente: &str, s: &crate::topics::Scelte) -> Esito<()> {
        let b = crypto::cifra(&self.chiavi.credenziali, &serde_json::to_vec(s).unwrap_or_default(), &format!("categorie:{utente}"));
        self.esegui("INSERT INTO topics VALUES (?,?) ON CONFLICT (user_id) DO UPDATE SET data = excluded.data", params![utente, b]).map(drop)
    }
    /// Latest searches, newest first.
    pub fn ricerche(&self, utente: &str) -> Esito<Vec<String>> { self.ricerche_in(&self.db(), utente) }
    pub(super) fn ricerche_in(&self, db: &Connection, utente: &str) -> Esito<Vec<String>> {
        let b: Option<Vec<u8>> = db.query_row("SELECT data FROM searches WHERE user_id = ?", [utente], |r| r.get(0)).optional()?;
        Ok(b.and_then(|b| serde_json::from_slice(&crypto::decifra(&self.chiavi.credenziali, &b, &format!("ricerche:{utente}")).ok()?).ok()).unwrap_or_default())
    }
    /// `cambia` works on the list as it is now, with nobody else in between: two devices may search at the same moment.
    pub(super) fn cambia_ricerche(&self, utente: &str, cambia: impl FnOnce(&mut Vec<String>)) -> Esito<Vec<String>> {
        let db = self.db();
        let mut l = self.ricerche_in(&db, utente)?;
        cambia(&mut l);
        let b = crypto::cifra(&self.chiavi.credenziali, &serde_json::to_vec(&l).unwrap_or_default(), &format!("ricerche:{utente}"));
        db.execute("INSERT INTO searches VALUES (?,?) ON CONFLICT (user_id) DO UPDATE SET data = excluded.data", params![utente, b])?;
        Ok(l)
    }
    /// Done again, a search goes back to the top instead of being there twice.
    pub fn ricorda_ricerca(&self, utente: &str, q: &str) -> Esito<Vec<String>> {
        let q: String = q.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect();
        if q.is_empty() { return self.ricerche(utente) }
        self.cambia_ricerche(utente, |l| { l.retain(|x| x.to_lowercase() != q.to_lowercase()); l.insert(0, q); l.truncate(MAX_RICERCHE) })
    }
    /// One, or all of them.
    pub fn togli_ricerca(&self, utente: &str, q: Option<&str>) -> Esito<Vec<String>> { self.cambia_ricerche(utente, |l| match q { Some(q) => l.retain(|x| x != q), None => l.clear() }) }
    pub fn regole(&self, utente: &str) -> Esito<Vec<crate::rules::Regola>> {
        let l = self.elenco("SELECT id, data FROM star_rules WHERE user_id = ? ORDER BY at, rowid", [utente], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)))?;
        Ok(l.into_iter().filter_map(|(id, b)| {
            let b = crypto::decifra(&self.chiavi.credenziali, &b, &format!("regola:{utente}:{id}")).ok()?;
            Some(crate::rules::Regola { id, ..serde_json::from_slice(&b).ok()? })
        }).collect())
    }
    pub fn aggiungi_regola(&self, utente: &str, r: &crate::rules::Regola) -> Esito<()> {
        let s = crypto::cifra(&self.chiavi.credenziali, &serde_json::to_vec(r).unwrap_or_default(), &format!("regola:{utente}:{}", r.id));
        self.esegui("INSERT INTO star_rules VALUES (?,?,?,?)", params![r.id, utente, s, adesso()]).map(drop)
    }
    pub fn togli_regola(&self, utente: &str, id: &str) -> Esito<bool> { Ok(self.esegui("DELETE FROM star_rules WHERE user_id = ? AND id = ?", [utente, id])? > 0) }
    pub fn segno_regole(&self, casella: &str) -> Esito<Option<(String, u32)>> {
        Ok(self.db().query_row("SELECT uid_validity, last_uid FROM star_state WHERE account_id = ?", [casella], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }
    pub fn imposta_segno_regole(&self, casella: &str, validita: &str, ultimo: u32) -> Esito<()> {
        self.esegui("INSERT INTO star_state SELECT id, ?2, ?3 FROM accounts WHERE id = ?1 ON CONFLICT (account_id) DO UPDATE SET uid_validity = excluded.uid_validity, last_uid = excluded.last_uid",
            params![casella, validita, ultimo]).map(drop)
    }
    pub fn dimentica_segni_regole(&self, utente: &str) -> Esito<()> {
        self.esegui("DELETE FROM star_state WHERE account_id IN (SELECT id FROM accounts WHERE user_id = ?)", [utente]).map(drop)
    }

    pub fn segno_arrivi(&self, casella: &str) -> Esito<Option<(String, u32)>> {
        Ok(self.db().query_row("SELECT uid_validity, last_uid FROM inbox_state WHERE account_id = ?", [casella], |r| Ok((r.get(0)?, r.get(1)?))).optional()?)
    }
    pub fn imposta_segno(&self, casella: &str, validita: &str, ultimo: u32) -> Esito<()> {
        self.esegui("INSERT INTO inbox_state SELECT id, ?2, ?3 FROM accounts WHERE id = ?1 ON CONFLICT (account_id) DO UPDATE SET uid_validity = excluded.uid_validity, last_uid = excluded.last_uid",
            params![casella, validita, ultimo]).map(drop)
    }
    pub fn dimentica_segni(&self, utente: &str) -> Esito<()> {
        self.esegui("DELETE FROM inbox_state WHERE account_id IN (SELECT id FROM accounts WHERE user_id = ?)", [utente]).map(drop)
    }
}
