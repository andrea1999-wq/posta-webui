# Posta WebUI: server e pagina web insieme (repo pubblica dal 27/12/2026)

Webmail personale. Il progetto si chiama **posta-webui**, perché server e pagina web stanno qui insieme. La repo su GitHub è `vinciraia99/posta-webui`: fino al 26/12/2026 si chiamava `vinciraia99/posta-api`, e il vecchio indirizzo rimanda qui finché non si crea un'altra repo con quel nome. Contiene il server Rust e l'interfaccia web, e produce l'immagine Docker.

## Lavori chiesti il 28/12/2026, da finire

Scelte dell'utente. Ogni pezzo esce **prima solo sul sito**; su PC e Android si porta dopo che l'ha visto e approvato. Si toglie da qui ciò che è fatto.

1. **Calendario**: sul sito è fatto (1.24.0). Manca su Android e PC. I promemoria (1.28.0): `giro_promemoria` avvisa browser, pagine aperte e le app che ascoltano `/api/notifications?appuntamenti=1`; a chi non lo chiede non arrivano, perché una versione vecchia dell'app li prenderebbe per mail.
2. **Posta senza server**: sul sito è fatta (1.25.0). Manca su Android e PC, dopo l'approvazione dell'utente.
3. **PEC**: sul sito è fatta (1.26.0). Manca su Android e PC, dopo l'approvazione dell'utente.
4. **Esportare e importare una casella**: sul sito è fatto (1.26.0). Manca su Android e PC, dopo l'approvazione dell'utente.

5. **Firme** (1.27.0): fatte sul sito. Mancano su Android e PC, che usano ancora il testo semplice.

Il 29/12 l'utente ha approvato il sito: finite le firme, tutto questo si porta su PC e Android.

La madre le ha già (0.25, 0.28, 0.29, 0.35, 0.38): si guarda il suo codice e si riscrive nelle nostre cartelle.

## Le repo e come sono legate

| Nostra | Repo madre (pubblica) | Che cos'è |
|---|---|---|
| `vinciraia99/posta-webui`, questa | `andrea1999-wq/posta-api` | Server Rust in `server/`, immagine Docker |
| cartella `webui/` di questa | `andrea1999-wq/posta-webui` | Pagina web React. Nella madre è un sottomodulo, qui è un `git subtree` |
| `vinciraia99/posta-android` | `andrea1999-wq/posta-android` | App Android nativa in Kotlin |
| `vinciraia99/posta-windows` | `andrea1999-wq/posta-windows` | Programma per PC, riscritto in Rust con Slint |

```
posta-webui (madre) ──subtree──▶ nostra/webui  ──build──▶ immagine Docker ──▶ sito
posta-api   (madre) ──merge────▶ nostra/server ─────────▶ immagine Docker
                                      │ API /api/*, /auth/*
posta-android (madre) ──merge──▶ posta-android ◀──────────── parla con il server; ricopia temi, testi, loghi e servizi dal web
```

- **L'app non è una WebView**: una modifica alla pagina web non arriva nell'app da sola, va riscritta in Kotlin.
- **L'app dipende dalle API**: non togliere né cambiare un campo o un indirizzo di `/api` senza guardare chi lo usa in `posta-android`. Aggiungere va bene; l'app deve reggere un server più vecchio.
- Il nostro `compose.yml` usa `ghcr.io/vinciraia99/posta-webui:latest` (dalla 1.21.0), non l'immagine della madre: nelle unioni resta il nostro.
- **Pubblicare il server**: basta alzare il numero in `package.json`, `webui/package.json` (con i due `package-lock.json`), `server/Cargo.toml` e `Cargo.lock`, scrivere le novità in `NOTE.md` (inglese, `---`, italiano) e mandare su `main`. Se quella versione non ha ancora una release, `build.yml` compila anche per ARM e, solo con tutte le prove verdi, manda su ghcr.io `X.Y.Z` e `latest` e crea la release `vX.Y.Z`. La release si crea per ultima, perché è quella che i server leggono. Le etichette `v*` non si mandano a mano: farebbero partire `release.yml`, che è della madre.
- **Avviso di versione nuova** (1.21.0, `updates.rs`, `ServerVersion.tsx`): il server legge l'ultima release da GitHub una volta al giorno, senza dire né chi è né che versione ha; si spegne dalle impostazioni. Sta solo sul sito, in Accessi e aggiornamenti, e solo per chi gestisce, per scelta dell'utente; niente aggiornamento con un clic. Le novità si mostrano come solo testo.
- Le versioni sono nostre dalla 1.0 (27/12/2026), nella forma X.Y, e non seguono più quelle della madre: nelle unioni resta la nostra. Y sale a ogni APK consegnato, X per i cambiamenti grandi. L'app ha `1.0` in `package.json`; qui `package.json`, `webui/package.json` e `server/Cargo.toml` vogliono tre numeri, quindi `1.0.0` con l'ultimo sempre zero: immagine, `compose.yml` e pagina mostrano `1.0`. Il codice interno di Android si calcola sempre su tre numeri (1.0 → 10000), altrimenti il telefono rifiuta l'aggiornamento.
- `SETUP.md` è la guida passo per passo per chi installa da zero, in inglese e italiano: va aggiornata se cambiano `compose.yml`, `.env.example`, i comandi di `/posta` o i messaggi d'errore dell'avvio.

Se cambi qui, controlla anche nell'app: temi (`webui/web/src/appearance/themes.ts` e `[data-tema]` in `styles/themes.css` → `Themes.kt`), servizi di posta (`accountForm.ts` → `Providers.kt`), icone delle categorie (`Topics.tsx` → `Categories.kt`), loghi (`logos/`, `monoLogos.ts` → `res/`, `Logos.kt`), testi (`i18n/*.json` → `Texts.kt`).

## Prendere le novità dalle madri

Attenzione ai nomi: `andrea1999-wq/posta-webui` è solo la pagina web originale, `vinciraia99/posta-webui` è la nostra, con server e pagina web.

Remoti: `origin` = la nostra, `madre` = `andrea1999-wq/posta-api`, `madre-webui` = `andrea1999-wq/posta-webui`.

```
git fetch madre && git merge madre/main
git fetch madre-webui && git subtree pull --prefix webui madre-webui main
```

Le madri usano ancora i nomi vecchi (tabella sotto). Git segue da solo i file rinominati, ma un file **nuovo** della madre arriva nella cartella vecchia: dopo ogni unione `git ls-files motore installazione webui/web/src/testi webui/web/src/loghi webui/web/src/components` deve essere vuoto, altrimenti si sposta a mano con `git mv` e si correggono i percorsi. I commenti qui sono in inglese: quando una riga di commento è in conflitto si tiene la nostra, tradotta se il significato è cambiato.

Nei conflitti restano le nostre scelte (sotto). Le **migrazioni** in `server/src/storage/db/migrations.rs` si applicano per posizione: quelle già andate sul server non cambiano posto né testo, le nuove, anche della madre, vanno in fondo. La migrazione `invites` della madre (0.32.0) **va saltata**: la nostra, insieme a ruoli e limiti, c'è già.

