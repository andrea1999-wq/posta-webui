# Posta: codice comune (repo privata)

Webmail personale con server in Rust, pagina web in React e app per Android, Windows e Linux. Qui sta tutto il codice; le repo
pubbliche si generano da qui e non si modificano a mano.

## Le repo e come sono legate

| Repo pubblica | Che cos'è | Da dove viene |
|---|---|---|
| `posta-webui` | Server Rust, pagina web, immagine Docker, guida | `server/`, `webui/`, `deploy/`, `docs/`, `public/webui/` |
| `posta-android` | App nativa in Kotlin | `android/`, `public/android/` |
| `posta-windows` | App nativa per Windows e Linux (Rust, Slint) | `app/`, `public/windows/` |
| `posta-ios` | Solo la guida: su iPhone e iPad va la pagina web | `public/ios/` |

Dal 29/12/2026 server e pagina web stanno insieme in `posta-webui`, con il lavoro di `vinciraia99`; `posta-api` è chiusa e privata.

`node scripts/pubblico.mjs NOTE.md` prepara le repo e si ferma se trova un dato personale.
`node scripts/pubblica.mjs NOTE.md webui=1.29.0 windows=1.24.0 android=1.31` pubblica quelle nominate, una dopo l'altra, aspetta le prove e firma il server.
Dal 30/12/2026 ogni parte ha la sua numerazione, la stessa di `vinciraia99` (`versions.json`). Le app riconoscono il server con `Mail.has` e `state::has`: sotto la 1 vale la vecchia numerazione comune, dalla 1 quella del server.
**Le prove girano solo su GitHub**, mai in locale: dopo due fallimenti sullo stesso punto ci si ferma e si chiede.

## Cartelle, file e README

Ogni componente ha la sua cartella, con un README. **Leggere queste tabelle prima di cercare un file o di crearne uno.**
`x/` è una cartella: che cosa c'è dentro lo dice il README del componente.

Server, in `server/src/` (fuori resta solo `main.rs`):

| Cartella | Che cosa c'è |
|---|---|
| `http/` | Che cosa risponde il server: `api/`, `mcp/`, `pages.rs`, `updates.rs`, `openapi` |
| `access/` | Chi entra: `auth.rs`, `attempts.rs`, `passkey.rs`, `users.rs`, `oauth.rs` |
| `mail/` | La posta: `mailbox/`, `imap/`, `message/`, `compose.rs`, `signatures.rs`, `office.rs`, `clicks.rs`, `replies.rs`, `away.rs`, `query.rs`, `contacts.rs`, `openings.rs`, `networks.txt`, `drives.rs`, `discover.rs`, `zip.rs` |
| `sorting/` | Mettere in ordine la posta: `topics/`, `links.rs`, `rules.rs`, `spam.rs`, `subscriptions.rs`, `corrections.rs`, `habits.rs` |
| `content/` | Che cosa c’è in un messaggio: `sanitize/`, `css.rs`, `images.rs`, `icons.rs`, `trackers.rs`, `check/`, `virus/`, `codes.rs`, `invoices/` |
| `calendars/` | Calendari: `format/`, `caldav/`, `scheduling/`, `calendar_alerts.rs`, `suggest.rs`, `places.rs` |
| `transfer/` | Esportare e importare una casella: `export.rs`, `upload.rs`, `archive.rs`, `import.rs`, `mbox.rs`, `names.rs` |
| `alerts/` | Avvisi e lavori di fondo: `hub/`, `push.rs`, `sounds.rs` |
| `storage/` | Che cosa si conserva: `db/`, `cache.rs`, `crypto.rs` |
| `base/` | Ciò che usano tutti: `config.rs`, `language.rs`, `i18n.json`, `network.rs`, `types.rs`, `error.rs` |

Pagina web, in `webui/web/src/` (fuori restano solo `main.tsx` e `App.tsx`); la logica sta nella cartella, le schermate nel suo `components/`:

