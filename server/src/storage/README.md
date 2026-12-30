# What is kept

**English** · [Italiano](#che-cosa-si-conserva) · [all the components](../../README.md)

Everything personal is encrypted before reaching the disk.

| File | What it does |
|---|---|
| `db/mod.rs` | the database: opening it, and its types |
| `db/migrations.rs` | the migrations: applied by position, never move or edit one already released |
| `db/users.rs` | users, preferences, second factor |
| `db/sessions.rs` | open sessions and sign-in log |
| `db/accounts.rs` | mailboxes, with passwords encrypted |
| `db/sign_ins.rs` | Google and Microsoft, and the drives for big files |
| `db/calendars.rs` | connected calendars |
| `db/keys.rs` | passkeys and assistants’ tokens |
| `db/people.rs` | recipients, address book, what is known of each sender |
| `db/learning.rs` | what the spam filter and the reading habits have learnt |
| `db/openings.rs` | openings of sent messages |
| `db/choices.rs` | notifications, categories, latest searches, rules |
| `db/recents.rs` | whom one wrote to recently, for the suggestions and the spam filter |
| `db/signatures.rs` | signatures and their templates |
| `db/office.rs` | signatures for everybody, and the people’s details |
| `db/personal.rs` | ready-made replies and the automatic answer of each user |
| `db/awaited.rs` | messages waiting for an answer |
| `db/outbox.rs` | snoozed, outgoing and unfinished messages |
| `db/copies.rs` | copying, checking and restoring |
| `db/moving.rs` | moving to and from vinciraia99’s server |
| `cache.rs` | what was just opened or listed; can be deleted at any time |
| `crypto.rs` | all the cryptography |

---

# Che cosa si conserva

[English](#what-is-kept) · **Italiano** · [tutti i componenti](../../README.md)

Tutto ciò che è personale si cifra prima di andare su disco.

| File | Che cosa fa |
|---|---|
| `db/mod.rs` | il database: apertura, e i suoi tipi |
| `db/migrations.rs` | le migrazioni: si applicano per posizione, quelle già uscite non si spostano né si cambiano |
| `db/users.rs` | utenti, preferenze, secondo fattore |
| `db/sessions.rs` | sessioni aperte e registro degli accessi |
| `db/accounts.rs` | caselle, con le password cifrate |
| `db/sign_ins.rs` | Google e Microsoft, e i dischi per i file grandi |
| `db/calendars.rs` | calendari collegati |
| `db/keys.rs` | passkey e gettoni degli assistenti |
| `db/people.rs` | destinatari, rubrica, ciò che si sa di ogni mittente |
| `db/learning.rs` | ciò che hanno imparato il filtro dello spam e le abitudini di lettura |
| `db/openings.rs` | aperture dei messaggi inviati |
| `db/choices.rs` | notifiche, categorie, ultime ricerche, regole |
| `db/recents.rs` | a chi si è scritto da poco, per i suggerimenti e il filtro dello spam |
| `db/signatures.rs` | firme e i loro modelli |
| `db/office.rs` | firme per tutti, e i dati delle persone |
| `db/personal.rs` | risposte pronte e risposta automatica di ognuno |
| `db/awaited.rs` | messaggi che aspettano una risposta |
| `db/outbox.rs` | messaggi posticipati, in uscita e a metà |
| `db/copies.rs` | copia, controllo e ripristino |
| `db/moving.rs` | passaggio dal server di vinciraia99 e verso di lui |
| `cache.rs` | ciò che si è appena aperto o elencato; si può cancellare quando si vuole |
| `crypto.rs` | tutta la crittografia |
