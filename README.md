<div align="center">

<img src="docs/icon.svg" width="96" alt="">

# Posta, the interface

**The web interface of Posta, personal email on your own server.**

[![Latest release](https://img.shields.io/github/v/release/andrea1999-wq/posta-webui?label=release&color=0a64f0)](https://github.com/andrea1999-wq/posta-webui/releases/latest)
[![Build](https://github.com/andrea1999-wq/posta-webui/actions/workflows/release.yml/badge.svg)](https://github.com/andrea1999-wq/posta-webui/actions/workflows/release.yml)
![React](https://img.shields.io/badge/web-React-61dafb)
![Installable](https://img.shields.io/badge/PWA-installable-5a0fc8)
![English, German, Italian](https://img.shields.io/badge/languages-EN%20%C2%B7%20DE%20%C2%B7%20IT-2e7d32)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-lightgrey)](LICENSE)

**English** · [Italiano](#posta-linterfaccia)

<img src="docs/desktop.png" width="840" alt="All mailboxes with an open conversation">

<img src="docs/dark.png" width="600" alt="The dark look"> <img src="docs/phone.png" width="184" alt="On a phone">

<img src="docs/calendar.png" width="600" alt="The calendar">

<sub>The mail in the pictures is invented.</sub>

</div>

**To use Posta, start from [posta-api](https://github.com/andrea1999-wq/posta-api#installation)**: the server already includes this interface. This repository is for those who want to change it.

| The family | |
|---|---|
| [posta-api](https://github.com/andrea1999-wq/posta-api) | the server, with the installation guide |
| **posta-webui** | the interface, already included in the server (this one) |
| [posta-windows](https://github.com/andrea1999-wq/posta-windows) | the app for Windows and Linux · [download](https://github.com/andrea1999-wq/posta-windows/releases/latest) |
| [posta-android](https://github.com/andrea1999-wq/posta-android) | the app for Android · [download](https://github.com/andrea1999-wq/posta-android/releases/latest) |
| [posta-ios](https://github.com/andrea1999-wq/posta-ios) | the version for iPhone and iPad: from Safari to the Home Screen · [how to install it](https://github.com/andrea1999-wq/posta-ios#install) |

- **For every screen**: three columns on a PC, side by side on an iPad, one hand on a phone. On iPhone and iPad it goes on the Home Screen from Safari, notifications included.
- **Yours**: nine themes, light and dark, size of the text and of the whole interface, position of the menu, gestures.
- **Without the server too**, if you want: the messages of the last days are kept on the device and can be read and searched. On from the start on iPhone and iPad, elsewhere in Settings → Reading.
- **Private**: it holds no address and no key and only talks to the server it is opened from. Messages are shown in an isolated frame, without scripts and without network.

## Development

    npm ci --ignore-scripts
    npm test
    npm run build:web      # dist/web, the folder the server reads (POSTA_WEB)
    npm run dev:web        # development, with the server running next to it

`web/` is the interface, `shared/` the types it shares with the server. Every [release](https://github.com/andrea1999-wq/posta-webui/releases) has the compiled files.
Texts in the code are in Italian and are the keys of the translations in `web/src/i18n/`; the tests fail if one is missing.

## License

AGPL-3.0. Part of [Posta](https://github.com/andrea1999-wq/posta-api), derived from [Ratatoskr](https://github.com/magnuspihl/Ratatoskr).
The search filters, the recent searches, part of the fraud check and the adjustable interface size come from the work of [vinciraia99](https://github.com/vinciraia99), who maintains [a version of their own](https://github.com/vinciraia99/posta-webui).
Found a security problem? [Report it privately](https://github.com/andrea1999-wq/posta-api/security/advisories/new).

---

<div align="center">

<img src="docs/icon.svg" width="96" alt="">

# Posta, l'interfaccia

**L’interfaccia web di Posta, la posta personale sul proprio server.**

[![Latest release](https://img.shields.io/github/v/release/andrea1999-wq/posta-webui?label=release&color=0a64f0)](https://github.com/andrea1999-wq/posta-webui/releases/latest)
[![Build](https://github.com/andrea1999-wq/posta-webui/actions/workflows/release.yml/badge.svg)](https://github.com/andrea1999-wq/posta-webui/actions/workflows/release.yml)
![React](https://img.shields.io/badge/web-React-61dafb)
![Installable](https://img.shields.io/badge/PWA-installable-5a0fc8)
![English, German, Italian](https://img.shields.io/badge/languages-EN%20%C2%B7%20DE%20%C2%B7%20IT-2e7d32)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-lightgrey)](LICENSE)

[English](#posta-the-interface) · **Italiano**

<img src="docs/desktop.png" width="840" alt="Tutte le caselle con una conversazione aperta">

<img src="docs/dark.png" width="600" alt="L’aspetto scuro"> <img src="docs/phone.png" width="184" alt="Sul telefono">

<img src="docs/calendar.png" width="600" alt="Il calendario">

<sub>La posta nelle immagini è inventata.</sub>

</div>

**Per usare Posta si parte da [posta-api](https://github.com/andrea1999-wq/posta-api#installazione)**: il server comprende già questa interfaccia. Questo repo serve a chi la vuole modificare.

| La famiglia | |
|---|---|
| [posta-api](https://github.com/andrea1999-wq/posta-api) | il server, con la guida all’installazione |
| **posta-webui** | l’interfaccia, già compresa nel server (questo) |
| [posta-windows](https://github.com/andrea1999-wq/posta-windows) | l’app per Windows e Linux · [scarica](https://github.com/andrea1999-wq/posta-windows/releases/latest) |
| [posta-android](https://github.com/andrea1999-wq/posta-android) | l’app per Android · [scarica](https://github.com/andrea1999-wq/posta-android/releases/latest) |
| [posta-ios](https://github.com/andrea1999-wq/posta-ios) | la versione per iPhone e iPad: da Safari alla schermata Home · [come si installa](https://github.com/andrea1999-wq/posta-ios#installazione) |

- **Per ogni schermo**: tre colonne sul PC, affiancata su iPad, con una mano sul telefono. Su iPhone e iPad si mette nella schermata Home da Safari, notifiche comprese.
- **Come piace a te**: nove temi, chiari e scuri, dimensione del testo e di tutta l'interfaccia, posto del menu, gesti.
- **Anche senza server**, se si vuole: i messaggi degli ultimi giorni restano sul dispositivo e si leggono e si cercano. Su iPhone e iPad è acceso di serie, altrove in Impostazioni → Lettura.
- **Privata**: dentro non ha indirizzi né chiavi e parla solo con il server da cui viene aperta. I messaggi stanno in un riquadro isolato, senza programmi e senza rete.

## Sviluppo

I comandi sono [quelli qui sopra](#development). `web/` è l'interfaccia, `shared/` i tipi in comune con il server. Ogni [versione](https://github.com/andrea1999-wq/posta-webui/releases) ha i file
compilati. I testi nel codice sono in italiano e fanno da chiave per le traduzioni in `web/src/i18n/`; se ne manca una, le prove non passano.

## Licenza

AGPL-3.0. Fa parte di [Posta](https://github.com/andrea1999-wq/posta-api), derivata da [Ratatoskr](https://github.com/magnuspihl/Ratatoskr).
I filtri e le ultime ricerche, parte del controllo antitruffa e la dimensione dell’interfaccia vengono dal lavoro di [vinciraia99](https://github.com/vinciraia99), che mantiene [una propria versione](https://github.com/vinciraia99/posta-webui).
Un problema di sicurezza? [Segnalazione privata](https://github.com/andrea1999-wq/posta-api/security/advisories/new).
