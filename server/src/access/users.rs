//! More than one user on the same server. The owner is one and can hand the server over; the managers, chosen by the owner, invite
//! people, give access back, set limits and remove those who aren't managers. Whoever manages sees who is there, never their mail.
//! Links are secrets valid once: the database only keeps their fingerprint.
use crate::{
    api::{App, Ip, JsonBody},
    auth::{self, Me, OurPage, network_of},
    crypto,
    db::{Database, Prepared},
    error::{AppError, Outcome},
    language,
    oauth::{self, Provider, Purpose},
    types::{iso, right_now},
};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::HeaderMap,
    response::Response,
    routing::{delete, get, post, put},
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const DAY: i64 = 86_400_000;
/// An invitation has to wait for the other person; a link into an existing user must not lie around.
const INVITE_VALID_FOR: i64 = 7 * DAY;
const RETURN_VALID_FOR: i64 = DAY;
const MAX_INVITES: usize = 50;
/// Whatever the limits say: every mailbox keeps connections open.
const MAX_MAILBOXES: i64 = 50;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Manager,
    Owner,
}

/// How much a user may take of what everyone shares; 0: as much as they like. In a single user `None` means the same as the others.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Quotas {
    /// Mailboxes connected.
    #[serde(default)]
    pub accounts: Option<u32>,
    /// Messages sent in a day: one for each recipient, or a single one to a thousand people would count as one.
    #[serde(default)]
    pub sends: Option<u32>,
    /// MB of mail kept ready on the server's disk (`cache.rs`).
    #[serde(default)]
    pub cache: Option<u32>,
}
impl Quotas {
    /// Until the owner chooses, for whoever isn't the owner.
    const BUILT_IN: Quotas = Quotas { accounts: Some(5), sends: Some(200), cache: Some(50) };
    fn valid(&self) -> bool {
        self.accounts.is_none_or(|n| n as i64 <= MAX_MAILBOXES)
            && [self.sends, self.cache].iter().all(|n| n.is_none_or(|n| n <= 100_000))
    }
    fn or(self, others: Quotas) -> Quotas {
        Quotas {
            accounts: self.accounts.or(others.accounts),
            sends: self.sends.or(others.sends),
            cache: self.cache.or(others.cache),
        }
    }
}
/// A link still valid. `user` (id and name): it gives access back to someone who is already there.
pub struct Invitation {
    pub id: String,
    pub user: Option<(String, String)>,
    pub expires: i64,
    from: Option<String>,
}

// ---- what is kept ------------------------------------------------------------------------------------

