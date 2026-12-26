# Server

**English** · [Italiano](#server-in-italiano)

The Rust program behind Posta. It speaks IMAP and SMTP with the mailboxes, serves the API (`/api/*`, `/auth/*`, `/mcp`) and the web
interface, and keeps its data in a single SQLite database. The content of received messages is never written to disk.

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
| `accesso.rs`, `passkey.rs` | sign-in: password, second factor, sessions, passkeys, protection against password guessing |
| `oauth.rs` | signing in to mailboxes on Google's and Microsoft's site |
| `db.rs`, `cifra.rs` | database with its migrations; all the cryptography |
| `posta.rs`, `imap/` | folders, lists, conversations, actions; the IMAP client |
| `messaggio.rs`, `scrivi.rs` | reading messages; composing and sending them |
| `centro.rs`, `push.rs` | background work: new mail, alerts, outbox, snoozed messages; Web Push |
| `pulizia.rs`, `css.rs`, `immagini.rs`, `tracciatori.rs` | cleaning hostile HTML and CSS, remote images, tracking pixels |
| `letture.rs`, `iscrizioni.rs`, `spam.rs`, `controllo.rs` | openings of sent messages, newsletters, spam hints, antivirus and fraud check |
| `calendario.rs`, `caldav.rs` | iCalendar format; online calendars |
| `mcp.rs` | access for assistants |
| `ricerca.rs`, `rete.rs` | finding a mailbox's servers; connections to public addresses only |
| `lingua.rs`, `i18n.json`, `pagine.rs` | languages of what the server says; public pages |
| `tipi.rs`, `errore.rs` | types shared with the interface; errors |

## Rules worth knowing

- Migrations in `db.rs` are applied by position: never move or edit one already released, add new ones at the end.
- Italian texts inside `tr!` are the translation keys. Changing one means changing it in `i18n.json` too: a test checks.
- Every new feature comes with its tests. Whole-program tests are in [`tests/`](tests/README.md).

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
tiene i dati in un solo database SQLite. Il contenuto dei messaggi ricevuti non viene mai scritto su disco.

I comandi sono quelli qui sopra: prove, compilazione, copia, verifica e ripristino del database, password nuova per chi resta chiuso fuori.

## Dove sono le cose

I nomi nel codice sono in italiano, come nel progetto originale; i commenti sono in inglese.

| File in `src/` | Che cosa fa |
|---|---|
| `main.rs`, `config.rs` | avvio, comandi, configurazione dalle variabili d'ambiente |
| `api.rs` | rotte HTTP e WebSocket |
| `accesso.rs`, `passkey.rs` | accesso: password, secondo fattore, sessioni, passkey, difesa da chi prova password |
| `oauth.rs` | accesso alle caselle dal sito di Google e Microsoft |
| `db.rs`, `cifra.rs` | database con le sue migrazioni; tutta la crittografia |
| `posta.rs`, `imap/` | cartelle, elenchi, conversazioni, azioni; il client IMAP |
| `messaggio.rs`, `scrivi.rs` | lettura dei messaggi; composizione e invio |
| `centro.rs`, `push.rs` | lavoro in secondo piano: posta nuova, avvisi, posta in uscita, posticipi; Web Push |
| `pulizia.rs`, `css.rs`, `immagini.rs`, `tracciatori.rs` | pulizia di HTML e CSS ostili, immagini remote, pixel di tracciamento |
| `letture.rs`, `iscrizioni.rs`, `spam.rs`, `controllo.rs` | aperture dei messaggi spediti, newsletter, sospetto spam, antivirus e truffe |
| `calendario.rs`, `caldav.rs` | formato iCalendar; calendari in rete |
| `mcp.rs` | accesso per gli assistenti |
| `ricerca.rs`, `rete.rs` | ricerca dei server di una casella; collegamenti solo verso indirizzi pubblici |
| `lingua.rs`, `i18n.json`, `pagine.rs` | lingue di ciò che dice il server; pagine pubbliche |
| `tipi.rs`, `errore.rs` | tipi in comune con la pagina web; errori |

## Regole da sapere

- Le migrazioni in `db.rs` si applicano per posizione: quelle già uscite non si spostano né si cambiano, le nuove vanno in fondo.
- I testi italiani dentro `tr!` sono le chiavi delle traduzioni: se ne cambia uno, va cambiato anche in `i18n.json`. Una prova controlla.
- Ogni funzione nuova esce con le sue prove. Quelle del programma intero sono in [`tests/`](tests/README.md).

## Chi prova a indovinare la password

I tentativi si contano prima di controllare la password, in finestre di 15 minuti: 10 per lo stesso nome e indirizzo, 30 per lo stesso indirizzo
(una rete IPv6 /64 vale uno), 50 per lo stesso nome da indirizzi sconosciuti, 10 per il codice del secondo fattore o la password attuale.
Oltre il limite l'indirizzo resta bloccato 15 minuti, poi 1 ora, 6 ore e 24 ore a ogni ripetizione; due giorni tranquilli e si riparte da capo.
I blocchi legati al solo account si fermano a un'ora, e non toccano gli indirizzi da cui il proprietario è già entrato: chi attacca non può
chiuderlo fuori a lungo. Il proprietario riceve un avviso, al massimo uno ogni 15 minuti, e ritrova il blocco in "Attività recente".
I conteggi stanno in memoria: riavviando il server si azzerano. Per bloccare anche sul proxy c'è l'esempio per CrowdSec in
[`deploy/proxy`](../deploy/README.md).