| Cartella | Che cosa c'è |
|---|---|
| `core/` | Ciò che usano tutte le schermate: `api.ts`, `hooks.ts`, `router.ts`, `routing.ts`, `language.ts`, `i18n`, `dialogs.tsx`, `devices.ts`, `environment.ts`, `ios.ts`, `push.ts`, `sounds.ts`, `outcome.ts`, `util.ts`, `InstallHint.tsx`, `ServerDown.tsx`, `ToastView.tsx` |
| `appearance/` | Aspetto: `themes.ts`, `themeColor.ts`, `textSize.ts`, `uiSize.ts`, `columns.ts`, `paneWidths.ts`, `previewLines.ts`, `menuPlace.ts`, `sheets.ts`, `pinch.ts`, `AccentColor.tsx`, `ColumnsButton.tsx`, `PaneDivider.tsx` |
| `sign-in/` | Accesso: `passkey.ts`, `connectApp.ts`, `invitation.ts`, `Login.tsx`, `ConnectApp.tsx`, `Invitation.tsx` |
| `mailboxes/` | Caselle: `accountForm.ts`, `monoLogos.ts`, `logos`, `AccountsDialog.tsx`, `AccountForm.tsx`, `AccountColor.tsx`, `SiteSignIn.tsx`, `SoundPicker.tsx`, `Logo.tsx` |
| `list/` | Menu ed elenco dei messaggi: `smart.ts`, `filters.ts`, `messageActions.ts`, `arrivals.ts`, `sticky.ts`, `swipe.ts`, `snooze.ts`, `Sidebar.tsx`, `MessageList.tsx`, `SwipeRow.tsx`, `SearchBox.tsx`, `Avatar.tsx`, `MoveMenu.tsx`, `SnoozeMenu.tsx`, `CategoryMenu.tsx` |
| `reading/` | Il messaggio aperto: `pixel.ts`, `download.ts`, `openAfter.ts`, `keep.ts`, `print.ts`, `pec.ts`, `pdf.ts`, `pdfDocument.ts`, `pdfZoom.ts`, `Reader.tsx`, `Summary.tsx`, `MessageCard.tsx`, `MessageParts.tsx`, `AttachmentChip.tsx`, `MessageFrame.tsx`, `MessageMenu.tsx`, `MessageCheck.tsx`, `AttachmentViewer.tsx`, `PdfReader.tsx`, `PecMessage.tsx`, `InvoiceView.tsx`, `Pixel.tsx`, `QuickButton.tsx` |
| `writing/` | Scrivere e inviare: `recipients.ts`, `replies.ts`, `mailto.ts`, `autosave.ts`, `inlineImages.ts`, `formatting.ts`, `pictures.ts`, `pictureFrame.ts`, `photo.ts`, `links.ts`, `attachmentLimit.ts`, `bigFiles.ts`, `sendDelay.ts`, `openings.ts`, `assistant.ts`, `useAssistant.ts`, `Composer.tsx`, `Toolbar.tsx`, `PicturePanel.tsx`, `ComposerParts.tsx`, `Recipients.tsx`, `BigFiles.tsx`, `Countdown.tsx`, `OutboxDialog.tsx`, `OpeningsDialog.tsx`, `AssistantPanel.tsx`, `AssistantWait.tsx` |
| `answers/` | Risposte pronte, automatiche e attese: `replies.ts`, `away.ts`, `waiting.ts`, `ReplySettings.tsx`, `ReplyEditor.tsx`, `ReplyMenu.tsx`, `AwaySettings.tsx`, `AwayForm.tsx`, `WaitMenu.tsx`, `AwaitedDialog.tsx` |
| `sorting/` | Categorie, regole, spam: `spam.ts`, `Topics.tsx`, `StarRules.tsx`, `SpamSettings.tsx`, `SubscriptionsDialog.tsx` |
| `calendar/` | Calendario: `calendar.ts`, `eventForm.ts`, `reminders.ts`, `places.ts`, `invites.ts`, `openedFile.ts`, `moving.ts`, `drag.ts`, `useDragEvents.ts`, `services.ts`, `CalendarView.tsx`, `MonthView.tsx`, `WeekView.tsx`, `EventRow.tsx`, `EventSearch.tsx`, `EventDialog.tsx`, `PlaceField.tsx`, `RemindersField.tsx`, `GuestList.tsx`, `EventLinks.tsx`, `EventFromMessage.tsx`, `Invites.tsx`, `InviteCard.tsx`, `EventFile.tsx`, `CalendarsDialog.tsx` |
| `offline/` | Senza server: `settings.ts`, `store.ts`, `connection.ts`, `lists.ts`, `search.ts`, `messages.ts`, `files.ts`, `page.ts`, `room.ts`, `collect.ts`, `useCopy.ts`, `OfflineSettings.tsx`, `Away.tsx` |
| `transfer/` | Esportare e importare una casella: `export.ts`, `upload.ts`, `transferText.ts`, `TransferSettings.tsx`, `ExportForm.tsx`, `ImportForm.tsx`, `TransferStatus.tsx`, `SettingsFile.tsx` |
| `signatures/` | Firme: `choose.ts`, `useSignatures.ts`, `layouts.ts`, `networks.ts`, `social.ts`, `office.ts`, `useFields.ts`, `SignatureSettings.tsx`, `WhereUsed.tsx`, `SignatureEditor.tsx`, `LayoutPanel.tsx`, `SocialPanel.tsx`, `NumberField.tsx`, `SignatureMenu.tsx`, `OfficeSettings.tsx`, `OfficeEditor.tsx`, `OfficePeople.tsx`, `OfficeClicks.tsx`, `OfficeNote.tsx` |
| `settings/` | Impostazioni: `SettingsDialog.tsx`, `sections.tsx`, `DeviceSettings.tsx`, `MailSettings.tsx`, `NotificationSettings.tsx`, `AccountSounds.tsx`, `DevicePush.tsx`, `CalendarSettings.tsx`, `SecuritySettings.tsx`, `AssistantSettings.tsx`, `UserSettings.tsx`, `ServerSignIns.tsx`, `ServerVersion.tsx` |
| `apiDocs/` | Documentazione delle API: `page.ts`, `page.css`, `rules.ts`, `swagger-ui.d.ts` |
| `app/` | La pagina principale: `useMailView.ts`, `useMailActions.ts`, `useWriting.ts`, `useNotices.ts`, `useShortcuts.ts` |
| `styles/` | Stile: `index.ts`, `themes.css`, `base.css`, `sidebar.css`, `list.css`, `reader.css`, `attachments.css`, `pdf.css`, `dialogs.css`, `composer.css`, `settings.css`, `boxes.css`, `reply.css`, `responsive.css`, `calendar.css`, `events.css`, `snooze.css`, `connecting.css`, `transfer.css`, `signatures.css`, `accounts.css`, `panes.css`, `ios.css` |

