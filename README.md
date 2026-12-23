# Posta

Posta elettronica personale per PC e telefono, con le comodità di Spark ma sul proprio server.
Si usa dal browser o si installa come app; funziona con qualsiasi casella IMAP/SMTP.

*Self-hosted webmail (Rust server, web UI, Windows and Android apps) with a Spark-like smart inbox. The interface and docs are in Italian.*

[Installazione](#installazione) · [Sicurezza](#sicurezza) · [App](#app-per-windows-e-android) · [Sviluppo](#sviluppo)

- **Posta smart**: persone, notifiche e newsletter separate; si può correggere il gruppo di un mittente.
- Vista unica di tutte le caselle, conversazioni, ricerca, gesti sul telefono, aspetto chiaro e scuro in stile iOS e One UI.
- **Annulla invio**, **invio programmato**, posticipo dei messaggi, bozze, firma, allegati.
- Notifiche push cifrate; di serie non dicono chi ha scritto né che cosa, a scelta mostrano mittente, oggetto e inizio del messaggio.
- Aggiungere una casella è facile: basta l'indirizzo. I servizi più usati sono già pronti (Gmail, Outlook, Microsoft 365,
  iCloud, Yahoo, Libero, Aruba, GMX…), per gli altri domini trova da sola i server; si possono anche scrivere a mano.
- **Calendari**: CalDAV (iCloud, Infomaniak, Nextcloud, GMX…) da leggere e modificare, indirizzi iCal (Google, Outlook) in
  sola lettura.
- **Assistenti**: Claude e altri possono usare posta e calendari via MCP, ognuno con la sua chiave e i suoi permessi.
- **Controlla**: un pulsante su ogni messaggio cerca virus (ClamAV, sul proprio server) e segni di truffa.
- **Impronta o volto**: passkey nel browser, blocco dell'app su Android, Windows Hello su Windows.
- App per Windows e Android, con avvisi presi direttamente dal proprio server.
- Le stesse impostazioni ovunque: stanno sul server. La posta resta nella casella di origine.

## Sicurezza

- **Accesso**: password (scrypt), verifica in due passaggi con codici di recupero, elenco dei dispositivi
  con revoca immediata, limiti ai tentativi contati prima della verifica.
- **Passkey** (WebAuthn): valgono solo per questo indirizzo, quindi un sito che lo imita non le può usare. Il dispositivo
  deve verificare chi lo usa, perciò sostituiscono anche i due passaggi; per crearle servono password e codice.
- **Blocco delle app**: dopo un minuto (Android) o cinque (Windows) senza usarle. Ferma chi prende in mano un dispositivo già
  sbloccato, non chi ne controlla il sistema.
- **Controllo dei messaggi**: niente va a servizi esterni e nessun collegamento viene aperto. Riconosce virus noti e trucchi
  comuni: un esito buono non è una garanzia. Che il mittente sia vero lo dice la casella; se la casella non fa questo
  controllo, chi spedisce può provare a scriverlo da sé, e non sempre lo si riconosce.
- **Dati**: password delle caselle, segreto 2FA e posta in uscita sono cifrati (AES-256-GCM). Il contenuto dei
  messaggi ricevuti non viene mai scritto su disco: l'ultimo elenco, mostrato subito alla riapertura, sta solo in memoria. Chi ha sia la cartella dei dati sia la chiave può leggere tutto:
  vanno conservate separate.
- **Messaggi**: ogni mail è considerata ostile. L'HTML viene ripulito in un processo a parte, senza chiavi e con
  limiti di tempo e memoria, poi mostrato in un riquadro isolato senza programmi e senza rete.
- **Immagini remote** bloccate; se le si vuole, le scarica il server e il mittente non vede chi legge.
- **Calendari**: gli eventi non vengono scritti su disco; password e indirizzi segreti sono cifrati e le credenziali vanno
  solo al servizio per cui sono state date.
- **Assistenti**: le chiavi si creano con la password, sono salvate solo come impronta e si revocano una per una (tutte,
  cambiando password). Spedire è un permesso a parte, con un minuto per fermare l'invio; eliminare per sempre non è
  possibile. Ciò che un assistente legge arriva a chi lo gestisce, e una mail ostile può provare a dargli ordini.
