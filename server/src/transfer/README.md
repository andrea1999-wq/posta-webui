# Export and import

**English** · [Italiano](#esportare-e-importare) · [all the components](../../README.md)

A mailbox in a file: a ZIP with one MBOX per folder, also protected with a password (AES-256).

The export keeps nothing on the server. The import does, for as long as it takes: the file waits in `importa/` inside the data folder, and is deleted when it
ends, when it is stopped, after a day or at the next start. Imported mail doesn't alert, isn't touched by the rules, and stays below today's
(`mixed_folders`, `mail/mailbox/by_date.rs`).

| File | What it does |
|---|---|
| `mod.rs` | the jobs going on, one export and one import per person, and the routes |
| `export.rs` | from the mailbox to a ZIP, straight to whoever downloads it |
| `upload.rs` | the file to import, which arrives in pieces |
| `archive.rs` | opens it: a ZIP, also with a password, an MBOX or an EML |
| `import.rs` | puts its messages into the mailbox, without repeating them |
| `mbox.rs` | the MBOX format, written and read |
| `names.rs` | folders and the files that stand for them |

---

# Esportare e importare

[English](#export-and-import) · **Italiano** · [tutti i componenti](../../README.md)

Una casella in un file: uno ZIP con un MBOX per cartella, anche protetto con una password (AES-256).

L’esportazione non lascia niente sul server. L’importazione sì, finché dura: il file aspetta in `importa/` nella cartella dei dati, e si cancella quando
finisce, quando la si ferma, dopo un giorno o al prossimo avvio. La posta importata non avvisa, le regole non la toccano, e resta sotto quella di oggi
(`mixed_folders`, `mail/mailbox/by_date.rs`).

| File | Che cosa fa |
|---|---|
| `mod.rs` | i lavori in corso, un’esportazione e un’importazione a testa, e gli indirizzi |
| `export.rs` | dalla casella a uno ZIP, dritto a chi lo scarica |
| `upload.rs` | il file da importare, che arriva a pezzi |
| `archive.rs` | lo apre: uno ZIP, anche con la password, un MBOX o un EML |
| `import.rs` | mette i suoi messaggi nella casella, senza ripeterli |
| `mbox.rs` | il formato MBOX, scritto e letto |
| `names.rs` | le cartelle e i file che le rappresentano |