- **Nessun file di codice oltre 800 righe**: lo deve poter leggere una persona. Quando ci si avvicina si divide **per argomento**, con un
  nome che dice che cosa c'è dentro; mai `parte1` e `parte2`, mai righe unite per stare nel limite.
- **Un file nuovo** va nella cartella del suo componente e prende un nome inglese, con una riga nel README di quella cartella (in inglese e in
  italiano), nella tabella del README di `server/` o `webui/` e in quella qui sopra. Un componente nuovo: cartella, README bilingue e riga in
  tutte queste tabelle.
- Spostato, rinominato o tolto un file, si aggiornano nello stesso commit i README, queste tabelle e i percorsi scritti altrove.
- Lo controlla `webui/web/test/folders.test.ts`, che su GitHub ferma la build; nelle app lo fa `folders.py`.
- **Server**: i moduli si dichiarano in `main.rs` con `#[path = "…"]` e nel codice restano `crate::auth`, mai `crate::access::auth`. Un modulo
  diviso è una cartella (`storage/db/mod.rs` più `users.rs`, `outbox.rs`…): i pezzi cominciano con `use super::*`, ciò che si passano è
  `pub(super)`, le prove stanno in `tests.rs` e da fuori resta `crate::db`.
- **Pagina web**: `App.tsx` mette insieme i file di `app/`; in `styles/` l'ordine in `index.ts` conta; i tipi stanno in
  `webui/shared/types/`, e si importano da `shared/types.ts`.

## Regole

