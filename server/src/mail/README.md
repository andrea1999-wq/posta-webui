# The mail

**English** · [Italiano](#la-posta) · [all the components](../../README.md)

Reading, searching, writing and sending. Received mail stays in the mailbox: here it’s only asked for.

| File | What it does |
|---|---|
| `mailbox/mod.rs` | types, limits and what is kept in memory for the mailboxes |
| `mailbox/lines.rs` | connections to the mail servers, kept open and lent out |
| `mailbox/folders.rs` | folders and what each is for |
| `mailbox/list.rs` | the list as it is asked for, one or more folders together |
| `mailbox/pages.rs` | a page of one folder, and the rest of its conversations |
| `mailbox/by_date.rs` | the pages of folders where mail was imported, by date |
| `mailbox/threads.rs` | merging several mailboxes; which messages belong together |
| `mailbox/search.rs` | searching, also on servers that refuse a criterion |
| `mailbox/reading.rs` | one message, with its images and attachments |
| `mailbox/actions.rs` | read, star, move, delete, append |
| `mailbox/answers.rs` | whether somebody has answered a message |
| `mailbox/kept.rs` | what is remembered to answer at once |
| `mailbox/rows.rs` | the list rows in memory, shared by every list |
| `mailbox/turns.rs` | the lists kept ready are read a few mailboxes at a time |
| `mailbox/background.rs` | filling the categories while nobody is using the mail |
| `imap/mod.rs` | the IMAP client: connection, sign-in, reading and writing |
| `imap/commands.rs` | what is asked of the server: folders, messages, flags, waiting for news |
| `imap/values.rs` | the values in the answers |
| `imap/dates.rs` | dates as IMAP writes them |
| `message/mod.rs` | a whole message, and its row in the list |
| `message/parts.rs` | the structure of a message and the text of its parts |
| `message/domains.rs` | domains and senders, and whether they are who they say (DMARC) |
| `message/pec.rs` | certified mail (PEC): envelopes and receipts |
| `message/unsubscribe.rs` | the unsubscribe link written at the bottom of a newsletter |
| `compose.rs` | composing and sending (SMTP) |
| `signatures.rs` | signatures with a name: which goes where, and their plain text |
| `office.rs` | signatures for everybody: whom they are for, their details, and putting them in |
| `clicks.rs` | how many times the links of those signatures are followed |
| `replies.rs` | ready-made replies, with the details filled in |
| `away.rs` | the automatic answer: when it holds, and who gets one |
| `query.rs` | search filters, in three languages |
| `contacts.rs` | addresses suggested while writing |
| `openings.rs` | the reading pixel of sent messages |
| `networks.txt` | networks of servers, whose openings don’t count |
| `drives.rs` | big files, to Google Drive or OneDrive |
| `discover.rs` | finds a mailbox’s servers from its address |
| `zip.rs` | several attachments in one file |

---

# La posta

[English](#the-mail) · **Italiano** · [tutti i componenti](../../README.md)

Leggere, cercare, scrivere e inviare. La posta ricevuta resta nella casella: qui la si chiede soltanto.

| File | Che cosa fa |
|---|---|
| `mailbox/mod.rs` | tipi, limiti e ciò che si tiene in memoria per le caselle |
| `mailbox/lines.rs` | collegamenti ai server di posta, tenuti aperti e prestati |
| `mailbox/folders.rs` | cartelle, e a che cosa serve ognuna |
| `mailbox/list.rs` | l’elenco come lo si chiede, una o più cartelle insieme |
| `mailbox/pages.rs` | una pagina di una cartella, e il resto delle sue conversazioni |
| `mailbox/by_date.rs` | le pagine delle cartelle dove si è importata posta, per data |
| `mailbox/threads.rs` | unione di più caselle; quali messaggi stanno insieme |
| `mailbox/search.rs` | ricerca, anche sui server che rifiutano un criterio |
| `mailbox/reading.rs` | un messaggio, con immagini e allegati |
| `mailbox/actions.rs` | letto, stella, spostamento, eliminazione, aggiunta |
| `mailbox/answers.rs` | se qualcuno ha risposto a un messaggio |
| `mailbox/kept.rs` | ciò che si ricorda per rispondere subito |
| `mailbox/rows.rs` | le righe degli elenchi in memoria, le stesse per ogni elenco |
| `mailbox/turns.rs` | gli elenchi tenuti pronti si leggono poche caselle alla volta |
| `mailbox/background.rs` | riempimento delle categorie quando nessuno usa la posta |
| `imap/mod.rs` | il client IMAP: collegamento, accesso, lettura e scrittura |
| `imap/commands.rs` | ciò che si chiede al server: cartelle, messaggi, segni, attesa di novità |
| `imap/values.rs` | i valori nelle risposte |
| `imap/dates.rs` | le date come le scrive IMAP |
| `message/mod.rs` | un messaggio intero, e la sua riga nell’elenco |
| `message/parts.rs` | la struttura di un messaggio e il testo delle sue parti |
| `message/domains.rs` | domini e mittenti, e se sono chi dicono di essere (DMARC) |
| `message/pec.rs` | posta certificata (PEC): buste e ricevute |
| `message/unsubscribe.rs` | il link per disiscriversi scritto in fondo a una newsletter |
| `compose.rs` | composizione e invio (SMTP) |
| `signatures.rs` | firme con un nome: quale va dove, e il loro testo semplice |
| `office.rs` | firme per tutti: per chi valgono, i dati di ognuno, e come entrano nel messaggio |
| `clicks.rs` | quante volte si seguono i link di quelle firme |
| `replies.rs` | risposte pronte, con i dati già compilati |
| `away.rs` | la risposta automatica: quando vale, e chi la riceve |
| `query.rs` | filtri della ricerca, in tre lingue |
| `contacts.rs` | indirizzi suggeriti mentre si scrive |
| `openings.rs` | il pixel di lettura dei messaggi inviati |
| `networks.txt` | reti di server, le cui aperture non contano |
| `drives.rs` | file grandi, su Google Drive o OneDrive |
| `discover.rs` | trova i server di una casella dall’indirizzo |
| `zip.rs` | più allegati in un solo file |
