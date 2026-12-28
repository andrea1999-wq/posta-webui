# What is inside a message

**English** · [Italiano](#che-cosa-cè-in-un-messaggio) · [all the components](../../README.md)

Whoever writes may be hostile: here a message is cleaned, checked and read. The riskiest work is done in a separate, locked-down process.

| File | What it does |
|---|---|
| `sanitize.rs` | cleans the HTML, in the separate process |
| `css.rs` | cleans the styles |
| `images.rs` | remote images, fetched by the server |
| `icons.rs` | senders’ pictures |
| `trackers.rs` | tracking pixels |
| `check.rs` | signs of fraud, and the outcome shown by the shield |
| `virus.rs` | built-in antivirus |
| `codes.rs` | one-time codes, to copy with one tap |
| `invoices.rs` | electronic invoices |

---

# Che cosa c’è in un messaggio

[English](#what-is-inside-a-message) · **Italiano** · [tutti i componenti](../../README.md)

Chi scrive può essere ostile: qui un messaggio si ripulisce, si controlla e si legge. Il lavoro più rischioso sta in un processo a parte, isolato.

| File | Che cosa fa |
|---|---|
| `sanitize.rs` | ripulisce l’HTML, nel processo a parte |
| `css.rs` | ripulisce gli stili |
| `images.rs` | immagini esterne, scaricate dal server |
| `icons.rs` | foto dei mittenti |
| `trackers.rs` | pixel spia |
| `check.rs` | indizi di truffa, e l’esito mostrato dallo scudo |
| `virus.rs` | antivirus integrato |
| `codes.rs` | codici monouso, da copiare con un tocco |
| `invoices.rs` | fatture elettroniche |