- **Changelog in due lingue** (regola dell'utente, 02/01/2027): ogni release ha le sue note in `NOTE.md`, prima in inglese, poi `---`, poi le stesse in italiano. Mai una lingua sola, mai note vecchie lasciate lì.
- **L'installer di Windows si chiama `setup`**, mai `installa`: `Posta-<versione>-setup.exe` (repo `posta-windows`).
- **I rami si cancellano appena finiti**: quando le modifiche sono su `main` e le prove sono verdi si elimina il ramo, su GitHub e in locale. Prima si controlla che non contenga lavoro che su `main` manca.
- Ogni modifica vale per web, Windows, Linux, Android e iPhone (dalla pagina web), ed esce con le sue prove: Rust accanto al codice, web in
  `webui/web/test`, programma intero in `server/tests/e2e`.
- I testi sono in italiano nel codice, dentro `tr`; inglese e tedesco in `webui/web/src/core/i18n`, `server/src/base/i18n.json` e nei testi delle
  app. Una prova fallisce se ne manca o ne avanza uno.
- **Nomi e commenti in inglese**: file, funzioni, variabili, tipi e campi. Il nome dice che cosa è o che cosa fa quella cosa lì, per intero
  (`failed_attempts`, non `f`); l'italiano è solo per i testi a schermo. README in inglese e in italiano, da aggiornare insieme al codice.
- **Il codice si formatta con lo strumento del linguaggio**, mai a mano: `cargo fmt` (`rustfmt.toml`), `prettier` (`webui/.prettierrc.json`),
  `ktfmt --kotlinlang-style --enable-editorconfig`, `google-java-format --aosp --skip-reflowing-long-strings`, `black -S -l 120`.
- Le **migrazioni** in `server/src/storage/db/migrations.rs` si applicano per posizione: quelle uscite non cambiano posto né testo, le nuove vanno in fondo.
- Una rotta nuova o cambiata si descrive in `server/api-docs/paths/` e `schemas/`, poi `node server/api-docs/build.mjs`. I file in
  `server/src/http/openapi` e `docs/api` non si toccano a mano.
- Se cambiano le regole dello scudo si alza `VERSION` in `content/check/`; se cambiano le righe degli elenchi quella in `storage/cache.rs`.
- **Mai `allow-scripts`** nel riquadro del messaggio: con `allow-same-origin` annulla l'isolamento.
- Scudo arancione o rosso: aprendo la mail l'avviso compare da solo, ovunque. In "Tutte le caselle" ogni riga ha il logo del servizio nel colore
  della casella, e a sinistra la foto o il logo del mittente.
- Se cambia nella pagina web, si controlla anche nelle app: temi, servizi di posta, icone delle categorie, loghi, testi, sezioni delle impostazioni.
- `SETUP.md` è la guida per chi installa da zero: si aggiorna se cambiano `compose.yml`, `.env.example`, i comandi di `/posta` o gli errori dell'avvio.
- Niente segreti, indirizzi veri o dati personali nel codice, nelle prove e nei commit; come esempio `posta.example.com`.
- Perché una cosa è fatta così: [`docs/decisions.md`](docs/decisions.md).

## Nomi rimasti in italiano apposta

- Li usano server accesi, app installate, Google o Microsoft: indirizzi `/api`, `/auth`, `/informazioni`, `/privacy`, cartelle `/dati` e `segreti`, SQL delle
  migrazioni.
- Le variabili `POSTA_*`, i loro valori e i comandi (`copy`, `verify`, `restore`, `reset`) sono in inglese dalla 1.35. I nomi di prima valgono
  ancora (`OLD_NAMES` in `config.rs`, `command_of_today` in `main.rs`, `compose.yml`): non toglierli, li usano i server già installati e
  quello di `vinciraia99`. `switch.sh` li traduce quando si passa da lui.
- Aggiornamento del server: `posta-aggiorna`, `ultima.txt`, `aggiorna.sh` nel pacchetto e `dentro.sh` sull'host Proxmox.
- Parole che il programma scambia o salva: valori delle impostazioni (`"mese"`, `"archivia"`), classi CSS e attributi `data-*`, messaggi fra
  la pagina di scrittura e le app. Cambiarle romperebbe dati e app già installate.
- Alcuni script in `scripts/` (`pubblica.mjs`, `pubblico.mjs`…): solo il nome del file.

## Cartelle: nome vecchio e nome nuovo

Per cercare la storia di un file da prima del cambio: `git log --follow <file>`.

| Prima | Adesso |
|---|---|
| `motore/`, `installazione/`, `pubblico/` | `server/`, `deploy/`, `public/` |
| `web/`, `shared/` | `webui/web/`, `webui/shared/` |
| `server/src/i18n.json`, `web/src/i18n/`, `web/src/logos/` | `server/src/base/i18n.json`, `webui/web/src/core/i18n/`, `webui/web/src/mailboxes/logos/` |
| `server/src/archivio.rs`, `posta.rs`, `messaggio.rs`, `calendario.rs` | `storage/db/`, `mail/mailbox/`, `mail/message/`, `calendars/format/` |
| `web/src/components/` | la cartella `components/` di ogni componente |
| `.github/workflows/versione.yml` | `.github/workflows/release.yml` |