impl Database {
    /// The server's owner. There always is one: with nobody marked, whoever signed up first.
    pub fn server_owner(&self) -> Outcome<Option<String>> {
        Ok(self
            .db()
            .one("SELECT id FROM users ORDER BY role = 'owner' DESC, created_at, rowid LIMIT 1", [], |r| r.get(0))
            .optional()?)
    }
    pub fn role(&self, id: &str) -> Outcome<Role> {
        if self.server_owner()?.as_deref() == Some(id) {
            return Ok(Role::Owner);
        }
        let r: Option<String> = self.db().one("SELECT role FROM users WHERE id = ?", [id], |r| r.get(0)).optional()?;
        Ok(if r.as_deref() == Some("manager") { Role::Manager } else { Role::User })
    }
    /// Links made by whoever stops managing, or into whoever starts, are no longer good. False: it already was so, or it's the owner.
    pub fn set_manager(&self, id: &str, provider: bool) -> Outcome<bool> {
        let (from, a) = if provider { ("user", "manager") } else { ("manager", "user") };
        let mut db = self.db();
        let t = db.transaction()?;
        if t.run("UPDATE users SET role = ?3 WHERE id = ?1 AND role = ?2", [id, from, a])? == 0 {
            return Ok(false);
        }
        t.run(
            if provider { "DELETE FROM invites WHERE user_id = ?" } else { "DELETE FROM invites WHERE created_by = ?" },
            [id],
        )?;
        t.commit()?;
        Ok(true)
    }
    /// The old owner stays as a manager.
    pub fn hand_over(&self, from: &str, to: &str) -> Outcome<bool> {
        if self.server_owner()?.as_deref() != Some(from) || from == to {
            return Ok(false);
        }
        let mut db = self.db();
        let t = db.transaction()?;
        t.run("UPDATE users SET role = 'manager' WHERE id = ?", [from])?;
        if t.run("UPDATE users SET role = 'owner', limits = NULL WHERE id = ?", [to])? == 0 {
            return Ok(false);
        }
        t.run("DELETE FROM invites WHERE user_id = ?1 OR (created_by = ?2 AND user_id IS NOT NULL)", [to, from])?;
        t.commit()?;
        Ok(true)
    }
    /// What applies to those without limits of their own.
    pub fn default_quotas(&self) -> Outcome<Quotas> {
        let s: Option<String> =
            self.db().one("SELECT value FROM server_settings WHERE name = 'limits'", [], |r| r.get(0)).optional()?;
        Ok(s.and_then(|s| serde_json::from_str::<Quotas>(&s).ok()).unwrap_or_default().or(Quotas::BUILT_IN))
    }
    fn save_default_quotas(&self, t: &Quotas) -> Outcome<()> {
        self.execute(
            "INSERT INTO server_settings VALUES ('limits', ?1) ON CONFLICT(name) DO UPDATE SET value = ?1",
            [serde_json::to_string(t).unwrap_or_default()],
        )
        .map(drop)
    }
    fn own_quotas(&self, id: &str) -> Outcome<Quotas> {
        let s: Option<Option<String>> =
            self.db().one("SELECT limits FROM users WHERE id = ?", [id], |r| r.get(0)).optional()?;
        Ok(s.flatten().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }
    /// What applies to this user. The owner has none.
    pub fn quotas(&self, id: &str) -> Outcome<Quotas> {
        if self.role(id)? == Role::Owner {
            return Ok(Quotas { accounts: Some(0), sends: Some(0), cache: Some(0) });
        }
        Ok(self.own_quotas(id)?.or(self.default_quotas()?))
    }
    fn save_quotas(&self, id: &str, t: &Quotas) -> Outcome<()> {
        let s = (*t != Quotas::default()).then(|| serde_json::to_string(t).unwrap_or_default());
        self.execute("UPDATE users SET limits = ? WHERE id = ?", params![s, id]).map(drop)
    }
    /// Is there room for one more mailbox? Asked before trying it, and again when it's saved.
    pub fn slot_per_mailbox(&self, user: &str) -> Outcome<()> {
        let max = match self.quotas(user)?.accounts {
            Some(n) if n > 0 => n as i64,
            _ => MAX_MAILBOXES,
        };
        let n: i64 = self.db().one("SELECT COUNT(*) FROM accounts WHERE user_id = ?", [user], |r| r.get(0))?;
        if n < max {
            Ok(())
        } else if max == MAX_MAILBOXES {
            Err(AppError::Data(tr!("Al massimo 50 caselle")))
        } else {
            Err(AppError::Code(
                403,
                tr!(
                    "Su questo server puoi collegare al massimo {0} caselle. Per averne di più chiedi a chi lo gestisce.",
                    max
                ),
            ))
        }
    }
    /// Whose mailbox it is and how much they may send in a day (0: as much as they like).
    pub fn send_quota(&self, mailbox: &str) -> Outcome<Option<(String, u32)>> {
        let u = self
            .db()
            .one("SELECT user_id FROM accounts WHERE id = ?", [mailbox], |r| r.get::<_, String>(0))
            .optional()?;
        u.map(|u| {
            let max = self.quotas(&u)?.sends.unwrap_or(0);
            Ok((u, max))
        })
        .transpose()
    }
    /// It never left: it doesn't count, and it goes from the queue.
    pub fn withdraw_outgoing(&self, id: &str) -> Outcome<()> {
        self.execute("UPDATE sends SET n = MAX(0, n - (SELECT recipients FROM outbox WHERE id = ?1)) WHERE (user_id, day) = (SELECT a.user_id, o.created_at / ?2 FROM outbox o JOIN accounts a ON a.id = o.account_id WHERE o.id = ?1)", params![id, DAY])?;
        self.remove_outgoing(id)
    }

    /// What whoever manages the server sees: who is there, not what they read.
    fn users(&self) -> Outcome<Vec<Value>> {
        self.listing("SELECT id, username, created_at, totp_attivo, (SELECT MAX(last_used) FROM sessions WHERE user_id = users.id), (SELECT COUNT(*) FROM accounts WHERE user_id = users.id),
            (SELECT n FROM sends WHERE user_id = users.id AND day = ?1) FROM users ORDER BY created_at, rowid", [right_now() / DAY], |r| {
            Ok(json!({
                "id": r.get::<_,
                String>(0)?,
                "name": r.get::<_,
                String>(1)?,
                "createdAt": iso(r.get(2)?),
                "twoFactor": r.get::<_,
                bool>(3)?,
                "lastSeen": r.get::<_,
                Option<i64>>(4)?.map(iso),
                "accounts": r.get::<_,
                i64>(5)?,
                "sends": r.get::<_,
                Option<i64>>(6)?.unwrap_or(0),
            }))
        })
    }
    /// Those waiting for someone new.
    fn invites(&self) -> Outcome<Vec<Value>> {
        self.execute("DELETE FROM invites WHERE expires_at <= ?", [right_now()])?;
        self.listing(
            "SELECT id, note, created_at, expires_at FROM invites WHERE user_id IS NULL ORDER BY created_at, rowid",
            [],
            |r| {
                Ok(json!({
                    "id": r.get::<_,
                    String>(0)?,
                    "note": r.get::<_,
                    String>(1)?,
                    "createdAt": iso(r.get(2)?),
                    "expiresAt": iso(r.get(3)?),
                }))
            },
        )
    }
    /// Returns when it expires. For someone who is already there only the last link works.
    fn create_invite(
        &self,
        fingerprint: &[u8],
        from: &str,
        user: Option<&str>,
        note: &str,
        duration: i64,
    ) -> Outcome<i64> {
        let now = right_now();
        if let Some(u) = user {
            self.execute("DELETE FROM invites WHERE user_id = ?", [u])?;
        }
        self.execute(
            "INSERT INTO invites (id, hash, user_id, created_by, note, created_at, expires_at) VALUES (?,?,?,?,?,?,?)",
            params![crypto::new_id(), fingerprint, user, from, note, now, now + duration],
        )?;
        Ok(now + duration)
    }
    fn remove_invite(&self, id: &str) -> Outcome<()> {
        self.execute("DELETE FROM invites WHERE id = ? AND user_id IS NULL", [id]).map(drop)
    }
    fn invite(&self, fingerprint: &[u8]) -> Outcome<Option<Invitation>> {
        Ok(self
            .db()
            .one("SELECT i.id, u.id, u.username, i.expires_at, i.created_by FROM invites i LEFT JOIN users u ON u.id = i.user_id WHERE i.hash = ? AND i.expires_at > ?", params![fingerprint, right_now()], |r| {
                Ok(Invitation {
                    id: r.get(0)?,
                    user: r.get::<_, Option<String>>(1)?.zip(r.get(2)?),
                    expires: r.get(3)?,
                    from: r.get(4)?,
                })
            })
            .optional()?)
    }
    /// The new user, or `None` if the link was used meanwhile. With a name already taken it stays valid.
    fn use_invite(&self, invite: &str, username: &str, hash: &str) -> Outcome<Option<String>> {
        let id = crypto::new_id();
        let mut db = self.db();
        let t = db.transaction()?;
        if t.run(
            "DELETE FROM invites WHERE id = ? AND user_id IS NULL AND expires_at > ?",
            params![invite, right_now()],
        )? == 0
        {
            return Ok(None);
        }
        if t.run(
            "INSERT INTO users (id, username, password_hash, created_at) VALUES (?,?,?,?) ON CONFLICT DO NOTHING",
            params![id, username, hash, right_now()],
        )? == 0
        {
            return Err(AppError::Code(409, tr!("Questo nome utente è già preso")));
        }
        t.commit()?;
        Ok(Some(id))
    }
    /// A new password; two steps, passkeys, devices and assistants from before go away. False if the link was used meanwhile.
    fn use_re_entry(&self, invite: &str, user: &str, hash: &str) -> Outcome<bool> {
        let mut db = self.db();
        let t = db.transaction()?;
        if t.run(
            "DELETE FROM invites WHERE id = ? AND user_id = ? AND expires_at > ?",
            params![invite, user, right_now()],
        )? == 0
        {
            return Ok(false);
        }
        t.run(
            "UPDATE users SET password_hash = ?, totp = NULL, totp_attivo = 0, totp_ultimo = 0 WHERE id = ?",
            [hash, user],
        )?;
        for table in ["recovery_codes", "passkeys", "sessions", "mcp_tokens"] {
            t.run(&format!("DELETE FROM {table} WHERE user_id = ?"), [user])?;
        }
        t.commit()?;
        Ok(true)
    }
    /// Everything that belongs to them goes too (ON DELETE CASCADE). Never the owner.
    fn delete_user(&self, id: &str) -> Outcome<bool> {
        if self.server_owner()?.as_deref() == Some(id) {
            return Ok(false);
        }
        Ok(self.execute("DELETE FROM users WHERE id = ? AND role <> 'owner'", [id])? > 0)
    }
}