## Corrispondenze con le repo originali

| Nella madre | Qui |
|---|---|
| repo `andrea1999-wq/posta-api` e `andrea1999-wq/posta-webui` | un'unica repo, `vinciraia99/posta-webui` |
| `motore/` | `server/` |
| `motore/src/testi.json` | `server/src/base/i18n.json` |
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
| posta-webui: `web/src/testi/`, `web/src/loghi/` | `webui/web/src/core/i18n/`, `webui/web/src/mailboxes/logos/` |

File rinominati, stesso contenuto:

- `motore/src/` → `server/src/`: `accesso.rs` → `auth.rs`, `calendario.rs` → `calendar.rs`, `centro.rs` → `hub.rs`, `cifra.rs` → `crypto.rs`, `controllo.rs` → `check.rs`, `errore.rs` → `error.rs`, `immagini.rs` → `images.rs`, `iscrizioni.rs` → `subscriptions.rs`, `letture.rs` → `openings.rs`, `lingua.rs` → `language.rs`, `messaggio.rs` → `message.rs`, `pagine.rs` → `pages.rs`, `posta.rs` → `mailbox.rs`, `pulizia.rs` → `sanitize.rs`, `rete.rs` → `network.rs`, `ricerca.rs` → `discover.rs`, `scrivi.rs` → `compose.rs`, `tipi.rs` → `types.rs`, `tracciatori.rs` → `trackers.rs`, `imap/valori.rs` → `imap/values.rs`. Cambiano anche i nomi dei moduli: `crate::accesso::` della madre qui è `crate::auth::`.
- `motore/prove/server/` → `server/tests/e2e/` (`.test.ts`): `accessi` → `server-oauth`, `accesso` → `auth`, `attacchi` → `attacks`, `calendari` → `calendars`, `controllo` → `check`, `conversazioni` → `conversations`, `elenco` → `list`, `google-calendari` → `google-calendars`, `iscrizioni` → `subscriptions`, `letture` → `openings`, `lingua` → `language`, `notifiche` → `notifications`, `posta` → `mail`, `posticipo` → `snooze`, `ripristino` → `restore`, `uscita` → `outbox`.
- `webui/web/src/`: `aperture` → `openings`, `attesa` → `sendDelay`, `autosalva` → `autosave`, `calendario` → `calendar`, `collegaApp` → `connectApp`, `dispositivi` → `devices`, `domande` → `dialogs`, `esito` → `outcome`, `lingua` → `language`, `loghiMono` → `monoLogos`, `temi` → `themes`.
- `webui/web/src/components/`: `AccessiServer` → `ServerSignIns`, `AccessoSito` → `SiteSignIn`, `CollegaApp` → `ConnectApp`, `Colore` → `AccentColor`, `Conto` → `Countdown`. Il componente dentro il file ha ancora il nome italiano.
- Calendario, diviso qui e intero nella madre: `calendar.rs` → `calendars/format/` (resta `crate::calendar`), `caldav.rs` → `calendars/caldav/`, `components/CalendarView.tsx` → `CalendarView`, `MonthView`, `WeekView`, `EventRow`, `EventSearch` e `useDragEvents.ts`, `EventDialog.tsx` → anche `RemindersField`, `GuestList`, `EventFromMessage`, `Invite.tsx` → `Invites`, `InviteCard` e `invites.ts`, `web/src/calendar.ts` → `calendar.ts`, `eventForm.ts`, `reminders.ts`, `moving.ts`, `services.ts`, `places.ts`.
- `webui/shared/`: `pagine` → `pages`, `scuro` → `darkMode`. `webui/web/test/`: `attesa` → `sendDelay`, `autosalva` → `autosave`, `calendario` → `calendar`, `collegaApp` → `connectApp`, `iscrizioni` → `subscriptions`, `lingua` → `language`, `loghi` → `logos`, `novita` → `features`, `pagine` → `pages`, `scuro` → `darkMode`, `temi` → `themes`, `italiano` → `italian`.

Nelle tabelle qui sopra i nomi sono senza cartella: dove sta ogni file lo dice la sezione "Cartelle, file e README".

Non rinominati apposta, perché li usano il server acceso, l'app o Google e Microsoft: variabili `POSTA_*`, comandi del programma (`copia`, `verifica`, `ripristina`…), indirizzi `/api`, `/auth`, `/informazioni`, `/privacy`, cartella `/dati`, SQL delle migrazioni. Funzioni, tipi e variabili dentro il codice hanno ancora i nomi italiani dell'originale, così le unioni restano possibili: che cosa fa ogni file è in `server/README.md`.

## Cartelle, file e README (regola dell'utente, 28/12/2026)

Nella madre i file stanno tutti insieme; qui in cartelle per componente, ognuna con il suo README. **Leggere queste tabelle prima di cercare un file o di crearne uno.** `x/` è una cartella: che cosa c'è dentro lo dice il README del componente.

Server, in `server/src/` (fuori resta solo `main.rs`):

| Cartella | Che cosa c'è |
|---|---|
| `http/` | Che cosa risponde il server: `api/`, `mcp.rs`, `pages.rs`, `updates.rs`, `openapi` |
| `access/` | Chi entra: `auth.rs`, `passkey.rs`, `users.rs`, `oauth.rs` |
| `mail/` | La posta: `mailbox/`, `imap/`, `message/`, `compose.rs`, `signatures.rs`, `query.rs`, `contacts.rs`, `openings.rs`, `networks.txt`, `drives.rs`, `discover.rs`, `zip.rs` |
| `sorting/` | Mettere in ordine la posta: `topics/`, `links.rs`, `rules.rs`, `spam.rs`, `subscriptions.rs`, `habits.rs` |
| `content/` | Che cosa c’è in un messaggio: `sanitize/`, `css.rs`, `images.rs`, `icons.rs`, `trackers.rs`, `check/`, `virus.rs`, `codes.rs`, `invoices/` |
| `calendars/` | Calendari: `format/`, `caldav/`, `scheduling/`, `calendar_alerts.rs`, `suggest.rs`, `places.rs` |
| `transfer/` | Esportare e importare una casella: `export.rs`, `upload.rs`, `archive.rs`, `import.rs`, `mbox.rs`, `names.rs` |
| `alerts/` | Avvisi e lavori di fondo: `hub/`, `push.rs` |
| `storage/` | Che cosa si conserva: `db/`, `cache.rs`, `crypto.rs` |
| `base/` | Ciò che usano tutti: `config.rs`, `language.rs`, `i18n.json`, `network.rs`, `types.rs`, `error.rs` |

Pagina web, in `webui/web/src/` (fuori restano solo `main.tsx` e `App.tsx`); la logica sta nella cartella, le schermate nel suo `components/`:

