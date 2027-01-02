//! The migrations, applied by position: never move or edit one already released, new ones go at the end.

pub(super) const MIGRATIONS: &[&str] = &["
CREATE TABLE users (
  id TEXT PRIMARY KEY, username TEXT NOT NULL UNIQUE, password_hash TEXT,
  totp BLOB, totp_attivo INTEGER NOT NULL DEFAULT 0, totp_ultimo INTEGER NOT NULL DEFAULT 0,
  preferences TEXT NOT NULL DEFAULT '{}', created_at INTEGER NOT NULL);
CREATE TABLE recovery_codes (user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, hash BLOB NOT NULL, PRIMARY KEY (user_id, hash));
CREATE TABLE sessions (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, token_hash BLOB NOT NULL UNIQUE,
  created_at INTEGER NOT NULL, last_used INTEGER NOT NULL, user_agent TEXT NOT NULL, ip TEXT NOT NULL);
CREATE TABLE accounts (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  name TEXT NOT NULL, display_name TEXT NOT NULL, email TEXT NOT NULL, color TEXT NOT NULL,
  imap TEXT NOT NULL, imap_password BLOB NOT NULL, smtp TEXT NOT NULL, smtp_password BLOB NOT NULL,
  append_sent INTEGER NOT NULL, position INTEGER NOT NULL, created_at INTEGER NOT NULL);
CREATE INDEX accounts_user ON accounts(user_id);
CREATE TABLE recent_recipients (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, address TEXT NOT NULL, name TEXT NOT NULL,
  last_used INTEGER NOT NULL, uses INTEGER NOT NULL DEFAULT 1, PRIMARY KEY (user_id, address));
CREATE TABLE image_domains (user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, domain TEXT NOT NULL, PRIMARY KEY (user_id, domain));
CREATE TABLE sender_categories (user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, address TEXT NOT NULL, category TEXT NOT NULL, PRIMARY KEY (user_id, address));
CREATE TABLE push_subscriptions (
  endpoint TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  p256dh TEXT NOT NULL, auth TEXT NOT NULL, created_at INTEGER NOT NULL);
CREATE TABLE inbox_state (account_id TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE, uid_validity TEXT NOT NULL, last_uid INTEGER NOT NULL);
CREATE TABLE snoozes (
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE, folder TEXT NOT NULL, uid_validity TEXT NOT NULL,
  uid INTEGER NOT NULL, until INTEGER NOT NULL, PRIMARY KEY (account_id, folder, uid_validity, uid));
CREATE INDEX snoozes_until ON snoozes(until);
CREATE TABLE outbox (
  id TEXT PRIMARY KEY, account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  due INTEGER NOT NULL, state TEXT NOT NULL, scheduled INTEGER NOT NULL, attempts INTEGER NOT NULL DEFAULT 0, error TEXT,
  sealed BLOB NOT NULL, created_at INTEGER NOT NULL);
CREATE INDEX outbox_due ON outbox(state, due);
", "
ALTER TABLE accounts ADD COLUMN google INTEGER NOT NULL DEFAULT 0;
CREATE TABLE google_clients (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, client_id TEXT NOT NULL, secret BLOB NOT NULL);
", "
DROP TABLE google_clients;
ALTER TABLE accounts DROP COLUMN google;
ALTER TABLE accounts ADD COLUMN microsoft INTEGER NOT NULL DEFAULT 0;
CREATE TABLE microsoft_clients (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, client_id TEXT NOT NULL);
CREATE TABLE calendar_sources (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, kind TEXT NOT NULL,
  name TEXT NOT NULL, url BLOB NOT NULL, username TEXT NOT NULL, password BLOB NOT NULL, created_at INTEGER NOT NULL);
CREATE INDEX calendar_sources_user ON calendar_sources(user_id);
CREATE TABLE calendars (
  id TEXT PRIMARY KEY, source_id TEXT NOT NULL REFERENCES calendar_sources(id) ON DELETE CASCADE, url BLOB NOT NULL,
  name TEXT NOT NULL, color TEXT NOT NULL, visible INTEGER NOT NULL DEFAULT 1, writable INTEGER NOT NULL, position INTEGER NOT NULL);
CREATE TABLE mcp_tokens (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, token_hash BLOB NOT NULL UNIQUE,
  name TEXT NOT NULL, scopes TEXT NOT NULL, accounts TEXT, created_at INTEGER NOT NULL, expires_at INTEGER, last_used INTEGER, last_ip TEXT);
", "
CREATE TABLE passkeys (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, name TEXT NOT NULL,
  alg INTEGER NOT NULL, public_key BLOB NOT NULL, count INTEGER NOT NULL, created_at INTEGER NOT NULL, last_used INTEGER);
CREATE INDEX passkeys_user ON passkeys(user_id);
", "
CREATE TABLE security_events (
  id INTEGER PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, at INTEGER NOT NULL,
  kind TEXT NOT NULL, failed INTEGER NOT NULL, ip TEXT NOT NULL, user_agent TEXT NOT NULL, detail TEXT NOT NULL);
CREATE INDEX security_events_user ON security_events(user_id, failed, id);
", "
CREATE TABLE assistant_events (
  id INTEGER PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, at INTEGER NOT NULL, token_id TEXT NOT NULL,
  assistant TEXT NOT NULL, tool TEXT NOT NULL, mailbox TEXT NOT NULL, detail TEXT NOT NULL, failed INTEGER NOT NULL, times INTEGER NOT NULL DEFAULT 1);
CREATE INDEX assistant_events_user ON assistant_events(user_id, id);
", "
CREATE TABLE autosaves (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, id TEXT NOT NULL, updated_at INTEGER NOT NULL, sealed BLOB NOT NULL,
  PRIMARY KEY (user_id, id));
", "
CREATE TABLE unsubscriptions (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  address TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (account_id, address));
", "
CREATE TABLE oauth_clients (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, provider TEXT NOT NULL, client_id TEXT NOT NULL, secret BLOB NOT NULL,
  PRIMARY KEY (user_id, provider));
INSERT INTO oauth_clients SELECT user_id, 'microsoft', client_id, x'' FROM microsoft_clients;
DROP TABLE microsoft_clients;
ALTER TABLE accounts ADD COLUMN oauth TEXT;
UPDATE accounts SET oauth = 'microsoft' WHERE microsoft = 1;
ALTER TABLE accounts DROP COLUMN microsoft;
", "
DROP TABLE oauth_clients;
", "
ALTER TABLE users ADD COLUMN lingua TEXT NOT NULL DEFAULT 'it';
", "
CREATE TABLE tracked (
  token TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  message_id TEXT NOT NULL, created_at INTEGER NOT NULL, opens INTEGER NOT NULL DEFAULT 0, auto_opens INTEGER NOT NULL DEFAULT 0, first_open INTEGER, last_open INTEGER);
CREATE INDEX tracked_message ON tracked(user_id, account_id, message_id);
", "
CREATE TABLE spam_words (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, word BLOB NOT NULL, spam INTEGER NOT NULL, ham INTEGER NOT NULL,
  PRIMARY KEY (user_id, word)) WITHOUT ROWID;
CREATE TABLE spam_messages (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, message BLOB NOT NULL, spam INTEGER NOT NULL, by_hand INTEGER NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (user_id, message)) WITHOUT ROWID;
CREATE TABLE spam_senders (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, sender BLOB NOT NULL, spam INTEGER NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (user_id, sender)) WITHOUT ROWID;
", "
-- Indirizzi e domini a cui l'utente permette di sapere quando apre i loro messaggi.
CREATE TABLE pixel_allowed (user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, who TEXT NOT NULL, PRIMARY KEY (user_id, who));
", "
-- Le app registrate presso Google e Microsoft da chi gestisce il server, quando le mette dalle impostazioni.
CREATE TABLE server_oauth (provider TEXT PRIMARY KEY, client_id TEXT NOT NULL, secret BLOB NOT NULL);
", "
-- Oggetto e destinatari dei messaggi seguiti, cifrati, per l'elenco delle aperture. `cancelled`: non e mai partito.
ALTER TABLE tracked ADD COLUMN detail BLOB;
ALTER TABLE tracked ADD COLUMN cancelled INTEGER NOT NULL DEFAULT 0;
", "
-- Le prime righe di tutte le caselle, cifrate: si vedono subito anche dopo un riavvio.
CREATE TABLE last_list (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, data BLOB NOT NULL);
", "
-- L'esito del controllo di ogni messaggio, cifrato: si controlla una volta sola. `message` e un'impronta.
CREATE TABLE checks (account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE, message TEXT NOT NULL, data BLOB NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (account_id, message));
", "
-- Regole che contrassegnano da sole le mail in arrivo, cifrate, e fin dove sono state applicate in ogni casella.
CREATE TABLE star_rules (id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, data BLOB NOT NULL, at INTEGER NOT NULL);
CREATE TABLE star_state (account_id TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE, uid_validity TEXT NOT NULL, last_uid INTEGER NOT NULL);
", "
-- Che cosa apre di solito ogni utente, per scaricarlo in anticipo: impronte con chiave e conteggi, mai parole.
CREATE TABLE habit_words (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, word BLOB NOT NULL, opened INTEGER NOT NULL, ignored INTEGER NOT NULL,
  PRIMARY KEY (user_id, word)) WITHOUT ROWID;
CREATE TABLE habit_messages (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, message BLOB NOT NULL, opened INTEGER NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (user_id, message)) WITHOUT ROWID;
", "
-- Con chi si scrive, letto in sottofondo dalle intestazioni delle caselle, per suggerire i destinatari. E fin dove si e arrivati.
CREATE TABLE contacts (
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE, address TEXT NOT NULL, name TEXT NOT NULL,
  written INTEGER NOT NULL, received INTEGER NOT NULL, last_seen INTEGER NOT NULL, PRIMARY KEY (account_id, address)) WITHOUT ROWID;
CREATE TABLE contact_state (
  account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE, folder TEXT NOT NULL, uid_validity TEXT NOT NULL, last_uid INTEGER NOT NULL,
  PRIMARY KEY (account_id, folder)) WITHOUT ROWID;
", "
-- Cartelle dove si e importata posta: li l'ordine di arrivo non e piu quello delle date.
CREATE TABLE mixed_folders (account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE, folder TEXT NOT NULL, PRIMARY KEY (account_id, folder)) WITHOUT ROWID;
", "
-- Ultime ricerche, uguali su tutti i dispositivi: un elenco cifrato per utente.
CREATE TABLE searches (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, data BLOB NOT NULL);
", "
-- I collegamenti per chi e invitato (senza utente) o deve rientrare. Del segreto resta solo l'impronta.
CREATE TABLE invites (
  id TEXT PRIMARY KEY, hash BLOB NOT NULL UNIQUE, user_id TEXT REFERENCES users(id) ON DELETE CASCADE,
  note TEXT NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL);
", "
-- Categorie delle mail: quali ci sono, le loro regole e che cosa ha detto l'utente, tutto cifrato.
CREATE TABLE topics (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, data BLOB NOT NULL);
-- In quale categoria sta ogni mail: solo dov'è, mai che cosa dice. Categorie e mittenti sono impronte con chiave; quello che si è imparato è cifrato.
CREATE TABLE topic_places (
  place INTEGER PRIMARY KEY, account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE, folder TEXT NOT NULL, validity TEXT NOT NULL,
  UNIQUE (account_id, folder));
CREATE TABLE topic_links (
  place INTEGER NOT NULL REFERENCES topic_places(place) ON DELETE CASCADE, uid INTEGER NOT NULL, arrived INTEGER NOT NULL, seen INTEGER NOT NULL,
  topic INTEGER NOT NULL, sender INTEGER NOT NULL, how INTEGER NOT NULL, again INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (place, uid)) WITHOUT ROWID;
CREATE INDEX topic_links_topic ON topic_links(topic, arrived, place, uid, seen) WHERE topic <> 0;
CREATE TABLE topic_learned (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, data BLOB NOT NULL);
", "
-- Per distinguere chi legge dai programmi che controllano la posta: quando è partita, l'ultima apertura contata (e quella prima, per tornare indietro) e quando qualcuno ha seguito l'esca.
ALTER TABLE tracked ADD COLUMN left_at INTEGER;
ALTER TABLE tracked ADD COLUMN counted_at INTEGER;
ALTER TABLE tracked ADD COLUMN prev_open INTEGER;
ALTER TABLE tracked ADD COLUMN trap_at INTEGER;
UPDATE tracked SET left_at = created_at;
", "
-- La rubrica e i destinatari recenti diventano cifrati: uno per casella e uno per utente. Quelli di prima li converte `contacts.rs` subito dopo.
ALTER TABLE contacts RENAME TO contacts_plain;
CREATE TABLE contacts (account_id TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE, data BLOB NOT NULL);
CREATE TABLE recents (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, data BLOB NOT NULL);
", "
-- Google Drive e OneDrive collegati, per i file troppo grandi per una mail.
CREATE TABLE drives (
  id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, kind TEXT NOT NULL, email TEXT NOT NULL,
  token BLOB NOT NULL, created_at INTEGER NOT NULL, UNIQUE (user_id, kind, email));
", "
-- Più persone sullo stesso server: chi è il proprietario, chi lo gestisce con lui e quanto può prendere ognuno. I limiti sono JSON; NULL: quelli di tutti.
ALTER TABLE users ADD COLUMN role TEXT NOT NULL DEFAULT 'user';
ALTER TABLE users ADD COLUMN limits TEXT;
UPDATE users SET role = 'owner' WHERE id = (SELECT id FROM users ORDER BY created_at, rowid LIMIT 1);
CREATE UNIQUE INDEX users_owner ON users(role) WHERE role = 'owner';
CREATE TABLE server_settings (name TEXT PRIMARY KEY, value TEXT NOT NULL);
-- Chi ha fatto il collegamento: quando smette di gestire, i suoi non valgono più.
ALTER TABLE invites ADD COLUMN created_by TEXT REFERENCES users(id) ON DELETE CASCADE;
UPDATE invites SET created_by = (SELECT id FROM users WHERE role = 'owner');
-- Quanto ha spedito ognuno nell'ultimo giorno in cui l'ha fatto, contando i destinatari: anche quelli di ogni messaggio in coda.
CREATE TABLE sends (user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE, day INTEGER NOT NULL, n INTEGER NOT NULL);
ALTER TABLE outbox ADD COLUMN recipients INTEGER NOT NULL DEFAULT 0;
", "
-- Il fuso di chi guarda il calendario, per gli avvisi degli eventi, e che cosa ha risposto agli inviti (dell'evento solo l'impronta).
ALTER TABLE users ADD COLUMN tz TEXT NOT NULL DEFAULT '';
CREATE TABLE invite_answers (user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, event TEXT NOT NULL, answer TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (user_id, event)) WITHOUT ROWID;
", "
-- Firme con un nome, e i modelli da cui partire. Senza casella valgono per tutte: scollegata la sua, una firma resta.
CREATE TABLE signatures (id TEXT PRIMARY KEY, user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, account_id TEXT REFERENCES accounts(id) ON DELETE SET NULL, at INTEGER NOT NULL, data BLOB NOT NULL);
CREATE INDEX signatures_user ON signatures(user_id, at);
", "
-- Gli avvisi del calendario hanno ora impostazioni proprie: chi li aveva spenti li ritrova spenti.
UPDATE users SET preferences = json_set(preferences, '$.calendarAlerts', json_object('enabled', json('false'))) WHERE json_valid(preferences) AND json_extract(preferences, '$.eventReminders') = 0 AND json_type(preferences, '$.calendarAlerts') IS NULL;
", "
-- Le firme decise da chi gestisce, e i dati delle persone che ci vanno dentro: tutto cifrato.
CREATE TABLE office (name TEXT PRIMARY KEY, data BLOB NOT NULL);
", "
-- Le cose che ognuno si scrive da sé: risposte pronte e assenza. Tutto cifrato.
CREATE TABLE personal (user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE, name TEXT NOT NULL, data BLOB NOT NULL, PRIMARY KEY (user_id, name)) WITHOUT ROWID;
-- I messaggi di cui si aspetta la risposta: quando ricordarlo, e se il momento è passato. Oggetto e destinatari sono cifrati.
CREATE TABLE awaited (id TEXT PRIMARY KEY, account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE, message_id TEXT NOT NULL, due INTEGER NOT NULL, late INTEGER NOT NULL DEFAULT 0, data BLOB NOT NULL, UNIQUE (account_id, message_id));
CREATE INDEX awaited_due ON awaited(due) WHERE late = 0;
-- La risposta automatica: fin dove si è guardato in ogni casella, per quale assenza, e a chi si è già risposto (solo l'impronta).
CREATE TABLE away_state (account_id TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE, which TEXT NOT NULL, uid_validity TEXT NOT NULL, last_uid INTEGER NOT NULL);
CREATE TABLE away_told (account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE, who BLOB NOT NULL, PRIMARY KEY (account_id, who)) WITHOUT ROWID;
-- I collegamenti delle firme decise da chi gestisce, e quante volte al giorno si seguono: mai da chi. Le firme partite si contano allo stesso modo.
CREATE TABLE office_links (token TEXT PRIMARY KEY, signature TEXT NOT NULL, url TEXT NOT NULL, UNIQUE (signature, url));
CREATE TABLE office_counts (what TEXT NOT NULL, day TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY (what, day)) WITHOUT ROWID;
", "
-- Assistants that connect by themselves (OAuth): the token lasts until access_until and the second one renews it; the
-- one before stays good for a moment, for whoever asks twice. client is the fingerprint of who registered, site where the yes went.
ALTER TABLE mcp_tokens ADD COLUMN access_until INTEGER;
ALTER TABLE mcp_tokens ADD COLUMN refresh_hash BLOB;
ALTER TABLE mcp_tokens ADD COLUMN old_refresh BLOB;
ALTER TABLE mcp_tokens ADD COLUMN old_until INTEGER;
ALTER TABLE mcp_tokens ADD COLUMN client BLOB;
ALTER TABLE mcp_tokens ADD COLUMN site TEXT;
CREATE INDEX mcp_tokens_refresh ON mcp_tokens(refresh_hash) WHERE refresh_hash IS NOT NULL;
"];