/// What leaves today. In the same transaction that puts the message in the queue: two sends together can't go over, and what isn't queued doesn't count.
pub fn count_send(t: &rusqlite::Transaction, user: &str, max: u32, how_many: i64) -> Outcome<()> {
    let today = right_now() / DAY;
    let completed: i64 = t
        .one("SELECT n FROM sends WHERE user_id = ? AND day = ?", params![user, today], |r| r.get(0))
        .optional()?
        .unwrap_or(0);
    if max > 0 && completed + how_many > max as i64 {
        return Err(AppError::Code(
            429,
            tr!(
                "Puoi spedire al massimo {0} messaggi al giorno, contando ogni destinatario. Riprova domani, o chiedi a chi gestisce il server.",
                max
            ),
        ));
    }
    t.run(
        "INSERT INTO sends VALUES (?1, ?2, ?3) ON CONFLICT(user_id) DO UPDATE SET n = ?3, day = ?2",
        params![user, today, completed + how_many],
    )?;
    Ok(())
}

// ---- for whoever manages the server --------------------------------------------------------------------

pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/users", get(listing))
        .route("/api/users/invites", post(invite_guest))
        .route("/api/users/invites/{id}", delete(revoke_invite))
        .route("/api/users/limits", put(default_limits))
        .route("/api/users/{id}/limits", put(limits))
        .route("/api/users/{id}/reset", post(re_entry))
        .route("/api/users/{id}/delete", post(delete_account))
        .route("/api/users/{id}/role", post(change_role))
        .route("/api/users/{id}/owner", post(hand_over))
        .route("/auth/invite", post(look_at_invite))
        .route("/auth/invite/accept", post(accept))
}

