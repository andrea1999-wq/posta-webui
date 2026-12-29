//! Connected calendars and where they come from.
use super::*;

impl Archivio {
    pub(super) fn chiudi_cal(&self, utente: &str, id: &str, tipo: &str, v: &str) -> Vec<u8> { crypto::cifra(&self.chiavi.credenziali, v.as_bytes(), &format!("calendario:{utente}:{id}:{tipo}")) }
    pub(super) fn apri_cal(&self, utente: &str, id: &str, tipo: &str, v: &[u8]) -> Esito<String> { Ok(String::from_utf8_lossy(&crypto::decifra(&self.chiavi.credenziali, v, &format!("calendario:{utente}:{id}:{tipo}"))?).into_owned()) }
    pub fn fonti(&self, utente: &str) -> Esito<Vec<Fonte>> {
        self.elenco("SELECT id, kind, name, url, username, password FROM calendar_sources WHERE user_id = ? ORDER BY created_at", [utente], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get::<_, Vec<u8>>(3)?, r.get(4)?, r.get::<_, Vec<u8>>(5)?)))?
            .into_iter().map(|(id, tipo, nome, u, n, p)| Ok(Fonte { url: self.apri_cal(utente, &id, "url", &u)?, password: self.apri_cal(utente, &id, "password", &p)?, id, tipo, nome, utente: n })).collect()
    }
    pub fn fonte(&self, utente: &str, id: &str) -> Esito<Fonte> { self.fonti(utente)?.into_iter().find(|f| f.id == id).ok_or_else(|| Errore::Assente(tr!("Calendario non trovato"))) }
    pub fn calendari(&self, utente: &str) -> Esito<Vec<(Calendario, Fonte)>> {
        let fonti = self.fonti(utente)?;
        let l = self.elenco("SELECT c.id, c.source_id, c.url, c.name, c.color, c.visible, c.writable FROM calendars c JOIN calendar_sources s ON s.id = c.source_id WHERE s.user_id = ? ORDER BY s.created_at, c.position", [utente],
            |r| Ok((Calendario { id: r.get(0)?, fonte: r.get(1)?, url: String::new(), nome: r.get(3)?, colore: r.get(4)?, visibile: r.get(5)?, scrive: r.get(6)? }, r.get::<_, Vec<u8>>(2)?)))?;
        l.into_iter().filter_map(|(c, u)| { let f = fonti.iter().find(|f| f.id == c.fonte)?.clone(); Some(self.apri_cal(utente, &c.id, "url", &u).map(|url| (Calendario { url, ..c }, f))) }).collect()
    }
    pub(super) fn aggiungi_calendari(&self, t: &rusqlite::Transaction, utente: &str, fonte: &str, l: &[Calendario], da: usize) -> Esito<()> {
        for (i, c) in l.iter().enumerate() {
            let id = crypto::nuovo_id();
            t.execute("INSERT INTO calendars (id, source_id, url, name, color, visible, writable, position) VALUES (?,?,?,?,?,?,?,?)", params![id, fonte, self.chiudi_cal(utente, &id, "url", &c.url), c.nome, c.colore, c.visibile, c.scrive, (da + i) as i64])?;
        }
        Ok(())
    }
    pub fn salva_fonte(&self, utente: &str, f: &Fonte, l: &[Calendario]) -> Esito<()> {
        let id = crypto::nuovo_id();
        let mut db = self.db();
        let t = db.transaction()?;
        t.execute("INSERT INTO calendar_sources (id, user_id, kind, name, url, username, password, created_at) VALUES (?,?,?,?,?,?,?,?)",
            params![id, utente, f.tipo, f.nome, self.chiudi_cal(utente, &id, "url", &f.url), f.utente, self.chiudi_cal(utente, &id, "password", &f.password), adesso()])?;
        self.aggiungi_calendari(&t, utente, &id, l, 0)?;
        Ok(t.commit()?)
    }
    /// A new sign-in to a service already connected.
    pub fn cambia_password_fonte(&self, utente: &str, id: &str, password: &str) -> Esito<()> {
        self.esegui("UPDATE calendar_sources SET password = ? WHERE id = ? AND user_id = ?", params![self.chiudi_cal(utente, id, "password", password), id, utente])?;
        Ok(())
    }
    /// Aligns the list with the service's, keeping names and colours chosen here.
    pub fn aggiorna_fonte(&self, utente: &str, id: &str, l: &[Calendario]) -> Esito<()> {
        let miei: Vec<Calendario> = self.calendari(utente)?.into_iter().map(|c| c.0).filter(|c| c.fonte == id).collect();
        let nuovi: Vec<Calendario> = l.iter().filter(|c| !miei.iter().any(|m| m.url == c.url)).cloned().collect();
        let mut db = self.db();
        let t = db.transaction()?;
        for m in &miei {
            match l.iter().find(|c| c.url == m.url) { Some(c) => t.execute("UPDATE calendars SET writable = ? WHERE id = ?", params![c.scrive, m.id])?, None => t.execute("DELETE FROM calendars WHERE id = ?", [&m.id])? };
        }
        self.aggiungi_calendari(&t, utente, id, &nuovi, miei.len())?;
        Ok(t.commit()?)
    }
    pub fn elimina_fonte(&self, utente: &str, id: &str) -> Esito<bool> { Ok(self.esegui("DELETE FROM calendar_sources WHERE user_id = ? AND id = ?", [utente, id])? > 0) }
    pub fn cambia_calendario(&self, utente: &str, id: &str, nome: &str, colore: &str, visibile: bool) -> Esito<bool> {
        Ok(self.esegui("UPDATE calendars SET name = ?, color = ?, visible = ? WHERE id = ? AND source_id IN (SELECT id FROM calendar_sources WHERE user_id = ?)", params![nome, colore, visibile, id, utente])? > 0)
    }

    // ---- notices and invitations -----------------------------------------------------------------------

    /// The time zone of the last place where they looked at the calendar: all-day events and notices follow it.
    pub fn segna_fuso(&self, utente: &str, tz: &str) -> Esito<()> { crate::calendar::fuso(tz)?; self.esegui("UPDATE users SET tz = ?2 WHERE id = ?1 AND tz <> ?2", [utente, tz]).map(drop) }
    pub fn fuso_di(&self, utente: &str) -> Esito<chrono_tz::Tz> {
        let s: String = self.db().query_row("SELECT tz FROM users WHERE id = ?", [utente], |r| r.get(0))?;
        Ok(s.parse().unwrap_or(chrono_tz::Europe::Rome))
    }
    pub fn con_calendari(&self) -> Esito<Vec<String>> { self.elenco("SELECT DISTINCT user_id FROM calendar_sources", [], |r| r.get(0)) }
    /// Up to when the notices were given: after a restart they aren't repeated.
    pub fn ultimo_promemoria(&self) -> Esito<i64> {
        let s: Option<String> = self.db().query_row("SELECT value FROM server_settings WHERE name = 'reminders'", [], |r| r.get(0)).optional()?;
        Ok(s.and_then(|s| s.parse().ok()).unwrap_or(0))
    }
    pub fn segna_promemoria(&self, t: i64) -> Esito<()> { self.esegui("INSERT INTO server_settings VALUES ('reminders', ?1) ON CONFLICT(name) DO UPDATE SET value = ?1", [t.to_string()]).map(drop) }
    /// Of an invitation only a fingerprint is kept: which event it was can't be told from here.
    pub fn segna_risposta_invito(&self, utente: &str, uid: &str, come: &str) -> Esito<()> {
        self.esegui("INSERT INTO invite_answers VALUES (?1, ?2, ?3, ?4) ON CONFLICT(user_id, event) DO UPDATE SET answer = ?3, at = ?4", params![utente, impronta_evento(uid), come, adesso()])?;
        self.esegui("DELETE FROM invite_answers WHERE at < ?", [adesso() - 400 * 86_400_000]).map(drop)
    }
    pub fn risposta_data(&self, utente: &str, uid: &str) -> Esito<Option<String>> { Ok(self.db().query_row("SELECT answer FROM invite_answers WHERE user_id = ? AND event = ?", [utente, &impronta_evento(uid)], |r| r.get(0)).optional()?) }
}
pub fn impronta_evento(uid: &str) -> String { crypto::sha256_hex(uid.as_bytes())[..32].into() }
