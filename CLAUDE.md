# Posta: il server e la pagina web (repo privata)

Webmail personale. Questa repo contiene il server Rust e l'interfaccia web, e produce l'immagine Docker che gira sul server di casa.

## Le repo e come sono legate

| Nostra (privata) | Repo madre (pubblica) | Che cos'è |
|---|---|---|
| `vinciraia99/posta-api`, questa | `andrea1999-wq/posta-api` | Server Rust in `motore/`, immagine Docker |
| cartella `webui/` di questa | `andrea1999-wq/posta-webui` | Pagina web React. Nella madre è un sottomodulo, qui è un `git subtree` |
| `vinciraia99/posta-android` | `andrea1999-wq/posta-android` | App Android nativa in Kotlin |

```
posta-webui (madre) ──subtree──▶ posta-api/webui ──build──▶ immagine Docker ──▶ sito
posta-api   (madre) ──merge────▶ posta-api/motore ─────────▶ immagine Docker
                                      │ API /api/*, /auth/*
posta-android (madre) ──merge──▶ posta-android ◀──────────── parla con il server; ricopia temi, testi, loghi e servizi dal web
```

- **L'app non è una WebView**: una modifica alla pagina web non arriva nell'app da sola, va riscritta in Kotlin.
- **L'app dipende dalle API**: non togliere né cambiare un campo o un indirizzo di `/api` senza guardare chi lo usa in `posta-android`. Aggiungere va bene; l'app deve reggere un server più vecchio.
- Le versioni vanno insieme: `package.json`, `webui/package.json`, `motore/Cargo.toml` e l'app hanno lo stesso numero della madre da cui si è partiti.

Se cambi qui, controlla anche nell'app: temi (`webui/web/src/temi.ts` e `[data-tema]` in `styles.css` → `Temi.kt`), servizi di posta (`accountForm.ts` → `Fornitori.kt`), loghi (`loghi/`, `loghiMono.ts` → `res/`, `Loghi.kt`), testi (`testi/*.json` → `Testi.kt`).

## Prendere le novità dalle madri

Remoti: `madre` = posta-api, `madre-webui` = posta-webui.

```
git fetch madre && git merge madre/main
git fetch madre-webui && git subtree pull --prefix webui madre-webui main
```

Nei conflitti restano le nostre scelte (sotto). Le **migrazioni** in `motore/src/db.rs` si applicano per posizione: quelle già andate sul server non cambiano posto né testo, le nuove, anche della madre, vanno in fondo.

## Che cosa abbiamo cambiato rispetto alla madre

- Tema scelto fra molti, menu a sinistra, niente barra in basso, elenco piatto, loghi dei servizi a un colore.
- Inviati di tutte le caselle insieme (`folder=\Sent` senza casella).
- Il pixel di lettura si chiede a ogni invio: no, nascosto, con avviso. Mai di serie.
- Pixel in arrivo: icona con i dettagli e permesso per indirizzo o dominio (`pixel_allowed`).
- Elenchi preparati prima del clic (`scalda` in `posta.rs`).
- Google e Microsoft si accendono al primo avvio o da Impostazioni, Accessi: può farlo solo il primo utente (`server_oauth`, segreto cifrato). La configurazione del server, se c'è, vince.
- Password da 8 caratteri, nessun promemoria sulla verifica in due passaggi, finestre nostre al posto di quelle del browser (`domande.tsx`).

## Regole

- Ogni cosa nuova esce con le sue prove: Rust accanto al codice, web in `webui/web/test`, server vero in `motore/prove/server`.
- I testi sono in italiano nel codice, dentro `tr`; inglese e tedesco in `webui/web/src/testi` e `motore/src/testi.json`. Una prova fallisce se ne manca o ne avanza uno.
- Non compilare sul Raspberry né sul server: Rust e immagine li fa GitHub Actions. Per la pagina web basta un contenitore `node:22-slim`.
- Niente segreti, indirizzi veri o dati personali nel codice, nelle prove e nei commit; come esempio `posta.example.com`.
- Nei commit nessun riferimento a strumenti di scrittura automatica.

## Provare e pubblicare

Il push su `main` avvia `.github/workflows/immagine.yml`: prove Rust, prove web, immagine, prove del server con il programma dell'immagine. I soli `.md` non lo avviano. `versione.yml` è dell'autore e parte solo con le etichette `v*`: qui non si mettono.

A prove verdi si scarica l'artefatto `immagine`, lo si carica sul server con `docker load` e si riavvia il compose. Prima: copia del database con `/posta copia` ed etichetta di riserva sull'immagine in uso.
