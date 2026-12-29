//! More than one user on the same server. The owner is one and can hand the server over; the managers, chosen by the owner, invite
//! people, give access back, set limits and remove those who aren't managers. Whoever manages sees who is there, never their mail.
//! Links are secrets valid once: the database only keeps their fingerprint.
use crate::{api::{App, Corpo, Ip}, auth::{self, Io, Nostra, rete_di}, crypto, db::Archivio, error::{Errore, Esito}, language, oauth::{self, Chi, Scopo}, types::{adesso, iso}};
use axum::{Json, Router, extract::{Path, State}, http::HeaderMap, response::Response, routing::{delete, get, post, put}};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const GIORNO: i64 = 86_400_000;
/// An invitation has to wait for the other person; a link into an existing user must not lie around.
const VALE_INVITO: i64 = 7 * GIORNO;
const VALE_RIENTRO: i64 = GIORNO;
const MAX_INVITI: usize = 50;
/// Whatever the limits say: every mailbox keeps connections open.
const MAX_CASELLE: i64 = 50;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Ruolo { User, Manager, Owner }

/// How much a user may take of what everyone shares; 0: as much as they like. In a single user `None` means the same as the others.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Tetti {
    /// Mailboxes connected.
    #[serde(default)] pub accounts: Option<u32>,
    /// Messages sent in a day: one for each recipient, or a single one to a thousand people would count as one.
    #[serde(default)] pub sends: Option<u32>,
    /// MB of mail kept ready on the server's disk (`cache.rs`).
    #[serde(default)] pub cache: Option<u32>,
}
impl Tetti {
    /// Until the owner chooses, for whoever isn't the owner.
    const DI_SERIE: Tetti = Tetti { accounts: Some(5), sends: Some(200), cache: Some(50) };
    fn valide(&self) -> bool { self.accounts.is_none_or(|n| n as i64 <= MAX_CASELLE) && [self.sends, self.cache].iter().all(|n| n.is_none_or(|n| n <= 100_000)) }
    fn sopra(self, altri: Tetti) -> Tetti { Tetti { accounts: self.accounts.or(altri.accounts), sends: self.sends.or(altri.sends), cache: self.cache.or(altri.cache) } }
}
/// A link still valid. `utente` (id and name): it gives access back to someone who is already there.
pub struct Invitato { pub id: String, pub utente: Option<(String, String)>, pub scade: i64, da: Option<String> }

// ---- what is kept ------------------------------------------------------------------------------------