- **Rete**: solo TLS con certificati validi, niente indirizzi interni, CSP severa, difese CSRF.

Limiti noti: è un progetto personale, senza una revisione esterna; le newsletter perdono gli elementi sovrapposti
(`position`). Gmail, iCloud, Yahoo e altri vogliono una "password per le app". Per Microsoft si entra dal suo sito: serve
una propria app registrata su Microsoft Entra (i passi sono nella finestra della casella) e un'azienda può non permetterlo.
Nei calendari mancano promemoria, inviti e il cambio della ricorrenza di una serie già creata.

## Installazione

Servono un server Linux (x86_64; su ARM non è mai stata provata), un indirizzo proprio (per esempio `posta.example.com`) che punta lì e un proxy
HTTPS. La casella resta dov'è: Posta la legge via IMAP e spedisce via SMTP, non è un server di posta.

### Con Docker

    git clone https://github.com/andrea1999-wq/posta && cd posta
    cp .env.example .env            # e si scrive il proprio indirizzo in POSTA_INDIRIZZO
    mkdir -p dati segreti
    head -c 48 /dev/urandom | base64 > segreti/chiave
    sudo chown -R 10001:10001 dati segreti
    sudo chmod 700 dati segreti && sudo chmod 400 segreti/chiave
    sudo docker compose up -d --build

La prima volta compila tutto: ci vogliono alcuni minuti e qualche GB di RAM, poi ne bastano 384 MB.

1. **Proxy**: Posta ascolta solo su `127.0.0.1:8090`. Davanti va un proxy sulla stessa macchina che faccia HTTPS, inoltri
   i WebSocket, mantenga `Host` e scriva `X-Forwarded-For`. Con Caddy bastano due righe:

       posta.example.com {
           reverse_proxy 127.0.0.1:8090
       }

   Un esempio più completo è in `installazione/proxy/`, con uno scenario per CrowdSec. Il proxy deve essere uno solo.
2. **Primo utente**: si apre l'indirizzo e ci si registra con il codice scritto nel registro. Poi la registrazione si chiude.

       sudo docker compose logs posta | grep 'codice di avvio'

3. **Caselle**: si aggiungono dall'interfaccia. Gmail, iCloud, Yahoo e altri vogliono una "password per le app".
4. **Accesso**: in Impostazioni conviene attivare subito la verifica in due passaggi o una passkey.

**Copie**: servono `dati/` (a Posta ferma) e `segreti/chiave`, conservate in due posti diversi. Senza la chiave le password
delle caselle non si aprono più; chi ha entrambe può leggere tutto.

**Aggiornare**: `git pull && sudo docker compose up -d --build`, dopo aver fatto una copia.

Per provarla sul proprio PC senza proxy si mette `POSTA_INDIRIZZO=http://localhost:8090`.

### Su Proxmox, senza Docker

    # servono Node, Rust con x86_64-unknown-linux-musl e un compilatore C per musl
    installazione/pacchetto.sh      # crea dist/pacchetto

Si copiano `dist/pacchetto/*` e `installazione/lxc/*` in una sola cartella sull'host e lì si esegue `crea.sh` (in cima al file
c'è come). Crea un contenitore Debian con Posta come servizio ristretto, nginx per HTTPS e un firewall che la isola dal
resto della rete: la raggiunge solo il proxy. `prova.sh`, da eseguire nel contenitore, la verifica con dati finti.

### Antivirus (facoltativo)

Nel contenitore Proxmox, o su qualsiasi Debian con lo stesso servizio, `antivirus.sh` aggiunge ClamAV senza rete e senza
privilegi: vuole circa 2,5 GB di RAM (`pct set <id> --memory 2560`). Con Docker si collega il socket di un `clamd` proprio e si
imposta `POSTA_ANTIVIRUS`. Senza antivirus il pulsante "Controlla" guarda solo i segni di truffa.

### Impostazioni

