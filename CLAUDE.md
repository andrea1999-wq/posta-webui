# Posta WebUI: server e pagina web insieme (repo privata)

Webmail personale. Il progetto si chiama **posta-webui**, perché server e pagina web stanno qui insieme. La repo su GitHub è `vinciraia99/posta-webui`: fino al 26/12/2026 si chiamava `vinciraia99/posta-api`, e il vecchio indirizzo rimanda qui finché non si crea un'altra repo con quel nome. Contiene il server Rust e l'interfaccia web, e produce l'immagine Docker che gira sul server di casa.

## Le repo e come sono legate

| Nostra (privata) | Repo madre (pubblica) | Che cos'è |
|---|---|---|
| `vinciraia99/posta-webui`, questa | `andrea1999-wq/posta-api` | Server Rust in `server/`, immagine Docker |
| cartella `webui/` di questa | `andrea1999-wq/posta-webui` | Pagina web React. Nella madre è un sottomodulo, qui è un `git subtree` |
| `vinciraia99/posta-android` | `andrea1999-wq/posta-android` | App Android nativa in Kotlin |

```
posta-webui (madre) ──subtree──▶ nostra/webui  ──build──▶ immagine Docker ──▶ sito
posta-api   (madre) ──merge────▶ nostra/server ─────────▶ immagine Docker
                                      │ API /api/*, /auth/*
posta-android (madre) ──merge──▶ posta-android ◀──────────── parla con il server; ricopia temi, testi, loghi e servizi dal web
```

- **L'app non è una WebView**: una modifica alla pagina web non arriva nell'app da sola, va riscritta in Kotlin.
- **L'app dipende dalle API**: non togliere né cambiare un campo o un indirizzo di `/api` senza guardare chi lo usa in `posta-android`. Aggiungere va bene; l'app deve reggere un server più vecchio.
- Le versioni vanno insieme: `package.json`, `webui/package.json`, `server/Cargo.toml` e l'app hanno lo stesso numero della madre da cui si è partiti.

Se cambi qui, controlla anche nell'app: temi (`webui/web/src/temi.ts` e `[data-tema]` in `styles.css` → `Temi.kt`), servizi di posta (`accountForm.ts` → `Fornitori.kt`), loghi (`logos/`, `loghiMono.ts` → `res/`, `Loghi.kt`), testi (`i18n/*.json` → `Testi.kt`).

## Prendere le novità dalle madri

Attenzione ai nomi: `andrea1999-wq/posta-webui` è solo la pagina web originale, `vinciraia99/posta-webui` è la nostra, con server e pagina web.

Remoti: `origin` = la nostra, `madre` = `andrea1999-wq/posta-api`, `madre-webui` = `andrea1999-wq/posta-webui`.

```
git fetch madre && git merge madre/main
git fetch madre-webui && git subtree pull --prefix webui madre-webui main
```

Le madri usano ancora i nomi vecchi (tabella sotto). Git segue da solo i file rinominati, ma un file **nuovo** della madre arriva nella cartella vecchia: dopo ogni unione `git ls-files motore installazione webui/web/src/testi webui/web/src/loghi` deve essere vuoto, altrimenti si sposta a mano con `git mv` e si correggono i percorsi. I commenti qui sono in inglese: quando una riga di commento è in conflitto si tiene la nostra, tradotta se il significato è cambiato.

Nei conflitti restano le nostre scelte (sotto). Le **migrazioni** in `server/src/db.rs` si applicano per posizione: quelle già andate sul server non cambiano posto né testo, le nuove, anche della madre, vanno in fondo.

## Corrispondenze con le repo originali

