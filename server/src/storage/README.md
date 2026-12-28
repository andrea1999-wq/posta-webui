# What is kept

**English** · [Italiano](#che-cosa-si-conserva) · [all the components](../../README.md)

Everything personal is encrypted before reaching the disk.

| File | What it does |
|---|---|
| `db.rs` | the database and its migrations: applied by position, never move or edit one already released |
| `cache.rs` | what was just opened or listed; can be deleted at any time |
| `crypto.rs` | all the cryptography |

---

# Che cosa si conserva

[English](#what-is-kept) · **Italiano** · [tutti i componenti](../../README.md)

Tutto ciò che è personale si cifra prima di andare su disco.

| File | Che cosa fa |
|---|---|
| `db.rs` | il database e le sue migrazioni: si applicano per posizione, quelle già uscite non si spostano né si cambiano |
| `cache.rs` | ciò che si è appena aperto o elencato; si può cancellare quando si vuole |
| `crypto.rs` | tutta la crittografia |
