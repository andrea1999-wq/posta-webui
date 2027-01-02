# API di Posta

[English](README.md) · **Italiano**

Le API del server di Posta: le stesse che usano il sito e le app per Android e PC.

**Entrare.** Si entra con `POST /auth/password/login`, che dà un cookie di sessione: `__Host-posta` con HTTPS, `posta` senza. Vale 30 giorni dall'ultimo uso, al massimo 90 in tutto.

**L'intestazione `x-posta: 1`** serve in ogni richiesta che cambia qualcosa (POST, PUT, DELETE): senza, la risposta è 403. Un altro sito non può aggiungerla.

**Lingua.** `x-lingua: it`, `en` o `de` sceglie la lingua dei messaggi.

**Errori.** Sempre JSON con `error`, un testo che si può mostrare. Gli orari sono ISO 8601 in UTC, salvo dove è scritto altro.

**Attenzione.** Sono fatte per i programmi di Posta e possono cambiare da una versione all'altra. Per collegare un assistente c'è `/mcp`.

La stessa descrizione, in formato OpenAPI: [`it.json`](../../server/src/openapi/it.json), da aprire con Swagger, Postman e simili. Dentro Posta sta in Impostazioni, Assistenti, "Documentazione delle API", dove le chiamate che leggono si possono anche provare.

