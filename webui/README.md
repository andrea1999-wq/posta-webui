# Posta, the interface

**English** · [Italiano](#posta-linterfaccia)

The web interface of [Posta](https://github.com/andrea1999-wq/posta-api), personal email on your own server: React, installable from the browser, in English, German
and Italian. The server already includes it: **to use Posta, start [there](https://github.com/andrea1999-wq/posta-api#installation)**.

    npm ci --ignore-scripts
    npm test
    npm run build:web      # dist/web, the folder the server reads (POSTA_WEB)
    npm run dev:web        # development, with the server running next to it

`web/` is the interface, `shared/` the types it shares with the server. Every [release](https://github.com/andrea1999-wq/posta-webui/releases) has the compiled files.
It holds no address and no key: it only talks to the server it is opened from. Comments in the code are in English, texts in Italian: the texts are
the keys of the translations in `web/src/i18n/`, and the tests fail if one is missing.

| Folder | What it is |
|---|---|
| `web/src/components/` | one file per screen or dialog |
| `web/src/*.ts` | logic without screens (calendar, smart mail, themes, autosave…), each with its test |
| `web/src/i18n/` | English and German texts |
| `web/api-docs/`, `web/src/apiDocs/` | the documentation of the API (Swagger UI), a page of its own |
| `web/src/logos/` | logos of the mail services |
| `web/scaleFonts.ts` | build step: every font size follows the text size chosen in the settings |
| `web/src/menuPlace.ts` | whether the menu's shared entries sit above or below the mailboxes, per device |
| `web/src/columns.ts`, `previewLines.ts` | two or three columns on a computer and preview lines in the list, per device |
| `web/public/` | icons, manifest, service worker for notifications |
| `shared/` | types and functions shared with the server's tests |
| `web/test/` | tests |
| `scripts/icons.mjs` | draws the icons again |


## License

AGPL-3.0. Part of [Posta](https://github.com/andrea1999-wq/posta-api), derived from [Ratatoskr](https://github.com/magnuspihl/Ratatoskr).
Found a security problem? [Report it privately](https://github.com/andrea1999-wq/posta-api/security/advisories/new).

---

# Posta, l'interfaccia

[English](#posta-the-interface) · **Italiano**

L'interfaccia web di [Posta](https://github.com/andrea1999-wq/posta-api), la posta personale sul proprio server: React, installabile dal browser, in italiano, inglese
e tedesco. Il server la comprende già: **per usare Posta si parte [da lì](https://github.com/andrea1999-wq/posta-api#installazione)**.

I comandi sono quelli qui sopra. `web/` è l'interfaccia, `shared/` i tipi in comune con il server. Ogni [versione](https://github.com/andrea1999-wq/posta-webui/releases)
ha i file compilati. Dentro non ci sono indirizzi né chiavi: parla solo con il server da cui viene aperta. I testi nel codice sono in
italiano e fanno da chiave per le traduzioni in `web/src/i18n/`; se ne manca una, le prove non passano. I commenti sono in inglese.

| Cartella | Che cos'è |
|---|---|
| `web/src/components/` | un file per schermata o finestra |
| `web/src/*.ts` | logica senza schermate (calendario, posta smart, temi, salvataggio automatico…), ognuna con la sua prova |
| `web/src/i18n/` | testi in inglese e tedesco |
| `web/api-docs/`, `web/src/apiDocs/` | la documentazione delle API (Swagger UI), una pagina a parte |
| `web/src/logos/` | loghi dei servizi di posta |
| `web/scaleFonts.ts` | passo della build: ogni carattere segue la dimensione del testo scelta nelle impostazioni |
| `web/src/menuPlace.ts` | se le voci comuni del menu stanno sopra o sotto le caselle, per dispositivo |
| `web/src/columns.ts`, `previewLines.ts` | due o tre colonne sul computer e righe di anteprima nell'elenco, per dispositivo |
| `web/public/` | icone, manifest, service worker per le notifiche |
| `shared/` | tipi e funzioni in comune con le prove del server |
| `web/test/` | prove |
| `scripts/icons.mjs` | ridisegna le icone |


## Licenza

AGPL-3.0. Fa parte di [Posta](https://github.com/andrea1999-wq/posta-api), derivata da [Ratatoskr](https://github.com/magnuspihl/Ratatoskr).
Un problema di sicurezza? [Segnalazione privata](https://github.com/andrea1999-wq/posta-api/security/advisories/new).