/// The owner and the managers.
pub fn managers_only(a: &App, me: &Me) -> Outcome<Role> {
    let r = a.c.db.role(&me.u.id)?;
    if r >= Role::Manager { Ok(r) } else { Err(AppError::Code(403, tr!("Può farlo solo chi gestisce il server"))) }
}
fn proprietor_only(a: &App, me: &Me) -> Outcome<()> {
    if a.c.db.role(&me.u.id)? == Role::Owner {
        Ok(())
    } else {
        Err(AppError::Code(403, tr!("Può farlo solo il proprietario del server")))
    }
}
/// Another user, and one below: the managers don't touch each other, nor the owner.
fn managed_user(a: &App, me: &Me, id: &str) -> Outcome<crate::db::User> {
    let own = managers_only(a, me)?;
    if id == me.u.id {
        return Err(AppError::Data(tr!("Questo sei tu: non puoi farlo su te stesso")));
    }
    let u = a.c.db.user(id)?.ok_or_else(|| AppError::Missing(tr!("Utente non trovato")))?;
    if a.c.db.role(id)? >= own {
        return Err(AppError::Code(403, tr!("Può farlo solo il proprietario del server")));
    }
    Ok(u)
}
/// After the `#`: browsers don't send that part, so the secret ends up in no log.
fn hyperlink(a: &App, secret: &str) -> String {
    format!("{}#invito={secret}", a.c.cfg.base.join("/").expect("indirizzo"))
}
fn all_users(a: &App, me: &Me) -> Outcome<Value> {
    let weights = a.c.mail.cached_weights();
    let whose: std::collections::HashMap<String, i64> =
        a.c.db.all_mailboxes()?.into_iter().fold(weights.clone(), |mut m, (u, c)| {
            *m.entry(u).or_default() += weights.get(&c).copied().unwrap_or(0);
            m
        });
    let users =
        a.c.db
            .users()?
            .into_iter()
            .map(|mut u| {
                let id = u["id"].as_str().unwrap_or_default().to_string();
                u["role"] = json!(a.c.db.role(&id)?);
                u["me"] = (id == me.u.id).into();
                u["cache"] = whose.get(&id).copied().unwrap_or(0).into();
                u["ownLimits"] = json!(a.c.db.own_quotas(&id)?);
                u["limits"] = json!(a.c.db.quotas(&id)?);
                Ok(u)
            })
            .collect::<Outcome<Vec<Value>>>()?;
    Ok(json!({"users": users, "invites": a.c.db.invites()?, "limits": a.c.db.default_quotas()?}))
}
async fn listing(State(a): State<App>, me: Me) -> Outcome<Json<Value>> {
    managers_only(&a, &me)?;
    Ok(Json(all_users(&a, &me)?))
}

