# Posta, the interface

**English** · [Italiano](#posta-linterfaccia)

The web interface of [Posta](https://github.com/andrea1999-wq/posta-api), personal email on your own server: React, installable from the browser, in English, German
and Italian. The server already includes it: **to use Posta, start [there](https://github.com/andrea1999-wq/posta-api#installation)**.

    npm ci --ignore-scripts
    npm test
    npm run build:web      # dist/web, the folder the server reads (POSTA_WEB)
    npm run dev:web        # development, with the server running next to it

`web/` is the interface, `shared/` the types it shares with the server. Every [release](https://github.com/andrea1999-wq/posta-webui/releases) has the compiled files.
It holds no address and no key: it only talks to the server it is opened from. Texts and comments in the code are in Italian; the texts are
the keys of the translations in `web/src/testi/`, and the tests fail if one is missing.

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
italiano e fanno da chiave per le traduzioni in `web/src/testi/`; se ne manca una, le prove non passano.

## Licenza

AGPL-3.0. Fa parte di [Posta](https://github.com/andrea1999-wq/posta-api), derivata da [Ratatoskr](https://github.com/magnuspihl/Ratatoskr).
Un problema di sicurezza? [Segnalazione privata](https://github.com/andrea1999-wq/posta-api/security/advisories/new).
