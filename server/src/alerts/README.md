# Alerts and background work

**English** · [Italiano](#avvisi-e-lavori-di-fondo) · [all the components](../../README.md)

What goes on without anybody asking.

| File | What it does |
|---|---|
| `hub/mod.rs` | the centre: what starts, and when |
| `hub/browsers.rs` | connected browsers and devices |
| `hub/watch.rs` | watching the mailboxes for new mail |
| `hub/notices.rs` | notifications: what they say, and to whom they go |
| `hub/outbox.rs` | outgoing messages, with their retries |
| `hub/snoozed.rs` | snoozed messages |
| `hub/awaited.rs` | messages nobody has answered yet |
| `hub/away.rs` | sending the automatic answers |
| `hub/imported.rs` | mail being imported, which isn’t new mail |
| `sounds.rs` | the sound of new mail, chosen for each mailbox |
| `push.rs` | browser notifications (Web Push) |

---

# Avvisi e lavori di fondo

[English](#alerts-and-background-work) · **Italiano** · [tutti i componenti](../../README.md)

Ciò che va avanti senza che nessuno lo chieda.

| File | Che cosa fa |
|---|---|
| `hub/mod.rs` | il centro: che cosa parte, e quando |
| `hub/browsers.rs` | browser e dispositivi collegati |
| `hub/watch.rs` | sorveglianza delle caselle per la posta nuova |
| `hub/notices.rs` | notifiche: che cosa dicono, e a chi vanno |
| `hub/outbox.rs` | messaggi in uscita, con i nuovi tentativi |
| `hub/snoozed.rs` | messaggi posticipati |
| `hub/awaited.rs` | messaggi a cui nessuno ha ancora risposto |
| `hub/away.rs` | invio delle risposte automatiche |
| `hub/imported.rs` | la posta che si importa, che non è posta nuova |
| `sounds.rs` | il suono della posta nuova, scelto per ogni casella |
| `push.rs` | notifiche del browser (Web Push) |
