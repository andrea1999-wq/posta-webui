# Posta, the interface

**English** · [Italiano](#posta-linterfaccia)

The web interface of [Posta](https://github.com/andrea1999-wq/posta-webui), personal email on your own server: React, installable from the browser, in English, German
and Italian. The server already includes it: **to use Posta, start [there](../README.md#installation)**.

    npm ci --ignore-scripts
    npm test
    npm run build:web      # dist/web, the folder the server reads (POSTA_WEB)
    npm run dev:web        # development, with the server running next to it

`web/` is the interface, `shared/` the types it shares with the server. Every [release](https://github.com/andrea1999-wq/posta-webui/releases) has the compiled files.
It holds no address and no key: it only talks to the server it is opened from. Comments in the code are in English, texts in Italian: the texts are
the keys of the translations in `web/src/core/i18n/`, and the tests fail if one is missing.

In each folder of `web/src/` the logic comes first, without screens and with its tests; the screens are in its `components/`.

| Folder | What it is |
|---|---|
| `web/src/main.tsx`, `App.tsx` | the start and the page that holds everything together |
| [`web/src/core/`](web/src/core/README.md) | What every screen uses: `api.ts`, `hooks.ts`, `router.ts`, `routing.ts`, `language.ts`, `i18n`, `dialogs.tsx`, `devices.ts`, `environment.ts`, `ios.ts`, `push.ts`, `sounds.ts`, `outcome.ts`, `util.ts`, `InstallHint.tsx`, `ServerDown.tsx`, `ToastView.tsx` |
| [`web/src/appearance/`](web/src/appearance/README.md) | Appearance: `themes.ts`, `themeColor.ts`, `textSize.ts`, `uiSize.ts`, `columns.ts`, `paneWidths.ts`, `previewLines.ts`, `menuPlace.ts`, `sheets.ts`, `pinch.ts`, `AccentColor.tsx`, `ColumnsButton.tsx`, `PaneDivider.tsx` |
| [`web/src/sign-in/`](web/src/sign-in/README.md) | Signing in: `passkey.ts`, `connectApp.ts`, `invitation.ts`, `Login.tsx`, `ConnectApp.tsx`, `Invitation.tsx` |
| [`web/src/mailboxes/`](web/src/mailboxes/README.md) | Mailboxes: `accountForm.ts`, `monoLogos.ts`, `logos`, `AccountsDialog.tsx`, `AccountForm.tsx`, `AccountColor.tsx`, `SiteSignIn.tsx`, `SoundPicker.tsx`, `Logo.tsx` |
| [`web/src/list/`](web/src/list/README.md) | Menu and message list: `smart.ts`, `filters.ts`, `messageActions.ts`, `arrivals.ts`, `sticky.ts`, `swipe.ts`, `snooze.ts`, `Sidebar.tsx`, `MessageList.tsx`, `SwipeRow.tsx`, `SearchBox.tsx`, `Avatar.tsx`, `MoveMenu.tsx`, `SnoozeMenu.tsx`, `CategoryMenu.tsx` |
| [`web/src/reading/`](web/src/reading/README.md) | The open message: `pixel.ts`, `download.ts`, `openAfter.ts`, `keep.ts`, `print.ts`, `pec.ts`, `pdf.ts`, `pdfDocument.ts`, `pdfZoom.ts`, `Reader.tsx`, `Summary.tsx`, `MessageCard.tsx`, `MessageParts.tsx`, `AttachmentChip.tsx`, `MessageFrame.tsx`, `MessageMenu.tsx`, `MessageCheck.tsx`, `AttachmentViewer.tsx`, `PdfReader.tsx`, `PecMessage.tsx`, `InvoiceView.tsx`, `Pixel.tsx`, `QuickButton.tsx` |
| [`web/src/writing/`](web/src/writing/README.md) | Writing and sending: `recipients.ts`, `replies.ts`, `mailto.ts`, `autosave.ts`, `inlineImages.ts`, `formatting.ts`, `pictures.ts`, `pictureFrame.ts`, `photo.ts`, `links.ts`, `attachmentLimit.ts`, `bigFiles.ts`, `sendDelay.ts`, `openings.ts`, `assistant.ts`, `useAssistant.ts`, `Composer.tsx`, `Toolbar.tsx`, `PicturePanel.tsx`, `ComposerParts.tsx`, `Recipients.tsx`, `BigFiles.tsx`, `Countdown.tsx`, `OutboxDialog.tsx`, `OpeningsDialog.tsx`, `AssistantPanel.tsx`, `AssistantWait.tsx` |
| [`web/src/answers/`](web/src/answers/README.md) | Ready-made replies, automatic answers, awaited ones: `replies.ts`, `away.ts`, `waiting.ts`, `ReplySettings.tsx`, `ReplyEditor.tsx`, `ReplyMenu.tsx`, `AwaySettings.tsx`, `AwayForm.tsx`, `WaitMenu.tsx`, `AwaitedDialog.tsx` |
| [`web/src/sorting/`](web/src/sorting/README.md) | Categories, rules, spam: `spam.ts`, `Topics.tsx`, `StarRules.tsx`, `SpamSettings.tsx`, `SubscriptionsDialog.tsx` |
| [`web/src/calendar/`](web/src/calendar/README.md) | Calendar: `calendar.ts`, `eventForm.ts`, `reminders.ts`, `places.ts`, `invites.ts`, `openedFile.ts`, `moving.ts`, `drag.ts`, `useDragEvents.ts`, `services.ts`, `CalendarView.tsx`, `MonthView.tsx`, `WeekView.tsx`, `EventRow.tsx`, `EventSearch.tsx`, `EventDialog.tsx`, `PlaceField.tsx`, `RemindersField.tsx`, `GuestList.tsx`, `EventLinks.tsx`, `EventFromMessage.tsx`, `Invites.tsx`, `InviteCard.tsx`, `EventFile.tsx`, `CalendarsDialog.tsx` |
| [`web/src/offline/`](web/src/offline/README.md) | Without the server: `settings.ts`, `store.ts`, `connection.ts`, `lists.ts`, `search.ts`, `messages.ts`, `files.ts`, `page.ts`, `room.ts`, `collect.ts`, `useCopy.ts`, `OfflineSettings.tsx`, `Away.tsx` |
| [`web/src/transfer/`](web/src/transfer/README.md) | Export and import a mailbox: `export.ts`, `upload.ts`, `transferText.ts`, `TransferSettings.tsx`, `ExportForm.tsx`, `ImportForm.tsx`, `TransferStatus.tsx`, `SettingsFile.tsx` |
| [`web/src/signatures/`](web/src/signatures/README.md) | Signatures: `choose.ts`, `useSignatures.ts`, `layouts.ts`, `networks.ts`, `social.ts`, `office.ts`, `useFields.ts`, `SignatureSettings.tsx`, `WhereUsed.tsx`, `SignatureEditor.tsx`, `LayoutPanel.tsx`, `SocialPanel.tsx`, `NumberField.tsx`, `SignatureMenu.tsx`, `OfficeSettings.tsx`, `OfficeEditor.tsx`, `OfficePeople.tsx`, `OfficeClicks.tsx`, `OfficeNote.tsx` |
| [`web/src/settings/`](web/src/settings/README.md) | Settings: `SettingsDialog.tsx`, `sections.tsx`, `DeviceSettings.tsx`, `MailSettings.tsx`, `NotificationSettings.tsx`, `AccountSounds.tsx`, `DevicePush.tsx`, `CalendarSettings.tsx`, `SecuritySettings.tsx`, `AssistantSettings.tsx`, `UserSettings.tsx`, `ServerSignIns.tsx`, `ServerVersion.tsx` |
| [`web/src/apiDocs/`](web/src/apiDocs/README.md) | Documentation of the API: `page.ts`, `page.css`, `rules.ts`, `swagger-ui.d.ts` |
| [`web/src/app/`](web/src/app/README.md) | The main page: `useMailView.ts`, `useMailActions.ts`, `useWriting.ts`, `useNotices.ts`, `useShortcuts.ts` |
| [`web/src/styles/`](web/src/styles/README.md) | Style: `index.ts`, `themes.css`, `base.css`, `sidebar.css`, `list.css`, `reader.css`, `attachments.css`, `pdf.css`, `dialogs.css`, `composer.css`, `settings.css`, `boxes.css`, `reply.css`, `responsive.css`, `calendar.css`, `events.css`, `snooze.css`, `connecting.css`, `transfer.css`, `signatures.css`, `accounts.css`, `panes.css`, `ios.css` |
| `web/api-docs/` | the page of the API documentation |
| `web/offlineFiles.ts` | build step: the list of the files the page needs to open without the server |
| `web/scaleFonts.ts` | build step: every font size follows the text size chosen in the settings |
| `web/public/` | icons, manifest, service worker for notifications |
| `shared/` | types and functions shared with the server's tests |
| `web/test/` | tests |
| `scripts/icons.mjs` | draws the icons again |


## License

AGPL-3.0. Part of [Posta](https://github.com/andrea1999-wq/posta-webui), derived from [Ratatoskr](https://github.com/magnuspihl/Ratatoskr).
Found a security problem? [Report it privately](https://github.com/andrea1999-wq/posta-webui/security/advisories/new).

---

# Posta, l'interfaccia

[English](#posta-the-interface) · **Italiano**

L'interfaccia web di [Posta](https://github.com/andrea1999-wq/posta-webui), la posta personale sul proprio server: React, installabile dal browser, in italiano, inglese
e tedesco. Il server la comprende già: **per usare Posta si parte [da lì](../README.md#installazione)**.

I comandi sono quelli qui sopra. `web/` è l'interfaccia, `shared/` i tipi in comune con il server. Ogni [versione](https://github.com/andrea1999-wq/posta-webui/releases)
ha i file compilati. Dentro non ci sono indirizzi né chiavi: parla solo con il server da cui viene aperta. I testi nel codice sono in
italiano e fanno da chiave per le traduzioni in `web/src/core/i18n/`; se ne manca una, le prove non passano. I commenti sono in inglese.

In ogni cartella di `web/src/` c’è prima la logica, senza schermate e con le sue prove; le schermate stanno in `components/`.

| Cartella | Che cos'è |
|---|---|
| `web/src/main.tsx`, `App.tsx` | l’avvio e la pagina che tiene insieme tutto |
| [`web/src/core/`](web/src/core/README.md) | Ciò che usano tutte le schermate: `api.ts`, `hooks.ts`, `router.ts`, `routing.ts`, `language.ts`, `i18n`, `dialogs.tsx`, `devices.ts`, `environment.ts`, `ios.ts`, `push.ts`, `sounds.ts`, `outcome.ts`, `util.ts`, `InstallHint.tsx`, `ServerDown.tsx`, `ToastView.tsx` |
| [`web/src/appearance/`](web/src/appearance/README.md) | Aspetto: `themes.ts`, `themeColor.ts`, `textSize.ts`, `uiSize.ts`, `columns.ts`, `paneWidths.ts`, `previewLines.ts`, `menuPlace.ts`, `sheets.ts`, `pinch.ts`, `AccentColor.tsx`, `ColumnsButton.tsx`, `PaneDivider.tsx` |
| [`web/src/sign-in/`](web/src/sign-in/README.md) | Accesso: `passkey.ts`, `connectApp.ts`, `invitation.ts`, `Login.tsx`, `ConnectApp.tsx`, `Invitation.tsx` |
| [`web/src/mailboxes/`](web/src/mailboxes/README.md) | Caselle: `accountForm.ts`, `monoLogos.ts`, `logos`, `AccountsDialog.tsx`, `AccountForm.tsx`, `AccountColor.tsx`, `SiteSignIn.tsx`, `SoundPicker.tsx`, `Logo.tsx` |
| [`web/src/list/`](web/src/list/README.md) | Menu ed elenco dei messaggi: `smart.ts`, `filters.ts`, `messageActions.ts`, `arrivals.ts`, `sticky.ts`, `swipe.ts`, `snooze.ts`, `Sidebar.tsx`, `MessageList.tsx`, `SwipeRow.tsx`, `SearchBox.tsx`, `Avatar.tsx`, `MoveMenu.tsx`, `SnoozeMenu.tsx`, `CategoryMenu.tsx` |
| [`web/src/reading/`](web/src/reading/README.md) | Il messaggio aperto: `pixel.ts`, `download.ts`, `openAfter.ts`, `keep.ts`, `print.ts`, `pec.ts`, `pdf.ts`, `pdfDocument.ts`, `pdfZoom.ts`, `Reader.tsx`, `Summary.tsx`, `MessageCard.tsx`, `MessageParts.tsx`, `AttachmentChip.tsx`, `MessageFrame.tsx`, `MessageMenu.tsx`, `MessageCheck.tsx`, `AttachmentViewer.tsx`, `PdfReader.tsx`, `PecMessage.tsx`, `InvoiceView.tsx`, `Pixel.tsx`, `QuickButton.tsx` |
| [`web/src/writing/`](web/src/writing/README.md) | Scrivere e inviare: `recipients.ts`, `replies.ts`, `mailto.ts`, `autosave.ts`, `inlineImages.ts`, `formatting.ts`, `pictures.ts`, `pictureFrame.ts`, `photo.ts`, `links.ts`, `attachmentLimit.ts`, `bigFiles.ts`, `sendDelay.ts`, `openings.ts`, `assistant.ts`, `useAssistant.ts`, `Composer.tsx`, `Toolbar.tsx`, `PicturePanel.tsx`, `ComposerParts.tsx`, `Recipients.tsx`, `BigFiles.tsx`, `Countdown.tsx`, `OutboxDialog.tsx`, `OpeningsDialog.tsx`, `AssistantPanel.tsx`, `AssistantWait.tsx` |
| [`web/src/answers/`](web/src/answers/README.md) | Risposte pronte, automatiche e attese: `replies.ts`, `away.ts`, `waiting.ts`, `ReplySettings.tsx`, `ReplyEditor.tsx`, `ReplyMenu.tsx`, `AwaySettings.tsx`, `AwayForm.tsx`, `WaitMenu.tsx`, `AwaitedDialog.tsx` |
| [`web/src/sorting/`](web/src/sorting/README.md) | Categorie, regole, spam: `spam.ts`, `Topics.tsx`, `StarRules.tsx`, `SpamSettings.tsx`, `SubscriptionsDialog.tsx` |
| [`web/src/calendar/`](web/src/calendar/README.md) | Calendario: `calendar.ts`, `eventForm.ts`, `reminders.ts`, `places.ts`, `invites.ts`, `openedFile.ts`, `moving.ts`, `drag.ts`, `useDragEvents.ts`, `services.ts`, `CalendarView.tsx`, `MonthView.tsx`, `WeekView.tsx`, `EventRow.tsx`, `EventSearch.tsx`, `EventDialog.tsx`, `PlaceField.tsx`, `RemindersField.tsx`, `GuestList.tsx`, `EventLinks.tsx`, `EventFromMessage.tsx`, `Invites.tsx`, `InviteCard.tsx`, `EventFile.tsx`, `CalendarsDialog.tsx` |
| [`web/src/offline/`](web/src/offline/README.md) | Senza server: `settings.ts`, `store.ts`, `connection.ts`, `lists.ts`, `search.ts`, `messages.ts`, `files.ts`, `page.ts`, `room.ts`, `collect.ts`, `useCopy.ts`, `OfflineSettings.tsx`, `Away.tsx` |
| [`web/src/transfer/`](web/src/transfer/README.md) | Esportare e importare una casella: `export.ts`, `upload.ts`, `transferText.ts`, `TransferSettings.tsx`, `ExportForm.tsx`, `ImportForm.tsx`, `TransferStatus.tsx`, `SettingsFile.tsx` |
| [`web/src/signatures/`](web/src/signatures/README.md) | Firme: `choose.ts`, `useSignatures.ts`, `layouts.ts`, `networks.ts`, `social.ts`, `office.ts`, `useFields.ts`, `SignatureSettings.tsx`, `WhereUsed.tsx`, `SignatureEditor.tsx`, `LayoutPanel.tsx`, `SocialPanel.tsx`, `NumberField.tsx`, `SignatureMenu.tsx`, `OfficeSettings.tsx`, `OfficeEditor.tsx`, `OfficePeople.tsx`, `OfficeClicks.tsx`, `OfficeNote.tsx` |
| [`web/src/settings/`](web/src/settings/README.md) | Impostazioni: `SettingsDialog.tsx`, `sections.tsx`, `DeviceSettings.tsx`, `MailSettings.tsx`, `NotificationSettings.tsx`, `AccountSounds.tsx`, `DevicePush.tsx`, `CalendarSettings.tsx`, `SecuritySettings.tsx`, `AssistantSettings.tsx`, `UserSettings.tsx`, `ServerSignIns.tsx`, `ServerVersion.tsx` |
| [`web/src/apiDocs/`](web/src/apiDocs/README.md) | Documentazione delle API: `page.ts`, `page.css`, `rules.ts`, `swagger-ui.d.ts` |
| [`web/src/app/`](web/src/app/README.md) | La pagina principale: `useMailView.ts`, `useMailActions.ts`, `useWriting.ts`, `useNotices.ts`, `useShortcuts.ts` |
| [`web/src/styles/`](web/src/styles/README.md) | Stile: `index.ts`, `themes.css`, `base.css`, `sidebar.css`, `list.css`, `reader.css`, `attachments.css`, `pdf.css`, `dialogs.css`, `composer.css`, `settings.css`, `boxes.css`, `reply.css`, `responsive.css`, `calendar.css`, `events.css`, `snooze.css`, `connecting.css`, `transfer.css`, `signatures.css`, `accounts.css`, `panes.css`, `ios.css` |
| `web/api-docs/` | la pagina della documentazione delle API |
| `web/offlineFiles.ts` | passo della build: l’elenco dei file che servono alla pagina per aprirsi senza server |
| `web/scaleFonts.ts` | passo della build: ogni carattere segue la dimensione del testo scelta nelle impostazioni |
| `web/public/` | icone, manifest, service worker per le notifiche |
| `shared/` | tipi e funzioni in comune con le prove del server |
| `web/test/` | prove |
| `scripts/icons.mjs` | ridisegna le icone |


## Licenza

AGPL-3.0. Fa parte di [Posta](https://github.com/andrea1999-wq/posta-webui), derivata da [Ratatoskr](https://github.com/magnuspihl/Ratatoskr).
Un problema di sicurezza? [Segnalazione privata](https://github.com/andrea1999-wq/posta-webui/security/advisories/new).