- [Accesso](#accesso): Entrare e uscire. Chi entra riceve il cookie di sessione.
- [Utente e preferenze](#utente-e-preferenze): Chi sono e come voglio Posta.
- [Sicurezza](#sicurezza): Password, verifica in due passaggi, passkey e dispositivi.
- [Caselle](#caselle): Le caselle di posta collegate, con password o dal sito di Google e Microsoft.
- [Leggere la posta](#leggere-la-posta): Cartelle, elenchi, ricerca, messaggi e allegati.
- [Mettere in ordine](#mettere-in-ordine): Segnare, spostare, eliminare, iscrizioni, spam, categorie e regole.
- [Scrivere e inviare](#scrivere-e-inviare): Invio, bozze, messaggi in uscita, pixel di lettura e file grandi.
- [Firme](#firme): Firme con un nome, per tutte le caselle o per una sola. Quale usare si sceglie nelle preferenze (`signatureUse`).
- [Risposte pronte e assenze](#risposte-pronte-e-assenze): Testi da mettere in un messaggio, risposta automatica di chi è via e messaggi che aspettano una risposta.
- [Esportare e importare](#esportare-e-importare): Una casella in un file, e viceversa: uno ZIP con un MBOX per cartella.
- [Immagini e pixel spia](#immagini-e-pixel-spia): Di chi si mostrano le immagini e chi può sapere quando si apre un messaggio.
- [Calendari](#calendari): CalDAV, indirizzi iCal in sola lettura e Google.
- [Avvisi e tempo reale](#avvisi-e-tempo-reale): Notifiche del browser, canale delle app e WebSocket della pagina.
- [Assistenti (MCP)](#assistenti-mcp): Claude, ChatGPT e altri programmi che usano Posta con un gettone: una chiave creata a mano, o il permesso chiesto da soli (OAuth).
- [Gestione del server](#gestione-del-server): Utenti, inviti, limiti, accessi di Google e Microsoft, versione. Solo per chi gestisce.
- [Altro](#altro): Stato, questa descrizione e pagine pubbliche.
- [Assistenti che si collegano da soli](#assistenti-che-si-collegano-da-soli): ChatGPT, Claude e gli altri chiedono il permesso con OAuth 2.1, come vuole la specifica MCP: si registrano, mandano l’utente su Posta a dire sì, e ritirano un gettone per `/mcp`.
- [Forme dei dati](#forme-dei-dati)

## Accesso

Entrare e uscire. Chi entra riceve il cookie di sessione.

### Come si può entrare

`GET /auth/methods`

Senza accesso.

**Riceve**: { password: boolean; registration: boolean; registrationCode: boolean; passkey: boolean; oidc: { label: string } oppure null; dev: boolean }

### Entra con nome e password

`POST /auth/password/login`

Con la verifica in due passaggi attiva la prima risposta è 401 con `totpRequired`: si riprova aggiungendo `code`. Chi sbaglia troppe volte resta fuori per un tempo sempre più lungo (429).

Senza accesso.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `username` | string |  |
| `password` | string |  |
| `code` (facoltativo) | string | Codice della verifica in due passaggi, o uno di recupero. |

**Riceve**: [Ok](#ok)

**Errori**: 400, 401, 403, 429

### Crea un utente

`POST /auth/password/register`

Senza accesso.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `username` | string |  |
| `password` | string |  |
| `code` (facoltativo) | string | Codice di avvio, per il primo utente. |

**Riceve**: [Ok](#ok)

**Errori**: 400, 403, 409, 429

### Esci da questo dispositivo

`POST /auth/logout`

Senza accesso.

**Riceve**: { redirect: string }

**Errori**: 403

### Comincia l’accesso con passkey

`POST /auth/passkey/start`

Senza accesso.

**Riceve**: { challenge: string; rpId: string }

**Errori**: 403

### Entra con la passkey

`POST /auth/passkey/login`

I valori vengono da WebAuthn, in base64url.

Senza accesso.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string |  |
| `clientData` | string |  |
| `authenticatorData` | string |  |
| `signature` | string |  |
| `userHandle` (facoltativo) | string oppure null |  |

**Riceve**: [Ok](#ok)

**Errori**: 400, 401, 403, 429

### Codice per collegare un’app

`POST /auth/app/code`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `challenge` | string | SHA-256 del segreto dell’app, in base64url (PKCE). |

**Riceve**: { code: string }

**Errori**: 400, 401, 403

### L’app entra con il codice

`POST /auth/app/token`

Senza accesso.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `code` | string |  |
| `verifier` | string |  |

**Riceve**: [Ok](#ok)

**Errori**: 400, 401, 403, 429

### Guarda un invito

`POST /auth/invite`

Senza accesso.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `code` | string |  |

**Riceve**: { username: string oppure null; expiresAt: string }

**Errori**: 400, 403, 404, 429

### Accetta un invito

`POST /auth/invite/accept`

Senza accesso.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `code` | string |  |
| `username` (facoltativo) | string |  |
| `password` | string |  |

**Riceve**: [Ok](#ok)

**Errori**: 400, 403, 404, 409, 429

### Ritorno da Google o Microsoft

`GET /auth/{provider}/ritorno`

Ci arriva il browser dopo l’accesso sul loro sito: non si chiama a mano.

Senza accesso.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `provider` | `google`, `microsoft` | Il servizio. |
| `state` (facoltativo) | string |  |
| `code` (facoltativo) | string |  |
| `error` (facoltativo) | string |  |
| `error_description` (facoltativo) | string |  |

**Riceve**: `text/html`

**Errori**: 400

### Conferma di chi è la casella

`POST /auth/{provider}/ritorno`

Lo manda la domanda "Di chi è questa Posta?".

Senza accesso.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `provider` | `google`, `microsoft` | Il servizio. |

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `state` | string |  |
| `code` | string |  |

**Riceve**: `text/html`

**Errori**: 400

### Entra senza password (solo sviluppo)

`GET /auth/dev-login`

Esiste solo con `POSTA_DEVELOPMENT`: su un server vero risponde 404.

Senza accesso.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `user` (facoltativo) | string |  |

**Errori**: 400, 403, 404

## Utente e preferenze

Chi sono e come voglio Posta.

### Chi sono

`GET /api/me`

La prima chiamata da fare: dice se la sessione vale (401 se no), le preferenze e il ruolo.

**Riceve**: [Me](#me)

**Errori**: 401

### Salva le preferenze

`PUT /api/preferences`

Vanno mandate tutte: un campo che manca torna al valore di serie.

**Manda**: [Preferences](#preferences)

**Riceve**: [Preferences](#preferences)

**Errori**: 400, 401, 403

## Sicurezza

Password, verifica in due passaggi, passkey e dispositivi.

### Cambia la password

`PUT /api/password`

Chiude gli altri dispositivi e toglie passkey e assistenti.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `current` | string |  |
| `next` | string |  |

**Riceve**: [Ok](#ok)

**Errori**: 400, 401, 403, 429

### Stato della verifica in due passaggi

`GET /api/2fa`

**Riceve**: { enabled: boolean; recoveryCodes: integer }

**Errori**: 401

### Prepara la verifica in due passaggi

`POST /api/2fa/setup`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `password` | string |  |

**Riceve**: { secret: string; uri: string; qr: string }

**Errori**: 400, 401, 403, 429

### Attivala con il primo codice

`POST /api/2fa/enable`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `code` | string |  |

**Riceve**: { recoveryCodes: elenco di string }

**Errori**: 400, 401, 403, 429

### Disattivala

`POST /api/2fa/disable`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `password` | string |  |
| `code` | string |  |

**Riceve**: [Ok](#ok)

**Errori**: 400, 401, 403, 429

### Le passkey

`GET /api/passkeys`

**Riceve**: [Passkeys](#passkeys)

**Errori**: 401

### Salva la passkey

`POST /api/passkeys`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `name` | string |  |
| `id` | string |  |
| `clientData` | string |  |
| `authenticatorData` | string |  |
| `publicKey` | string |  |
| `alg` | `-7`, `-257` |  |

**Riceve**: [Passkeys](#passkeys)

**Errori**: 400, 401, 403, 409

### Comincia una passkey nuova

`POST /api/passkeys/start`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `password` | string |  |
| `code` (facoltativo) | string |  |

**Riceve**: { challenge: string; rpId: string; userId: string; userName: string; exclude: elenco di string }

**Errori**: 400, 401, 403, 429

### Togli una passkey

`DELETE /api/passkeys/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della passkey. |

**Riceve**: [Passkeys](#passkeys)

**Errori**: 401, 403, 404

### I dispositivi collegati

`GET /api/sessions`

**Riceve**: elenco di [Session](#session)

**Errori**: 401

### Scollega un dispositivo

`DELETE /api/sessions/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della sessione. |

**Riceve**: [Ok](#ok)

**Errori**: 401, 403, 404

### Scollega tutti gli altri

`POST /api/sessions/revoke-others`

**Riceve**: { closed: integer }

**Errori**: 401, 403

### Attività recente

`GET /api/security-events`

Gli ultimi 100: accessi, tentativi falliti e cambi di sicurezza.

**Riceve**: elenco di [SecurityEvent](#securityevent)

**Errori**: 401

## Caselle

Le caselle di posta collegate, con password o dal sito di Google e Microsoft.

### Le mie caselle

`GET /api/accounts`

Le password non tornano mai indietro. L’`id` serve in quasi tutte le altre chiamate, come `accountId`.

**Riceve**: elenco di [Account](#account)

**Errori**: 401

### Aggiungi una casella

`POST /api/accounts`

Prima di salvarla prova IMAP e SMTP. Oltre il limite dell’utente risponde 403.

**Manda**: [AccountInput](#accountinput)

**Riceve**: [Account](#account)

**Errori**: 400, 401, 403, 502

### Cambia una casella

`PUT /api/accounts/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della casella. |

**Manda**: [AccountInput](#accountinput)

**Riceve**: [Account](#account)

**Errori**: 400, 401, 403, 404, 502

### Togli una casella

`DELETE /api/accounts/{id}`

Da Posta, non dal servizio: i messaggi restano dove sono. 409 se ha ancora messaggi in uscita.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della casella. |

**Riceve**: [Ok](#ok)

**Errori**: 401, 403, 404, 409

### Il suono della sua posta nuova

`PUT /api/accounts/{id}/sound`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della casella. |

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `sound` | string | Come in `accountSounds`; vuoto per quello del dispositivo. |

**Riceve**: [Preferences](#preferences)

**Errori**: 400, 401, 403, 404

### Prova i dati senza salvare

`POST /api/accounts/test`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `account` | [AccountInput](#accountinput) |  |
| `id` (facoltativo) | string oppure null | Casella già salvata, per usare la sua password. |

**Riceve**: [Ok](#ok)

**Errori**: 400, 401, 403, 404, 502

### Trova i server dall’indirizzo

`POST /api/accounts/discover`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `email` | string |  |

**Riceve**: { found: [DiscoveredServers](#discoveredservers) oppure null }

**Errori**: 400, 401, 403, 429

### Collega da Google o Microsoft

`POST /api/oauth/{provider}/start`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `provider` | `google`, `microsoft` | Il servizio. |

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `email` (facoltativo) | string |  |
| `displayName` (facoltativo) | string |  |
| `color` (facoltativo) | string | Obbligatorio per una casella. |
| `calendar` (facoltativo) | boolean | I calendari invece della posta (solo Google). |
| `files` (facoltativo) | boolean | Drive o OneDrive. |

**Riceve**: { id: string; url: string }

**Errori**: 400, 401, 403, 404

### A che punto è il collegamento

`GET /api/oauth/{provider}/start/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `provider` | `google`, `microsoft` | Il servizio. |
| `id` | string | Quello dato da start. |

**Riceve**: { state: `wait`, `done`, `error`; accountId?: string; warning?: string oppure null; error?: string }

**Errori**: 401, 404

## Leggere la posta

Cartelle, elenchi, ricerca, messaggi e allegati.

### Le cartelle di tutte le caselle

`GET /api/folders`

**Riceve**: elenco di [AccountFolders](#accountfolders)

**Errori**: 401

### Elenco e ricerca

`GET /api/messages`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` (facoltativo) | string | Una sola casella. Senza, tutte insieme. |
| `folder` (facoltativo) | string | `path` della cartella. Senza `accountId`: vuoto per la posta in arrivo, oppure `\Sent`, `\Drafts`, `\Junk`, `\Trash`, `\Flagged`. `\Topic:&lt;id>` per una categoria. |
| `q` (facoltativo) | string | Cerca. Filtri: `da:` `a:` `cc:` `oggetto:` `testo:` `ha:allegato` `è:nonletto` `dopo:` `prima:` `casella:`, anche in inglese e tedesco. |
| `unread` (facoltativo) | `1` | Solo da leggere. |
| `cursor` (facoltativo) | string | Quello della pagina prima. |
| `limit` (facoltativo) | integer |  |
| `quick` (facoltativo) | `1` | Subito ciò che il server ha già, se c’è, con `stale`. |
| `fast` (facoltativo) | `1` | Non aspetta le caselle lente: finiscono in `pending`. |

**Riceve**: [MessageList](#messagelist)

**Errori**: 400, 401, 404, 409, 502

### Apri un messaggio

`GET /api/message`

Non lo segna come letto: per quello c’è /api/messages/actions.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string | Id della casella. |
| `folder` | string | `path` della cartella. |
| `uid` | integer |  |
| `uidValidity` | string |  |
| `remote` (facoltativo) | `0`, `1` | Immagini esterne: 1 le carica, 0 no. Senza, decidono le preferenze. |
| `pixel` (facoltativo) | `1` | Stavolta passano anche i pixel spia. |

**Riceve**: [MessageDetail](#messagedetail)

**Errori**: 400, 401, 404, 409, 502, 504

### Un messaggio da tenere sul dispositivo

`GET /api/offline/message`

Come /api/message, ma per nessuno risulta aperto: niente immagini esterne, e Posta non ne impara niente.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string | Id della casella. |
| `folder` | string | `path` della cartella. |
| `uid` | integer |  |
| `uidValidity` | string |  |

**Riceve**: [MessageDetail](#messagedetail)

**Errori**: 400, 401, 404, 409, 502, 504

### Controlla virus e truffe

`POST /api/message/check`

**Manda**: [MessageRef](#messageref) + { once?: boolean }

**Riceve**: [MessageCheck](#messagecheck)

**Errori**: 400, 401, 403, 404, 409, 502, 504

### Segnala un avviso sbagliato

`POST /api/message/check/wrong`

Vale per questo messaggio e per i suoi allegati, anche in altri messaggi. Un modello impara dalle segnalazioni di ognuno e abbassa gli avvisi simili, solo se il mittente è verificato; un virus noto non lo scusa mai da solo.

**Manda**: [MessageRef](#messageref) + { wrong: boolean }

**Riceve**: [MessageCheck](#messagecheck)

**Errori**: 400, 401, 403, 404, 409, 429, 502, 504

### Leggi un messaggio allegato

`GET /api/eml`

Un allegato .eml, aperto come un messaggio qualunque.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string | Id della casella. |
| `folder` | string | `path` della cartella. |
| `uid` | integer |  |
| `uidValidity` | string |  |
| `index` (facoltativo) | integer | Numero dell’allegato (`index` nel messaggio). |
| `part` (facoltativo) | string | Oppure la sua parte (`part`), per i messaggi grandi. |
| `inside` (facoltativo) | string | La strada fino a un allegato dentro un messaggio allegato. |
| `remote` (facoltativo) | `1` | Con le immagini esterne. |

**Riceve**: [MessageDetail](#messagedetail)

**Errori**: 400, 401, 404, 409, 502, 504

### Scarica un allegato

`GET /api/attachment`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string | Id della casella. |
| `folder` | string | `path` della cartella. |
| `uid` | integer |  |
| `uidValidity` | string |  |
| `index` (facoltativo) | integer | Numero dell’allegato (`index` nel messaggio). |
| `part` (facoltativo) | string | Oppure la sua parte (`part`), per i messaggi grandi. |
| `inside` (facoltativo) | string | La strada fino a un allegato dentro un messaggio allegato. |
| `view` (facoltativo) | `pdf` | Lo mostra nel browser, solo se è davvero un PDF. |

**Riceve**: `application/octet-stream`

**Errori**: 400, 401, 404, 409, 415, 502

### Leggi un messaggio allegato

`GET /api/attachment/message`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string | Id della casella. |
| `folder` | string | `path` della cartella. |
| `uid` | integer |  |
| `uidValidity` | string |  |
| `index` (facoltativo) | integer | Numero dell’allegato (`index` nel messaggio). |
| `part` (facoltativo) | string | Oppure la sua parte (`part`), per i messaggi grandi. |
| `inside` (facoltativo) | string | La strada fino a un allegato dentro un messaggio allegato. |
| `remote` (facoltativo) | `1` | Carica le immagini esterne. |

**Riceve**: [AttachedMessage](#attachedmessage)

**Errori**: 400, 401, 404, 409, 502, 504

### Leggi una fattura elettronica

`GET /api/attachment/invoice`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string | Id della casella. |
| `folder` | string | `path` della cartella. |
| `uid` | integer |  |
| `uidValidity` | string |  |
| `index` (facoltativo) | integer | Numero dell’allegato (`index` nel messaggio). |
| `part` (facoltativo) | string | Oppure la sua parte (`part`), per i messaggi grandi. |
| `inside` (facoltativo) | string | La strada fino a un allegato dentro un messaggio allegato. |

**Riceve**: [Invoices](#invoices)

**Errori**: 400, 401, 404, 409, 502

### Scarica più allegati in uno zip

`GET /api/attachments/zip`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string | Id della casella. |
| `folder` | string | `path` della cartella. |
| `uid` | integer |  |
| `uidValidity` | string |  |
| `all` | string | Numeri degli allegati, o parti con la p davanti (`p2,p3.1`). |
| `name` (facoltativo) | string | La cartella dentro lo zip. |

**Riceve**: `application/zip`

**Errori**: 400, 401, 404, 409, 502

### Foto di un mittente

`GET /api/avatar`

404 se non c’è, o se le foto sono spente nelle preferenze.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `email` | string |  |
| `v` (facoltativo) | string | La versione scritta nell’elenco (`photo`): così si tiene a lungo. |

**Riceve**: `image/png`

**Errori**: 400, 401, 404

### Le ultime ricerche

`GET /api/searches`

**Riceve**: elenco di string

**Errori**: 401

### Ricorda una ricerca

`POST /api/searches`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `q` | string |  |

**Riceve**: elenco di string

**Errori**: 400, 401, 403

### Dimentica una ricerca

`POST /api/searches/remove`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `q` (facoltativo) | string | Senza, le dimentica tutte. |

**Riceve**: elenco di string

**Errori**: 400, 401, 403

## Mettere in ordine

Segnare, spostare, eliminare, iscrizioni, spam, categorie e regole.

### Fai qualcosa su uno o più messaggi

`POST /api/messages/actions`

Letto, contrassegna, sposta, archivia, elimina, posticipa.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `messages` | elenco di [MessageRef](#messageref) |  |
| `action` | [MessageAction](#messageaction) |  |

**Riceve**: [ActionResult](#actionresult)

**Errori**: 400, 401, 403, 404, 409, 502

### Segna tutto come letto

`POST /api/folders/read`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` (facoltativo) | string oppure null |  |
| `folder` | string | Come in /api/messages, ma obbligatorio: `INBOX` per la posta in arrivo. |

**Riceve**: [ReadAllResult](#readallresult)

**Errori**: 400, 401, 403, 404, 502

### Quante contrassegnate da leggere

`GET /api/starred/unread`

**Riceve**: { unread: integer }

**Errori**: 401

### Regole che contrassegnano da sole

`GET /api/star-rules`

**Riceve**: elenco di [Rule](#rule)

**Errori**: 401

### Aggiungi una regola

`POST /api/star-rules`

**Manda**: [RuleInput](#ruleinput) + { existing?: boolean }

**Riceve**: { rules: elenco di [Rule](#rule); starred: integer; unreachable: elenco di string }

**Errori**: 400, 401, 403

### Togli una regola

`DELETE /api/star-rules/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della regola. |

**Riceve**: elenco di [Rule](#rule)

**Errori**: 401, 403

### Le categorie

`GET /api/topics`

**Riceve**: [Topics](#topics)

**Errori**: 401

### Aggiungi una categoria

`POST /api/topics`

Al massimo 40.

**Manda**: [TopicInput](#topicinput)

**Riceve**: [Topics](#topics)

**Errori**: 400, 401, 403

### Cambia nome e regole

`PUT /api/topics/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della categoria. |

**Manda**: [TopicInput](#topicinput)

**Riceve**: [Topics](#topics)

**Errori**: 400, 401, 403

### Elimina una categoria

`DELETE /api/topics/{id}`

I messaggi restano dove sono.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della categoria. |

**Riceve**: [Topics](#topics)

**Errori**: 401, 403

### Mostrala o no nel menu

`PUT /api/topics/{id}/menu`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della categoria. |

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `on` | boolean |  |

**Riceve**: [Topics](#topics)

**Errori**: 400, 401, 403

### Accendi o spegni le categorie

`PUT /api/topics/settings`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `on` | boolean |  |

**Riceve**: [Topics](#topics)

**Errori**: 400, 401, 403

### Rimetti quelle di serie

`POST /api/topics/defaults`

**Riceve**: [Topics](#topics)

**Errori**: 401, 403

### Di’ in che categoria va un messaggio

`POST /api/topics/said`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `messages` | elenco di [MessageRef](#messageref) |  |
| `topic` | string oppure null | null: in nessuna. |
| `sender` (facoltativo) | boolean | Da ora in poi tutto ciò che scrive quel mittente. |

**Riceve**: [Topics](#topics)

**Errori**: 400, 401, 403, 404, 502

### Correggi il gruppo di un mittente

`POST /api/categories`

I tre gruppi della posta smart, non le categorie di /api/topics. Vale per quel mittente; un modello impara dalle correzioni e sposta fra newsletter e notifiche anche i messaggi simili di altri.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `address` | string |  |
| `category` | `person`, `notification`, `newsletter` oppure null | null: di nuovo automatico. |
| `message` (facoltativo) | [MessageRef](#messageref) | Il messaggio da cui è partita la correzione, per imparare anche da quello. |

**Riceve**: [Ok](#ok)

**Errori**: 400, 401, 403

### Newsletter e liste che ricevo

`GET /api/subscriptions`

Solo dagli ultimi 3 mesi.

**Riceve**: [Subscriptions](#subscriptions)

**Errori**: 401

### Disiscriviti con un clic

`POST /api/message/unsubscribe`

Solo se `unsubscribe.kind` è `clic`.

**Manda**: [MessageRef](#messageref) + { forged?: boolean }

**Riceve**: { ok: boolean; host: string }

**Errori**: 400, 401, 403, 404, 409, 429, 502

### Cestina la posta di una lista

`POST /api/subscriptions/trash`

500 messaggi alla volta: si richiama finché `remaining` è zero.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string |  |
| `address` | string |  |

**Riceve**: { undo: elenco di [UndoInfo](#undoinfo); moved: integer; remaining: integer }

**Errori**: 400, 401, 403, 404, 502

### Quanto ha imparato il filtro spam

`GET /api/spam`

**Riceve**: [SpamLearned](#spamlearned)

**Errori**: 401

### Fagli dimenticare tutto

`DELETE /api/spam`

**Riceve**: [SpamLearned](#spamlearned)

**Errori**: 401, 403

### Fallo imparare dalla posta che c’è

`POST /api/spam/learn`

**Riceve**: [SpamLearned](#spamlearned) + { errors: elenco di { accountId: string; error: string } }

**Errori**: 401, 403, 429

### “Non è spam”

`POST /api/not-spam`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `messages` | elenco di [MessageRef](#messageref) |  |

**Riceve**: [Ok](#ok)

**Errori**: 400, 401, 403, 404, 409, 502

## Scrivere e inviare

Invio, bozze, messaggi in uscita, pixel di lettura e file grandi.

### Invia un messaggio

`POST /api/send`

`multipart/form-data`: il messaggio in JSON nel campo `payload`, i file nei campi `files`. Con `undoSeconds` o `sendAt` resta in uscita, e si può ancora fermare.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `payload` | [ComposePayload](#composepayload) |  |
| `files` (facoltativo) | elenco di file |  |

**Riceve**: [SendResult](#sendresult)

**Errori**: 400, 401, 403, 404, 413, 429, 502

### Salva una bozza

`POST /api/drafts`

Stesso formato di /api/send.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `payload` | [ComposePayload](#composepayload) |  |
| `files` (facoltativo) | elenco di file |  |

**Riceve**: [DraftResult](#draftresult)

**Errori**: 400, 401, 403, 404, 413, 502

### Quanto possono pesare gli allegati

`GET /api/send-limit`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string |  |

**Riceve**: { files: integer }

**Errori**: 400, 401, 404

### Suggerisci destinatari

`GET /api/recipients`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `q` (facoltativo) | string | Le prime lettere di nome o indirizzo. |

**Riceve**: elenco di [Address](#address)

**Errori**: 400, 401

### Messaggi in uscita

`GET /api/outbox`

**Riceve**: elenco di [OutboxItem](#outboxitem)

**Errori**: 401

### Buttane uno

`DELETE /api/outbox/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id in uscita. |

**Riceve**: [Ok](#ok)

**Errori**: 401, 403, 410

### Annulla l’invio e rimettilo in Bozze

`POST /api/outbox/{id}/cancel`

410: è già partito.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id in uscita. |

**Riceve**: [DraftResult](#draftresult)

**Errori**: 401, 403, 410, 502

### Invia subito

`POST /api/outbox/{id}/send-now`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id in uscita. |

**Riceve**: [Ok](#ok)

**Errori**: 401, 403, 410

### Messaggi lasciati a metà

`GET /api/autosaves`

**Riceve**: elenco di { id: string; updatedAt: string; subject: string; to: string }

**Errori**: 401

### Riprendine uno

`GET /api/autosaves/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id del salvataggio. |

**Riceve**: [Autosave](#autosave)

**Errori**: 401, 404

### Salva un messaggio a metà

`PUT /api/autosaves/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Lo sceglie chi salva: da 8 a 64 lettere, numeri o trattini. |

**Manda**: [Autosave](#autosave)

**Riceve**: { updatedAt: string }

**Errori**: 400, 401, 403

### Butta un messaggio a metà

`DELETE /api/autosaves/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id del salvataggio. |

**Riceve**: [Ok](#ok)

**Errori**: 401, 403

### Messaggi inviati con il pixel di lettura

`GET /api/tracked`

**Riceve**: { messages: elenco di [TrackedMessage](#trackedmessage) }

**Errori**: 401

### Dove sta quel messaggio in Inviati

`GET /api/tracked/open`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string |  |
| `messageId` | string |  |

**Riceve**: { url: string }

**Errori**: 400, 401, 404, 502

### Smetti di seguirlo

`POST /api/tracked/forget`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string |  |
| `messageId` | string |  |

**Riceve**: [Ok](#ok)

**Errori**: 400, 401, 403, 404

### L’immagine del pixel di lettura

`GET /i/{name}`

La chiede il programma di chi riceve: chiederla conta come un’apertura. Risponde sempre allo stesso modo, anche se il segno non esiste.

Senza accesso.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `name` | string | Segno del messaggio, con `.gif` (o `.htm` per l’esca dei programmi). |

**Riceve**: `image/gif`

### Spazi per i file grandi

`GET /api/drives`

**Riceve**: [Drives](#drives)

**Errori**: 401

### Google Drive è pronto?

`GET /api/drives/check`

**Riceve**: { google: `ok`, `off`, `missing`, `unknown` }

**Errori**: 401

### Scollega uno spazio

`DELETE /api/drives/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id dello spazio. |

**Riceve**: [Drives](#drives)

**Errori**: 401, 403, 404

### Comincia a caricare un file grande

`POST /api/uploads`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `driveId` | string |  |
| `name` | string |  |
| `type` (facoltativo) | string |  |
| `size` | integer |  |

**Riceve**: { id: string; chunk: integer }

**Errori**: 400, 401, 403, 404, 502, 503

### Manda un pezzo

`PUT /api/uploads/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id del caricamento. |
| `from` | integer | Da che byte comincia. |

**Manda**: file

**Riceve**: { next: integer; url?: string }

**Errori**: 400, 401, 403, 404, 413, 502, 503

### Annulla il caricamento o cancella il file

`DELETE /api/uploads/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id del caricamento. |

**Riceve**: [Ok](#ok)

**Errori**: 401, 403, 404, 502, 503

## Firme

Firme con un nome, per tutte le caselle o per una sola. Quale usare si sceglie nelle preferenze (`signatureUse`).

### Firme e modelli

`GET /api/signatures`

**Riceve**: elenco di [Signature](#signature)

**Errori**: 401

### Aggiungi una firma o un modello

`POST /api/signatures`

Al massimo 60. Copiarne una in un’altra casella è aggiungerla di nuovo con quell’`accountId`.

**Manda**: [SignatureInput](#signatureinput)

**Riceve**: [Signature](#signature)

**Errori**: 400, 401, 403, 404

### Cambia una firma, o spostala

`PUT /api/signatures/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della firma. |

**Manda**: [SignatureInput](#signatureinput)

**Riceve**: [Signature](#signature)

**Errori**: 400, 401, 403, 404

### Elimina una firma

`DELETE /api/signatures/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della firma. |

**Riceve**: [Ok](#ok)

**Errori**: 401, 403, 404

### Che cosa si aggiunge a ciò che scrivo

`GET /api/office/mine`

Solo quelle che oggi possono valere per questo indirizzo; quali esattamente dipende anche dai destinatari.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string | La casella da cui si scrive. |

**Riceve**: { instead: elenco di string; below: elenco di string }

**Errori**: 400, 401, 404

### Le firme per tutti e i dati delle persone

`GET /api/office`

Solo proprietario e gestori.

**Riceve**: { signatures: elenco di [OfficeSignature](#officesignature); people: [OfficePeople](#officepeople) }

**Errori**: 401, 403

### Aggiungi una firma per tutti

`POST /api/office/signatures`

Solo proprietario e gestori.

Al massimo 50.

**Manda**: [OfficeSignature](#officesignature)

**Riceve**: [OfficeSignature](#officesignature)

**Errori**: 400, 401, 403

### Cambia una firma per tutti

`PUT /api/office/signatures/{id}`

Solo proprietario e gestori.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della firma. |

**Manda**: [OfficeSignature](#officesignature)

**Riceve**: [OfficeSignature](#officesignature)

**Errori**: 400, 401, 403, 404

### Elimina una firma per tutti

`DELETE /api/office/signatures/{id}`

Solo proprietario e gestori.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della firma. |

**Riceve**: [Ok](#ok)

**Errori**: 401, 403, 404

### Cambia l’ordine delle firme per tutti

`PUT /api/office/order`

Solo proprietario e gestori.

Fra quelle che prendono il posto della propria vale la prima.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `ids` | elenco di string |  |

**Riceve**: [Ok](#ok)

**Errori**: 400, 401, 403

### Salva i dati delle persone

`PUT /api/office/people`

Solo proprietario e gestori.

Sostituisce tutto l’elenco; al massimo 2000.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `people` | [OfficePeople](#officepeople) |  |

**Riceve**: [OfficePeople](#officepeople)

**Errori**: 400, 401, 403

### Come viene una firma per una persona

`POST /api/office/preview`

Solo proprietario e gestori.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `html` | string |  |
| `email` | string |  |

**Riceve**: { html: string }

**Errori**: 400, 401, 403

### Quanto si seguono i link delle firme per tutti

`GET /api/office/clicks`

Solo proprietario e gestori.

Solo numeri: né chi, né da quale messaggio.

**Riceve**: [OfficeClicks](#officeclicks)

**Errori**: 401, 403

### Un link contato di una firma

`GET /c/{token}`

Porta alla pagina (302) e aggiunge un clic al giorno.

Senza accesso.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `token` | string |  |

**Riceve**: `text/plain`

**Errori**: 404

## Risposte pronte e assenze

Testi da mettere in un messaggio, risposta automatica di chi è via e messaggi che aspettano una risposta.

### Le mie risposte pronte

`GET /api/replies`

**Riceve**: { own: elenco di [ReadyReply](#readyreply); shared: elenco di [ReadyReply](#readyreply) }

**Errori**: 401

### Aggiungi una risposta pronta

`POST /api/replies`

Al massimo 200.

**Manda**: [ReadyReplyInput](#readyreplyinput)

**Riceve**: [ReadyReply](#readyreply)

**Errori**: 400, 401, 403

### Cambia una risposta pronta

`PUT /api/replies/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della risposta. |

**Manda**: [ReadyReplyInput](#readyreplyinput)

**Riceve**: [ReadyReply](#readyreply)

**Errori**: 400, 401, 403, 404

### Elimina una risposta pronta

`DELETE /api/replies/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della risposta. |

**Riceve**: [Ok](#ok)

**Errori**: 401, 403, 404

### Il testo per questo messaggio

`POST /api/replies/{id}/text`

Con i dati già compilati; dove manca qualcosa della persona o del messaggio c’è “…”.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della risposta, propria o condivisa. |

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string |  |
| `to` (facoltativo) | string | I destinatari, come nel messaggio. |
| `subject` (facoltativo) | string |  |

**Riceve**: { html: string; text: string }

**Errori**: 400, 401, 403, 404

### Le risposte condivise

`GET /api/office/replies`

Solo proprietario e gestori.

**Riceve**: { replies: elenco di [ReadyReply](#readyreply) }

**Errori**: 401, 403

### Condividi una risposta

`POST /api/office/replies`

Solo proprietario e gestori.

**Manda**: [ReadyReplyInput](#readyreplyinput)

**Riceve**: [ReadyReply](#readyreply)

**Errori**: 400, 401, 403

### Cambia una risposta condivisa

`PUT /api/office/replies/{id}`

Solo proprietario e gestori.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della risposta. |

**Manda**: [ReadyReplyInput](#readyreplyinput)

**Riceve**: [ReadyReply](#readyreply)

**Errori**: 400, 401, 403, 404

### Elimina una risposta condivisa

`DELETE /api/office/replies/{id}`

Solo proprietario e gestori.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della risposta. |

**Riceve**: [Ok](#ok)

**Errori**: 401, 403, 404

### La mia risposta automatica

`GET /api/away`

**Riceve**: [AwayStatus](#awaystatus)

**Errori**: 401

### Cambia la risposta automatica

`PUT /api/away`

**Manda**: [Away](#away)

**Riceve**: [AwayStatus](#awaystatus)

**Errori**: 400, 401, 403, 404

### Le risposte automatiche decise per gli altri

`GET /api/office/away`

Solo proprietario e gestori.

**Riceve**: { away: elenco di [OfficeAway](#officeaway) }

**Errori**: 401, 403

### Decidi le risposte automatiche per gli altri

`PUT /api/office/away`

Solo proprietario e gestori.

Sostituisce tutto l’elenco; al massimo 500 indirizzi.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `away` | elenco di [OfficeAway](#officeaway) |  |

**Riceve**: { away: elenco di [OfficeAway](#officeaway) }

**Errori**: 400, 401, 403

### I messaggi che aspettano una risposta

`GET /api/awaited`

Si aggiungono spedendo con `awaitUntil`; chi risponde li toglie.

**Riceve**: [Awaited](#awaited)

**Errori**: 401

### Aspetta ancora

`PUT /api/awaited/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id dell’attesa. |

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `until` | string |  |

**Riceve**: [Awaited](#awaited)

**Errori**: 400, 401, 403, 404

### Non aspettare più

`DELETE /api/awaited/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id dell’attesa. |

**Riceve**: [Awaited](#awaited)

**Errori**: 401, 403, 404

### La pagina di quel messaggio

`GET /api/awaited/{id}/open`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id dell’attesa. |

**Riceve**: { url: string }

**Errori**: 401, 404, 502

## Esportare e importare

Una casella in un file, e viceversa: uno ZIP con un MBOX per cartella.

### A che punto sono

`GET /api/transfers`

**Riceve**: elenco di [Transfer](#transfer)

**Errori**: 401

### Ferma un lavoro, o dimentica com’è finito

`DELETE /api/transfers/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id del lavoro. |

**Riceve**: [Ok](#ok)

**Errori**: 401, 403

### La password del file che sta per partire

`POST /api/export`

Facoltativa. Vale due minuti, per l’esportazione con lo stesso `id`.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string |  |
| `password` | string |  |

**Riceve**: [Ok](#ok)

**Errori**: 400, 401, 403

### Scarica una casella

`GET /api/export`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Lo sceglie chi chiama, per seguirla in /api/transfers. |
| `accountId` | string |  |
| `folder` (facoltativo) | string | Solo questa cartella. |
| `locked` (facoltativo) | `1` | Rifiuta se la password non è arrivata. |

**Riceve**: `application/zip`

**Errori**: 400, 401, 404, 409, 502

### Annuncia un file da importare

`POST /api/import`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `name` | string |  |
| `size` | integer |  |

**Riceve**: { id: string; chunk: integer }

**Errori**: 400, 401, 403, 413

### Manda un pezzo

`PUT /api/import/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id del file. |
| `at` | integer | Da che byte comincia. |

**Manda**: file

**Riceve**: { received: integer }

**Errori**: 400, 401, 403, 404

### Comincia a importare

`POST /api/import/{id}`

423: il file ha una password, o quella mandata non è giusta.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id del file. |

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string |  |
| `folder` (facoltativo) | string oppure null | Senza, le cartelle indicate dal file. |
| `password` (facoltativo) | string |  |

**Riceve**: [Transfer](#transfer)

**Errori**: 400, 401, 403, 404, 409, 423

### Butta il file caricato

`DELETE /api/import/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id del file. |

**Riceve**: [Ok](#ok)

**Errori**: 401, 403

### Scarica le impostazioni

`GET /api/settings/export`

**Riceve**: [SettingsFile](#settingsfile)

**Errori**: 401

### Riprendi le impostazioni da un file

`POST /api/settings/import`

Si aggiungono a ciò che c’è, senza doppioni; le preferenze lo sostituiscono. Le caselle si riconoscono dall’indirizzo.

**Manda**: [SettingsFile](#settingsfile)

**Riceve**: [SettingsImported](#settingsimported)

**Errori**: 400, 401, 403, 413

## Immagini e pixel spia

Di chi si mostrano le immagini e chi può sapere quando si apre un messaggio.

### Domini con immagini sempre visibili

`GET /api/image-domains`

**Riceve**: elenco di [DomainName](#domainname)

**Errori**: 401

### Aggiungi un dominio

`POST /api/image-domains`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `domain` | string |  |

**Riceve**: elenco di [DomainName](#domainname)

**Errori**: 400, 401, 403

### Togli un dominio

`DELETE /api/image-domains/{dominio}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `dominio` | string | Il dominio. |

**Riceve**: elenco di [DomainName](#domainname)

**Errori**: 401, 403, 404

### Chi può usare i pixel spia

`GET /api/pixel-allowed`

**Riceve**: elenco di string

**Errori**: 401

### Permettili a qualcuno

`POST /api/pixel-allowed`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `who` | string | Indirizzo o dominio. |

**Riceve**: elenco di string

**Errori**: 400, 401, 403

### Togli il permesso

`DELETE /api/pixel-allowed/{address}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `address` | string | Indirizzo o dominio. |

**Riceve**: elenco di string

**Errori**: 401, 403

## Calendari

CalDAV, indirizzi iCal in sola lettura e Google.

### I miei calendari

`GET /api/calendars`

**Riceve**: elenco di [CalendarSource](#calendarsource)

**Errori**: 401

### Cambia nome, colore o visibilità

`PUT /api/calendars/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id del calendario. |

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `name` | string |  |
| `color` | string |  |
| `visible` | boolean |  |

**Riceve**: elenco di [CalendarSource](#calendarsource)

**Errori**: 400, 401, 403, 404

### Collega un servizio

`POST /api/calendar-sources`

Quelli di Google si collegano da /api/oauth/google/start con `calendar`.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `kind` | `caldav`, `ics` |  |
| `name` (facoltativo) | string |  |
| `url` | string |  |
| `user` (facoltativo) | string |  |
| `password` (facoltativo) | string |  |

**Riceve**: elenco di [CalendarSource](#calendarsource)

**Errori**: 400, 401, 403, 429, 502

### Scollega un servizio

`DELETE /api/calendar-sources/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id del servizio. |

**Riceve**: elenco di [CalendarSource](#calendarsource)

**Errori**: 401, 403, 404

### Rileggi i suoi calendari

`POST /api/calendar-sources/{id}/refresh`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id del servizio. |

**Riceve**: elenco di [CalendarSource](#calendarsource)

**Errori**: 401, 403, 404, 502

### Eventi di un periodo

`GET /api/events`

Quelli ripetuti arrivano già uno per volta.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `from` | string |  |
| `to` | string |  |
| `tz` | string |  |
| `fast` (facoltativo) | `1` | Subito quelli già pronti, se ci sono, con `stale`. |

**Riceve**: [Events](#events)

**Errori**: 400, 401

### Crea un evento

`POST /api/events`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `calendarId` | string |  |
| `event` | [EventInput](#eventinput) |  |

**Riceve**: { uid: string }

**Errori**: 400, 401, 403, 404, 502

### Cambia un evento

`PUT /api/events`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `target` | [EventTarget](#eventtarget) |  |
| `event` | [EventInput](#eventinput) |  |

**Riceve**: [Ok](#ok)

**Errori**: 400, 401, 403, 404, 409, 502

### Elimina un evento

`POST /api/events/delete`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `target` | [EventTarget](#eventtarget) |  |
| `single` (facoltativo) | boolean | Solo quella volta, le altre restano. |
| `tz` | string |  |

**Riceve**: [Ok](#ok)

**Errori**: 400, 401, 403, 404, 409, 502

### Cerca fra gli eventi

`GET /api/events/search`

Da un anno fa a fra un anno, nel titolo, nel luogo, nelle note e fra gli invitati. Di una serie solo la prossima volta.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `q` | string |  |
| `tz` | string |  |

**Riceve**: [Events](#events)

**Errori**: 400, 401

### Cerca un luogo

`GET /api/places`

Dati di OpenStreetMap. Chiede il server, non il browser. Sotto i tre caratteri non cerca.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `q` | string |  |

**Riceve**: { available: boolean; places: elenco di [Place](#place) }

**Errori**: 400, 401, 429, 502

### Evento proposto da un messaggio

`GET /api/message/event`

Giorno, ora e luogo trovati nel testo. Non crea niente.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string | Id della casella. |
| `folder` | string | `path` della cartella. |
| `uid` | integer |  |
| `uidValidity` | string |  |
| `tz` | string |  |

**Riceve**: [EventProposal](#eventproposal)

**Errori**: 400, 401, 404, 409, 502

### Leggi un invito

`GET /api/invite`

Un allegato .ics di un messaggio.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string | Id della casella. |
| `folder` | string | `path` della cartella. |
| `uid` | integer |  |
| `uidValidity` | string |  |
| `index` (facoltativo) | integer | Numero dell’allegato (`index` nel messaggio). |
| `part` (facoltativo) | string | Oppure la sua parte (`part`), per i messaggi grandi. |
| `inside` (facoltativo) | string | La strada fino a un allegato dentro un messaggio allegato. |
| `tz` | string |  |
| `saved` (facoltativo) | `1` | Guarda anche se è già in un calendario. |

**Riceve**: [Invite](#invite)

**Errori**: 400, 401, 404, 409, 502

### Metti un invito in calendario

`POST /api/invite`

Senza rispondere a chi invita. Se era annullato, lo toglie.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `message` | { accountId: string; folder: string; uid: integer; uidValidity: string; index?: integer; part?: string; inside?: string; tz: string } |  |
| `calendarId` | string | Vuoto se c’è già: si aggiorna dov’è. |

**Riceve**: [InviteResult](#inviteresult)

**Errori**: 400, 401, 403, 404, 409, 502

### Rispondi a un invito

`POST /api/invite/answer`

La risposta parte per posta, da «In uscita».

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `message` | { accountId: string; folder: string; uid: integer; uidValidity: string; index?: integer; part?: string; inside?: string; tz: string } |  |
| `answer` | `accepted`, `declined`, `tentative` |  |
| `calendarId` (facoltativo) | string oppure null | Dove tenerlo; senza, parte solo la risposta. |

**Riceve**: [InviteResult](#inviteresult)

**Errori**: 400, 401, 403, 404, 409, 502

### Leggi un file .ics

`POST /api/invite/file`

Un file aperto dal dispositivo, non arrivato per posta: `asks` è sempre falso, perché non c’è una casella da cui rispondere.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `content` | string | Il testo del file. |
| `tz` (facoltativo) | string |  |
| `saved` (facoltativo) | boolean | Guarda anche se è già in un calendario. |

**Riceve**: [Invite](#invite)

**Errori**: 400, 401, 403, 502

### Metti in calendario un file .ics

`POST /api/invite/file/keep`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `content` | string | Il testo del file. |
| `tz` (facoltativo) | string |  |
| `calendarId` | string | Vuoto se c’è già: si aggiorna dov’è. |

**Riceve**: [InviteResult](#inviteresult)

**Errori**: 400, 401, 403, 404, 409, 502

## Avvisi e tempo reale

Notifiche del browser, canale delle app e WebSocket della pagina.

### WebSocket della pagina

`GET /api/ws`

Accetta solo la pagina di questo server (`Origin`); senza sessione si chiude con il codice 4401. Manda oggetti JSON con `type`: `hello`, `mailbox`, `reset`, `changed`, `threads`, `snoozeEnded`, `outbox`, `reads`, `readAll`. La pagina può mandare `{"type":"presence","active":true}`: finché è davanti agli occhi gli altri browser non ricevono notifiche.

**Errori**: 401

### Canale degli avvisi per le app

`GET /api/notifications`

Resta aperto (Server-Sent Events): prima `pronto` con l’ora del server, poi un evento `avviso` per ogni notifica.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `da` (facoltativo) | integer | Momento dell’ultimo avviso visto, in millisecondi: si ricevono quelli persi. |
| `battito` (facoltativo) | integer | Secondi fra un segno di vita e l’altro. |
| `appuntamenti` (facoltativo) | `1` | Anche i promemoria degli appuntamenti (`event: true`): chi li chiede deve poterli spegnere. |

**Riceve**: `text/event-stream`

**Errori**: 400, 401, 403

### Chiave per le notifiche del browser

`GET /api/push`

**Riceve**: { publicKey: string }

**Errori**: 401

### Iscrivi questo browser

`POST /api/push/subscriptions`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `endpoint` | string |  |
| `keys` | { p256dh: string; auth: string } |  |

**Riceve**: [Ok](#ok)

**Errori**: 400, 401, 403

### Togli l’iscrizione

`DELETE /api/push/subscriptions`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `endpoint` | string |  |

**Riceve**: [Ok](#ok)

**Errori**: 400, 401, 403

### Manda una notifica di prova

`POST /api/push/test`

**Riceve**: { delivered: integer }

**Errori**: 401, 403

## Assistenti (MCP)

Claude, ChatGPT e altri programmi che usano Posta con un gettone: una chiave creata a mano, o il permesso chiesto da soli (OAuth).

### L’indirizzo per gli assistenti

`POST /mcp`

Model Context Protocol via HTTP (JSON-RPC 2.0), con `Authorization: Bearer <gettone>`. Il gettone decide che cosa si vede. Un messaggio inviato da qui aspetta un minuto in uscita.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `jsonrpc` | `2.0` |  |
| `id` (facoltativo) | string oppure integer |  |
| `method` | string |  |
| `params` (facoltativo) | object |  |

**Riceve**: { jsonrpc: string; id: string oppure integer; result?: object; error?: { code: integer; message: string } }

**Errori**: 400, 401

### Gli assistenti collegati

`GET /api/assistants`

**Riceve**: { url: string; tokens: elenco di [Assistant](#assistant) }

**Errori**: 401

### Collega un assistente

`POST /api/assistants`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `name` | string |  |
| `scopes` | elenco di [AssistantScope](#assistantscope) |  |
| `accounts` (facoltativo) | elenco di string oppure null | null: tutte le caselle. |
| `days` (facoltativo) | integer oppure null | null: senza scadenza. |
| `password` | string |  |

**Riceve**: { token: string }

**Errori**: 400, 401, 403, 404, 429

### Scollega un assistente

`DELETE /api/assistants/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id dell’assistente. |

**Riceve**: [Ok](#ok)

**Errori**: 401, 403, 404

### Che cosa hanno fatto

`GET /api/assistants/activity`

**Riceve**: elenco di [AssistantEvent](#assistantevent)

**Errori**: 401

### Chiedi aiuto per scrivere, o un riassunto

`POST /api/writing-help`

Qui non gira nessun modello: la richiesta la legge un assistente collegato con il permesso di preparare bozze (409 se non ce n’è uno per questa casella), con gli strumenti `get_writing_request` e `answer_writing_request`. Resta in memoria per 30 minuti.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string |  |
| `task` | `reply`, `improve`, `summary` | `reply`: una risposta. `improve`: lo stesso testo, detto meglio. `summary`: il riassunto di `thread`. |
| `written` (facoltativo) | string | Che cosa c’è già di scritto. |
| `wish` (facoltativo) | string |  |
| `about` (facoltativo) | [MessageRef](#messageref) oppure null | Il messaggio a cui si risponde. |
| `thread` (facoltativo) | elenco di [MessageRef](#messageref) | La conversazione da riassumere, dal più vecchio; contano gli ultimi 25. |

**Riceve**: { id: string; prompt: string; url: string }

**Errori**: 400, 401, 403, 404, 409

### A che punto è

`GET /api/writing-help/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della richiesta. |

**Riceve**: { id: string; state: `waiting`, `read`, `done`; text: string; by: string }

**Errori**: 401, 404

### Lascia perdere

`DELETE /api/writing-help/{id}`

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id della richiesta. |

**Riceve**: [Ok](#ok)

**Errori**: 401, 403

## Gestione del server

Utenti, inviti, limiti, accessi di Google e Microsoft, versione. Solo per chi gestisce.

### Gli utenti del server

`GET /api/users`

Solo proprietario e gestori.

Chi c’è e quanto usa, mai la sua posta.

**Riceve**: [ServerUsers](#serverusers)

**Errori**: 401, 403

### Invita qualcuno

`POST /api/users/invites`

Solo proprietario e gestori.

Vale 7 giorni.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `note` (facoltativo) | string |  |

**Riceve**: [Link](#link)

**Errori**: 400, 401, 403

### Ritira un invito

`DELETE /api/users/invites/{id}`

Solo proprietario e gestori.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id dell’invito. |

**Riceve**: [ServerUsers](#serverusers)

**Errori**: 401, 403

### Limiti per tutti

`PUT /api/users/limits`

Solo il proprietario.

**Manda**: [UserLimits](#userlimits)

**Riceve**: [ServerUsers](#serverusers)

**Errori**: 400, 401, 403

### Limiti di un utente

`PUT /api/users/{id}/limits`

Solo proprietario e gestori.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id dell’utente. |

**Manda**: [UserLimits](#userlimits)

**Riceve**: [ServerUsers](#serverusers)

**Errori**: 400, 401, 403, 404

### Fai rientrare chi è rimasto fuori

`POST /api/users/{id}/reset`

Solo proprietario e gestori.

Un collegamento per scegliere una password nuova, valido un giorno.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id dell’utente. |

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `password` | string | La propria. |

**Riceve**: [Link](#link)

**Errori**: 400, 401, 403, 404, 429

### Nomina o togli un gestore

`POST /api/users/{id}/role`

Solo il proprietario.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id dell’utente. |

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `manager` | boolean |  |
| `password` | string |  |

**Riceve**: [ServerUsers](#serverusers)

**Errori**: 400, 401, 403, 404, 429

### Cedi il server

`POST /api/users/{id}/owner`

Solo il proprietario.

Solo il nuovo proprietario può restituirlo.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id dell’utente. |

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `password` | string |  |

**Riceve**: [ServerUsers](#serverusers)

**Errori**: 400, 401, 403, 404, 409, 429

### Elimina un utente

`POST /api/users/{id}/delete`

Solo proprietario e gestori.

Con tutto ciò che ha in Posta. Non si può annullare.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string | Id dell’utente. |

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `password` | string |  |

**Riceve**: [ServerUsers](#serverusers)

**Errori**: 400, 401, 403, 404, 429

### Accessi di Google e Microsoft

`GET /api/server/oauth`

Solo proprietario e gestori.

**Riceve**: elenco di [ServerOauth](#serveroauth)

**Errori**: 401, 403

### Accendine uno

`PUT /api/server/oauth/{provider}`

Solo proprietario e gestori.

Il segreto non torna mai indietro.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `provider` | `google`, `microsoft` | Il servizio. |

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `clientId` | string |  |
| `secret` (facoltativo) | string |  |

**Riceve**: elenco di [ServerOauth](#serveroauth)

**Errori**: 400, 401, 403, 404

### Spegnilo

`DELETE /api/server/oauth/{provider}`

Solo proprietario e gestori.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `provider` | `google`, `microsoft` | Il servizio. |

**Riceve**: elenco di [ServerOauth](#serveroauth)

**Errori**: 401, 403, 404

### Versione, e se ce n’è una nuova

`GET /api/server/version`

Solo proprietario e gestori.

**Riceve**: [ServerVersion](#serverversion)

**Errori**: 401, 403

### Accendi o spegni il controllo

`PUT /api/server/version`

Solo proprietario e gestori.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `check` | boolean |  |

**Riceve**: [ServerVersion](#serverversion)

**Errori**: 400, 401, 403

### Controlla adesso

`POST /api/server/version/check`

Solo proprietario e gestori.

**Riceve**: [ServerVersion](#serverversion)

**Errori**: 401, 403, 502

## Altro

Stato, questa descrizione e pagine pubbliche.

### Il server è acceso?

`GET /healthz`

Senza accesso.

**Riceve**: [Ok](#ok)

### Questa descrizione

`GET /api/openapi.json`

In formato OpenAPI 3.0.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `lang` (facoltativo) | `it`, `en` | Senza, la lingua di chi chiede; il tedesco riceve l’inglese. |

**Riceve**: object

**Errori**: 400, 401

### Che cos’è Posta

`GET /informazioni`

Senza accesso.

**Riceve**: `text/html`

### Privacy

`GET /privacy`

Senza accesso.

**Riceve**: `text/html`

### Condizioni

`GET /condizioni`

Senza accesso.

**Riceve**: `text/html`

## Assistenti che si collegano da soli

ChatGPT, Claude e gli altri chiedono il permesso con OAuth 2.1, come vuole la specifica MCP: si registrano, mandano l’utente su Posta a dire sì, e ritirano un gettone per `/mcp`.

### Chi chiede di collegarsi

`GET /api/assistants/request`

Quello che un assistente scrive nell’indirizzo `/oauth/authorize` a cui manda l’utente (OAuth 2.1 con PKCE). La pagina lo mostra prima di chiedere il permesso.

**Parametri**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `client_id` | string |  |
| `redirect_uri` | string |  |
| `response_type` | `code` |  |
| `code_challenge` | string |  |
| `code_challenge_method` | `S256` |  |
| `state` (facoltativo) | string |  |
| `scope` (facoltativo) | string |  |
| `resource` (facoltativo) | string |  |

**Riceve**: [AssistantRequest](#assistantrequest)

**Errori**: 400, 401

### Dai il permesso a un assistente

`POST /api/assistants/grant`

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `request` | object | Gli stessi campi di /api/assistants/request. |
| `scopes` | elenco di [AssistantScope](#assistantscope) |  |
| `accounts` (facoltativo) | elenco di string oppure null | null: tutte le caselle. |
| `days` (facoltativo) | integer oppure null | null: senza scadenza. |
| `password` | string |  |

**Riceve**: { redirect: string }

**Errori**: 400, 401, 403, 404, 429

### Dove si chiede il permesso per /mcp

`GET /.well-known/oauth-protected-resource`

Per gli assistenti che si collegano da soli (RFC 9728). Lo stesso indirizzo sta nel rifiuto di /mcp.

Senza accesso.

**Riceve**: { resource: string; authorization_servers: elenco di string; scopes_supported: elenco di string }

### Lo stesso, dove lo cerca chi parte da /mcp

`GET /.well-known/oauth-protected-resource/mcp`

Senza accesso.

**Riceve**: { resource: string; authorization_servers: elenco di string; scopes_supported: elenco di string }

### Come si chiede il permesso

`GET /.well-known/oauth-authorization-server`

OAuth 2.1 (RFC 8414): solo codice con PKCE S256, senza segreti. L’utente dice sì su `/oauth/authorize`, una pagina di Posta.

Senza accesso.

**Riceve**: { issuer: string; authorization_endpoint: string; token_endpoint: string; registration_endpoint: string; code_challenge_methods_supported: elenco di string }

### Un assistente si registra

`POST /oauth/register`

Registrazione dinamica (RFC 7591), risponde 201. Gli indirizzi di ritorno devono essere https, o http su localhost. Non dà accesso a niente: serve il sì dell’utente.

Senza accesso.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `client_name` (facoltativo) | string |  |
| `redirect_uris` | elenco di string |  |

**Riceve**: { client_id: string; client_name: string; redirect_uris: elenco di string }

**Errori**: 400, 429

### Un assistente ritira o rinnova il gettone

`POST /oauth/token`

Il gettone dura un’ora; quello per rinnovarlo cambia a ogni uso, e il precedente vale ancora due minuti.

Senza accesso.

**Manda**

| Campo | Tipo | Che cos’è |
|---|---|---|
| `grant_type` | `authorization_code`, `refresh_token` |  |
| `client_id` | string |  |
| `code` (facoltativo) | string |  |
| `code_verifier` (facoltativo) | string |  |
| `redirect_uri` (facoltativo) | string |  |
| `refresh_token` (facoltativo) | string |  |

**Riceve**: { access_token: string; token_type: string; expires_in: integer; refresh_token: string; scope: string }

**Errori**: 401, 429

## Forme dei dati

### Error

| Campo | Tipo | Che cos’è |
|---|---|---|
| `error` | string | Il messaggio da mostrare, già nella lingua di chi chiede. |
| `stale` (facoltativo) | boolean | Solo con 409: la cartella è cambiata sul server di posta, va riletto l’elenco. |
| `totpRequired` (facoltativo) | boolean | Solo all’accesso: serve (o era sbagliato) il codice della verifica in due passaggi. |

### Ok

| Campo | Tipo | Che cos’è |
|---|---|---|
| `ok` | boolean |  |

### Preferences

| Campo | Tipo | Che cos’è |
|---|---|---|
| `theme` | `system`, `light`, `white`, `sepia`, `dark`, `amoled`, `gray`, `darcula`, `dracula`, `nord` |  |
| `accent` | `blue`, `teal`, `green`, `orange`, `red`, `pink`, `purple`, `graphite` |  |
| `language` | `it`, `en`, `de` oppure null | null: la lingua del dispositivo. |
| `pageSize` | integer | Messaggi per pagina. |
| `markReadOnOpen` | boolean |  |
| `swipeLeft` | [SwipeAction](#swipeaction) |  |
| `swipeRight` | [SwipeAction](#swipeaction) |  |
| `notificationContent` | `preview`, `full`, `minimal` | Che cosa dicono gli avvisi: anche l’inizio del messaggio, solo mittente e oggetto, oppure niente. |
| `contactPhotos` | boolean |  |
| `alwaysShowImages` | boolean | Immagini esterne mostrate subito, tranne in spam, cestino e con un mittente falso. |
| `imagesEverywhere` (facoltativo) | boolean | Con `alwaysShowImages`: anche nello spam, nel cestino e con un mittente che sembra falso. Senza, resta come prima. |
| `spamFilter` | boolean |  |
| `blockTrackers` | boolean | I pixel spia non si scaricano mai. |
| `undoSendSeconds` | integer | Secondi per annullare un invio (0: parte subito). |
| `smartInbox` | boolean |  |
| `trackOpens` | boolean | Non più usato dal sito, resta per le app. |
| `askTracking` | boolean |  |
| `mailAlerts` | boolean | Avvisi della posta nuova, su ogni dispositivo. Quelli del calendario sono a parte. |
| `notifyPeopleOnly` | boolean |  |
| `accountSounds` (facoltativo) | object | Il suono della posta nuova: id della casella → suono. Chi manca usa quello del dispositivo. Senza, resta come prima. |
| `assistantDirect` (facoltativo) | boolean | Il testo scritto dall’assistente va subito nel messaggio, senza essere proposto prima. Senza, resta come prima. |
| `signature` | string | Solo testo, per le app che non conoscono `signatureUse`: il server la tiene uguale alla firma scelta lì. |
| `signatures` | object | Firme diverse per singole caselle: id della casella → testo. |
| `signatureUse` (facoltativo) | [SignatureUse](#signatureuse) oppure null | Senza, resta come prima. null: si chiede /api/signatures, che prepara le firme. |
| `inviteTarget` | string | Dove vanno gli appuntamenti ricevuti: id di un calendario, `app` per un’altra app, vuoto per chiedere. |
| `calendarAlerts` (facoltativo) | [CalendarAlerts](#calendaralerts) | Senza, restano quelli di prima. |

### SignatureUse

Quale firma va dove: id di una firma, vuoto per nessuna, null per fare come tutte le caselle.

| Campo | Tipo | Che cos’è |
|---|---|---|
| `line` | boolean | La riga «-- » sopra la firma. |
| `photo` | integer | Larghezza massima delle foto messe in una firma, in pixel; 0: come sono. |
| `boxes` | object | Per casella; la chiave vuota vale per tutte. |

### SignatureInput

| Campo | Tipo | Che cos’è |
|---|---|---|
| `name` | string | Il nome lo vedi solo tu. |
| `html` | string | Con le foto dentro (`data:`), al massimo 3 MB. Il server lo ripulisce. |
| `accountId` | string oppure null | null: per tutte le caselle. |
| `template` (facoltativo) | boolean | Un modello da cui partire, non una firma. |
| `design` (facoltativo) | object oppure null | Con che cosa è stata fatta: lo usa solo la pagina. |

### Signature

[SignatureInput](#signatureinput) +

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string |  |

### OfficeSignature

Una firma per tutti. La mette il server quando il messaggio parte.

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` (facoltativo) | string | Lo sceglie il server. |
| `name` | string |  |
| `on` | boolean |  |
| `html` | string | Con i dati della persona fra doppie graffe: `{{name}}`, `{{role}}`, `{{department}}`, `{{company}}`, `{{phone}}`, `{{mobile}}`, `{{email}}`, `{{website}}`, `{{address}}`, anche in italiano e in tedesco. Al massimo 3 MB. |
| `design` (facoltativo) | object oppure null | Con che cosa è stata disegnata. |
| `place` | `instead`, `below` | `instead`: al posto di quella personale. `below`: sotto. |
| `senders` | elenco di string | Indirizzi e domini di chi scrive. |
| `except` (facoltativo) | elenco di string |  |
| `towards` | `all`, `inside`, `outside` | `inside`: solo verso il proprio dominio. |
| `kind` | `all`, `fresh`, `reply` | `reply`: risposte e inoltri. |
| `from` (facoltativo) | string oppure null |  |
| `until` (facoltativo) | string oppure null |  |
| `clicks` (facoltativo) | boolean | I link passano da questo server, che conta quante volte si seguono. |

### OfficePeople

I dati di ognuno, per indirizzo: `name`, `role`, `department`, `company`, `phone`, `mobile`, `website`, `address`.

object

### ReadyReplyInput

| Campo | Tipo | Che cos’è |
|---|---|---|
| `name` | string |  |
| `html` | string | Con i dati di chi scrive, come nelle firme per tutti, e in più `{{recipient}}`, `{{subject}}` e `{{today}}`. Al massimo 1 MB. |
| `senders` (facoltativo) | elenco di string | Di una condivisa: per quali indirizzi e domini. Vuoto: per tutti. |

### ReadyReply

[ReadyReplyInput](#readyreplyinput) +

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string |  |

### Away

La risposta automatica di chi è via. Una volta sola a persona, mai a liste e programmi.

| Campo | Tipo | Che cos’è |
|---|---|---|
| `on` | boolean |  |
| `from` (facoltativo) | string oppure null |  |
| `until` (facoltativo) | string oppure null |  |
| `subject` (facoltativo) | string | Vuoto: fatto con quello del messaggio ricevuto. |
| `text` | string |  |
| `accounts` (facoltativo) | elenco di string | Le caselle per cui vale. Vuoto: tutte. |

### AwayStatus

| Campo | Tipo | Che cos’è |
|---|---|---|
| `own` | [Away](#away) |  |
| `office` | elenco di { accountId: string; away: [Away](#away) } | Decise da chi gestisce il server: valgono se la propria è spenta. |
| `active` | elenco di { accountId: string; office: boolean } | Le caselle che oggi rispondono da sole. |

### OfficeAway

| Campo | Tipo | Che cos’è |
|---|---|---|
| `email` | string |  |
| `away` | [Away](#away) |  |

### Awaited

| Campo | Tipo | Che cos’è |
|---|---|---|
| `messages` | elenco di { id: string; accountId: string; messageId: string; until: string; late: boolean; subject: string; to: elenco di [Address](#address); sentAt: string } |  |

### OfficeClicks

| Campo | Tipo | Che cos’è |
|---|---|---|
| `since` | string |  |
| `days` | integer | Quanti giorni contano come recenti. |
| `signatures` | elenco di { id: string; name: string; counting: boolean; sent: integer; links: elenco di { url: string; total: integer; recent: integer }; days: elenco di { day: string; clicks: integer } } |  |

### SettingsFile

Firme, regole, categorie, risposte pronte, risposta automatica e preferenze. Per chi gestisce il server, anche ciò che ha deciso per tutti. Nessuna password.

object

### SettingsImported

| Campo | Tipo | Che cos’è |
|---|---|---|
| `signatures` | integer |  |
| `rules` | integer |  |
| `topics` | integer |  |
| `senders` | integer |  |
| `replies` | integer |  |
| `away` | boolean |  |
| `office` | integer |  |
| `preferences` | boolean |  |
| `missing` | elenco di string | Caselle del file che qui non ci sono. |

### CalendarAlerts

Le notifiche del calendario, separate da quelle della posta.

| Campo | Tipo | Che cos’è |
|---|---|---|
| `enabled` | boolean |  |
| `content` | `full`, `minimal` | Titolo, ora e luogo, oppure solo che c’è un appuntamento. |
| `timed` | elenco di integer | Promemoria soliti di un evento nuovo con un orario. |
| `allDay` | elenco di integer | Promemoria soliti di un evento che dura tutto il giorno, contati dalla mezzanotte. |
| `forAll` | boolean | I soliti valgono anche per gli eventi che non ne hanno. |
| `muted` | elenco di string | Id dei calendari che non avvisano. |
| `lateMinutes` | integer | Quanto dopo un avviso vale ancora, se il server era spento. |
| `refreshMinutes` | integer | Ogni quanto si rileggono i calendari. |

### SwipeAction

`none`, `delete`, `archive`, `toggleRead`, `toggleFlag`, `snooze`

### ServerRole

Proprietario (uno solo), gestore o utente.

`owner`, `manager`, `user`

### Me

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string |  |
| `name` | string |  |
| `email` | string |  |
| `preferences` | [Preferences](#preferences) |  |
| `hasPassword` | boolean |  |
| `twoFactor` | boolean |  |
| `version` | string | Versione del server, solo i primi due numeri. |
| `oauth` | elenco di `google`, `microsoft` | Da quali siti si può collegare una casella senza password. |
| `manager` | boolean | Vero per il proprietario e i gestori. |
| `role` | [ServerRole](#serverrole) |  |
| `accountDefaults` | object | Valori di partenza per una casella nuova. |

### MailServer

| Campo | Tipo | Che cos’è |
|---|---|---|
| `host` | string |  |
| `port` | integer |  |
| `tls` | `tls`, `starttls`, `none` |  |
| `user` | string |  |

### MailServerInput

[MailServer](#mailserver) +

| Campo | Tipo | Che cos’è |
|---|---|---|
| `password` (facoltativo) | string | Vuota su una casella già salvata: resta quella di prima, ma solo se il server non cambia. |

### Account

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string |  |
| `name` | string |  |
| `displayName` | string | Il nome del mittente. |
| `email` | string |  |
| `color` | string |  |
| `imap` | [MailServer](#mailserver) |  |
| `smtp` | [MailServer](#mailserver) |  |
| `appendSent` | boolean | Posta mette la copia in Inviati, perché quel servizio non lo fa da solo. |
| `oauth` | `google`, `microsoft` oppure null | Collegata dal sito di Google o Microsoft, senza password. |

### AccountInput

| Campo | Tipo | Che cos’è |
|---|---|---|
| `name` | string |  |
| `displayName` | string |  |
| `email` | string |  |
| `color` | string |  |
| `imap` | [MailServerInput](#mailserverinput) |  |
| `smtp` | [MailServerInput](#mailserverinput) |  |
| `appendSent` | boolean |  |

### DiscoveredServers

| Campo | Tipo | Che cos’è |
|---|---|---|
| `imap` | [MailServer](#mailserver) |  |
| `smtp` | [MailServer](#mailserver) |  |
| `source` | `domain`, `thunderbird`, `dns`, `guess` | Da dove vengono i dati; `guess` è un tentativo. |
| `check` | boolean | Il server è di un altro dominio e lo dice solo il DNS: chi legge deve controllarlo. |
| `oauthOnly` | boolean | Il servizio non accetta più password dai programmi di posta. |

### Drives

| Campo | Tipo | Che cos’è |
|---|---|---|
| `drives` | elenco di { id: string; kind: `google`, `microsoft`; email: string } |  |
| `available` | elenco di `google`, `microsoft` | Servizi che si possono collegare qui. |

### Folder

| Campo | Tipo | Che cos’è |
|---|---|---|
| `path` | string | Il nome da usare in `folder` nelle altre chiamate. |
| `name` | string |  |
| `delimiter` | string |  |
| `parentPath` | string |  |
| `specialUse` | `inbox`, `sent`, `drafts`, `trash`, `archive`, `junk`, `all`, `flagged`, `snoozed` oppure null |  |
| `selectable` | boolean |  |
| `unread` | integer oppure null |  |
| `total` | integer oppure null |  |

### AccountFolders

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string |  |
| `folders` | elenco di [Folder](#folder) |  |
| `error` (facoltativo) | string | La casella non ha risposto. |

### Address

| Campo | Tipo | Che cos’è |
|---|---|---|
| `name` | string |  |
| `address` | string |  |
| `photo` (facoltativo) | string | Versione della foto, da passare come `v` a /api/avatar; vuota se non c’è, assente se non è ancora stata cercata. |

### Reads

| Campo | Tipo | Che cos’è |
|---|---|---|
| `opens` | integer |  |
| `first` | string oppure null |  |
| `last` | string oppure null |  |
| `auto` | boolean | L’immagine l’ha chiesta anche un programma da solo, senza che nessuno leggesse. |

### MessageRef

Dove sta un messaggio: servono sempre tutti e quattro i campi, presi da un elenco. Se la cartella cambia numerazione la risposta è 409.

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string |  |
| `folder` | string |  |
| `uid` | integer |  |
| `uidValidity` | string |  |

### MessageSummary

[MessageRef](#messageref) +

| Campo | Tipo | Che cos’è |
|---|---|---|
| `messageId` | string oppure null |  |
| `inReplyTo` | string oppure null |  |
| `references` | elenco di string |  |
| `subject` | string |  |
| `from` | elenco di [Address](#address) |  |
| `to` | elenco di [Address](#address) |  |
| `date` | string |  |
| `snippet` | string | Anteprima, solo testo. |
| `seen` | boolean |  |
| `flagged` | boolean |  |
| `answered` | boolean |  |
| `draft` | boolean |  |
| `hasAttachments` | boolean |  |
| `size` | integer |  |
| `arrived` | integer | Arrivo nella casella, in millisecondi: ordina gli elenchi unificati. |
| `category` | `person`, `notification`, `newsletter` |  |
| `topic` (facoltativo) | string | Id della categoria in cui è finito. |
| `reads` (facoltativo) | [Reads](#reads) |  |
| `spam` (facoltativo) | elenco di string | Perché sembra spam. |
| `snoozedUntil` (facoltativo) | string |  |

### MessageList

| Campo | Tipo | Che cos’è |
|---|---|---|
| `messages` | elenco di [MessageSummary](#messagesummary) |  |
| `related` | elenco di [MessageSummary](#messagesummary) | Altri messaggi delle stesse conversazioni, come le tue risposte in Inviati. |
| `cursor` | string oppure null | Da ripassare per la pagina dopo; null: è finita. |
| `errors` | elenco di { accountId: string; error: string } | Caselle che non hanno risposto. |
| `reset` | boolean | La cartella è cambiata: ricomincia dalla prima pagina. |
| `stale` (facoltativo) | boolean | Risposta tenuta da prima (`quick=1`): richiedi quella vera. |
| `pending` (facoltativo) | elenco di string | Caselle in ritardo (`fast=1`): i loro messaggi arrivano con la pagina dopo. |

### Attachment

| Campo | Tipo | Che cos’è |
|---|---|---|
| `index` | integer |  |
| `part` (facoltativo) | string | Se c’è, l’allegato si chiede con `part` invece che con `index`. |
| `filename` | string |  |
| `mimeType` | string |  |
| `size` | integer |  |
| `inline` | boolean |  |
| `contentId` | string oppure null |  |
| `invoice` (facoltativo) | boolean | Si può leggere come fattura elettronica. |

### DomainName

| Campo | Tipo | Che cos’è |
|---|---|---|
| `domain` | string |  |
| `display` | string |  |

### Unsubscribe

`clic`: la fa il server con /api/message/unsubscribe; `mail`: un messaggio da spedire; `pagina`: un sito da aprire, anche preso dal testo.

| Campo | Tipo | Che cos’è |
|---|---|---|
| `kind` | `clic`, `mail`, `pagina` |  |
| `host` (facoltativo) | string |  |
| `mailto` (facoltativo) | string |  |
| `url` (facoltativo) | string |  |

### MessageDetail

[MessageRef](#messageref) +

| Campo | Tipo | Che cos’è |
|---|---|---|
| `messageId` | string oppure null |  |
| `inReplyTo` | string oppure null |  |
| `references` | elenco di string |  |
| `subject` | string |  |
| `from` | elenco di [Address](#address) |  |
| `to` | elenco di [Address](#address) |  |
| `cc` | elenco di [Address](#address) |  |
| `bcc` | elenco di [Address](#address) |  |
| `replyTo` | elenco di [Address](#address) |  |
| `date` | string |  |
| `seen` | boolean |  |
| `flagged` | boolean |  |
| `text` | string oppure null |  |
| `html` | string oppure null | Già ripulito, ma va comunque mostrato in un riquadro isolato, senza script. |
| `css` | string |  |
| `htmlStyle` | `simple`, `designed` oppure null |  |
| `remoteContentBlocked` | integer | Quante immagini esterne sono state fermate. |
| `remoteContentLoaded` | boolean |  |
| `senderDomain` | [DomainName](#domainname) oppure null |  |
| `imagesAllowedBy` | [DomainName](#domainname) oppure null |  |
| `allowlistSkipped` | `dmarc-fail` oppure null |  |
| `trackers` (facoltativo) | { count: integer; names: elenco di string; blocked: boolean; passed: elenco di string; allowedBy: string oppure null } | Pixel spia trovati. |
| `attachments` | elenco di [Attachment](#attachment) |  |
| `partial` (facoltativo) | boolean | Messaggio grande: scaricati solo intestazioni e testo. |
| `pec` (facoltativo) | { kind: `message`, `anomaly`, `receipt`; receipt?: `accettazione`, `non-accettazione`, `presa-in-carico`, `avvenuta-consegna`, `errore-consegna`, `preavviso-errore-consegna`, `rilevazione-virus` } | Posta certificata: che cosa dice di essere la busta. Il messaggio vero è l’allegato `postacert.eml`. La firma del gestore non è verificata. |
| `unsubscribe` (facoltativo) | [Unsubscribe](#unsubscribe) |  |
| `unsubscribeForged` (facoltativo) | boolean | Il controllo del mittente è fallito: avvisa prima di disiscrivere. |
| `unsubscribedAt` (facoltativo) | string | Quando ti sei già disiscritto. |
| `category` (facoltativo) | `person`, `notification`, `newsletter` |  |
| `code` (facoltativo) | string | Codice monouso trovato nel messaggio. |
| `reads` (facoltativo) | [Reads](#reads) |  |
| `spam` (facoltativo) | elenco di string |  |
| `snoozedUntil` (facoltativo) | string |  |

### AttachedMessage

| Campo | Tipo | Che cos’è |
|---|---|---|
| `subject` | string |  |
| `from` | elenco di [Address](#address) |  |
| `to` | elenco di [Address](#address) |  |
| `cc` | elenco di [Address](#address) |  |
| `date` | string oppure null |  |
| `text` | string oppure null |  |
| `html` | string oppure null |  |
| `css` | string |  |
| `htmlStyle` | `simple`, `designed` oppure null |  |
| `remoteContentBlocked` | integer |  |
| `remoteContentLoaded` | boolean |  |
| `attachments` | elenco di [Attachment](#attachment) |  |

### Invoices

| Campo | Tipo | Che cos’è |
|---|---|---|
| `invoices` | elenco di { title: string; date: string; total: string; format: string; signed: boolean; sections: elenco di { title: string; rows: elenco di { label: string; value: string; note?: string }; lines?: boolean } } |  |
| `warning` | string |  |

### MessageCheck

| Campo | Tipo | Che cos’è |
|---|---|---|
| `verdict` | `ok`, `warning`, `danger` |  |
| `notes` | elenco di { level: `ok`, `info`, `warning`, `danger`; text: string } | I motivi, prima i più gravi. |
| `blocked` (facoltativo) | elenco di string | Allegati con un virus: da aprire solo dopo una conferma. |
| `reported` (facoltativo) | boolean | Se gli avvisi sono stati segnalati come sbagliati. Manca se non c’è niente da segnalare. |

### MessageAction

Che cosa fare: `type` e, per alcune azioni, un altro campo.

- { type: `seen`; value: boolean }
- { type: `flagged`; value: boolean }
- { type: `move`; destination: string }
- { type: `archive`, `delete`, `unsnooze` }
- { type: `snooze`; until: string }

### UndoInfo

Dove sono finiti i messaggi: per annullare si spostano da `folder` a `restoreTo`.

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string |  |
| `folder` | string |  |
| `uidValidity` | string |  |
| `uids` | elenco di integer |  |
| `restoreTo` | string |  |

### ActionResult

| Campo | Tipo | Che cos’è |
|---|---|---|
| `undo` | elenco di [UndoInfo](#undoinfo) |  |
| `permanent` | boolean | Eliminati per sempre: non si può annullare. |
| `createdFolders` | elenco di string |  |

### ReadAllResult

| Campo | Tipo | Che cos’è |
|---|---|---|
| `marked` | elenco di { accountId: string; folder: string; uidValidity: string; uids: elenco di integer } |  |
| `errors` | elenco di { accountId: string; error: string } |  |
| `pending` (facoltativo) | boolean | Ci vuole tempo: va avanti da solo, poi arriva l’evento `readAll`. |

### ComposePayload

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string |  |
| `to` | string | Indirizzi separati da virgole. |
| `cc` | string |  |
| `bcc` | string |  |
| `subject` | string |  |
| `html` | string |  |
| `inReplyTo` (facoltativo) | string oppure null |  |
| `references` (facoltativo) | elenco di string |  |
| `forwardFrom` (facoltativo) | [MessageRef](#messageref) + { indices?: elenco di integer; parts?: elenco di string } oppure null | Allegati da riprendere da un messaggio che c’è già. |
| `replaceDraft` (facoltativo) | [MessageRef](#messageref) oppure null | La bozza da sostituire. |
| `answering` (facoltativo) | [MessageRef](#messageref) oppure null | Il messaggio a cui si risponde. |
| `sendAt` (facoltativo) | string oppure null | Invio programmato, al massimo fra cinque anni. |
| `undoSeconds` (facoltativo) | integer | Secondi in cui si può ancora annullare. |
| `autosave` (facoltativo) | string | Id del salvataggio automatico, che a questo punto si cancella. |
| `awaitUntil` (facoltativo) | string oppure null | Se per allora nessuno ha risposto, avvisa. Dopo la partenza. |
| `track` (facoltativo) | boolean | Mette il pixel di lettura. |
| `trackNotice` (facoltativo) | boolean | Con `track`: una riga in fondo avvisa chi riceve. |

### SendResult

| Campo | Tipo | Che cos’è |
|---|---|---|
| `messageId` | string |  |
| `savedToSent` | boolean |  |
| `warning` | string oppure null |  |
| `queued` (facoltativo) | { id: string; sendAt: string; scheduled: boolean } | Sta in uscita: per poterlo annullare o perché è programmato. |

### DraftResult

| Campo | Tipo | Che cos’è |
|---|---|---|
| `draft` | [MessageRef](#messageref) oppure null |  |

### Autosave

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string |  |
| `to` | string |  |
| `cc` | string |  |
| `bcc` | string |  |
| `subject` | string |  |
| `html` | string |  |
| `inReplyTo` | string oppure null |  |
| `references` | elenco di string |  |
| `forwardFrom` | [MessageRef](#messageref) oppure null |  |
| `forwardAttachments` | elenco di [Attachment](#attachment) |  |
| `replaceDraft` | [MessageRef](#messageref) oppure null |  |
| `answering` | [MessageRef](#messageref) oppure null |  |
| `files` | elenco di string | Solo i nomi dei file allegati. |
| `track` (facoltativo) | boolean |  |

### OutboxItem

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string |  |
| `accountId` | string |  |
| `sendAt` | string |  |
| `scheduled` | boolean |  |
| `state` | `waiting`, `sending`, `failed`, `saving`, `sent` | `saving` e `sent`: è già partito, manca la copia in Inviati. |
| `attempts` | integer |  |
| `error` | string oppure null |  |
| `subject` | string |  |
| `to` | elenco di [Address](#address) |  |
| `assistant` | string oppure null | L’assistente che l’ha scritto. |

### TrackedMessage

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accountId` | string |  |
| `messageId` | string |  |
| `subject` | string oppure null |  |
| `to` | elenco di [Address](#address) |  |
| `sentAt` | string |  |
| `reads` | [Reads](#reads) |  |

### RuleInput

| Campo | Tipo | Che cos’è |
|---|---|---|
| `all` | boolean | Vero: servono tutte le condizioni. Falso: ne basta una. |
| `conditions` | elenco di { in: `any`, `subject`, `text`, `from`; words: string } |  |

### Rule

[RuleInput](#ruleinput) +

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string |  |

### TopicInput

| Campo | Tipo | Che cos’è |
|---|---|---|
| `name` | string |  |
| `rules` (facoltativo) | elenco di [RuleInput](#ruleinput) |  |

### Topics

| Campo | Tipo | Che cos’è |
|---|---|---|
| `on` | boolean |  |
| `available` | boolean |  |
| `topics` | elenco di { id: string; name: string; builtin: boolean; hidden?: boolean; rules: elenco di [Rule](#rule); total: integer; unread: integer } |  |
| `suggestions` | elenco di { name: string; words: string; count: integer } | Mittenti frequenti senza categoria. |
| `removed` | integer | Quante di serie sono state eliminate. |
| `preparing` (facoltativo) | boolean |  |

### SpamLearned

| Campo | Tipo | Che cos’è |
|---|---|---|
| `spam` | integer |  |
| `ham` | integer | Esempi di posta buona. |

### Subscriptions

| Campo | Tipo | Che cos’è |
|---|---|---|
| `senders` | elenco di { accountId: string; address: string; name: string; count: integer; last: string; message: [MessageRef](#messageref) oppure null; unsubscribe: [Unsubscribe](#unsubscribe) oppure null; unsubscribedAt: string oppure null } |  |
| `mailboxes` | elenco di { accountId: string; scanned: integer; total: integer; scanning: boolean; complete: boolean; limited: boolean; error: string oppure null } |  |

### CalendarSource

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string |  |
| `kind` | `caldav`, `ics`, `google` |  |
| `name` | string |  |
| `host` | string oppure null |  |
| `user` | string |  |
| `calendars` | elenco di { id: string; name: string; color: string; visible: boolean; writable: boolean } |  |

### EventInput

| Campo | Tipo | Che cos’è |
|---|---|---|
| `title` | string |  |
| `start` | string | Data e ora ISO, o solo la data se dura tutto il giorno. |
| `end` | string |  |
| `allDay` (facoltativo) | boolean |  |
| `tz` | string |  |
| `location` (facoltativo) | string |  |
| `description` (facoltativo) | string |  |
| `repeat` (facoltativo) | `daily`, `weekly`, `monthly`, `yearly` oppure null |  |
| `repeatUntil` (facoltativo) | string oppure null |  |
| `changeRepeat` (facoltativo) | boolean | Su un evento che c’è già: vale la ripetizione scritta qui. |
| `reminders` (facoltativo) | elenco di integer | Minuti prima dell’inizio. Senza, restano quelli che ha. |
| `guests` (facoltativo) | elenco di string | Indirizzi da invitare: ricevono una mail. Senza, restano quelli che ha. |
| `from` (facoltativo) | string | Casella da cui partono gli inviti. |

### Guest

| Campo | Tipo | Che cos’è |
|---|---|---|
| `address` | string |  |
| `name` | string |  |
| `state` | `accepted`, `declined`, `tentative`, `waiting` |  |

### Place

| Campo | Tipo | Che cos’è |
|---|---|---|
| `title` | string |  |
| `detail` | string |  |
| `address` | string | Tutto su una riga, da scrivere nell’evento. |

### EventProposal

| Campo | Tipo | Che cos’è |
|---|---|---|
| `title` | string |  |
| `start` | string | Vuoto se nel testo non c’è un giorno. |
| `end` | string |  |
| `allDay` | boolean |  |
| `location` | string |  |
| `description` | string |  |

### Invite

| Campo | Tipo | Che cos’è |
|---|---|---|
| `checked` | boolean | Tutti i calendari hanno detto se ce l’hanno già. |
| `events` | elenco di { uid: string; title: string; start: string; end: string; allDay: boolean; location: string; description: string; recurring: boolean; organizer: string oppure null; guests: elenco di [Guest](#guest); join: string oppure null; cancelled: boolean; asks: boolean; reply: [Guest](#guest) oppure null; answer: `accepted`, `declined`, `tentative`, ``; saved: { calendarId: string; calendar: string; start: string; end: string; allDay: boolean; same: boolean } oppure null } |  |

### InviteResult

| Campo | Tipo | Che cos’è |
|---|---|---|
| `added` | integer |  |
| `updated` | integer |  |
| `removed` | integer |  |

### EventTarget

Quale evento: i valori vengono da GET /api/events.

| Campo | Tipo | Che cos’è |
|---|---|---|
| `calendarId` | string |  |
| `href` | string |  |
| `etag` (facoltativo) | string oppure null |  |
| `recurrenceId` (facoltativo) | string oppure null |  |
| `occurrence` (facoltativo) | string | Inizio della singola volta toccata. |

### Events

| Campo | Tipo | Che cos’è |
|---|---|---|
| `events` | elenco di { calendarId: string; href: string; etag: string oppure null; editable: boolean; uid: string; title: string; start: string; end: string; allDay: boolean; location: string; description: string; tentative: boolean; recurring: boolean; repeat: `daily`, `weekly`, `monthly`, `yearly`, `custom` oppure null; repeatUntil: string oppure null; recurrenceId: string oppure null; organizer: string oppure null; attendees: elenco di string; guests: elenco di [Guest](#guest); reminders: elenco di integer; join: string oppure null } |  |
| `errors` | elenco di { calendarId: string; name: string; error: string } |  |
| `stale` (facoltativo) | boolean |  |

### Session

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string |  |
| `current` | boolean | È quella che sta chiedendo. |
| `createdAt` | string |  |
| `lastUsed` | string |  |
| `userAgent` | string |  |
| `ip` | string |  |

### SecurityEvent

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | integer |  |
| `at` | string |  |
| `kind` | string |  |
| `failed` | boolean |  |
| `ip` | string |  |
| `userAgent` | string |  |
| `detail` | string |  |

### Passkeys

| Campo | Tipo | Che cos’è |
|---|---|---|
| `available` | boolean | Servono un nome di dominio: con un indirizzo IP è falso. |
| `passkeys` | elenco di { id: string; name: string; createdAt: string; lastUsed: string oppure null } |  |

### AssistantScope

`mail:read`, `mail:organize`, `mail:draft`, `mail:send`, `calendar:read`, `calendar:write`

### Assistant

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string |  |
| `name` | string |  |
| `scopes` | elenco di [AssistantScope](#assistantscope) |  |
| `accounts` | elenco di string oppure null | null: tutte le caselle. |
| `createdAt` | string |  |
| `expiresAt` | string oppure null |  |
| `lastUsed` | string oppure null |  |
| `lastIp` | string oppure null |  |
| `site` | string oppure null | Il sito da cui si è collegato da solo; null se usa una chiave. |

### AssistantRequest

| Campo | Tipo | Che cos’è |
|---|---|---|
| `name` | string |  |
| `site` | string | Il sito che riceve il permesso. |
| `known` | boolean | False se non è uno degli assistenti più noti. |
| `scopes` | elenco di [AssistantScope](#assistantscope) |  |
| `refuse` | string | Dove andare per dirgli di no. |

### AssistantEvent

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | integer |  |
| `at` | string |  |
| `assistant` | string |  |
| `tool` | string |  |
| `mailbox` | string |  |
| `detail` | string |  |
| `failed` | boolean |  |
| `times` | integer |  |

### UserLimits

0: senza limite. null: come tutti gli altri.

| Campo | Tipo | Che cos’è |
|---|---|---|
| `accounts` (facoltativo) | integer oppure null |  |
| `sends` (facoltativo) | integer oppure null | Messaggi al giorno. |
| `cache` (facoltativo) | integer oppure null | MB di posta tenuta pronta. |

### ServerUsers

| Campo | Tipo | Che cos’è |
|---|---|---|
| `users` | elenco di { id: string; name: string; createdAt: string; lastSeen: string oppure null; twoFactor: boolean; role: [ServerRole](#serverrole); me: boolean; accounts: integer; sends: integer; cache: integer; limits: [UserLimits](#userlimits); ownLimits: [UserLimits](#userlimits) } |  |
| `invites` | elenco di { id: string; note: string; createdAt: string; expiresAt: string } |  |
| `limits` | [UserLimits](#userlimits) |  |

### Link

| Campo | Tipo | Che cos’è |
|---|---|---|
| `url` | string | Si vede solo adesso: vale una volta. |
| `expiresAt` | string |  |

### ServerOauth

| Campo | Tipo | Che cos’è |
|---|---|---|
| `provider` | `google`, `microsoft` |  |
| `clientId` | string oppure null |  |
| `fixed` | boolean | Viene dalla configurazione del server: da qui non si cambia. |
| `redirect` | string | L’indirizzo di ritorno da scrivere da Google o Microsoft. |

### ServerVersion

| Campo | Tipo | Che cos’è |
|---|---|---|
| `version` | string |  |
| `check` | boolean | Lo chiede a GitHub una volta al giorno. |
| `checkedAt` | string oppure null |  |
| `newer` | string oppure null |  |
| `notes` | string |  |

### Transfer

| Campo | Tipo | Che cos’è |
|---|---|---|
| `id` | string |  |
| `kind` | `export`, `import` |  |
| `accountId` | string |  |
| `name` | string | Nome del file. |
| `state` | `running`, `done`, `failed`, `cancelled` |  |
| `error` | string oppure null |  |
| `done` | integer | Messaggi fatti. |
| `skipped` | integer | C’erano già. |
| `failed` | integer |  |
| `folder` | string | La cartella a cui è arrivato. |
| `percent` | integer |  |

---

Questa pagina è generata: si cambia `server/api-docs`, poi `node server/api-docs/build.mjs`.