impl Archivio {
    /// The server's owner. There always is one: with nobody marked, whoever signed up first.
    pub fn proprietario(&self) -> Esito<Option<String>> {
        Ok(self.db().query_row("SELECT id FROM users ORDER BY role = 'owner' DESC, created_at, rowid LIMIT 1", [], |r| r.get(0)).optional()?)
    }
    pub fn ruolo(&self, id: &str) -> Esito<Ruolo> {
        if self.proprietario()?.as_deref() == Some(id) { return Ok(Ruolo::Owner) }
        let r: Option<String> = self.db().query_row("SELECT role FROM users WHERE id = ?", [id], |r| r.get(0)).optional()?;
        Ok(if r.as_deref() == Some("manager") { Ruolo::Manager } else { Ruolo::User })
    }
    /// Links made by whoever stops managing, or into whoever starts, are no longer good. False: it already was so, or it's the owner.
    pub fn nomina(&self, id: &str, gestore: bool) -> Esito<bool> {
        let (da, a) = if gestore { ("user", "manager") } else { ("manager", "user") };
        let mut db = self.db();
        let t = db.transaction()?;
        if t.execute("UPDATE users SET role = ?3 WHERE id = ?1 AND role = ?2", [id, da, a])? == 0 { return Ok(false) }
        t.execute(if gestore { "DELETE FROM invites WHERE user_id = ?" } else { "DELETE FROM invites WHERE created_by = ?" }, [id])?;
        t.commit()?;
        Ok(true)
    }
    /// The old owner stays as a manager.
    pub fn cedi(&self, da: &str, a: &str) -> Esito<bool> {
        if self.proprietario()?.as_deref() != Some(da) || da == a { return Ok(false) }
        let mut db = self.db();
        let t = db.transaction()?;
        t.execute("UPDATE users SET role = 'manager' WHERE id = ?", [da])?;
        if t.execute("UPDATE users SET role = 'owner', limits = NULL WHERE id = ?", [a])? == 0 { return Ok(false) }
        t.execute("DELETE FROM invites WHERE user_id = ?1 OR (created_by = ?2 AND user_id IS NOT NULL)", [a, da])?;
        t.commit()?;
        Ok(true)
    }
    /// What applies to those without limits of their own.
    pub fn tetti_di_serie(&self) -> Esito<Tetti> {
        let s: Option<String> = self.db().query_row("SELECT value FROM server_settings WHERE name = 'limits'", [], |r| r.get(0)).optional()?;
        Ok(s.and_then(|s| serde_json::from_str::<Tetti>(&s).ok()).unwrap_or_default().sopra(Tetti::DI_SERIE))
    }
    fn salva_tetti_di_serie(&self, t: &Tetti) -> Esito<()> {
        self.esegui("INSERT INTO server_settings VALUES ('limits', ?1) ON CONFLICT(name) DO UPDATE SET value = ?1", [serde_json::to_string(t).unwrap_or_default()]).map(drop)
    }
    fn tetti_suoi(&self, id: &str) -> Esito<Tetti> {
        let s: Option<Option<String>> = self.db().query_row("SELECT limits FROM users WHERE id = ?", [id], |r| r.get(0)).optional()?;
        Ok(s.flatten().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }
    /// What applies to this user. The owner has none.
    pub fn tetti(&self, id: &str) -> Esito<Tetti> {
        if self.ruolo(id)? == Ruolo::Owner { return Ok(Tetti { accounts: Some(0), sends: Some(0), cache: Some(0) }) }
        Ok(self.tetti_suoi(id)?.sopra(self.tetti_di_serie()?))
    }
    fn salva_tetti(&self, id: &str, t: &Tetti) -> Esito<()> {
        let s = (*t != Tetti::default()).then(|| serde_json::to_string(t).unwrap_or_default());
        self.esegui("UPDATE users SET limits = ? WHERE id = ?", params![s, id]).map(drop)
    }
    /// Is there room for one more mailbox? Asked before trying it, and again when it's saved.
    pub fn posto_per_casella(&self, utente: &str) -> Esito<()> {
        let max = match self.tetti(utente)?.accounts { Some(n) if n > 0 => n as i64, _ => MAX_CASELLE };
        let n: i64 = self.db().query_row("SELECT COUNT(*) FROM accounts WHERE user_id = ?", [utente], |r| r.get(0))?;
        if n < max { Ok(()) } else if max == MAX_CASELLE { Err(Errore::Dati(tr!("Al massimo 50 caselle"))) }
        else { Err(Errore::Codice(403, tr!("Su questo server puoi collegare al massimo {0} caselle. Per averne di più chiedi a chi lo gestisce.", max))) }
    }
    /// Whose mailbox it is and how much they may send in a day (0: as much as they like).
    pub fn tetto_invii(&self, casella: &str) -> Esito<Option<(String, u32)>> {
        let u = self.db().query_row("SELECT user_id FROM accounts WHERE id = ?", [casella], |r| r.get::<_, String>(0)).optional()?;
        u.map(|u| { let max = self.tetti(&u)?.sends.unwrap_or(0); Ok((u, max)) }).transpose()
    }
    /// It never left: it doesn't count, and it goes from the queue.
    pub fn ritira_uscita(&self, id: &str) -> Esito<()> {
        self.esegui("UPDATE sends SET n = MAX(0, n - (SELECT recipients FROM outbox WHERE id = ?1)) WHERE (user_id, day) = (SELECT a.user_id, o.created_at / ?2 FROM outbox o JOIN accounts a ON a.id = o.account_id WHERE o.id = ?1)", params![id, GIORNO])?;
        self.togli_uscita(id)
    }

    /// What whoever manages the server sees: who is there, not what they read.
    fn utenti(&self) -> Esito<Vec<Value>> {
        self.elenco("SELECT id, username, created_at, totp_attivo, (SELECT MAX(last_used) FROM sessions WHERE user_id = users.id), (SELECT COUNT(*) FROM accounts WHERE user_id = users.id),
            (SELECT n FROM sends WHERE user_id = users.id AND day = ?1) FROM users ORDER BY created_at, rowid", [adesso() / GIORNO], |r| {
            Ok(json!({"id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "createdAt": iso(r.get(2)?), "twoFactor": r.get::<_, bool>(3)?, "lastSeen": r.get::<_, Option<i64>>(4)?.map(iso), "accounts": r.get::<_, i64>(5)?, "sends": r.get::<_, Option<i64>>(6)?.unwrap_or(0)}))
        })
    }
    /// Those waiting for someone new.
    fn inviti(&self) -> Esito<Vec<Value>> {
        self.esegui("DELETE FROM invites WHERE expires_at <= ?", [adesso()])?;
        self.elenco("SELECT id, note, created_at, expires_at FROM invites WHERE user_id IS NULL ORDER BY created_at, rowid", [], |r| Ok(json!({"id": r.get::<_, String>(0)?, "note": r.get::<_, String>(1)?, "createdAt": iso(r.get(2)?), "expiresAt": iso(r.get(3)?)})))
    }
    /// Returns when it expires. For someone who is already there only the last link works.
    fn crea_invito(&self, impronta: &[u8], da: &str, utente: Option<&str>, nota: &str, durata: i64) -> Esito<i64> {
        let ora = adesso();
        if let Some(u) = utente { self.esegui("DELETE FROM invites WHERE user_id = ?", [u])?; }
        self.esegui("INSERT INTO invites (id, hash, user_id, created_by, note, created_at, expires_at) VALUES (?,?,?,?,?,?,?)", params![crypto::nuovo_id(), impronta, utente, da, nota, ora, ora + durata])?;
        Ok(ora + durata)
    }
    fn togli_invito(&self, id: &str) -> Esito<()> { self.esegui("DELETE FROM invites WHERE id = ? AND user_id IS NULL", [id]).map(drop) }
    fn invito(&self, impronta: &[u8]) -> Esito<Option<Invitato>> {
        Ok(self.db().query_row("SELECT i.id, u.id, u.username, i.expires_at, i.created_by FROM invites i LEFT JOIN users u ON u.id = i.user_id WHERE i.hash = ? AND i.expires_at > ?", params![impronta, adesso()],
            |r| Ok(Invitato { id: r.get(0)?, utente: r.get::<_, Option<String>>(1)?.zip(r.get(2)?), scade: r.get(3)?, da: r.get(4)? })).optional()?)
    }
    /// The new user, or `None` if the link was used meanwhile. With a name already taken it stays valid.
    fn usa_invito(&self, invito: &str, username: &str, hash: &str) -> Esito<Option<String>> {
        let id = crypto::nuovo_id();
        let mut db = self.db();
        let t = db.transaction()?;
        if t.execute("DELETE FROM invites WHERE id = ? AND user_id IS NULL AND expires_at > ?", params![invito, adesso()])? == 0 { return Ok(None) }
        if t.execute("INSERT INTO users (id, username, password_hash, created_at) VALUES (?,?,?,?) ON CONFLICT DO NOTHING", params![id, username, hash, adesso()])? == 0 { return Err(Errore::Codice(409, tr!("Questo nome utente è già preso"))) }
        t.commit()?;
        Ok(Some(id))
    }
    /// A new password; two steps, passkeys, devices and assistants from before go away. False if the link was used meanwhile.
    fn usa_rientro(&self, invito: &str, utente: &str, hash: &str) -> Esito<bool> {
        let mut db = self.db();
        let t = db.transaction()?;
        if t.execute("DELETE FROM invites WHERE id = ? AND user_id = ? AND expires_at > ?", params![invito, utente, adesso()])? == 0 { return Ok(false) }
        t.execute("UPDATE users SET password_hash = ?, totp = NULL, totp_attivo = 0, totp_ultimo = 0 WHERE id = ?", [hash, utente])?;
        for tabella in ["recovery_codes", "passkeys", "sessions", "mcp_tokens"] { t.execute(&format!("DELETE FROM {tabella} WHERE user_id = ?"), [utente])?; }
        t.commit()?;
        Ok(true)
    }
    /// Everything that belongs to them goes too (ON DELETE CASCADE). Never the owner.
    fn elimina_utente(&self, id: &str) -> Esito<bool> {
        if self.proprietario()?.as_deref() == Some(id) { return Ok(false) }
        Ok(self.esegui("DELETE FROM users WHERE id = ? AND role <> 'owner'", [id])? > 0)
    }
}

/// What leaves today. In the same transaction that puts the message in the queue: two sends together can't go over, and what isn't queued doesn't count.
pub fn conta_invio(t: &rusqlite::Transaction, utente: &str, max: u32, quanti: i64) -> Esito<()> {
    let oggi = adesso() / GIORNO;
    let fatti: i64 = t.query_row("SELECT n FROM sends WHERE user_id = ? AND day = ?", params![utente, oggi], |r| r.get(0)).optional()?.unwrap_or(0);
    if max > 0 && fatti + quanti > max as i64 { return Err(Errore::Codice(429, tr!("Puoi spedire al massimo {0} messaggi al giorno, contando ogni destinatario. Riprova domani, o chiedi a chi gestisce il server.", max))) }
    t.execute("INSERT INTO sends VALUES (?1, ?2, ?3) ON CONFLICT(user_id) DO UPDATE SET n = ?3, day = ?2", params![utente, oggi, fatti + quanti])?;
    Ok(())
}

// ---- for whoever manages the server --------------------------------------------------------------------

pub fn rotte() -> Router<App> {
    Router::new()
        .route("/api/users", get(elenco)).route("/api/users/invites", post(invita)).route("/api/users/invites/{id}", delete(ritira))
        .route("/api/users/limits", put(limiti_di_serie)).route("/api/users/{id}/limits", put(limiti))
        .route("/api/users/{id}/reset", post(rientro)).route("/api/users/{id}/delete", post(elimina))
        .route("/api/users/{id}/role", post(cambia_ruolo)).route("/api/users/{id}/owner", post(cedi))
        .route("/auth/invite", post(guarda)).route("/auth/invite/accept", post(accetta))
}

/// The owner and the managers.
pub fn solo_gestore(a: &App, io: &Io) -> Esito<Ruolo> {
    let r = a.c.db.ruolo(&io.u.id)?;
    if r >= Ruolo::Manager { Ok(r) } else { Err(Errore::Codice(403, tr!("Può farlo solo chi gestisce il server"))) }
}
fn solo_proprietario(a: &App, io: &Io) -> Esito<()> {
    if a.c.db.ruolo(&io.u.id)? == Ruolo::Owner { Ok(()) } else { Err(Errore::Codice(403, tr!("Può farlo solo il proprietario del server"))) }
}
/// Another user, and one below: the managers don't touch each other, nor the owner.
fn sotto(a: &App, io: &Io, id: &str) -> Esito<crate::db::Utente> {
    let mio = solo_gestore(a, io)?;
    if id == io.u.id { return Err(Errore::Dati(tr!("Questo sei tu: non puoi farlo su te stesso"))) }
    let u = a.c.db.utente(id)?.ok_or_else(|| Errore::Assente(tr!("Utente non trovato")))?;
    if a.c.db.ruolo(id)? >= mio { return Err(Errore::Codice(403, tr!("Può farlo solo il proprietario del server"))) }
    Ok(u)
}
/// After the `#`: browsers don't send that part, so the secret ends up in no log.
fn collegamento(a: &App, segreto: &str) -> String { format!("{}#invito={segreto}", a.c.cfg.base.join("/").expect("indirizzo")) }
fn tutti(a: &App, io: &Io) -> Esito<Value> {
    let pesi = a.c.posta.pesi_in_cache();
    let di_chi: std::collections::HashMap<String, i64> = a.c.db.tutte_le_caselle()?.into_iter().fold(pesi.clone(), |mut m, (u, c)| { *m.entry(u).or_default() += pesi.get(&c).copied().unwrap_or(0); m });
    let utenti = a.c.db.utenti()?.into_iter().map(|mut u| {
        let id = u["id"].as_str().unwrap_or_default().to_string();
        u["role"] = json!(a.c.db.ruolo(&id)?);
        u["me"] = (id == io.u.id).into();
        u["cache"] = di_chi.get(&id).copied().unwrap_or(0).into();
        u["ownLimits"] = json!(a.c.db.tetti_suoi(&id)?);
        u["limits"] = json!(a.c.db.tetti(&id)?);
        Ok(u)
    }).collect::<Esito<Vec<Value>>>()?;
    Ok(json!({"users": utenti, "invites": a.c.db.inviti()?, "limits": a.c.db.tetti_di_serie()?}))
}
async fn elenco(State(a): State<App>, io: Io) -> Esito<Json<Value>> { solo_gestore(&a, &io)?; Ok(Json(tutti(&a, &io)?)) }

#[derive(Deserialize)]
struct NuovoInvito { #[serde(default)] note: String }
async fn invita(State(a): State<App>, io: Io, Corpo(d): Corpo<NuovoInvito>) -> Esito<Json<Value>> {
    solo_gestore(&a, &io)?;
    let nota = d.note.trim();
    if nota.chars().count() > 60 { return Err(Errore::Dati(tr!("Il nome è troppo lungo"))) }
    if a.c.db.inviti()?.len() >= MAX_INVITI { return Err(Errore::Dati(tr!("Ci sono già troppi inviti in attesa: prima togline qualcuno"))) }
    let segreto = crypto::b64u(&crypto::casuali::<32>());
    let scade = a.c.db.crea_invito(&crypto::sha256(segreto.as_bytes()), &io.u.id, None, nota, VALE_INVITO)?;
    io.segna(&a, "user-invited", nota);
    Ok(Json(json!({"url": collegamento(&a, &segreto), "expiresAt": iso(scade)})))
}
async fn ritira(State(a): State<App>, io: Io, Path(id): Path<String>) -> Esito<Json<Value>> {
    solo_gestore(&a, &io)?;
    a.c.db.togli_invito(&id)?;
    Ok(Json(tutti(&a, &io)?))
}
async fn limiti_di_serie(State(a): State<App>, io: Io, Corpo(t): Corpo<Tetti>) -> Esito<Json<Value>> {
    solo_proprietario(&a, &io)?;
    if !t.valide() { return Err(Errore::Dati(tr!("Limiti non validi"))) }
    a.c.db.salva_tetti_di_serie(&t)?;
    Ok(Json(tutti(&a, &io)?))
}
/// Nothing already there is taken away: with fewer mailboxes allowed than connected, only new ones are refused. The mail kept
/// ready shrinks at the next round (`hub.rs`).
async fn limiti(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(t): Corpo<Tetti>) -> Esito<Json<Value>> {
    sotto(&a, &io, &id)?;
    if !t.valide() { return Err(Errore::Dati(tr!("Limiti non validi"))) }
    a.c.db.salva_tetti(&id, &t)?;
    Ok(Json(tutti(&a, &io)?))
}
#[derive(Deserialize)]
struct Conferma { #[serde(default)] password: String }
/// A link to choose a new password. Until it's used nothing changes; the user is told right away, on their devices.
async fn rientro(State(a): State<App>, io: Io, Ip(ip): Ip, h: HeaderMap, Path(id): Path<String>, Corpo(d): Corpo<Conferma>) -> Esito<Json<Value>> {
    let u = sotto(&a, &io, &id)?;
    auth::conferma(&a, &io, d.password).await?;
    let segreto = crypto::b64u(&crypto::casuali::<32>());
    let scade = a.c.db.crea_invito(&crypto::sha256(segreto.as_bytes()), &io.u.id, Some(&u.id), "", VALE_RIENTRO)?;
    auth::segna(&a, &u.id, "access-link", &ip, &auth::agente(&h), &io.u.username);
    io.segna(&a, "access-link-made", &u.username);
    Ok(Json(json!({"url": collegamento(&a, &segreto), "expiresAt": iso(scade)})))
}
#[derive(Deserialize)]
struct NuovoRuolo { manager: bool, #[serde(default)] password: String }
async fn cambia_ruolo(State(a): State<App>, io: Io, Ip(ip): Ip, h: HeaderMap, Path(id): Path<String>, Corpo(d): Corpo<NuovoRuolo>) -> Esito<Json<Value>> {
    solo_proprietario(&a, &io)?;
    let u = sotto(&a, &io, &id)?;
    auth::conferma(&a, &io, d.password).await?;
    if a.c.db.nomina(&u.id, d.manager)? {
        auth::segna(&a, &u.id, if d.manager { "manager-on" } else { "manager-off" }, &ip, &auth::agente(&h), &io.u.username);
        io.segna(&a, if d.manager { "manager-made" } else { "manager-removed" }, &u.username);
    }
    Ok(Json(tutti(&a, &io)?))
}
/// The server goes to someone else. Only the new owner can give it back.
async fn cedi(State(a): State<App>, io: Io, Ip(ip): Ip, h: HeaderMap, Path(id): Path<String>, Corpo(d): Corpo<Conferma>) -> Esito<Json<Value>> {
    solo_proprietario(&a, &io)?;
    let u = sotto(&a, &io, &id)?;
    auth::conferma(&a, &io, d.password).await?;
    if a.c.db.hash_utente(&u.id)?.is_none() { return Err(Errore::Dati(tr!("Questo utente non ha una password"))) }
    if !a.c.db.cedi(&io.u.id, &u.id)? { return Err(Errore::Codice(409, tr!("Può farlo solo il proprietario del server"))) }
    auth::segna(&a, &u.id, "owner-received", &ip, &auth::agente(&h), &io.u.username);
    io.segna(&a, "owner-given", &u.username);
    tracing::info!("il server ha un nuovo proprietario");
    Ok(Json(tutti(&a, &io)?))
}
async fn elimina(State(a): State<App>, io: Io, Path(id): Path<String>, Corpo(d): Corpo<Conferma>) -> Esito<Json<Value>> {
    let u = sotto(&a, &io, &id)?;
    auth::conferma(&a, &io, d.password).await?;
    let caselle = a.c.db.caselle(&u.id).unwrap_or_default();
    let fonti = a.c.db.fonti(&u.id).unwrap_or_default();
    a.trasferimenti.via(&u.id);
    let depositi: Vec<_> = a.c.db.depositi(&u.id).unwrap_or_default().into_iter().filter_map(|(d, ..)| Some((a.c.db.deposito(&u.id, &d).ok()?, d))).collect();
    if !a.c.db.elimina_utente(&u.id)? { return Err(Errore::Assente(tr!("Utente non trovato"))) }
    a.c.stacca(&u.id, |_| true);
    for c in &caselle { a.c.casella_cambiata(&u.id, &c.id); a.c.posta.svuota_casella(&c.id) }
    // Searches and pictures are kept under the user, not under a mailbox.
    a.c.posta.svuota_casella(&u.id);
    a.c.scorda_utente(&u.id);
    io.segna(&a, "user-deleted", &u.username);
    tracing::info!(caselle = caselle.len(), "utente eliminato da chi gestisce il server");
    // The permissions of Google and Microsoft must not outlive the user, unless another one uses the same account. Without waiting: the user is already gone.
    let c = a.c.clone();
    tokio::spawn(language::con(io.u.lingua, async move {
        for v in &caselle {
            let Some(o) = v.imap.oauth.as_ref() else { continue };
            oauth::scorda(&v.imap);
            if !c.db.stesso_accesso(&v.id, o.chi, &v.email).unwrap_or(true) && let Err(e) = oauth::revoca(o, &v.imap.password).await { tracing::warn!(errore = %e, "accesso con {} non revocato", o.chi.nome()) }
        }
        for ((d, o), id) in &depositi {
            oauth::dimentica(o, &d.email);
            if !c.db.stesso_accesso(id, o.chi, &d.email).unwrap_or(true) && let Err(e) = oauth::revoca(o, &d.rinnovo).await { tracing::warn!(errore = %e, "accesso ai file non revocato") }
        }
        for f in fonti.iter().filter(|f| f.tipo == Chi::Google.sigla()) {
            let Ok(o) = c.db.cliente(Chi::Google).map(|o| o.per(Scopo::Calendario)) else { continue };
            oauth::dimentica(&o, &f.utente);
            if !c.db.stesso_accesso(&f.id, o.chi, &f.utente).unwrap_or(true) && let Err(e) = oauth::revoca(&o, &f.password).await { tracing::warn!(errore = %e, "accesso ai calendari di Google non revocato") }
        }
    }));
    Ok(Json(tutti(&a, &io)?))
}

// ---- whoever receives the link -----------------------------------------------------------------------

fn scaduto() -> Errore { Errore::Codice(404, tr!("Questo collegamento è scaduto o è già stato usato: chiedine un altro a chi gestisce il server")) }
/// The limit counts wrong links only.
fn trova(a: &App, ip: &str, codice: &str) -> Esito<Invitato> {
    let k = format!("ip:{}", rete_di(ip));
    a.limiti.prova(&[(&k, 30)])?;
    let i = a.c.db.invito(&crypto::sha256(codice.trim().as_bytes()))?.ok_or_else(scaduto)?;
    a.limiti.rendi(&[(&k, 30)]);
    Ok(i)
}
#[derive(Deserialize)]
struct Codice { code: String }
async fn guarda(State(a): State<App>, _: Nostra, Ip(ip): Ip, Corpo(d): Corpo<Codice>) -> Esito<Json<Value>> {
    let i = trova(&a, &ip, &d.code)?;
    Ok(Json(json!({"username": i.utente.as_ref().map(|u| &u.1), "expiresAt": iso(i.scade)})))
}
#[derive(Deserialize)]
struct Accetta { code: String, #[serde(default)] username: String, password: String }
async fn accetta(State(a): State<App>, _: Nostra, Ip(ip): Ip, h: HeaderMap, Corpo(d): Corpo<Accetta>) -> Esito<Response> {
    let i = trova(&a, &ip, &d.code)?;
    let nome = match &i.utente { Some(u) => u.1.clone(), None => auth::nome_nuovo(&d.username)? };
    auth::password_nuova(&d.password, &nome)?;
    let hash = auth::lento(move || crypto::hash_password(&d.password)).await?;
    let id = match i.utente {
        Some((id, _)) => {
            // Whoever comes back starts clean: what the old access left open, or whoever had stolen it, no longer gets in.
            if !a.c.db.usa_rientro(&i.id, &id, &hash)? { return Err(scaduto()) }
            a.c.stacca(&id, |_| true);
            auth::segna(&a, &id, "password-changed", &ip, &auth::agente(&h), "");
            id
        }
        None => {
            let id = a.c.db.usa_invito(&i.id, &nome, &hash)?.ok_or_else(scaduto)?;
            auth::segna(&a, &id, "registered", &ip, &auth::agente(&h), "");
            if let Some(g) = i.da { auth::segna(&a, &g, "user-joined", &ip, &auth::agente(&h), &nome) }
            id
        }
    };
    auth::apri(&a, &id, &h, &ip, json!({"ok": true}))
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::crypto::Chiavi;
    use std::sync::Arc;
    fn nuovo() -> (Archivio, String, String, String) {
        let a = Archivio::apri(std::path::Path::new(":memory:"), Arc::new(Chiavi::nuove("0123456789012345678901234567890123"))).unwrap();
        let mut u = ["anna", "bruno", "carla"].map(|n| a.crea_utente(n, Some("x")).unwrap().unwrap()).into_iter();
        (a, u.next().unwrap(), u.next().unwrap(), u.next().unwrap())
    }
    fn casella(a: &Archivio, id: &str, u: &str) {
        a.esegui("INSERT INTO accounts (id, user_id, name, display_name, email, color, imap, imap_password, smtp, smtp_password, append_sent, position, created_at) VALUES (?1, ?2, '', '', 'a@x.it', '', '', x'', '', x'', 1, 0, 1)", [id, u]).unwrap();
    }
    #[test]
    fn un_proprietario_e_piu_gestori() {
        let (a, anna, bruno, carla) = nuovo();
        let r = |id: &str| a.ruolo(id).unwrap();
        assert_eq!((r(&anna), r(&bruno), r("nessuno")), (Ruolo::Owner, Ruolo::User, Ruolo::User));
        assert!(a.nomina(&bruno, true).unwrap() && a.nomina(&carla, true).unwrap() && !a.nomina(&carla, true).unwrap());
        assert!(!a.nomina(&anna, false).unwrap(), "il proprietario non si declassa: cede");
        assert_eq!((r(&bruno), r(&carla)), (Ruolo::Manager, Ruolo::Manager));
        assert!(!a.cedi(&bruno, &carla).unwrap() && !a.cedi(&anna, &anna).unwrap() && !a.cedi(&anna, "nessuno").unwrap());
        assert_eq!(r(&anna), Ruolo::Owner, "un passaggio non riuscito non lascia il server senza proprietario");
        assert!(a.cedi(&anna, &bruno).unwrap());
        assert_eq!((r(&anna), r(&bruno)), (Ruolo::Manager, Ruolo::Owner));
        assert!(!a.elimina_utente(&bruno).unwrap() && a.elimina_utente(&anna).unwrap());
        assert!(a.nomina(&carla, false).unwrap());
        assert_eq!(r(&carla), Ruolo::User);
    }
    #[test]
    fn i_collegamenti_seguono_i_ruoli() {
        let (a, anna, bruno, carla) = nuovo();
        a.nomina(&bruno, true).unwrap();
        a.crea_invito(b"1", &bruno, Some(&carla), "", GIORNO).unwrap();
        a.crea_invito(b"2", &bruno, None, "", GIORNO).unwrap();
        a.crea_invito(b"3", &anna, None, "", GIORNO).unwrap();
        // A link into a user must not become one into a manager.
        a.nomina(&carla, true).unwrap();
        assert!(a.invito(b"1").unwrap().is_none() && a.invito(b"2").unwrap().is_some());
        a.nomina(&bruno, false).unwrap();
        assert!(a.invito(b"2").unwrap().is_none() && a.invito(b"3").unwrap().is_some());
    }
    #[test]
    fn limiti_per_utente() {
        let (a, anna, bruno, carla) = nuovo();
        assert_eq!(a.tetti(&anna).unwrap(), Tetti { accounts: Some(0), sends: Some(0), cache: Some(0) });
        assert_eq!(a.tetti(&bruno).unwrap(), Tetti::DI_SERIE);
        a.salva_tetti_di_serie(&Tetti { accounts: Some(1), sends: Some(2), cache: None }).unwrap();
        a.salva_tetti(&carla, &Tetti { accounts: Some(2), ..Tetti::default() }).unwrap();
        assert_eq!(a.tetti(&carla).unwrap(), Tetti { accounts: Some(2), sends: Some(2), cache: Tetti::DI_SERIE.cache });
        for (c, u) in [("a", &anna), ("a2", &anna), ("b", &bruno), ("c", &carla)] { casella(&a, c, u) }
        assert!(a.posto_per_casella(&anna).is_ok() && a.posto_per_casella(&bruno).is_err() && a.posto_per_casella(&carla).is_ok());
        assert!(!Tetti { accounts: Some(51), ..Tetti::default() }.valide() && Tetti::default().valide());
    }
    #[test]
    fn invii_di_un_giorno() {
        let (a, _, bruno, _) = nuovo();
        casella(&a, "b", &bruno);
        a.salva_tetti(&bruno, &Tetti { sends: Some(2), ..Tetti::default() }).unwrap();
        let primo = a.accoda("b", adesso(), false, b"x", 1).unwrap().unwrap();
        a.accoda("b", adesso(), false, b"x", 1).unwrap().unwrap();
        assert!(matches!(a.accoda("b", adesso(), false, b"x", 1), Err(Errore::Codice(429, _))));
        assert!(matches!(a.accoda_subito("b", b"x", 1), Err(Errore::Codice(429, _))));
        // Cancelled before leaving: that place is free again. Sent: it isn't.
        a.ritira_uscita(&primo).unwrap();
        let terzo = a.accoda("b", adesso(), false, b"x", 1).unwrap().unwrap();
        a.togli_uscita(&terzo).unwrap();
        assert!(a.accoda("b", adesso(), false, b"x", 1).is_err());
        a.esegui("UPDATE sends SET day = day - 1", []).unwrap();
        assert!(a.accoda("b", adesso(), false, b"x", 1).is_ok(), "un altro giorno");
        a.salva_tetti(&bruno, &Tetti { sends: Some(0), ..Tetti::default() }).unwrap();
        let m = a.accoda("b", adesso(), false, b"x", 7).unwrap().unwrap();
        let quanti = || a.db().query_row("SELECT n FROM sends", [], |r| r.get::<_, i64>(0)).unwrap();
        let prima = quanti();
        a.ritira_uscita(&m).unwrap();
        assert_eq!(prima - quanti(), 7, "conta ogni destinatario");
        for _ in 0..5 { assert!(a.accoda("b", adesso(), false, b"x", 1).is_ok()) }
    }
}
