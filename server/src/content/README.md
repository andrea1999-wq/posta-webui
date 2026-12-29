# What is inside a message

**English** · [Italiano](#che-cosa-cè-in-un-messaggio) · [all the components](../../README.md)

Whoever writes may be hostile: here a message is cleaned, checked and read. The riskiest work is done in a separate, locked-down process.

| File | What it does |
|---|---|
| `sanitize/mod.rs` | cleans the HTML, in the separate process |
| `css.rs` | cleans the styles |
| `images.rs` | remote images, fetched by the server |
| `icons.rs` | senders’ pictures |
| `trackers.rs` | tracking pixels |
| `check/mod.rs` | signs of fraud, and the outcome shown by the shield |
| `check/names.rs` | domains that pass themselves off as others |
| `check/antivirus.rs` | asks the antivirus and the lists of known threats |
| `virus.rs` | built-in antivirus |
| `codes.rs` | one-time codes, to copy with one tap |
| `invoices/mod.rs` | electronic invoices: which files, and how they are shown |
| `invoices/envelope.rs` | what is around the XML: a signature, a PDF |
| `invoices/formats.rs` | the formats of the various countries |
| `invoices/numbers.rs` | numbers and dates |

---

# Che cosa c’è in un messaggio

[English](#what-is-inside-a-message) · **Italiano** · [tutti i componenti](../../README.md)

Chi scrive può essere ostile: qui un messaggio si ripulisce, si controlla e si legge. Il lavoro più rischioso sta in un processo a parte, isolato.

| File | Che cosa fa |
|---|---|
| `sanitize/mod.rs` | ripulisce l’HTML, nel processo a parte |
| `css.rs` | ripulisce gli stili |
| `images.rs` | immagini esterne, scaricate dal server |
| `icons.rs` | foto dei mittenti |
| `trackers.rs` | pixel spia |
| `check/mod.rs` | indizi di truffa, e l’esito mostrato dallo scudo |
| `check/names.rs` | domini che si spacciano per altri |
| `check/antivirus.rs` | chiede all’antivirus e agli elenchi delle minacce note |
| `virus.rs` | antivirus integrato |
| `codes.rs` | codici monouso, da copiare con un tocco |
| `invoices/mod.rs` | fatture elettroniche: quali file, e come si mostrano |
| `invoices/envelope.rs` | ciò che sta attorno all’XML: una firma, un PDF |
| `invoices/formats.rs` | i formati dei vari paesi |
| `invoices/numbers.rs` | numeri e date |
