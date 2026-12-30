# Without the server

**English** · [Italiano](#senza-server) · [all the components](../../../README.md)

The mail of the last 90 days, kept in the browser to be read when the server can't be reached. Always on; each device only chooses how much room it takes (1 GB unless changed).
On the server no mail is written: the copy is only here. While it is shown one can read and search, not act.

`api.ts` asks the server and, through these files, falls back on the copy. Only the server's absence counts: an error it says itself stays an error,
except when it is the mailbox's own service that doesn't answer.

| File | What it does |
|---|---|
| `settings.ts` | the room each device chooses, and the fixed days and times |
| `store.ts` | where the copy is kept, and how it is deleted |
| `connection.ts` | whether the server is there, and when to show the copy |
| `lists.ts` | the lists |
| `search.ts` | folders, filters and searches among the copy |
| `messages.ts` | the messages |
| `files.ts` | the attachments already opened, kept by `public/sw.js` |
| `page.ts` | the page itself, to open it without the server |
| `room.ts` | how much it takes, and what goes when space runs out |
| `collect.ts` | the round that fills the copy |
| `useCopy.ts` | when to do it, and what happens when the server goes and comes back |
| `components/OfflineSettings.tsx` | the room, in Settings, Reading |
| `components/Away.tsx` | the notice above the list |

---

# Senza server

[English](#without-the-server) · **Italiano** · [tutti i componenti](../../../README.md)

La posta degli ultimi 90 giorni, tenuta nel browser per leggerla quando il server non si raggiunge. È sempre accesa; ogni dispositivo sceglie solo quanto spazio occupa (1 GB se non si cambia).
Sul server non si scrive nessuna mail: la copia sta solo qui. Mentre si vede la copia si può leggere e cercare, non agire.

`api.ts` chiede al server e, passando da questi file, ripiega sulla copia. Conta solo se il server non c’è: un errore detto da lui resta un errore,
tranne quando è il servizio della casella a non rispondere.

| File | Che cosa fa |
|---|---|
| `settings.ts` | lo spazio che sceglie ogni dispositivo, e i giorni e i tempi fissi |
| `store.ts` | dove sta la copia, e come si cancella |
| `connection.ts` | se il server c’è, e quando mostrare la copia |
| `lists.ts` | gli elenchi |
| `search.ts` | cartelle, filtri e ricerche dentro la copia |
| `messages.ts` | i messaggi |
| `files.ts` | gli allegati già aperti, tenuti da `public/sw.js` |
| `page.ts` | la pagina stessa, per aprirla senza server |
| `room.ts` | quanto occupa, e che cosa se ne va quando lo spazio finisce |
| `collect.ts` | il giro che riempie la copia |
| `useCopy.ts` | quando farlo, e che cosa succede quando il server va e torna |
| `components/OfflineSettings.tsx` | lo spazio, in Impostazioni, Lettura |
| `components/Away.tsx` | l’avviso sopra l’elenco |