| Cartella | Che cosa c'è |
|---|---|
| `core/` | Ciò che usano tutte le schermate: `api.ts`, `hooks.ts`, `router.ts`, `routing.ts`, `language.ts`, `i18n`, `dialogs.tsx`, `devices.ts`, `push.ts`, `outcome.ts`, `util.ts`, `ServerDown.tsx`, `ToastView.tsx` |
| `appearance/` | Aspetto: `themes.ts`, `themeColor.ts`, `textSize.ts`, `uiSize.ts`, `columns.ts`, `paneWidths.ts`, `previewLines.ts`, `menuPlace.ts`, `sheets.ts`, `pinch.ts`, `AccentColor.tsx`, `ColumnsButton.tsx`, `PaneDivider.tsx` |
| `sign-in/` | Accesso: `passkey.ts`, `connectApp.ts`, `invitation.ts`, `Login.tsx`, `ConnectApp.tsx`, `Invitation.tsx` |
| `mailboxes/` | Caselle: `accountForm.ts`, `monoLogos.ts`, `logos`, `AccountsDialog.tsx`, `AccountForm.tsx`, `AccountColor.tsx`, `SiteSignIn.tsx`, `Logo.tsx` |
| `list/` | Menu ed elenco dei messaggi: `smart.ts`, `filters.ts`, `messageActions.ts`, `arrivals.ts`, `sticky.ts`, `swipe.ts`, `snooze.ts`, `Sidebar.tsx`, `MessageList.tsx`, `SwipeRow.tsx`, `SearchBox.tsx`, `Avatar.tsx`, `MoveMenu.tsx`, `SnoozeMenu.tsx`, `CategoryMenu.tsx` |
| `reading/` | Il messaggio aperto: `pixel.ts`, `download.ts`, `openAfter.ts`, `print.ts`, `pec.ts`, `pdf.ts`, `Reader.tsx`, `MessageCard.tsx`, `MessageParts.tsx`, `AttachmentChip.tsx`, `MessageFrame.tsx`, `MessageMenu.tsx`, `MessageCheck.tsx`, `AttachmentViewer.tsx`, `PecMessage.tsx`, `InvoiceView.tsx`, `Pixel.tsx`, `QuickButton.tsx` |
| `writing/` | Scrivere e inviare: `recipients.ts`, `replies.ts`, `mailto.ts`, `autosave.ts`, `inlineImages.ts`, `formatting.ts`, `pictures.ts`, `pictureFrame.ts`, `photo.ts`, `links.ts`, `attachmentLimit.ts`, `bigFiles.ts`, `sendDelay.ts`, `openings.ts`, `Composer.tsx`, `Toolbar.tsx`, `PicturePanel.tsx`, `ComposerParts.tsx`, `Recipients.tsx`, `BigFiles.tsx`, `Countdown.tsx`, `OutboxDialog.tsx`, `OpeningsDialog.tsx` |
| `sorting/` | Categorie, regole, spam: `spam.ts`, `Topics.tsx`, `StarRules.tsx`, `SpamSettings.tsx`, `SubscriptionsDialog.tsx` |
| `calendar/` | Calendario: `calendar.ts`, `eventForm.ts`, `reminders.ts`, `places.ts`, `invites.ts`, `moving.ts`, `drag.ts`, `useDragEvents.ts`, `services.ts`, `CalendarView.tsx`, `MonthView.tsx`, `WeekView.tsx`, `EventRow.tsx`, `EventSearch.tsx`, `EventDialog.tsx`, `PlaceField.tsx`, `RemindersField.tsx`, `GuestList.tsx`, `EventLinks.tsx`, `EventFromMessage.tsx`, `Invites.tsx`, `InviteCard.tsx`, `CalendarsDialog.tsx` |
| `offline/` | Senza server: `settings.ts`, `store.ts`, `connection.ts`, `lists.ts`, `search.ts`, `messages.ts`, `files.ts`, `page.ts`, `room.ts`, `collect.ts`, `useCopy.ts`, `OfflineSettings.tsx`, `Away.tsx` |
| `transfer/` | Esportare e importare una casella: `export.ts`, `upload.ts`, `transferText.ts`, `TransferSettings.tsx`, `ExportForm.tsx`, `ImportForm.tsx`, `TransferStatus.tsx` |
| `signatures/` | Firme: `choose.ts`, `useSignatures.ts`, `layouts.ts`, `networks.ts`, `social.ts`, `SignatureSettings.tsx`, `WhereUsed.tsx`, `SignatureEditor.tsx`, `LayoutPanel.tsx`, `SocialPanel.tsx`, `NumberField.tsx`, `SignatureMenu.tsx` |
| `settings/` | Impostazioni: `SettingsDialog.tsx`, `sections.tsx`, `DeviceSettings.tsx`, `MailSettings.tsx`, `NotificationSettings.tsx`, `DevicePush.tsx`, `CalendarSettings.tsx`, `SecuritySettings.tsx`, `AssistantSettings.tsx`, `UserSettings.tsx`, `ServerSignIns.tsx`, `ServerVersion.tsx` |
| `apiDocs/` | Documentazione delle API: `page.ts`, `page.css`, `rules.ts`, `swagger-ui.d.ts` |
| `app/` | La pagina principale: `useMailView.ts`, `useMailActions.ts`, `useWriting.ts`, `useNotices.ts`, `useShortcuts.ts` |
| `styles/` | Stile: `index.ts`, `themes.css`, `base.css`, `sidebar.css`, `list.css`, `reader.css`, `dialogs.css`, `composer.css`, `settings.css`, `responsive.css`, `calendar.css`, `events.css`, `snooze.css`, `connecting.css`, `transfer.css`, `signatures.css`, `accounts.css`, `panes.css` |

- **Nessun file di codice oltre 500 righe**: "lo deve poter leggere una persona". Quando un file ci si avvicina si divide **per argomento**, con un nome che dice che cosa c'è dentro; mai `parte1` e `parte2`, mai righe unite per stare nel limite.
- **Un file nuovo**, anche se arriva dalla madre, va nella cartella del suo componente, con una riga nel README di quella cartella (in inglese e in italiano), nella tabella del README di `server/` o `webui/` e in quella qui sopra. Un componente nuovo: cartella, README bilingue e riga in tutte queste tabelle.
- Spostato, rinominato o tolto un file, si aggiornano nello stesso commit i README, queste tabelle e i percorsi scritti altrove (prove, script, commenti, i `CLAUDE.md` delle due app).
- Lo controlla `webui/web/test/folders.test.ts`, che su GitHub ferma la build.
- **Server**: i moduli si dichiarano in `main.rs` con `#[path = "…"]` e nel codice restano `crate::auth`, mai `crate::access::auth`: è ciò che permette le unioni. Un modulo diviso è una cartella (`storage/db/mod.rs` più `users.rs`, `outbox.rs`…): i pezzi cominciano con `use super::*`, ciò che si passano è `pub(super)`, le prove stanno in `tests.rs` e da fuori resta `crate::db`.
- **Pagina web**: `App.tsx` mette insieme i file di `app/`; in `styles/` l'ordine in `index.ts` conta; i tipi stanno in `webui/shared/types/`, e si importano da `shared/types.ts`.
- Nelle unioni git non segue un file diviso: le modifiche della madre a `archivio.rs`/`db.rs`, `api.rs`, `mailbox.rs`, `App.tsx`, `styles.css` e agli altri file divisi vanno riportate a mano nel pezzo giusto.
- La stessa regola vale nelle tre repo: qui `folders.test.ts`, in `posta-android` e `posta-windows` `folders.py`.