#[derive(Deserialize)]
struct NewInvite {
    #[serde(default)]
    note: String,
}
async fn invite_guest(State(a): State<App>, me: Me, JsonBody(d): JsonBody<NewInvite>) -> Outcome<Json<Value>> {
    managers_only(&a, &me)?;
    let note = d.note.trim();
    if note.chars().count() > 60 {
        return Err(AppError::Data(tr!("Il nome è troppo lungo")));
    }
    if a.c.db.invites()?.len() >= MAX_INVITES {
        return Err(AppError::Data(tr!("Ci sono già troppi inviti in attesa: prima togline qualcuno")));
    }
    let secret = crypto::b64u(&crypto::random::<32>());
    let expires = a.c.db.create_invite(&crypto::sha256(secret.as_bytes()), &me.u.id, None, note, INVITE_VALID_FOR)?;
    me.mark(&a, "user-invited", note);
    Ok(Json(json!({"url": hyperlink(&a, &secret), "expiresAt": iso(expires)})))
}
async fn revoke_invite(State(a): State<App>, me: Me, Path(id): Path<String>) -> Outcome<Json<Value>> {
    managers_only(&a, &me)?;
    a.c.db.remove_invite(&id)?;
    Ok(Json(all_users(&a, &me)?))
}
async fn default_limits(State(a): State<App>, me: Me, JsonBody(t): JsonBody<Quotas>) -> Outcome<Json<Value>> {
    proprietor_only(&a, &me)?;
    if !t.valid() {
        return Err(AppError::Data(tr!("Limiti non validi")));
    }
    a.c.db.save_default_quotas(&t)?;
    Ok(Json(all_users(&a, &me)?))
}
/// Nothing already there is taken away: with fewer mailboxes allowed than connected, only new ones are refused. The mail kept
/// ready shrinks at the next round (`alerts/hub/`).
async fn limits(
    State(a): State<App>,
    me: Me,
    Path(id): Path<String>,
    JsonBody(t): JsonBody<Quotas>,
) -> Outcome<Json<Value>> {
    managed_user(&a, &me, &id)?;
    if !t.valid() {
        return Err(AppError::Data(tr!("Limiti non validi")));
    }
    a.c.db.save_quotas(&id, &t)?;
    Ok(Json(all_users(&a, &me)?))
}
#[derive(Deserialize)]
struct Confirmation {
    #[serde(default)]
    password: String,
}
/// A link to choose a new password. Until it's used nothing changes; the user is told right away, on their devices.
async fn re_entry(
    State(a): State<App>,
    me: Me,
    Ip(ip): Ip,
    h: HeaderMap,
    Path(id): Path<String>,
    JsonBody(d): JsonBody<Confirmation>,
) -> Outcome<Json<Value>> {
    let u = managed_user(&a, &me, &id)?;
    auth::confirm(&a, &me, d.password).await?;
    let secret = crypto::b64u(&crypto::random::<32>());
    let expires =
        a.c.db.create_invite(&crypto::sha256(secret.as_bytes()), &me.u.id, Some(&u.id), "", RETURN_VALID_FOR)?;
    auth::mark(&a, &u.id, "access-link", &ip, &auth::user_agent(&h), &me.u.username);
    me.mark(&a, "access-link-made", &u.username);
    Ok(Json(json!({"url": hyperlink(&a, &secret), "expiresAt": iso(expires)})))
}
#[derive(Deserialize)]
struct NewRole {
    manager: bool,
    #[serde(default)]
    password: String,
}
async fn change_role(
    State(a): State<App>,
    me: Me,
    Ip(ip): Ip,
    h: HeaderMap,
    Path(id): Path<String>,
    JsonBody(d): JsonBody<NewRole>,
) -> Outcome<Json<Value>> {
    proprietor_only(&a, &me)?;
    let u = managed_user(&a, &me, &id)?;
    auth::confirm(&a, &me, d.password).await?;
    if a.c.db.set_manager(&u.id, d.manager)? {
        auth::mark(
            &a,
            &u.id,
            if d.manager { "manager-on" } else { "manager-off" },
            &ip,
            &auth::user_agent(&h),
            &me.u.username,
        );
        me.mark(&a, if d.manager { "manager-made" } else { "manager-removed" }, &u.username);
    }
    Ok(Json(all_users(&a, &me)?))
}
/// The server goes to someone else. Only the new owner can give it back.
async fn hand_over(
    State(a): State<App>,
    me: Me,
    Ip(ip): Ip,
    h: HeaderMap,
    Path(id): Path<String>,
    JsonBody(d): JsonBody<Confirmation>,
) -> Outcome<Json<Value>> {
    proprietor_only(&a, &me)?;
    let u = managed_user(&a, &me, &id)?;
    auth::confirm(&a, &me, d.password).await?;
    if a.c.db.user_hash(&u.id)?.is_none() {
        return Err(AppError::Data(tr!("Questo utente non ha una password")));
    }
    if !a.c.db.hand_over(&me.u.id, &u.id)? {
        return Err(AppError::Code(409, tr!("Può farlo solo il proprietario del server")));
    }
    auth::mark(&a, &u.id, "owner-received", &ip, &auth::user_agent(&h), &me.u.username);
    me.mark(&a, "owner-given", &u.username);
    tracing::info!("il server ha un nuovo proprietario");
    Ok(Json(all_users(&a, &me)?))
}
async fn delete_account(
    State(a): State<App>,
    me: Me,
    Path(id): Path<String>,
    JsonBody(d): JsonBody<Confirmation>,
) -> Outcome<Json<Value>> {
    let u = managed_user(&a, &me, &id)?;
    auth::confirm(&a, &me, d.password).await?;
    let mailboxes = a.c.db.mailboxes(&u.id).unwrap_or_default();
    let sources = a.c.db.sources(&u.id).unwrap_or_default();
    a.transfers.forget_user(&u.id);
    let storages: Vec<_> =
        a.c.db
            .storages(&u.id)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(d, ..)| Some((a.c.db.storage(&u.id, &d).ok()?, d)))
            .collect();
    if !a.c.db.delete_user(&u.id)? {
        return Err(AppError::Missing(tr!("Utente non trovato")));
    }
    a.c.disconnect(&u.id, |_| true);
    for c in &mailboxes {
        a.c.mailbox_changed(&u.id, &c.id);
        a.c.mail.empty_mailbox(&c.id)
    }
    // Searches and pictures are kept under the user, not under a mailbox.
    a.c.mail.empty_mailbox(&u.id);
    a.c.forget_user(&u.id);
    me.mark(&a, "user-deleted", &u.username);
    tracing::info!(mailboxes = mailboxes.len(), "utente eliminato da chi gestisce il server");
    // The permissions of Google and Microsoft must not outlive the user, unless another one uses the same account. Without waiting: the user is already gone.
    let c = a.c.clone();
    tokio::spawn(language::scope(me.u.language, async move {
        for v in &mailboxes {
            let Some(o) = v.imap.oauth.as_ref() else { continue };
            oauth::forget_token(&v.imap);
            if !c.db.same_sign_in(&v.id, o.who, &v.email).unwrap_or(true)
                && let Err(e) = oauth::revoke(o, &v.imap.password).await
            {
                tracing::warn!(error = %e, "accesso con {} non revocato", o.who.name())
            }
        }
        for ((d, o), id) in &storages {
            oauth::forget(o, &d.email);
            if !c.db.same_sign_in(id, o.who, &d.email).unwrap_or(true)
                && let Err(e) = oauth::revoke(o, &d.renewal).await
            {
                tracing::warn!(error = %e, "accesso ai file non revocato")
            }
        }
        for f in sources.iter().filter(|f| f.kind == Provider::Google.short_code()) {
            let Ok(o) = c.db.client(Provider::Google).map(|o| o.for_purpose(Purpose::Calendar)) else { continue };
            oauth::forget(&o, &f.user);
            if !c.db.same_sign_in(&f.id, o.who, &f.user).unwrap_or(true)
                && let Err(e) = oauth::revoke(&o, &f.password).await
            {
                tracing::warn!(error = %e, "accesso ai calendari di Google non revocato")
            }
        }
    }));
    Ok(Json(all_users(&a, &me)?))
}