| Variabile | Significato | Di serie |
|---|---|---|
| `POSTA_INDIRIZZO` | indirizzo pubblico, `https://…` | `http://localhost:porta` |
| `POSTA_CHIAVE_FILE` / `POSTA_CHIAVE` | chiave principale, almeno 32 caratteri casuali | obbligatoria |
| `POSTA_ASCOLTO` | indirizzo e porta di ascolto | `127.0.0.1:8080` |
| `POSTA_DATI`, `POSTA_WEB` | cartella dei dati, cartella dell'interfaccia | `./dati`, `./dist/web` |
| `POSTA_REGISTRAZIONE` | `chiusa`, `primo` (solo il primo utente, con codice), `aperta` | `chiusa` |
| `POSTA_PROXY` | `1` se davanti c'è un solo proxy fidato | no |
| `POSTA_HOST_INTERNI` | `1` per permettere server di posta nella rete interna | no |
| `POSTA_ANTIVIRUS` | socket di `clamd`; senza, il controllo guarda solo i segni di truffa | nessuno |
| `POSTA_MAX_MESSAGGIO_MB`, `POSTA_MAX_ALLEGATI_MB` | misure massime | 50, 25 |

`posta reimposta <utente>` crea una nuova password e toglie secondo fattore e passkey a chi resta chiuso fuori.

## Assistenti (MCP)

L'indirizzo è `https://…/mcp`; la chiave si crea in Impostazioni, Assistenti, e si manda come `Authorization: Bearer posta_…`.
Per usarlo da claude.ai il proxy deve lasciar entrare [gli indirizzi di Anthropic](https://platform.claude.com/docs/en/api/ip-addresses),
solo su quel percorso. Da Claude Code:

    claude mcp add --transport http posta https://…/mcp --header "Authorization: Bearer posta_…"

## App per Windows e Android

Mostrano le pagine del server e tengono un collegamento aperto per gli avvisi: niente Google o Microsoft in mezzo.
La pagina non può dare ordini all'app. Un certificato fatto in casa si accetta solo dopo averne confrontato l'impronta.

Non ci sono app già pronte da scaricare: ognuno compila e firma le proprie, su Linux. All'avvio chiedono l'indirizzo del server.

    node scripts/windows.mjs   # app/ (Rust, Tauri) -> uscita/Posta-…-installa.exe
    node scripts/android.mjs   # android/ (Java, senza Gradle) -> uscita/Posta-….apk

Gli strumenti si cercano in `../posta-strumenti` (o in `POSTA_STRUMENTI`):

- **Android** (`android/`, o `POSTA_ANDROID`): `android.jar` di Android 36, `bt/` con i build-tools 36, `jdk/` con Java 17 o più nuovo.
- **Windows**: Rust con `x86_64-pc-windows-gnullvm` e un compilatore C per lo stesso sistema (per esempio llvm-mingw), `makensis`,
  `jsign.jar` ([Jsign](https://github.com/ebourg/jsign), o `POSTA_JSIGN`) e lo stesso `jdk/` (o `POSTA_JDK`).

Senza app si può comunque installare Posta dal browser ("Aggiungi a schermata Home"), notifiche comprese.

Le chiavi di firma nascono al primo uso in `app/firma/` e `android/firma/`: non vanno nel repo e vanno conservate,
senza quella di Android gli aggiornamenti non si installano sopra. La firma per Windows è fatta in casa, quindi
SmartScreen avvisa alla prima apertura.

## Aggiornamenti automatici (facoltativi)

Chi ha un proprio GitLab può far aggiornare da soli server e app, con pacchetti firmati con la propria chiave:
[installazione/aggiorna](installazione/aggiorna/README.md). Senza, le app compilate non cercano nulla in rete.

## Sviluppo

`motore/` è il server in Rust, `web/` l'interfaccia, `shared/` i tipi comuni. `npm test` prova l'interfaccia,
`cargo test` le parti del server, `npm run test:server` il programma intero contro un server di posta finto
(variabili `POSTA_BIN`, `JAVA`, `GREENMAIL_JAR`; `RADICALE` per i calendari), attacchi compresi (`attacchi.test.ts`).

## Licenza

AGPL-3.0. Deriva da [Ratatoskr](https://github.com/magnuspihl/Ratatoskr): l'interfaccia ne è un adattamento, il
server è stato riscritto. Chi offre questo programma ad altri in rete deve offrire anche il codice modificato.
