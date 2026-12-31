# Server

**English** · [Italiano](#server-in-italiano)

The Rust program behind Posta. It speaks IMAP and SMTP with the mailboxes, serves the API (`/api/*`, `/auth/*`, `/mcp`) and the web
interface, and keeps its data in a single SQLite database. A second one, `cache.db`, holds what was just opened, encrypted, and can be deleted at any time.

    cargo test --locked                        # unit tests, next to the code
    cargo build --release --locked             # target/release/posta
    posta copy|verify|restore <file>           # copy the database, check a copy, put it back
    posta reset <user>                         # new password for someone locked out

## Where things are

Names and comments are in English; only the texts people read are in Italian, with their translations next to them.
Every folder of `src/` is a component with its own README. `main.rs` declares the modules one by one with their path, so in the code they are
still `crate::auth`, whatever the folder: the changes of the original project, where the files are all together, can still be merged.

| File in `src/` | What it does |
|---|---|
| `src/main.rs` | start and commands |
| [`src/http/`](src/http/README.md) | What the server answers: `api/`, `mcp/`, `pages.rs`, `updates.rs`, `openapi` |
| [`src/access/`](src/access/README.md) | Who gets in: `auth.rs`, `attempts.rs`, `passkey.rs`, `users.rs`, `oauth.rs` |
| [`src/mail/`](src/mail/README.md) | The mail: `mailbox/`, `imap/`, `message/`, `compose.rs`, `signatures.rs`, `office.rs`, `clicks.rs`, `replies.rs`, `away.rs`, `query.rs`, `contacts.rs`, `openings.rs`, `networks.txt`, `drives.rs`, `discover.rs`, `zip.rs` |
| [`src/sorting/`](src/sorting/README.md) | Sorting the mail: `topics/`, `links.rs`, `rules.rs`, `spam.rs`, `subscriptions.rs`, `corrections.rs`, `habits.rs` |
| [`src/content/`](src/content/README.md) | What is inside a message: `sanitize/`, `css.rs`, `images.rs`, `icons.rs`, `trackers.rs`, `check/`, `virus/`, `codes.rs`, `invoices/` |
| [`src/calendars/`](src/calendars/README.md) | Calendars: `format/`, `caldav/`, `scheduling/`, `calendar_alerts.rs`, `suggest.rs`, `places.rs` |
| [`src/transfer/`](src/transfer/README.md) | Export and import a mailbox: `export.rs`, `upload.rs`, `archive.rs`, `import.rs`, `mbox.rs`, `names.rs` |
| [`src/alerts/`](src/alerts/README.md) | Alerts and background work: `hub/`, `push.rs`, `sounds.rs` |
| [`src/storage/`](src/storage/README.md) | What is kept: `db/`, `cache.rs`, `crypto.rs` |
| [`src/base/`](src/base/README.md) | What everyone uses: `config.rs`, `language.rs`, `i18n.json`, `network.rs`, `types.rs`, `error.rs` |
| [`api-docs/`](api-docs) | where the documentation of the API is written |
| [`tests/`](tests/README.md) | tests of the whole program |

## Rules worth knowing

- Migrations in `db.rs` are applied by position: never move or edit one already released, add new ones at the end.
- Italian texts inside `tr!` are the translation keys. Changing one means changing it in `i18n.json` too: a test checks.
- Every new feature comes with its tests. Whole-program tests are in [`tests/`](tests/README.md).

## Documentation of the API

[`docs/api`](../docs/api/README.md) explains every call. Inside Posta the same thing is at `/api-docs/` (Settings, Assistants), with Swagger, where the
calls that only read can be tried. It all comes from `api-docs/`: `paths/` has the calls, `schemas/` the shapes of the data, each text in Italian and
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

Nomi e commenti sono in inglese; in italiano ci sono solo i testi da leggere, con accanto le traduzioni.
Ogni cartella di `src/` è un componente con il suo README. `main.rs` dichiara i moduli uno per uno con il loro percorso, quindi nel codice
restano `crate::auth`, qualunque sia la cartella: così si possono ancora unire le novità del progetto originale, dove i file stanno tutti insieme.

| File in `src/` | Che cosa fa |
|---|---|
| `src/main.rs` | avvio e comandi |
| [`src/http/`](src/http/README.md) | Che cosa risponde il server: `api/`, `mcp/`, `pages.rs`, `updates.rs`, `openapi` |
| [`src/access/`](src/access/README.md) | Chi entra: `auth.rs`, `attempts.rs`, `passkey.rs`, `users.rs`, `oauth.rs` |
| [`src/mail/`](src/mail/README.md) | La posta: `mailbox/`, `imap/`, `message/`, `compose.rs`, `signatures.rs`, `office.rs`, `clicks.rs`, `replies.rs`, `away.rs`, `query.rs`, `contacts.rs`, `openings.rs`, `networks.txt`, `drives.rs`, `discover.rs`, `zip.rs` |
| [`src/sorting/`](src/sorting/README.md) | Mettere in ordine la posta: `topics/`, `links.rs`, `rules.rs`, `spam.rs`, `subscriptions.rs`, `corrections.rs`, `habits.rs` |
| [`src/content/`](src/content/README.md) | Che cosa c’è in un messaggio: `sanitize/`, `css.rs`, `images.rs`, `icons.rs`, `trackers.rs`, `check/`, `virus/`, `codes.rs`, `invoices/` |
| [`src/calendars/`](src/calendars/README.md) | Calendari: `format/`, `caldav/`, `scheduling/`, `calendar_alerts.rs`, `suggest.rs`, `places.rs` |
| [`src/transfer/`](src/transfer/README.md) | Esportare e importare una casella: `export.rs`, `upload.rs`, `archive.rs`, `import.rs`, `mbox.rs`, `names.rs` |
| [`src/alerts/`](src/alerts/README.md) | Avvisi e lavori di fondo: `hub/`, `push.rs`, `sounds.rs` |
| [`src/storage/`](src/storage/README.md) | Che cosa si conserva: `db/`, `cache.rs`, `crypto.rs` |
| [`src/base/`](src/base/README.md) | Ciò che usano tutti: `config.rs`, `language.rs`, `i18n.json`, `network.rs`, `types.rs`, `error.rs` |
| [`api-docs/`](api-docs) | dove si scrive la documentazione delle API |
| [`tests/`](tests/README.md) | prove del programma intero |

## Regole da sapere

- Le migrazioni in `db.rs` si applicano per posizione: quelle già uscite non si spostano né si cambiano, le nuove vanno in fondo.
- I testi italiani dentro `tr!` sono le chiavi delle traduzioni: se ne cambia uno, va cambiato anche in `i18n.json`. Una prova controlla.
- Ogni funzione nuova esce con le sue prove. Quelle del programma intero sono in [`tests/`](tests/README.md).

## Documentazione delle API

[`docs/api`](../docs/api/README.it.md) spiega ogni chiamata. Dentro Posta la stessa cosa sta in `/api-docs/` (Impostazioni, Assistenti), con Swagger, dove
le chiamate che leggono si possono provare. Viene tutto da `api-docs/`: in `paths/` le chiamate, in `schemas/` le forme dei dati, ogni testo in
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