// ---- whoever receives the link -----------------------------------------------------------------------

fn expired() -> AppError {
    AppError::Code(
        404,
        tr!("Questo collegamento è scaduto o è già stato usato: chiedine un altro a chi gestisce il server"),
    )
}
/// The limit counts wrong links only.
fn find(a: &App, ip: &str, code: &str) -> Outcome<Invitation> {
    let k = format!("ip:{}", network_of(ip));
    a.limits.attempt(&[(&k, 30)])?;
    let i = a.c.db.invite(&crypto::sha256(code.trim().as_bytes()))?.ok_or_else(expired)?;
    a.limits.give_back(&[(&k, 30)]);
    Ok(i)
}
#[derive(Deserialize)]
struct Code {
    code: String,
}
async fn look_at_invite(
    State(a): State<App>,
    _: OurPage,
    Ip(ip): Ip,
    JsonBody(d): JsonBody<Code>,
) -> Outcome<Json<Value>> {
    let i = find(&a, &ip, &d.code)?;
    Ok(Json(json!({"username": i.user.as_ref().map(|u| &u.1), "expiresAt": iso(i.expires)})))
}
#[derive(Deserialize)]
struct Accept {
    code: String,
    #[serde(default)]
    username: String,
    password: String,
}
async fn accept(
    State(a): State<App>,
    _: OurPage,
    Ip(ip): Ip,
    h: HeaderMap,
    JsonBody(d): JsonBody<Accept>,
) -> Outcome<Response> {
    let i = find(&a, &ip, &d.code)?;
    let name = match &i.user {
        Some(u) => u.1.clone(),
        None => auth::new_name(&d.username)?,
    };
    auth::new_password(&d.password, &name)?;
    let hash = auth::slow(move || crypto::hash_password(&d.password)).await?;
    let id = match i.user {
        Some((id, _)) => {
            // Whoever comes back starts clean: what the old access left open, or whoever had stolen it, no longer gets in.
            if !a.c.db.use_re_entry(&i.id, &id, &hash)? {
                return Err(expired());
            }
            a.c.disconnect(&id, |_| true);
            auth::mark(&a, &id, "password-changed", &ip, &auth::user_agent(&h), "");
            id
        }
        None => {
            let id = a.c.db.use_invite(&i.id, &name, &hash)?.ok_or_else(expired)?;
            auth::mark(&a, &id, "registered", &ip, &auth::user_agent(&h), "");
            if let Some(g) = i.from {
                auth::mark(&a, &g, "user-joined", &ip, &auth::user_agent(&h), &name)
            }
            id
        }
    };
    auth::open(&a, &id, &h, &ip, json!({"ok": true}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::Keys;
    use std::sync::Arc;
    fn new() -> (Database, String, String, String) {
        let a =
            Database::open(std::path::Path::new(":memory:"), Arc::new(Keys::new("0123456789012345678901234567890123")))
                .unwrap();
        let mut u = ["anna", "bruno", "carla"].map(|n| a.create_user(n, Some("x")).unwrap().unwrap()).into_iter();
        (a, u.next().unwrap(), u.next().unwrap(), u.next().unwrap())
    }
    fn mailbox(a: &Database, id: &str, u: &str) {
        a.execute("INSERT INTO accounts (id, user_id, name, display_name, email, color, imap, imap_password, smtp, smtp_password, append_sent, position, created_at) VALUES (?1, ?2, '', '', 'a@x.it', '', '', x'', '', x'', 1, 0, 1)", [id, u]).unwrap();
    }
    #[test]
    fn one_owner_and_several_managers() {
        let (a, anna, bruno, carla) = new();
        let r = |id: &str| a.role(id).unwrap();
        assert_eq!((r(&anna), r(&bruno), r("nessuno")), (Role::Owner, Role::User, Role::User));
        assert!(
            a.set_manager(&bruno, true).unwrap()
                && a.set_manager(&carla, true).unwrap()
                && !a.set_manager(&carla, true).unwrap()
        );
        assert!(!a.set_manager(&anna, false).unwrap(), "il proprietario non si declassa: cede");
        assert_eq!((r(&bruno), r(&carla)), (Role::Manager, Role::Manager));
        assert!(
            !a.hand_over(&bruno, &carla).unwrap()
                && !a.hand_over(&anna, &anna).unwrap()
                && !a.hand_over(&anna, "nessuno").unwrap()
        );
        assert_eq!(r(&anna), Role::Owner, "un passaggio non riuscito non lascia il server senza proprietario");
        assert!(a.hand_over(&anna, &bruno).unwrap());
        assert_eq!((r(&anna), r(&bruno)), (Role::Manager, Role::Owner));
        assert!(!a.delete_user(&bruno).unwrap() && a.delete_user(&anna).unwrap());
        assert!(a.set_manager(&carla, false).unwrap());
        assert_eq!(r(&carla), Role::User);
    }
    #[test]
    fn links_follow_the_roles() {
        let (a, anna, bruno, carla) = new();
        a.set_manager(&bruno, true).unwrap();
        a.create_invite(b"1", &bruno, Some(&carla), "", DAY).unwrap();
        a.create_invite(b"2", &bruno, None, "", DAY).unwrap();
        a.create_invite(b"3", &anna, None, "", DAY).unwrap();
        // A link into a user must not become one into a manager.
        a.set_manager(&carla, true).unwrap();
        assert!(a.invite(b"1").unwrap().is_none() && a.invite(b"2").unwrap().is_some());
        a.set_manager(&bruno, false).unwrap();
        assert!(a.invite(b"2").unwrap().is_none() && a.invite(b"3").unwrap().is_some());
    }
    #[test]
    fn limits_per_user() {
        let (a, anna, bruno, carla) = new();
        assert_eq!(a.quotas(&anna).unwrap(), Quotas { accounts: Some(0), sends: Some(0), cache: Some(0) });
        assert_eq!(a.quotas(&bruno).unwrap(), Quotas::BUILT_IN);
        a.save_default_quotas(&Quotas { accounts: Some(1), sends: Some(2), cache: None }).unwrap();
        a.save_quotas(&carla, &Quotas { accounts: Some(2), ..Quotas::default() }).unwrap();
        assert_eq!(
            a.quotas(&carla).unwrap(),
            Quotas { accounts: Some(2), sends: Some(2), cache: Quotas::BUILT_IN.cache }
        );
        for (c, u) in [("a", &anna), ("a2", &anna), ("b", &bruno), ("c", &carla)] {
            mailbox(&a, c, u)
        }
        assert!(
            a.slot_per_mailbox(&anna).is_ok()
                && a.slot_per_mailbox(&bruno).is_err()
                && a.slot_per_mailbox(&carla).is_ok()
        );
        assert!(!Quotas { accounts: Some(51), ..Quotas::default() }.valid() && Quotas::default().valid());
    }
    #[test]
    fn sends_of_a_day() {
        let (a, _, bruno, _) = new();
        mailbox(&a, "b", &bruno);
        a.save_quotas(&bruno, &Quotas { sends: Some(2), ..Quotas::default() }).unwrap();
        let first = a.enqueue("b", right_now(), false, b"x", 1).unwrap().unwrap();
        a.enqueue("b", right_now(), false, b"x", 1).unwrap().unwrap();
        assert!(matches!(a.enqueue("b", right_now(), false, b"x", 1), Err(AppError::Code(429, _))));
        assert!(matches!(a.enqueue_now("b", b"x", 1), Err(AppError::Code(429, _))));
        // Cancelled before leaving: that place is free again. Sent: it isn't.
        a.withdraw_outgoing(&first).unwrap();
        let third = a.enqueue("b", right_now(), false, b"x", 1).unwrap().unwrap();
        a.remove_outgoing(&third).unwrap();
        assert!(a.enqueue("b", right_now(), false, b"x", 1).is_err());
        a.execute("UPDATE sends SET day = day - 1", []).unwrap();
        assert!(a.enqueue("b", right_now(), false, b"x", 1).is_ok(), "un altro giorno");
        a.save_quotas(&bruno, &Quotas { sends: Some(0), ..Quotas::default() }).unwrap();
        let m = a.enqueue("b", right_now(), false, b"x", 7).unwrap().unwrap();
        let how_many = || a.db().query_row("SELECT n FROM sends", [], |r| r.get::<_, i64>(0)).unwrap();
        let before = how_many();
        a.withdraw_outgoing(&m).unwrap();
        assert_eq!(before - how_many(), 7, "conta ogni destinatario");
        for _ in 0..5 {
            assert!(a.enqueue("b", right_now(), false, b"x", 1).is_ok())
        }
    }
}
