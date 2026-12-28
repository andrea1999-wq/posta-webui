# Server

**English** · [Italiano](#server-in-italiano)

The Rust program behind Posta. It speaks IMAP and SMTP with the mailboxes, serves the API (`/api/*`, `/auth/*`, `/mcp`) and the web
interface, and keeps its data in a single SQLite database. A second one, `cache.db`, holds what was just opened, encrypted, and can be deleted at any time.

    cargo test --locked                        # unit tests, next to the code
    cargo build --release --locked             # target/release/posta
    posta copia|verifica|ripristina <file>     # copy the database, check a copy, put it back
    posta reimposta <user>                     # new password for someone locked out

## Where things are

Names in the code are Italian, as in the original project; comments are English.

| File in `src/` | What it does |
|---|---|
| `main.rs`, `config.rs` | start, commands, settings from the environment |
| `api.rs` | HTTP and WebSocket routes |
| `auth.rs`, `passkey.rs` | sign-in: password, second factor, sessions, passkeys, protection against password guessing |
| `oauth.rs` | signing in to mailboxes on Google's and Microsoft's site |
| `db.rs`, `crypto.rs` | database with its migrations; all the cryptography |
| `mailbox.rs`, `imap/` | folders, lists, conversations, actions; the IMAP client |
| `message.rs`, `compose.rs` | reading messages; composing and sending them |
| `hub.rs`, `push.rs` | background work: new mail, alerts, outbox, snoozed messages; Web Push |
| `sanitize.rs`, `css.rs`, `images.rs`, `trackers.rs` | cleaning hostile HTML and CSS, remote images, tracking pixels |
| `habits.rs` | learns which messages the user opens and downloads the likely ones ahead, in memory |
| `openings.rs`, `subscriptions.rs`, `spam.rs`, `check.rs` | openings of sent messages, newsletters, spam hints, antivirus and fraud check |
| `codes.rs` | one-time codes in messages, to copy with one tap |
| `links.rs` | which category each message is in: where it is, never what it says |
| `rules.rs` | rules that star arriving messages |
| `topics.rs` | categories: clues, rules, a model that learns from the mail as it goes by and from corrections |
| `drives.rs` | files too big for a message: upload in pieces to the user's Google Drive or OneDrive, then a read-only link (`/api/drives`, `/api/uploads`) |
| `contacts.rs` | addresses suggested while writing, read in the background from the mail |
| `calendar.rs`, `caldav.rs` | iCalendar format; online calendars |
| `mcp.rs` | access for assistants |
| `discover.rs`, `network.rs` | finding a mailbox's servers; connections to public addresses only |
| `language.rs`, `i18n.json`, `pages.rs` | languages of what the server says; public pages |
| `types.rs`, `error.rs` | types shared with the interface; errors |
| `openapi/` | the description of the API, answered by `/api/openapi.json`: generated, see below |

## Rules worth knowing

- Migrations in `db.rs` are applied by position: never move or edit one already released, add new ones at the end.
- Italian texts inside `tr!` are the translation keys. Changing one means changing it in `i18n.json` too: a test checks.
- Every new feature comes with its tests. Whole-program tests are in [`tests/`](tests/README.md).

## Documentation of the API

[`docs/api`](../docs/api/README.md) explains every call. Inside Posta the same thing is at `/api-docs/` (Settings, Assistants), with Swagger, where the
calls that only read can be tried. It all comes from `api-docs/`: `paths.mjs` has the calls, `schemas.mjs` the shapes of the data, each text in Italian and
English. After adding or changing a route, change them and run `node server/api-docs/build.mjs`: a test of the web interface (`apiDocs.test.ts`) fails if a
route isn't described or the generated files are old.

## Password guessing

Attempts are counted before the password is checked, in 15-minute windows: 10 for the same name and address, 30 for the same address
(an IPv6 /64 counts as one), 50 for the same name from unknown addresses, 10 for a second-factor code or the current password.
Past the limit the address is blocked for 15 minutes, then 1 hour, 6 hours and 24 hours at each repetition; two quiet days start it over.
Blocks tied to an account alone stop at one hour, and addresses the owner has already signed in from are not affected by them, so an attacker
can't lock the owner out for long. The owner gets an alert, at most one every 15 minutes, and finds the block in "Recent activity".
Counters are in memory: restarting the server clears them. For blocking at the proxy too, see the CrowdSec example in
[`deploy/proxy`](../deploy/README.md).

---

# Server, in italiano

[English](#server) · **Italiano**

Il programma in Rust dietro a Posta. Parla IMAP e SMTP con le caselle, offre le API (`/api/*`, `/auth/*`, `/mcp`) e la pagina web, e
tiene i dati in un solo database SQLite. Un secondo, `cache.db`, tiene cifrato ciò che si è appena aperto e si può cancellare quando si vuole.

I comandi sono quelli qui sopra: prove, compilazione, copia, verifica e ripristino del database, password nuova per chi resta chiuso fuori.

## Dove sono le cose

I nomi nel codice sono in italiano, come nel progetto originale; i commenti sono in inglese.

| File in `src/` | Che cosa fa |
|---|---|
| `main.rs`, `config.rs` | avvio, comandi, configurazione dalle variabili d'ambiente |
| `api.rs` | rotte HTTP e WebSocket |
| `auth.rs`, `passkey.rs` | accesso: password, secondo fattore, sessioni, passkey, difesa da chi prova password |
| `oauth.rs` | accesso alle caselle dal sito di Google e Microsoft |
| `db.rs`, `crypto.rs` | database con le sue migrazioni; tutta la crittografia |
| `mailbox.rs`, `imap/` | cartelle, elenchi, conversazioni, azioni; il client IMAP |
| `message.rs`, `compose.rs` | lettura dei messaggi; composizione e invio |
| `hub.rs`, `push.rs` | lavoro in secondo piano: posta nuova, avvisi, posta in uscita, posticipi; Web Push |
| `sanitize.rs`, `css.rs`, `images.rs`, `trackers.rs` | pulizia di HTML e CSS ostili, immagini remote, pixel di tracciamento |
| `habits.rs` | impara quali messaggi apre l'utente e scarica prima i più probabili, in memoria |
| `openings.rs`, `subscriptions.rs`, `spam.rs`, `check.rs` | aperture dei messaggi spediti, newsletter, sospetto spam, antivirus e truffe |
| `codes.rs` | codici monouso nei messaggi, da copiare con un tocco |
| `links.rs` | in quale categoria sta ogni mail: dove si trova, mai che cosa dice |
| `rules.rs` | regole che contrassegnano le mail in arrivo |
| `topics.rs` | categorie: indizi, regole, un modello che impara dalle mail che passano e dalle correzioni |
| `drives.rs` | file troppo grandi per una mail: caricati a pezzi nel Google Drive o OneDrive dell'utente, poi un link di sola lettura (`/api/drives`, `/api/uploads`) |
| `contacts.rs` | indirizzi suggeriti mentre si scrive, letti in background dalla posta |
| `calendar.rs`, `caldav.rs` | formato iCalendar; calendari in rete |
| `mcp.rs` | accesso per gli assistenti |
| `discover.rs`, `network.rs` | ricerca dei server di una casella; collegamenti solo verso indirizzi pubblici |
| `language.rs`, `i18n.json`, `pages.rs` | lingue di ciò che dice il server; pagine pubbliche |
| `types.rs`, `error.rs` | tipi in comune con la pagina web; errori |
| `openapi/` | la descrizione delle API, data da `/api/openapi.json`: generata, vedi sotto |

## Regole da sapere

- Le migrazioni in `db.rs` si applicano per posizione: quelle già uscite non si spostano né si cambiano, le nuove vanno in fondo.
- I testi italiani dentro `tr!` sono le chiavi delle traduzioni: se ne cambia uno, va cambiato anche in `i18n.json`. Una prova controlla.
- Ogni funzione nuova esce con le sue prove. Quelle del programma intero sono in [`tests/`](tests/README.md).

## Documentazione delle API

[`docs/api`](../docs/api/README.it.md) spiega ogni chiamata. Dentro Posta la stessa cosa sta in `/api-docs/` (Impostazioni, Assistenti), con Swagger, dove
le chiamate che leggono si possono provare. Viene tutto da `api-docs/`: in `paths.mjs` le chiamate, in `schemas.mjs` le forme dei dati, ogni testo in
italiano e inglese. Dopo aver aggiunto o cambiato una rotta si cambiano quelli e si lancia `node server/api-docs/build.mjs`: una prova della pagina web
(`apiDocs.test.ts`) fallisce se una rotta non è descritta o se i file generati sono vecchi.

## Chi prova a indovinare la password

I tentativi si contano prima di controllare la password, in finestre di 15 minuti: 10 per lo stesso nome e indirizzo, 30 per lo stesso indirizzo
(una rete IPv6 /64 vale uno), 50 per lo stesso nome da indirizzi sconosciuti, 10 per il codice del secondo fattore o la password attuale.
Oltre il limite l'indirizzo resta bloccato 15 minuti, poi 1 ora, 6 ore e 24 ore a ogni ripetizione; due giorni tranquilli e si riparte da capo.
I blocchi legati al solo account si fermano a un'ora, e non toccano gli indirizzi da cui il proprietario è già entrato: chi attacca non può
chiuderlo fuori a lungo. Il proprietario riceve un avviso, al massimo uno ogni 15 minuti, e ritrova il blocco in "Attività recente".
I conteggi stanno in memoria: riavviando il server si azzerano. Per bloccare anche sul proxy c'è l'esempio per CrowdSec in
[`deploy/proxy`](../deploy/README.md).
