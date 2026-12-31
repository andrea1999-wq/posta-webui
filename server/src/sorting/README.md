# Sorting the mail

**English** · [Italiano](#mettere-in-ordine-la-posta) · [all the components](../../README.md)

What Posta understands about messages by itself, and what it learns from corrections.

| File | What it does |
|---|---|
| `topics/mod.rs` | categories: how one is chosen for a message |
| `topics/defaults.rs` | the ready-made categories and their clues |
| `topics/model.rs` | the model that learns |
| `topics/requests.rs` | what the pages and the apps ask |
| `links.rs` | which category each message is in: where it is, never what it says |
| `rules.rs` | rules that star arriving messages |
| `spam.rs` | “Looks like spam” |
| `subscriptions.rs` | newsletters and lists |
| `corrections.rs` | wrong newsletters and wrong warnings: what the user said, and the model that learns from it |
| `habits.rs` | which messages the user usually opens, to have them ready |

---

# Mettere in ordine la posta

[English](#sorting-the-mail) · **Italiano** · [tutti i componenti](../../README.md)

Che cosa Posta capisce da sola dei messaggi, e che cosa impara dalle correzioni.

| File | Che cosa fa |
|---|---|
| `topics/mod.rs` | categorie: come si sceglie quella di un messaggio |
| `topics/defaults.rs` | le categorie già pronte e i loro indizi |
| `topics/model.rs` | il modello che impara |
| `topics/requests.rs` | ciò che chiedono le pagine e le app |
| `links.rs` | in che categoria sta ogni messaggio: dov’è, mai che cosa dice |
| `rules.rs` | regole che contrassegnano la posta in arrivo |
| `spam.rs` | “Sembra spam” |
| `subscriptions.rs` | newsletter e liste |
| `corrections.rs` | newsletter e avvisi sbagliati: che cosa ha detto l’utente, e il modello che ne impara |
| `habits.rs` | quali messaggi si aprono di solito, per averli pronti |
