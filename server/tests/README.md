# Tests of the whole server

**English** · [Italiano](#prove-del-server-intero)

| Here | What it is |
|---|---|
| `e2e/` | TypeScript tests that start the real program against a fake mail server (GreenMail), fake Google and Microsoft, a real CalDAV server |
| `e2e/engine.ts`, `e2e/fake-oauth.ts`, `e2e/setup.ts` | starting the program, the fake services, GreenMail |
| `hostile/` | hostile messages for the HTML cleaner, read by the unit tests |
| `mime/` | sample messages in unusual formats |
| `sanitize.rs` | the separate cleaning process |

From the root of the repository, with a compiled server and Java:

    npm ci --ignore-scripts && npm --prefix webui ci --ignore-scripts
    JAVA=java GREENMAIL_JAR=/path/greenmail-standalone.jar POSTA_BIN=/path/posta npm run test:e2e

`RADICALE=/folder` also runs the calendar tests. On GitHub the tests use the program taken from the image that goes to the server, in four parallel groups.

---

# Prove del server intero

[English](#tests-of-the-whole-server) · **Italiano**

| Qui | Che cos'è |
|---|---|
| `e2e/` | prove in TypeScript che avviano il programma vero contro un server di posta finto (GreenMail), Google e Microsoft finti, un server CalDAV vero |
| `e2e/engine.ts`, `e2e/fake-oauth.ts`, `e2e/setup.ts` | avvio del programma, servizi finti, GreenMail |
| `hostile/` | messaggi ostili per la pulizia dell'HTML, letti dalle prove unitarie |
| `mime/` | messaggi di esempio in formati insoliti |
| `sanitize.rs` | il processo di pulizia separato |

I comandi sono quelli qui sopra, dalla cartella principale, con il server già compilato e Java. `RADICALE=/cartella` aggiunge le prove
dei calendari. Su GitHub si prova il programma preso dall'immagine che va sul server, in quattro gruppi in parallelo.