## Che cosa abbiamo cambiato rispetto alla madre

- Tema scelto fra molti, menu a sinistra, niente barra in basso, elenco piatto, loghi dei servizi a un colore.
- Inviati, bozze, spam, cestino e contrassegnate di tutte le caselle insieme (`folder=\Sent`, `\Drafts`, `\Junk`, `\Trash`, `\Flagged` senza casella). Le contrassegnate vengono da più cartelle (`stellate` in `mailbox.rs`; su Gmail da "Tutti i messaggi"), quindi l'indirizzo della pagina porta anche la cartella del messaggio aperto (`in`). "Importante" ora si chiama "Contrassegna".
- Le prime 30 righe di "Tutte le caselle" stanno cifrate in `last_list`: si vedono subito anche dopo un riavvio (`salva_elenco` in `mailbox.rs`). Nella madre niente di ricevuto va su disco.
- **Niente copia della posta su disco**: l'archivio `mail.db` è stato tolto del tutto il 27/12/2026 su richiesta dell'utente (occupava 1,5 GB ed era più lento dei server di posta). All'avvio il file, se c'è, si cancella. Non rimetterlo.
- **Cache piccola** (`cache.rs`, `dati/cache.db`, `POSTA_CACHE_MB`, 150 di serie), chiesta dall'utente al posto dell'archivio: righe degli elenchi già visti (`metti_righe`, circa 1 KB l'una: senza, ogni pagina le richiede ai server di posta), messaggi aperti (fino a 2 MB), quelli arrivati nell'ultimo giorno (`prepara_letture`), immagini dei messaggi aperti e risultati delle ricerche ripetute (`tieni_ricerca`, risposti con `quick=1` come `stale`). Una scrittura per messaggio, nessun indice di parole; piena, esce ciò che non si usa da più tempo. È una copia: per cambiare le tabelle basta alzare `VERSIONE`. Un messaggio si apre da qui senza chiedere alla casella solo se era in un elenco negli ultimi 15 minuti (`stato_noto`, `viste`). Le immagini dei messaggi dell'ultimo giorno si scaricano all'arrivo (`prepara_immagini`), scelta dell'utente del 27/12/2026: stesse regole dell'apertura, pixel di tracciamento sempre fuori, niente per ciò che sembra spam.
- Il controllo di virus e truffe parte da solo aprendo un messaggio, tranne quelli scritti da noi, e l'avviso si apre da solo se l'esito è `warning` o `danger` (`daMostrare` in `MessageCheck.tsx`; vedi Regole). L'esito resta cifrato in `checks`, una volta per messaggio (`once` in `/api/message/check`); se cambiano le regole in `check.rs` si alza `VERSIONE`.
- Il controllo guarda anche che cosa chiede il messaggio (`richieste` in `check.rs`): fretta su account, pagamenti e pacchi, ricatti in criptovaluta, IBAN cambiati, moduli con password negli allegati. La fretta da sola non basta mai: serve un nome finto, un sito dove chiunque pubblica o un mittente non verificato. Lo stesso indizio pesa in "Sembra spam" (`mette_fretta`).
- Regole che contrassegnano da sole le mail in arrivo per parole in oggetto, testo o mittente (`rules.rs`, `StarRules.tsx`, `/api/star-rules`): cifrate in `star_rules`, con un segno per casella (`star_state`) così ogni messaggio si guarda una volta. Le contrassegnate non lette (`/api/starred/unread`) hanno un numero in evidenza nel menu e, sul telefono, una stella in alto.
- Categorie (`topics.rs`, `links.rs`, `Topics.tsx`, `Categories.kt`, `/api/topics`; nel codice "topics", perché `/api/categories` sono i gruppi della posta smart): 14 di serie, che si possono eliminare e rimettere, più quelle aggiunte a mano con regole. Decide nell'ordine: ciò che l'utente ha detto del messaggio, le regole, ciò che ha detto del mittente, gli indizi di `SERIE`, poi un modello bayesiano che impara dai casi sicuri. Ogni mail si legge una volta sola e resta un collegamento in `posta.db` (`topic_links`: dove sta, arrivo, letta, impronte di categoria e mittente, il motivo `how`; circa 100 byte). Il modello sta cifrato in `topic_learned`, con un limite di parole. Un elenco si chiede con `folder=\Topic:<id>`: le righe si chiedono ai server di posta, e anche la ricerca dentro una categoria. Una categoria si può togliere solo dal menu (`hidden`, `/api/topics/{id}/menu`).
- Riempimento delle categorie (`aggiorna_argomenti` in `mailbox.rs`): ogni 10 minuti, solo se nessuno usa la posta da un minuto (`usata` in `auth.rs`: le richieste che le pagine fanno da sole non contano) e il carico della macchina è basso (`carico_alto`). Dopo un cambio di regole le mail si segnano `again`: le ultime 1000 si riguardano subito se le righe sono già a portata, le altre con calma. Dopo le prime 2000 si riguardano una volta quelle rimaste senza categoria (`matura`).
- Deve girare anche con meno di 1 GB di memoria e un disco lento: ciò che si chiede spesso su tutte le righe passa da un indice (`topic_links_topic`), il database si tiene occupato per poco e chi aspetta cede il posto (`occupa` in `cache.rs`, `CORSIE` in `main.rs`).
- La ricerca chiede solo ai server di posta e mostra i risultati man mano: `fast=1` aspetta 400 ms (`PAZIENZA_CERCA`), chi è in ritardo finisce in `pending` e la pagina dopo si unisce alla stessa ricerca (`cercate` in `mailbox.rs`) invece di rifarla.
- Ricerca con filtri (`query.rs`: `da: a: cc: oggetto: testo: ha:allegato è:nonletto dopo: prima:`, e `casella:`, che sceglie a quali caselle chiedere e non arriva ai server di posta), capiti in italiano, inglese e tedesco insieme; le stesse parole stanno in `filters.ts` e in `Filters.kt` dell'app. Le ultime 50 ricerche stanno cifrate in `searches` (`/api/searches`), uguali su tutti i dispositivi; si salvano con Invio o scegliendo una voce (`SearchBox.tsx`).
- Ogni casella ha più collegamenti (`linea_*` in `mailbox.rs`), così chi legge non fa la coda dietro ai lavori lunghi; "segna tutto letto" ha il suo. Nel registro: una riga per richiesta (`diario` in `api.rs`, mai ricerche, indirizzi o identificativi), chi tiene occupato un collegamento e chi lo aspetta (`chi`, `davanti`), aperture, ricerche, e lo stato ogni 5 minuti.
- Foto dei mittenti salvate cifrate in `dati/icone.db` (`icons.rs`), una per indirizzo e una per sito: 30 giorni, 3 se non c'è. Si cercano all'arrivo della posta (`prepara_foto` da `hub.rs`); gli elenchi dicono la versione (`photo` in `from[0]` e `to[0]`: assente = mai cercata, vuota = non c'è), così pagina e app non chiedono a vuoto. Dalla 1.15 sono sempre PNG da 128 al massimo (`normale` in `images.rs`): Android e PC non disegnano SVG e ICO. Ordine: Gravatar, Libravatar, logo BIMI, `favicon.ico` del sito, DuckDuckGo (vede solo il nome del sito). Niente elenchi di marchi a mano. `DOMINI=… cargo test loghi_veri -- --ignored --nocapture` le prova con Internet vero.
- Sul telefono i riquadri che salgono dal basso si chiudono con la × o trascinandoli giù (`sheets.ts`, `PullBox.kt`): solo quelli con la maniglietta, mai le schermate intere (mail aperta, nuovo messaggio).
- Anteprime dell'elenco senza riempitivi (`&zwnj;` e simili, `una_riga` in `message.rs`); se i primi 3 KB sono solo stile se ne leggono 64. Elenco e notifiche mostrano solo parole (`solo_parole`): via tag, indirizzi tra parentesi, `[image: …]` e righe di trattini; di un indirizzo scritto da solo resta il sito. La mail aperta, le regole e i codici usano invece il testo intero. Se cambia, si alza `VERSIONE` in `cache.rs`, altrimenti le righe già viste restano come prima.
- La posta nuova entra in dissolvenza e quella eliminata esce così, mentre le altre righe scorrono al loro posto (`arrivals.ts`, `muovi` e `sfuma` in `MainActivity.kt`).
- Scrivendo, il riquadro di un destinatario mostra il nome e, toccato, l'indirizzo. Tenuto premuto torna testo da correggere.
- "Segna tutto come letto" vale anche per spam, contrassegnate e categorie, e chiede conferma due volte; sul telefono sta accanto al numero dei messaggi da leggere. Dopo 8 secondi il server risponde `pending` e continua da solo, poi manda l'evento `readAll` (senza annulla). L'app deve reggere entrambi.
- Le mail che l'utente apre di solito si scaricano prima (`habits.rs`, `prepara_letture` in `mailbox.rs`): filtro bayesiano su aperte e ignorate per un giorno, impronte in `habit_words` e `habit_messages`, messaggi solo in memoria.
- Elenchi preparati e "segna tutto" usano un collegamento a parte (`linea_fondo`); su Gmail la posta in arrivo non si riapre ogni volta.
- Colore delle caselle: 24 tonalità più una libera; a una casella nuova se ne propone uno lontano dagli altri, senza obbligo (`suggerisciColore` in `util.ts`, `AccountColor.tsx`).
- Voce di menu "Pixel di lettura" (`/api/tracked`, `OpeningsDialog.tsx`; `/api/tracked/forget` toglie una mail dalla lista e smette di seguirla; `/api/tracked/open` dice l'indirizzo della mail esatta negli Inviati, trovata dal Message-ID: mai cercare per oggetto, "7" o "Re: ciao" non portano da nessuna parte): le mail inviate con il pixel e se sono state aperte. Oggetto e destinatari stanno cifrati in `tracked.detail`; quelle vecchie si ritrovano negli Inviati.
- Letture vere e programmi (`openings.rs`, dalla 1.16.4): un'apertura è automatica (`auto_opens`) nei primi 2 minuti dalla partenza vera (`left_at`; 20 s per il proxy di Gmail), dalle reti di `networks.txt` (data center e filtri; mai i proxy di Google, dove c'è qualcuno che legge) o da programmi noti; chi segue l'esca `/i/<segno>.htm`, il collegamento attorno al pixel, annulla l'apertura appena contata. L'indirizzo si guarda al volo e non si salva mai. Nel registro, a ogni richiesta, solo `pixel richiesto` con i secondi dalla partenza e il motivo per cui sembra automatica (`docker logs … | grep pixel`).
- Antivirus integrato (`virus.rs`, dalla 1.17): regole YARA Forge preparate da `posta regole` in `dati/antivirus`, file letti da `posta esamina` (processo isolato, un controllo alla volta); con `POSTA_ABUSE_CHIAVE` anche impronte di MalwareBazaar e siti di URLhaus. `blocked` nell'esito del controllo: nomi degli allegati che le app aprono solo dopo una conferma. Chi cambia le regole di `check.rs` alza `VERSIONE`.
- Larghezza di menu ed elenco da trascinare, diversa per ogni dispositivo (`paneWidths.ts`, `PaneDivider.tsx`).
- Il pixel di lettura si chiede a ogni invio (no, nascosto, con avviso), oppure, spenta la scelta `askTracking` in Impostazioni, Scrittura, si mette con l'occhio in fondo a chi scrive. Mai di serie: ogni messaggio nuovo parte senza.
- Comandi del messaggio (archivia, sposta, elimina, posticipa, stampa…) tutti in "Altro" (`MessageMenu.tsx`, `comandi()` in `Reading.kt`); fuori restano solo "Rispondi" e "Rispondi a tutti", piccoli in basso a destra, con il nome tenendo premuto (`QuickButton.tsx`).
- Sul telefono (sito e app) la mail aperta prende tutto lo schermo: oggetto accanto a "Indietro", al massimo su due righe, intero toccandolo; i tasti per rispondere stanno sopra la mail, in basso a destra.
- Se il server non risponde (rete assente o 502-504 del proxy, senza `error` nel testo) all'avvio c'è una pagina con "Riprova", che ritenta da sola ogni 5 secondi (`ServerDown.tsx`, `senzaServer` in `MainActivity.kt`, `irraggiungibile` in `Api.kt`). A pagina già aperta un errore di `/api/me` non la toglie.
- "Rispondi a tutti" si vede solo se la risposta andrebbe a più di un indirizzo, i nostri esclusi (`aTutti` in `replies.ts` e in `Models.kt`).
- Solo nell'app: dimensione di tutta l'interfaccia con anteprima (`grandezza` in `SettingsScreen.kt`), avvisi anche con "Non disturbare" (`disturbo`), messaggio originale visibile e modificabile sotto risposte e inoltri (`cambiaOriginale` in `Compose.kt`; sul sito c'era già).
- A, Cc e Ccn su righe separate, ogni indirizzo in un riquadro, sia in lettura sia in scrittura (`Recipients.tsx`, `recipients.ts`, `Recipients.kt`). Al server arriva lo stesso testo separato da virgole di prima. In lettura, con più caselle, sotto i nomi c’è l’indirizzo di quella che ha ricevuto (`CasellaDi`, `inside` in `Reading.kt`); aprendo la testata un riquadro dice tutto (`Dettagli`, `whoAll`).
- Peso degli allegati: si controlla quando si sceglie il file e di nuovo all'invio (`limite_allegati` in `compose.rs`, `/api/send-limit`, `attachmentLimit.ts`, `Weight.kt`). Il limite è quello che il server SMTP dichiara, tolto l'aumento della codifica; se non lo dichiara 18 MB, con Outlook 20, mai più di `POSTA_MAX_ALLEGATI_MB`. L'avviso d'invio dice "con 2 allegati (4.2 MB)".
- "Posta smart" si propone solo nella posta in arrivo: altrove il menu del titolo ha "Tutti i messaggi" e "Da leggere" (`smartPossible`).
- File che superano il limite: su Google Drive o OneDrive dell'utente, con un link di sola lettura nella mail (`drives.rs`, `bigFiles.ts`, `BigFiles.tsx`, `BigFiles.kt`). Prima si spiega e si chiede. Il file passa dal server a pezzi da 10 MB, mai intero né su disco; se la rete cade si riparte da dove è arrivato. Permesso a parte (`Scopo::File`): `drive.file` e `Files.ReadWrite`; collegamenti cifrati in `drives`, caricamenti in memoria. Buttando il messaggio i file si cancellano.
- Indirizzi suggeriti mentre si scrive (`contacts.rs`, `/api/recipients`): letti in background dalla posta in arrivo e dagli Inviati, dopo le liste delle iscrizioni e sullo stesso collegamento; prima chi riceve posta dall'utente. Rubrica cifrata in `contacts`, una per casella, senza newsletter.
- Pixel in arrivo: icona con i dettagli e permesso per indirizzo o dominio (`pixel_allowed`).
- Le app ricevono gli avvisi anche con la pagina aperta davanti sul computer: tacciono solo i browser (`spingi_altrove` in `hub.rs`). Nella madre tacevano tutti e la mail non si annunciava più.
- Avvisi alle app uno per messaggio (`items` e `account` nel contenuto, `una_per_una` in `hub.rs`), così l'app li raggruppa per casella; ai browser ne arriva sempre uno solo, senza `items`.
- Elenchi preparati prima del clic (`scalda` in `mailbox.rs`) e pagina dopo letta in anticipo mentre si scorre (`anticipa`). Ogni 10 minuti si rifà tutto anche se non arriva posta (`GIRO` in `hub.rs`): elenchi, cartelle, pixel inviati e i periodi del calendario guardati da poco (`ripassa` in `caldav.rs`, solo in memoria; `fast=1` in `/api/events` dà subito quelli pronti con `stale`, poi si richiede). La pagina legge calendario, iscrizioni e pixel prima del clic (`usePronti`).
- Barra di scrittura (1.23.0): tutto ciò che fa al testo sta in `webui/web/src/writing/formatting.ts`, senza React; `Toolbar.tsx` la disegna. Il programma per PC usa lo stesso file tradotto in JavaScript (`src/writing/formatting.js` là): si cambia qui e si rigenera di là. Usa i comandi del browser, così Ctrl+Z funziona, e corregge subito dopo i valori segnaposto. Le prove girano in un Chrome vero (`webui/web/test/formatting.page.js`): su GitHub sempre, in locale solo se c'è il browser. Ciò che la barra produce deve passare da `pulisci_in_uscita`: prova `in_uscita_resta_cio_che_fa_la_barra`.
- In Iscrizioni si guarda solo la posta degli ultimi 3 mesi (`FERMA` in `subscriptions.rs`), e solo quella che la classifica dice newsletter. Le caselle si leggono in anticipo ogni 30 minuti (`liste_pronte`), non all'apertura della pagina. Chi ha accettato la disiscrizione non compare più (`ha_smesso`): lo decide il server, per tutte le app; le sue mail restano dove sono. Torna, con la data della richiesta, solo se scrive ancora oltre 3 giorni dopo (`PAZIENZA`). Vale anche per la disiscrizione che parte per mail: quando un messaggio lascia il server, `disdette_per_mail` lo confronta con i `mailto` delle liste. La mail aperta di un mittente già disdetto ha `unsubscribedAt`: le tre app dicono solo "È una newsletter: ti sei già disiscritto", senza pulsanti. Per "Sul sito" non si può sapere se la richiesta è andata a buon fine, quindi il riquadro resta. Quando arriva posta (`arrivata`, da `hub.rs`) la casella si rilegge all'apertura della pagina.
- In "Tutte le caselle" ogni riga ha il logo del servizio nel colore della casella, sotto l'orario, al posto della barretta.
- Sul computer tre colonne o due (`columns.ts`, `ColumnsButton.tsx`, `data-solo` su `.app`): con due la mail aperta prende il posto dell'elenco. La scelta sta in Elenco, per dispositivo; con tre un tasto nasconde l'elenco per il momento e sta solo sopra l'elenco; nella mail c'è soltanto mentre l'elenco è nascosto (`tastoQui`, chiesto dall'utente, uguale sul PC); con due il tasto non c'è (si chiude la mail).
- Righe di anteprima nell'elenco, da nessuna a 5, per dispositivo (`previewLines.ts`, `Dati.righe`); il server manda 320 caratteri (`ANTEPRIMA` in `message.rs`).
- Dimensione del testo in Impostazioni, Aspetto, diversa per ogni dispositivo (`textSize.ts`): il foglio di stile resta in pixel e li moltiplica la build (`webui/web/scaleFonts.ts`).
- Dimensione di tutta l'interfaccia, 80-130%, per dispositivo (`uiSize.ts`): è `zoom` su `html`; le misure in `vh`/`vw` le corregge la build (`scalaSchermo`), le posizioni del puntatore `daSchermo`.
- Con le dita, sullo schermo o sul touchpad, si ingrandisce solo il messaggio (`pinch.ts`), mai la pagina: nemmeno con Ctrl e rotella (restano Ctrl + e −). Per questo il riquadro ha `allow-same-origin`: **mai aggiungere `allow-scripts`**, insieme annullano l'isolamento (una prova lo controlla).
- Voci comuni del menu (Tutte le caselle, Contrassegnate, Calendario…) sopra o sotto le caselle, con anteprima in Impostazioni, Elenco; diverso per ogni dispositivo (`menuPlace.ts`). Nel messaggio lo sfondo bianco o scuro è un'icona in testata, versione HTML e solo testo stanno in cima ad "Altro", affiancate (`versioni` in `Vista.kt`).
- `verifica` e `ripristina` funzionano anche con caselle collegate da Google o Microsoft (`casella_in_chiaro` in `db.rs`).
- Google e Microsoft si accendono al primo avvio o da Impostazioni, Accessi: può farlo solo chi gestisce il server (`server_oauth`, segreto cifrato). La configurazione del server, se c'è, vince. Finché il calendario di Google non è collegato, Accessi mostra i passi che mancano (`AvvisoCalendari`); lo stesso per Google Drive (`AvvisoDrive`, `/api/drives/check`), e l'avviso sparisce quando l'API è accesa e Drive è collegato; prima di andare da Google si spiega l'avviso "app non sicura" (`AvvisoGoogle`).
- **Difesa dal login a forza bruta, fatta il 26/12/2026** (`Limiti` in `auth.rs`): blocchi sempre più lunghi per chi insiste (15 minuti, 1 ora, 6 ore, 24 ore), al massimo un'ora per quelli legati al solo account, limite per nome da 100 a 50, avviso al proprietario ed evento `login-blocked` in "Attività recente". Nella madre il blocco dura sempre 15 minuti e non avvisa. Numeri e motivi in `server/README.md`; i conteggi stanno in memoria.
- Classifica (`categoria` in `message.rs`): un indirizzo da programma (`updates@`, `no-reply@`) o un oggetto su ordini, pagamenti, scadenze e accessi non è una newsletter, nemmeno con `List-Unsubscribe`. Vale prima di tutto ciò che dice l'utente ("Non è una newsletter"). `unsubscribe` arriva solo per le newsletter.
- Impostazioni divise in dieci sezioni, uguali e con lo stesso colore su sito, Android e PC (`SEZIONI` in `sections.tsx`, `Sections.kt`, `sections.rs`): Aspetto, Elenco, Lettura, Scrittura, Filtri, Notifiche, Sicurezza, Assistenti, Utenti, Accessi e aggiornamenti; il PC ha in più "Questo computer". Una scelta nuova va nella sezione che dice dove se ne vede l'effetto. Cambiando sezione la pagina scorre di lato, verso quella scelta, e sta ferma con `prefers-reduced-motion`. Una sezione o un colore si cambia nelle tre repo insieme.
- Gli avvisi mostrano di serie mittente, oggetto e inizio del messaggio (`notificationContent` = `preview`); nella madre è `minimal`. La versione con privacy si sceglie in Impostazioni, Notifiche.
- "Invia ora" accanto ad "Annulla" nell'avviso che conta i secondi prima dell'invio (`ToastView.tsx`).
- Allegati `.eml` letti nella pagina e nell'app (`/api/attachment/message`, `messaggio_allegato` in `mailbox.rs`, `AttachmentViewer.tsx`, `Attachments.kt`): `inside=0.2` è la strada dentro un messaggio allegato. Immagini esterne solo a richiesta, pixel mai. I PDF si leggono solo sul sito e su schermi larghi (`view=pdf`, con il lettore del browser): è l'unica risposta che si può mostrare in un riquadro.
- Fatture elettroniche (`invoices.rs`, `/api/attachment/invoice`, dall'1.16): FatturaPA anche `.p7m`, UBL, CII (anche dentro un PDF), Facturae, KSeF, ebInterface, Finvoice, ISDOC, NAV, e-arve. Si leggono nel processo isolato (`fatture_a_parte` in `sanitize.rs`) e il server dà sezioni e righe già tradotte: pagina e app le disegnano e basta (`InvoiceView.tsx`, `Attachments.kt`, `header.rs` del PC). Un formato nuovo entra con il suo esempio inventato in `server/tests/invoices`. La firma non si controlla, e lo si dice. Manca eSLOG.
- "Scarica tutti" da due allegati in su: la pagina prende uno zip (`zip.rs`, `/api/attachments/zip`), le app scaricano i file uno a uno in una cartella con l'oggetto. Aprire da soli i file appena scaricati è una scelta del dispositivo: di serie solo i PDF, mai niente dallo spam (`openAfter.ts`, `Downloads.kt`, `file.rs` del PC).
- "Stampa" ed "Esporta in PDF" in "Altro" (`print.ts`, `pdf.ts`, `PrintOut.kt`): in una conversazione si chiede se una mail o tutte (solo sul sito). Sul sito il PDF lo scriviamo noi e si scarica: il browser disegna ogni foglio (SVG in un canvas) e sopra c'è il testo invisibile da cercare e copiare; se il browser non sa disegnarlo resta la finestra di stampa. Nell'app lo fa la stampa di Android.
- Lo sfondo di `<body>` della mail resta (`corpo_in_blocco` in `sanitize/`) e su foglio chiaro le regole `prefers-color-scheme: dark` del messaggio non valgono (`senzaBuio` in `srcdoc.ts` e in `Page.kt`): scrivevano in bianco sul bianco. Nell'app non valgono mai, e si toglie anche `color-scheme`: con quello Android non scurisce la mail e il foglio resta bianco.
- Codici monouso (`codes.rs`): `code` nel dettaglio del messaggio e negli avvisi, mai con il contenuto "minimal". Si copiano con un tocco.
- Menu stretto: solo le caselle, senza cartelle; allargato, ognuna torna aperta o chiusa come era (`caselleChiuse` in `Sidebar.tsx`, per dispositivo).
- Nel menu ogni casella ha un riquadro con un velo del suo colore, su uno sfondo un po' diverso dall'elenco.
- La posta di servizio (`help@`, `support@`, `account@`, domini `acct.` e `account.`) non è una newsletter solo perché ha `List-Unsubscribe`, e non propone di disiscriversi (`di_servizio` in `message.rs`).
- **Calendario** (1.24.0): inviti, promemoria, ricerca, trascinamento ed evento da una mail vengono dalla madre, divisi in file più piccoli. Di nostro: le notifiche del calendario hanno una sezione tutta loro nelle Impostazioni (`CalendarSettings.tsx`, `calendar_alerts.rs`) e quelle della posta si spengono da sole (`mailAlerts`); la ricerca dei luoghi (`places.rs`, `PlaceField.tsx`) passa dal nostro server, usa Photon su dati OpenStreetMap e si cambia o si spegne con `POSTA_LUOGHI`. Le preferenze che un'app vecchia non conosce restano com'erano (`RESTANO` in `http/api/preferences.rs`): aggiungere lì quelle nuove.
- **Posta senza server** (1.25.0, `webui/web/src/offline/`): dalla madre, divisa in file e cambiata. Di nostro: 90 giorni di serie, giorni e spazio massimo scritti a mano, quanto occupa, ogni quanto si aggiorna e dopo quanto usa la copia; allegati già aperti, tenuti dal service worker; un errore del servizio della casella non fa dire "server non raggiungibile" (`absent` in `ApiError`). Spenta di serie, per dispositivo. Una chiamata nuova che serve anche senza server passa da `kept` in `core/api.ts`; un file nuovo della pagina entra da solo in `offline.json` (`offlineFiles.ts`).
- **PEC** (1.26.0, `mail/message/pec.rs`, `reading/pec.ts`, `PecMessage.tsx`): dalla madre, il messaggio vero (`postacert.eml`) al posto della busta, e che cosa dice una ricevuta. Di nostro: l'originale si tiene anche senza server; una busta di un gestore noto (`GESTORI`) non è più spam né "nome finto" per lo scudo (`per_conto_di`): nota tranquilla solo se il mittente è verificato, sennò arancione. La firma del gestore non si verifica, e lo diciamo sempre.
- **Firme** (1.27.0, nostre: `mail/signatures.rs`, `db/signatures.rs`, `webui/web/src/signatures/`): con un nome, globali o di una casella; quale usare sta nella preferenza `signatureUse`. `signature` e `signatures` (solo testo) restano per le app e le riscrive il server (`fill_texts`): un'app vecchia che cambia il suo testo lo tiene fino alla prossima modifica dal sito. Nel messaggio la firma è `<div class="posta-firma">`, anche vuota: è il suo posto. Solo le classi in `SEGNI` (`sanitize/`) passano in uscita. Le icone sono PNG, perché Gmail e Outlook non mostrano gli SVG.
- **Foto nel testo** (1.27.0): `pictures.ts` (dove stanno) e `pictureFrame.ts` (cornice), senza React perché li usi anche il PC. Le prove girano in un browser vero (`pictures.page.js`). Niente posizione libera: `position` è vietata, e gli altri programmi la perderebbero.
- **Esportare e importare** (1.26.0, `server/src/transfer/`, `webui/web/src/transfer/`): dalla madre, diviso in file. L'esportazione non tocca il disco; l'importazione tiene il file in `dati/importa/` finché dura (cancellato alla fine, se la si ferma, dopo un giorno, al riavvio): è l'unica eccezione a "niente posta su disco". Di nostro: le regole non toccano la posta importata (`solo_arrivati` in `hub/imported.rs`). Nelle cartelle importate l'elenco va per data (`mixed_folders`, `by_date.rs`).
- Calendario di Yahoo via CalDAV e indirizzi Yahoo di tutti i paesi (`YAHOO` in `accountForm.ts`). Niente pulsante "Continua con Yahoo": Yahoo dà quell'accesso solo a chi firma un accordo commerciale.
- **Più utenti (1.20.0, `users.rs`, `UserSettings.tsx`, `Invitation.tsx`)**, preso dalla madre 0.32.0 e cambiato; la sezione è anche nelle app (`Users.kt` da Android 1.25, `src/users.rs` da PC 1.19.0), che la mostrano solo se `/api/me` dice `role`. Un proprietario (`users.role`, uno solo per indice), che può cedere il server e nominare più gestori; nella madre gestisce solo il primo iscritto. I gestori invitano, fanno rientrare, eliminano e cambiano i limiti di chi non gestisce, mai fra loro (`sotto` in `users.rs`, `azioni` nella pagina, `UserRules.actions` su Android, `actions` sul PC: vanno cambiate insieme). `manager` in `/api/me` è vero per proprietario e gestori: lo usano le app; `role` dice quale.
- Limiti per utente (`Tetti`): caselle, messaggi al giorno, MB di mail tenute pronte. Di serie 5, 200 e 50, cambiabili dalla pagina per tutti o per uno; 0 è senza limite, `NULL` come tutti, il proprietario non ne ha. Abbassarli non toglie nulla, tranne la copia veloce, che si sfoltisce nel giro di 10 minuti. Un invio si conta entrando in uscita e si rende se non parte (`ritira_uscita`, non `togli_uscita`).
- **Rispondere e inoltrare tengono le foto già viste** (1.20.0): `remote=0`, con cui sito e app chiedono una mail da citare, non scarica niente ma lascia le immagini che l'utente ha già aperto (`gia_scaricate` in `images.rs`), incorporate; i pixel spia restano fuori. Nella madre spariscono tutte. Di una mail grande quelle interne le aggiunge la pagina (`conLeFoto`) e il PC (`embed`); **manca in Android** (`Compose.kt`).
- Password da 8 caratteri, nessun promemoria sulla verifica in due passaggi, finestre nostre al posto di quelle del browser (`dialogs.tsx`).

- **Documentazione delle API** (`server/api-docs`, `/api/openapi.json`, pagina `/api-docs/`, `docs/api`): scelta dell'utente del 28/12/2026, dentro Posta (dopo l'accesso) e nella repo, in italiano e inglese; dalla pagina si provano solo le GET. Una rotta nuova o cambiata si descrive in `paths.mjs` e `schemas.mjs`, poi `node server/api-docs/build.mjs`: senza, `apiDocs.test.ts` fallisce. I file in `server/src/http/openapi` e `docs/api` non si toccano a mano. Swagger UI si installa sempre con `--ignore-scripts` (una sua dipendenza manda statistiche all'installazione).

## Regole

- **Scudo arancione o rosso: aprendo la mail l'avviso con i motivi compare da solo**, senza toccare niente. Vale per sito, Android e PC, e per ogni esito diverso da `ok`; con il verde resta chiuso dietro lo scudo. Chi legge lo può chiudere, ma riaprendo la mail ricompare. È stato chiesto più volte: non tornare a mostrarlo solo per il rosso. Qui lo decide `daMostrare` in `MessageCheck.tsx`, prova in `messageCheck.test.ts`.
- **I loghi accanto alle mail non si tolgono**: in «Tutte le caselle» ogni riga dell'elenco ha, in fondo alla riga dell'oggetto, il logo del servizio della casella nel suo colore (sito: `LogoMono` in `MessageList.tsx`; PC: `r.logo` in `ui/mail.slint`; Android: `Logos.mono` in `MessageList.kt`), e a sinistra la foto o il logo del mittente. Vale per sito, Android e PC, uguali. Sul PC mancava (c'era solo una riga colorata) e l'utente l'ha chiesto il 29/12/2026: chi tocca l'elenco confronta le foto delle schermate con il sito prima di pubblicare.
- Ogni cosa nuova esce con le sue prove: Rust accanto al codice, web in `webui/web/test`, server vero in `server/tests/e2e`.
- Commenti nel codice in inglese; un README bilingue (inglese e italiano) per ogni componente, da aggiornare insieme al codice.
- I testi sono in italiano nel codice, dentro `tr`; inglese e tedesco in `webui/web/src/core/i18n` e `server/src/base/i18n.json`. Una prova fallisce se ne manca o ne avanza uno.
- Non compilare sul Raspberry né sul server: Rust e immagine li fa GitHub Actions. Per la pagina web basta un contenitore `node:22-slim`.
- **La repo è pubblica**: commit, rami, registri e artefatti delle pipeline li vede chiunque.
- Niente segreti, indirizzi veri o dati personali nel codice, nelle prove e nei commit; come esempio `posta.example.com`.
- Nei commit nessun riferimento a strumenti di scrittura automatica.

## Provare e pubblicare

Per saltare le prove, solo se lo chiede l'utente: push con `[skip ci]`, poi `gh workflow run build.yml -f tests=false`. Il push su `main` avvia `.github/workflows/build.yml`: prove Rust, prove web, immagine, prove del server con il programma dell'immagine. Le librerie Rust restano in cache finché non cambia `Cargo.lock`; una volta a settimana si rifà tutto da zero, per prendere gli aggiornamenti delle immagini di base. I soli `.md` non lo avviano. `release.yml` è dell'autore e parte solo con le etichette `v*`: qui non si mettono.

A prove verdi si scarica l'artefatto `image` (immagine `posta-webui:<versione>`), lo si carica sul server con `docker load` e si riavvia il compose. Prima: copia del database con `/posta copia` ed etichetta di riserva sull'immagine in uso.