| Nella madre | Qui |
|---|---|
| repo `andrea1999-wq/posta-api` e `andrea1999-wq/posta-webui` | un'unica repo, `vinciraia99/posta-webui` |
| `motore/` | `server/` |
| `motore/src/testi.json` | `server/src/i18n.json` |
| `motore/prove/server/` | `server/tests/e2e/` |
| `motore/prove/server/motore.ts`, `preparazione.ts`, `oauth-finto.ts` | `server/tests/e2e/engine.ts`, `setup.ts`, `fake-oauth.ts` |
| `motore/prove/ostili/`, `motore/prove/mime/` | `server/tests/hostile/`, `server/tests/mime/` |
| `motore/tests/pulisci.rs` | `server/tests/sanitize.rs` |
| `installazione/` | `deploy/` |
| `installazione/pacchetto.sh` | `deploy/package.sh` |
| `installazione/aggiorna/dentro.sh` | `deploy/update/inside.sh` |
| `installazione/lxc/crea.sh`, `dentro.sh`, `prova.sh` | `deploy/lxc/create.sh`, `inside.sh`, `test.sh` |
| `vitest.motore.config.ts`, `npm run test:server` | `vitest.e2e.config.ts`, `npm run test:e2e` |
| `.github/workflows/versione.yml` | `.github/workflows/release.yml` |
| non c'è | `.github/workflows/build.yml` (la nostra, prima `immagine.yml`) |
| posta-webui: `web/src/testi/`, `web/src/loghi/` | `webui/web/src/i18n/`, `webui/web/src/logos/` |

Non rinominati apposta, perché li usano il server acceso, l'app o Google e Microsoft: variabili `POSTA_*`, comandi del programma (`copia`, `verifica`, `ripristina`…), indirizzi `/api`, `/auth`, `/informazioni`, `/privacy`, cartella `/dati`, SQL delle migrazioni. File e funzioni dentro `src/` hanno ancora i nomi italiani dell'originale, così le unioni restano possibili: che cosa fa ognuno è in `server/README.md`.

## Che cosa abbiamo cambiato rispetto alla madre

- Tema scelto fra molti, menu a sinistra, niente barra in basso, elenco piatto, loghi dei servizi a un colore.
- Inviati di tutte le caselle insieme (`folder=\Sent` senza casella).
- Il pixel di lettura si chiede a ogni invio: no, nascosto, con avviso. Mai di serie.
- Pixel in arrivo: icona con i dettagli e permesso per indirizzo o dominio (`pixel_allowed`).
- Elenchi preparati prima del clic (`scalda` in `posta.rs`).
- Google e Microsoft si accendono al primo avvio o da Impostazioni, Accessi: può farlo solo il primo utente (`server_oauth`, segreto cifrato). La configurazione del server, se c'è, vince.
- **Difesa dal login a forza bruta, fatta il 26/12/2026** (`Limiti` in `accesso.rs`): blocchi sempre più lunghi per chi insiste (15 minuti, 1 ora, 6 ore, 24 ore), al massimo un'ora per quelli legati al solo account, limite per nome da 100 a 50, avviso al proprietario ed evento `login-blocked` in "Attività recente". Nella madre il blocco dura sempre 15 minuti e non avvisa. Numeri e motivi in `server/README.md`; i conteggi stanno in memoria.
- Password da 8 caratteri, nessun promemoria sulla verifica in due passaggi, finestre nostre al posto di quelle del browser (`domande.tsx`).

## Regole

- Ogni cosa nuova esce con le sue prove: Rust accanto al codice, web in `webui/web/test`, server vero in `server/tests/e2e`.
- Commenti nel codice in inglese; un README bilingue (inglese e italiano) per ogni componente, da aggiornare insieme al codice.
- I testi sono in italiano nel codice, dentro `tr`; inglese e tedesco in `webui/web/src/i18n` e `server/src/i18n.json`. Una prova fallisce se ne manca o ne avanza uno.
- Non compilare sul Raspberry né sul server: Rust e immagine li fa GitHub Actions. Per la pagina web basta un contenitore `node:22-slim`.
- Niente segreti, indirizzi veri o dati personali nel codice, nelle prove e nei commit; come esempio `posta.example.com`.
- Nei commit nessun riferimento a strumenti di scrittura automatica.

## Provare e pubblicare

Il push su `main` avvia `.github/workflows/build.yml`: prove Rust, prove web, immagine, prove del server con il programma dell'immagine. Le librerie Rust restano in cache finché non cambia `Cargo.lock`; una volta a settimana si rifà tutto da zero, per prendere gli aggiornamenti delle immagini di base. I soli `.md` non lo avviano. `release.yml` è dell'autore e parte solo con le etichette `v*`: qui non si mettono.

A prove verdi si scarica l'artefatto `image` (immagine `posta-webui:<versione>`), lo si carica sul server con `docker load` e si riavvia il compose. Prima: copia del database con `/posta copia` ed etichetta di riserva sull'immagine in uso.
