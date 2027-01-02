<div align="center">

<img src="docs/icon.svg" width="96" alt="">

# Posta

**All your mailboxes in one fast, private webmail that runs on your own server.**

[![Latest release](https://img.shields.io/github/v/release/andrea1999-wq/posta-webui?label=release&color=0a64f0)](https://github.com/andrea1999-wq/posta-webui/releases/latest)
[![Build](https://github.com/andrea1999-wq/posta-webui/actions/workflows/build.yml/badge.svg)](https://github.com/andrea1999-wq/posta-webui/actions/workflows/build.yml)
![Rust](https://img.shields.io/badge/server-Rust-b7410e)
![Docker](https://img.shields.io/badge/Docker-ready-2496ed)
![English, German, Italian](https://img.shields.io/badge/languages-EN%20%C2%B7%20DE%20%C2%B7%20IT-2e7d32)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-lightgrey)](LICENSE)

**English** · [Italiano](#posta-in-italiano)

<img src="docs/desktop.png" width="840" alt="All mailboxes with an open conversation">

<img src="docs/dark.png" width="600" alt="The dark look"> <img src="docs/phone.png" width="184" alt="On a phone">

<sub>The mail in the pictures is invented.</sub>

</div>

Personal email for desktop and phone, in the browser or installed as an app. It works with any IMAP/SMTP mailbox: Gmail, Outlook, iCloud,
Yahoo, your own domain. Your mail stays where it is; Posta reads it, sorts it and shows it.

| | |
|---|---|
| 📥 **All mailboxes together** | inbox, sent mail, starred and drafts, as conversations; people, notifications and newsletters kept apart |
| 🔎 **Quick to search** | filters by button or typed, contacts while you type, latest searches on every device |
| ✍️ **Comfortable to write** | undo and "Send now", scheduled send, snooze, suggested addresses, signatures |
| 🛡️ **Private** | tracking pixels stay out, remote images are up to you, viruses and fraud are checked on your own server |
| 📎 **Opens everything here** | PDFs, `.eml` and certified mail, electronic invoices, appointments |
| 📅 **Calendars** | Google, iCloud, Nextcloud and others: reminders, invitations, drag and drop, search |
| 📱 **On every device** | browser, Windows, Linux, Android, iPhone and iPad, with the same settings |
| 🪶 **Light** | a single Rust program: 384 MB of memory are enough |

| The family | |
|---|---|
| **posta-webui** | server and interface together, with the installation guide (this one) |
| [posta-windows](https://github.com/andrea1999-wq/posta-windows) | the app for Windows and Linux · [download](https://github.com/andrea1999-wq/posta-windows/releases/latest) |
| [posta-android](https://github.com/andrea1999-wq/posta-android) | the app for Android · [download](https://github.com/andrea1999-wq/posta-android/releases/latest) |
| [posta-ios](https://github.com/andrea1999-wq/posta-ios) | the version for iPhone and iPad: from Safari to the Home Screen · [how to install it](https://github.com/andrea1999-wq/posta-ios#install) |

**Try it on your PC**, with Docker ([full guide](#installation)):

    mkdir posta && cd posta
    curl -fLO https://raw.githubusercontent.com/andrea1999-wq/posta-webui/main/compose.yml
    printf 'POSTA_ADDRESS=http://localhost:8090\n' > .env
    mkdir -p dati segreti && head -c 48 /dev/urandom | base64 > segreti/chiave
    sudo chown -R 10001:10001 dati segreti && sudo chmod 700 dati segreti && sudo chmod 400 segreti/chiave
    sudo docker compose up -d --wait; sleep 3
    sudo docker compose logs posta | grep 'codice di avvio'

Open <http://localhost:8090> and register with the code it printed.

[Everything it does](#everything-it-does) · [Security](#security) · [Installation](#installation) · [Apps](#windows-linux-and-android-apps) · [Development](#development) · [License](#license)

## Everything it does

- **Smart inbox**: people, notifications and newsletters are kept apart; you can correct the group of any sender.
- One view for all mailboxes (inbox and sent mail), conversations, touch gestures, light and dark look in the style of iOS and One UI. The whole interface can be made smaller or larger, from 80% to 130%, on each device.
- **Search**: latest searches, the same on every device, and contacts while you type. Filters as buttons or typed: `from:anna@example.com subject:hello has:attachment is:unread after:2026-12-01`, in English, German and Italian together. `after:` includes its day, `before:` doesn’t; typed the wrong way round, a button swaps them.
- **Reading without the server**: every version keeps the last 90 days of mail on the device, to read and search it when the server or the connection is missing. It is always on and updated every hour;
  in the settings you choose how much space it may take (1 GB unless changed). Sending, moving and deleting need the server.
- **Undo send**: messages wait before leaving, up to 10 minutes as you choose (10 seconds by default, or not at all), with a countdown to stop them or "Send now". **Scheduled send**, snooze, drafts, text saved while you write, attachments.
- **Signatures**: as many as you need, each with a name, for all mailboxes or a single one, and a different one for replies. With pictures, ready-made layouts, your own templates and social icons.
- **Signatures for everybody**: whoever manages the server decides them in one place (Settings → Signatures): in place of the personal one or below it, for some senders, only outside or only on new messages, between two dates.
  Name, role and phone of each person are filled in by the server, from a table you can load as CSV. They are put in when the message leaves, whichever device it is written on.
- **Know if a message was opened**, if you ask for it: the eye on the left of the bar at the bottom of a new message opens the choice, for that message only; in the settings you can be asked at every send.
  Off by default. It is a hint, not proof: see [how it works](#knowing-whether-a-message-was-opened).
- **Certified mail (PEC) and `.eml` files**: the original message opens inside the envelope, with its attachments, and receipts are recognised. Attached
  `.eml` files open the same way. Posta doesn't verify the provider's signature.
- **Large files**: what doesn't fit in a message goes to your own Google Drive or OneDrive, and the message carries a read-only link. The file passes through your server without being written on its disk. It needs the [sign-in with Google or Microsoft](#google-and-microsoft-sign-in-optional).
- **Categories**: work, orders, bank, bills, travel and others are filled by the server on its own and shown in the menu, next to the folders; messages stay where they are.
  You can correct a message, add, rename, hide or delete categories, give them rules, or turn them off. The server learns from your mail and your corrections, and nothing leaves it.
- **Attachments**: a click opens PDFs, invoices and attached messages; "Download all" puts them in one folder named after the subject. Android and the desktop app open a downloaded PDF
  with the default reader and let you choose where files are saved; in the desktop app a right click offers Download and Download to a folder.
- **Electronic invoices**: XRechnung (UBL and CII), ZUGFeRD / Factur-X (the PDF with the data inside), the Italian FatturaPA, ordinary and simplified, also signed (`.p7m`),
  the Spanish Facturae, the Polish KSeF, the Austrian ebInterface, the Finnish Finvoice, ISDOC, NAV and e-arve
  open as a readable page to print or save as PDF. They are shown as written: sums, sender, signature and IBAN are not checked.
- **Appointments received by mail (`.ics`)**: they go into a calendar you can write to or open with another app, as chosen in the settings. When one is
  moved or cancelled, the event is updated or removed from the message. You can answer yes, maybe or no: the reply leaves only when you choose it.
- **PDF reader**: attached PDFs open inside Posta, with zoom, links and password-protected files. On the web and in the desktop app it is Mozilla's PDF.js, which comes with Posta (the desktop app can hand PDFs to the computer's own program instead: Settings → Reading); on Android the phone's own engine (password-protected files and links need Android 15). Programs inside a PDF are never run.
- **Import and export**: in Settings → Reading, a whole mailbox becomes one ZIP with an MBOX file per folder, which Thunderbird and most mail programs can read. Import accepts ZIP, MBOX and EML, including Thunderbird and Google Takeout files; folders, dates, read and starred marks are kept and messages already there are skipped. The file can be protected with a password (AES-256; folder names stay readable), otherwise keep it somewhere safe. While importing, the server needs free space for the uploaded file.
- **Print and PDF** at the top of every message (on phones in its menu). The PDF is saved straight among the downloads, with text you can search and copy. Where the browser doesn't allow it (Safari) the print window opens instead.
- **One-time codes** (sign-in, two-step verification, numbers or letters) are shown above the message with a button to copy them.
- **Recipients**: a space after a complete address is enough to start the next one. While you type, Posta suggests the people you wrote to and those who
  wrote to you, from an [index](#security) built in the background.
- **Unsubscribe** from newsletters that allow it, after asking you. The **Subscriptions** page lists who sends them to any of
  your mailboxes and how many, and moves everything a sender sent to the bin.
- Encrypted push notifications with sender, subject and the first words; they can also say only that something arrived.
- **Continue with Google** and **Continue with Microsoft**: you sign in on their site, with no app passwords. The apps open it in a private window, so the account doesn't stay in the browser; the site gives you the link for one.
- Adding a mailbox is easy: the address is enough. Common providers are built in (Gmail, Outlook, Microsoft 365, iCloud, Yahoo,
  Libero, Aruba, Poste PEC, GMX…), for other domains the servers are found automatically; you can also type them in.
- **Calendars**: Google with the same button, CalDAV (iCloud, Infomaniak, Nextcloud, GMX…), both to read and edit; iCal addresses
  (Outlook and others) read-only. Reminders arrive as notifications; you can invite people, drag events to move or lengthen them, search them, join an online meeting, open a place on the map,
  and turn a message into an appointment: Posta suggests title, day and time from its text.
- **Assistants**: Claude and others can use mail and calendars through MCP, each with its own key and permissions.
- **Check**: every message is checked by itself when you open it: signs of fraud (imitated brands and addresses, links that lead elsewhere, messages that rush you, changed bank details, attached pages that ask for a password)
  and viruses, if you turn on an [antivirus](#antivirus-optional). When the shield is orange or red the warning opens by itself, with the reasons.
- **Wrong warnings and newsletters**: “Wrong warning” and “Not a newsletter” hold at once for that message, that file, that sender. A small model of yours, kept encrypted on the server, is trained again on what you said and gets similar mail right too. A known virus is never excused by likeness, and a report can be taken back.
- **More people on the same server**: each with their own mailboxes, calendars and settings. The owner and the managers they choose [invite the others](#more-people-on-the-same-server) with a link.
- **Fingerprint or face**: passkeys in the browser, app lock on Android, Windows Hello on Windows.
- Windows, Linux and Android apps, with notifications taken directly from your own server.
- **iPhone and iPad version**: the web version made to fit them, added to the Home Screen from Safari, with notifications. [How it's made](https://github.com/andrea1999-wq/posta-ios#how-its-made).
- The same settings everywhere: they live on the server. Your mail stays in its original mailbox.

## Security

- **Sign-in**: password (scrypt, the obvious ones are refused), two-step verification with recovery codes, limits on
  attempts counted before the check. A device is signed out after 30 days without use, and after 90 days in any case.
- **Recent activity**: every sign-in, failed attempt and change to security is listed with device and address. Your devices
  are notified of new sign-ins, changed passwords and of anyone who has the right password but not the code.
- **Passkeys** (WebAuthn): valid for this address only, so a look-alike site can't use them. The device has to verify who is
  using it, so they also replace the two steps; creating one takes password and code.
- **App lock**: after one minute (Android) or five (Windows) without use; not available on Linux. It stops someone who picks up an unlocked device,
  not someone who controls its system.
- **Message check**: nothing is sent to external services and no link is opened. It recognises known viruses and common
  tricks: a good result is no guarantee. Whether the sender is genuine is reported by the mailbox; if the mailbox doesn't do
  that check, a sender can try to write the result themselves, and this can't always be detected.
- **Data**: mailbox passwords, the 2FA secret and outgoing mail are encrypted (AES-256-GCM). The messages opened
  or just arrived, the pictures inside them and the latest lists are kept on disk too, encrypted, so they open at once: 150 MB in all unless you choose otherwise (`POSTA_CACHE_MB`), and what hasn't been opened for longest goes first.
  It loses what you delete, disappears when a mailbox is disconnected, and stays out of the backups. The latest 50 searches are kept encrypted, until you remove them. Anyone who has both
  the data folder and the key can read everything: keep them apart.
- **People index**: for the suggestions, Posta keeps names and addresses of the people in your messages on the server, encrypted and separately for each user, reading only
  the headers. Spam, bin, newsletters, notifications and senders that fail the checks are left out.
- **Copy on the device**: on Android it is encrypted with a key held by the phone; in the desktop app with a key locked by Windows for your user, or kept in the system's keyring on Linux (without a keyring the sign-in stays in a file only your user can read, and the kept messages last until Posta closes); in the browser it is protected only by the device's own lock. It is deleted on signing out, and as soon as the device learns from the server that its access was revoked. Filling it doesn't mark messages as read and doesn't load remote images.
- **Messages**: every mail is treated as hostile. HTML is cleaned in a separate process, without keys and with time and
  memory limits; that process can't open files, use the network or start programs (seccomp). The result is shown in an
  isolated frame without scripts and without network.
- **Remote images** are blocked; Settings → Reading can show them always, except in spam, in the trash and when the sender looks forged. If you want them, the server downloads them: the sender doesn't see your address or your
  device, but can still tell that the message was opened, because an image can be made for a single recipient.
- **Spam warning**: a message in the inbox that looks like spam says so, with the reason; it is never moved. Posta looks at failed sender
  checks and disguised senders, and learns from what you mark as "It's spam" and "Not spam" (what you archive counts as good mail). It works
  on sender, subject and preview only, separately for each user, and nothing leaves the server. What it learned is kept on disk as keyed
  fingerprints, not words: whoever has both data and key could still check whether a given word is there. What assistants move doesn't teach
  it anything. It can be turned off or made to forget in Settings → Filters.
- **Categories**: for each received message the server keeps on disk where it is and which category it belongs to, never its content. What it learned is encrypted, separate for each user,
  and turning categories off stops the work.
- **Tracking pixels** (Amazon, Google, Meta, Mailchimp, SendGrid and others, plus images that are clearly invisible) are not downloaded, not even when you
  show images, and the open message says who was behind them. On by default; it can be turned off in Settings → Reading. If you show images, one that doesn't
  state its size can only be recognised after loading it: then Posta warns you that it got through. A visible image from an unknown
  service can't be told apart from a photo, and links that pass through a tracking address still work as they are.
- **Opened messages**: only for the messages you choose, Posta keeps when and how many times they were opened, never by whom or
  from where. See [how it works](#knowing-whether-a-message-was-opened).
- **Calendars**: events are not written to disk; passwords and secret addresses are encrypted, and credentials only go to
  the service they were given for.
- **Assistants**: creating a key takes your password; keys are stored only as hashes and can be revoked one by one (or all at
  once by changing the password). Sending is a separate permission: your devices are notified and you have one minute to stop it. They can't
  delete messages permanently; with the permission to edit calendars they can delete events. Settings list what each assistant did, without subjects or texts. Whatever an assistant reads reaches whoever runs it, and a hostile mail can try to give it orders.
- **Network**: TLS with valid certificates only, no internal addresses, strict CSP, CSRF protection, requests started by
  other sites refused.

Found a problem? See [SECURITY.md](SECURITY.md).

Known limits: this is a personal project without an external audit; newsletters lose overlapping elements (`position`).
iCloud, Yahoo and others require an "app password". The Google and Microsoft buttons appear once whoever runs the server has
[turned them on](#google-and-microsoft-sign-in-optional); a company may not allow them. Google's app stays "unverified":
it warns you once per mailbox and once for calendars, and allows up to 100 accounts. For Gmail an app password works too. In calendars,
rules more complex than "every day, week, month or year" can be kept or replaced, not edited.

## Installation

**New here? [SETUP.md](SETUP.md) goes step by step**, from an empty server to the first mailbox. Below, the same in short.

You need a Linux server (x86_64 or ARM), your own address (for example `posta.example.com`) pointing to it, and an
HTTPS proxy. Your mailbox stays where it is: Posta reads it over IMAP and sends over SMTP, it is not a mail server.

### With Docker

    mkdir posta && cd posta
    curl -fLO https://raw.githubusercontent.com/andrea1999-wq/posta-webui/main/compose.yml
    curl -fL -o .env https://raw.githubusercontent.com/andrea1999-wq/posta-webui/main/.env.example   # then write your own address in POSTA_ADDRESS
    mkdir -p dati segreti
    head -c 48 /dev/urandom | base64 > segreti/chiave
    sudo chown -R 10001:10001 dati segreti
    sudo chmod 700 dati segreti && sudo chmod 400 segreti/chiave
    sudo docker compose pull && sudo docker compose up -d

384 MB of RAM are enough. The image is built by GitHub from this code; to compile it yourself, get the code with
`git clone` and use `sudo docker compose up -d --build` (a few minutes and a few GB of RAM).

1. **Proxy**: Posta only listens on `127.0.0.1:8090`. In front of it goes a proxy on the same machine that handles HTTPS,
   forwards WebSockets, keeps `Host` and sets `X-Forwarded-For`. With Caddy this is all it takes:

       posta.example.com {
           reverse_proxy 127.0.0.1:8090
       }

   A fuller example is in `deploy/proxy/`, with a CrowdSec scenario. There must be exactly one proxy.
2. **First user**: open the address and register with the code printed in the log. After that, registration closes: other people join with an invitation from Settings, Users.

       sudo docker compose logs posta | grep 'codice di avvio'

3. **Mailboxes**: add them from the interface. Gmail, iCloud, Yahoo and others require an "app password".
4. **Sign-in**: turn on two-step verification or a passkey right away in the settings.

**Backups**: you need the database and `segreti/chiave`, kept in two different places. Without the key the mailbox passwords
can't be opened any more; anyone who has both can read everything. This makes a complete copy while Posta is running (the file
must not exist yet) and checks that it really opens with the current key:

    sudo docker compose exec posta /posta copy /dati/copia.db
    sudo docker compose exec posta /posta verify /dati/copia.db

To restore it, with Posta stopped (the previous data stay next to it, as `posta.db.prima-…`). Messages that were waiting to be
sent may have left after the copy was made, so they don't leave again on their own: you find them in the outbox.

    sudo docker compose stop
    sudo docker compose run --rm posta restore /dati/copia.db
    sudo docker compose up -d

**Updating**: `sudo docker compose pull && sudo docker compose up -d`, after making a backup.

To try it on your own PC without a proxy, set `POSTA_ADDRESS=http://localhost:8090`.

### On Proxmox, without Docker

Unpack `posta-server.tgz` from the [latest release](https://github.com/andrea1999-wq/posta-webui/releases/latest) into an empty folder on the host and run
`create.sh` there (usage is at the top of the file; up to 0.24 the scripts are called `crea.sh`, `dentro.sh` and `prova.sh`). To update, copy the new `posta-server.tgz` into the container as `/root/posta-nuova.tgz` and run
`aggiorna.sh <version>`, from the same package, there: if the new version doesn't answer, the previous one comes back with its data. `create.sh` creates a Debian container with Posta as a restricted service, nginx for HTTPS and a firewall that isolates it
from the rest of the network: only the proxy can reach it. `test.sh`, run inside the container, checks it with fake data.

### Moving to vinciraia99's server and back

The two servers keep the same data and the same key, so you can move from one to the other without losing users, mailboxes, signatures, rules or assistants.
With Docker, in the folder with `compose.yml`:

    curl -fLO https://raw.githubusercontent.com/andrea1999-wq/posta-webui/main/deploy/switch.sh
    sudo bash switch.sh andrea1999-wq     # or: vinciraia99

It sets aside data, key and `compose.yml`, changes the image and waits for an answer; if none comes, everything goes back as it was by itself. Address, users and passwords stay the same and the apps reconnect on their own.
Without Docker: this server opens the other's data by itself. For the way back, `posta copy <file> vinciraia99` writes the data the way the other one reads it (from 1.28), and there `posta ripristina <file>` puts them in place, with the same key.

Good to know: the signatures for everybody don't exist there, so they stay out; the built-in antivirus is on there unless you turn it off, here it's the opposite (`POSTA_VIRUS`).
Export and Import in the settings move something else, only the mail of a mailbox, and work with both servers.

### Antivirus (optional)

The optional built-in scanner (`POSTA_VIRUS=1`, off by default) downloads YARA Forge rules daily and checks attachments locally, including archives, Office macros and PDF scripts. ClamAV is independent. A positive detection asks for confirmation in the reader; an absent warning is not a guarantee.

In the Proxmox container, or on any Debian with the same service, `antivirus.sh` adds ClamAV without network or privileges:
it needs about 2.5 GB of RAM (`pct set <id> --memory 2560`). With Docker, mount the socket of your own `clamd` and set
`POSTA_ANTIVIRUS`. Without an antivirus the check only looks for signs of fraud.

### Google and Microsoft sign-in (optional)

Whoever runs the server does this once, with their own Google or Microsoft account; it's free. Users then only see the
"Continue with Google" and "Continue with Microsoft" buttons. In the steps, replace `posta.example.com` with your address.

**Google**

1. Open [Google Auth Platform](https://console.cloud.google.com/auth/overview) with your Google account, create a project (any
   name) and press "Get started".
2. App name: for example `Posta`. User support email and contact information: **your own address**. Google shows the support one to
   whoever signs in, so pick one you don't mind showing. It goes only there, never into Posta's files. Audience: **External**.
3. **Branding**: leave the logo empty (it would require verification) and fill in
   - home page `https://posta.example.com/informazioni`
   - privacy policy `https://posta.example.com/privacy`
   - terms of service `https://posta.example.com/condizioni`
   - authorized domain `example.com`, without the part before it

   Posta already serves the three pages.
4. **Audience**: press "Publish app" and confirm. While it stays in testing, Google disconnects the mailboxes every 7 days.
   You don't need verification for yourself and a few people you know, up to 100 accounts.
5. **Clients**: "Create client", type **Web application**, authorized redirect URI
   `https://posta.example.com/auth/google/ritorno`. Create it and download the JSON file right away: Google shows the secret only once.
   Keep it like a password.
6. For calendars, turn on two APIs in the same project: [Google Calendar API](https://console.cloud.google.com/apis/library/calendar-json.googleapis.com)
   and [CalDAV API](https://console.cloud.google.com/apis/library/caldav.googleapis.com). Mail doesn't need them. To send large files as a link, turn on the
   [Google Drive API](https://console.cloud.google.com/apis/library/drive.googleapis.com) too: Posta only sees the files it uploads.

**Microsoft** (not tried with a real account yet)

1. Open [Entra, App registrations](https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade) and press
   "New registration". You need a work account that may do this, or a personal one with Azure turned on.
2. Supported accounts: **any organizational directory and personal Microsoft accounts**. Register.
3. **Authentication**: add the platform **Mobile and desktop applications** (not "Web") with
   `https://posta.example.com/auth/microsoft/ritorno`.
4. **API permissions**: from Microsoft Graph, "delegated", add `IMAP.AccessAsUser.All`, `SMTP.Send` and `offline_access`; for large files also `Files.ReadWrite`.
5. Copy the application (client) ID from the overview. There is no secret.

**Turn them on, with Docker**

1. Put Google's file next to the key:

       sudo install -o 10001 -g 10001 -m 400 client_secret_*.json segreti/google.json

2. Next to `compose.yml` create this file, leaving out what you don't use:

   ```yaml
   # compose.override.yml
   services:
     posta:
       environment:
         POSTA_GOOGLE_FILE: /run/secrets/posta_google
         POSTA_MICROSOFT_ID: 00000000-0000-0000-0000-000000000000
       volumes:
         - ./segreti/google.json:/run/secrets/posta_google:ro
   ```

3. `sudo docker compose up -d`

**Turn them on, in the Proxmox container**

1. From the host: `pct push <id> client_secret_….json /etc/posta/google.json --perms 400`. The Microsoft ID goes in
   `/etc/posta/ambiente`, as `POSTA_MICROSOFT_ID=…`.
2. In the container, `systemctl edit posta` and add:

   ```ini
   [Service]
   LoadCredential=google:/etc/posta/google.json
   Environment=POSTA_GOOGLE_FILE=%d/google
   ```

3. `systemctl restart posta`

Then delete the file you downloaded.

**Signing in**: Mailboxes, "Add mailbox", "Continue with Google". Google warns that the app isn't verified, because it's yours: "Advanced",
then "Go to Posta". Leave every box ticked. It happens once per mailbox, and again if you change your Google password.

**Calendars**: Calendar, "Connect a calendar", Google, "Continue with Google". It's a separate permission, so it's asked separately
even if the mailbox is already connected. Calendars Google doesn't offer over CalDAV, such as some holidays, are left out.

**If Posta says it isn't set up properly**, or Google or Microsoft stop you:

| Code | What to fix |
|---|---|
| `redirect_uri_mismatch`, `AADSTS50011` | the redirect URI is missing or isn't identical |
| `AADSTS7000218` | the redirect URI is under "Web" instead of "Mobile and desktop applications" |
| `invalid_client`, `AADSTS700016` | wrong ID or secret, or the app doesn't accept every kind of account |
| `accessNotConfigured` | the two calendar APIs are off; once turned on, they can take a few minutes |

### Settings

| Variable | Meaning | Default |
|---|---|---|
| `POSTA_ADDRESS` | public address, `https://…` | `http://localhost:port` |
| `POSTA_KEY_FILE` / `POSTA_KEY` | master key, at least 32 random characters | required |
| `POSTA_LISTEN` | listening address and port | `127.0.0.1:8080` |
| `POSTA_DATA`, `POSTA_WEB` | data folder, interface folder | `./dati`, `./dist/web` |
| `POSTA_REGISTRATION` | `closed`, `first` (first user only, with a code), `open` | `closed` |
| `POSTA_PROXY` | `1` if there is exactly one trusted proxy in front | no |
| `POSTA_INTERNAL_HOSTS` | `1` to allow mail servers on the internal network | no |
| `POSTA_ANTIVIRUS` | `clamd` socket | none |
| `POSTA_VIRUS` | optional local YARA scanner | 0 |
| `POSTA_ABUSE_KEY` | free key of auth.abuse.ch: known viruses and the sites that spread them | none |
| `POSTA_PLACES` | where places are searched for the calendar; `0`: nowhere | Photon, on OpenStreetMap |
| `POSTA_GOOGLE_FILE`, `POSTA_MICROSOFT_ID` | turn on [sign-in with Google and Microsoft](#google-and-microsoft-sign-in-optional) | off |
| `POSTA_MAX_MESSAGE_MB`, `POSTA_MAX_ATTACHMENTS_MB` | maximum sizes of messages and attachments | 50, 25 |
| `POSTA_CACHE_MB` | encrypted copy of the latest messages on disk; 0: none | 150 |
| `POSTA_BACKGROUND_MAILBOXES` | mailboxes read together while nobody is waiting: fewer is gentler on a small server; 0: all of them | 4 |
| `POSTA_PUSH_CONTACT` | contact given to the browsers' push services, `https://…` or `mailto:…` | the public address |
| `POSTA_LOG` | `debug` for a more detailed log | normal |

Up to 1.34 these names, their values and the commands below were in Italian (`POSTA_INDIRIZZO`, `primo`, `posta copia`…). They still work, so a server already set up needs no change; if both are written, the old name counts.

`posta reset <user>` creates a new password and removes the second factor and passkeys for someone who is locked out;
`posta copy <file>` copies the database, `posta verify <file>` checks a copy, `posta restore <file>` puts it back.

## More people on the same server

Registration stays closed: people come in by invitation. Whoever manages the server does everything in Settings → Users, on every device.

- **Owner and managers**: the first user is the owner, who can choose managers and hand the server over to someone else. Managers invite, give access back, set limits and delete users, but don't touch each other or the owner.
- **Limits**: how many mailboxes, how many messages a day (one for each recipient) and how much space on the server's disk, for everyone or for one person. At the start 5 mailboxes, 200 messages and 50 MB; none for the owner.
- **Inviting**: "Invite someone" creates a link that works once, for 7 days. Whoever opens it chooses a username and password; in the Android app the link is
  pasted in place of the server's address. An invitation not used yet can be removed.
- **Lost password**: "Lost their password" creates a link valid for 24 hours. The user is notified on the devices still signed in, and nothing changes until
  it's used; then the old password, two-step verification, passkeys, devices and assistants no longer work.
- **Deleting a user**: their mailboxes, contacts, rules and unsent messages disappear from the server. The mail stays in their mailboxes.
- **What the manager sees**: username, last use, how many mailboxes and whether two-step verification is on. Never mail, addresses or calendars. This is what the
  interface shows: whoever controls the machine has both data and key, and can also create a way into someone's user. Invite people who trust you.

The link's secret comes after the `#`, so it doesn't reach the proxy's logs, and the database keeps only its fingerprint. Creating a way back in or deleting a user asks for the manager's password.

## Knowing whether a message was opened

Off by default. Turn it on for a single message with the eye on the left of the bar at the bottom, choosing with or without a line that tells the recipient, or be asked at every send, in Settings → Writing. In Sent, an
open eye means that the message was opened and a crossed-out one that no opening is known; inside the message you find when and how many times.

**How it works.** The message carries an invisible 1×1 image (a "tracking pixel") with a random address of its own on your server,
`https://posta.example.com/i/….gif`. When the recipient's program shows the images it asks your server for it, and Posta notes the time.
It keeps only when and how many times, for a year at most: no network address and no program. Your proxy may still write them in its own log.

**Ask first.** In the European Union you normally need the recipient's consent *before* sending them such an image; telling them is not
enough. The [European guidelines](https://www.edpb.europa.eu/system/files/2024-10/edpb_guidelines_202302_technical_scope_art_53_eprivacydirective_v2_en_0.pdf)
name tracking pixels in emails explicitly, and so does the [Italian authority](https://www.garanteprivacy.it/temi/tracking-pixel); in Germany the rule is
[§ 25 TDDDG](https://www.gesetze-im-internet.de/ttdsg/__25.html). We found no clear exception for private individuals. This is not legal advice:
whoever uses the feature is responsible for it.

**What it can't tell you.** It is a hint, not proof:

- people who block images don't show up, even if they read the message;
- Posta estimates automatic downloads from timing, network, program and whether a hidden link (.htm) around the image is followed. Fast human reads can be misclassified;
- there is one image per message: with several recipients you know that somebody opened it, not who;
- reading your own copy in Posta doesn't count, but in another program (Gmail, Spark…) it does;
- Posta blocks these images for its own users: a message read in a mailbox on the same server never shows as opened.

**The proxy.** `/i/*` must be reachable from anywhere. If your proxy only lets some countries in, make an exception for that path: Gmail and
others download images from their own servers, which are often elsewhere. Nothing else is served there, and a made-up address gets the same
empty image. In Caddy, inside the matcher that shuts the others out:

    not path_regexp ^/i/[A-Za-z0-9_-]{22}\.(gif|htm)$

**Be fair.** The recipient doesn't see the image but can find it. For business mail, the law may require you to tell them or to have
their consent first (in the EU, for example): in doubt, leave it off.

## Assistants (MCP)

The address is `https://…/mcp`; create the key in Settings, Assistants, and send it as `Authorization: Bearer posta_…`.
To use it from claude.ai the proxy must let in [Anthropic's addresses](https://platform.claude.com/docs/en/api/ip-addresses),
on that path only. From Claude Code:

    claude mcp add --transport http posta https://…/mcp --header "Authorization: Bearer posta_…"

**Help with writing**: the "AI" button of a message being written prepares a reply or rewords what you wrote. There is no AI service or key in Posta: the
request waits on the server, Claude opens with the question ready, and your connected assistant leaves the text through MCP. You read it, then use it or not.
The key needs the "Prepare drafts" permission; an assistant connected before 1.29 must be connected again to see the new tools.

## Windows, Linux and Android apps

They keep a connection open for notifications: no Google or Microsoft in between. Both apps are native, in Rust with Slint for Windows and Linux
and in Kotlin for Android: they have their own screens and only get the data from the server. A self-made certificate is accepted only after comparing its fingerprint.

- **Linux**: [download](https://github.com/andrea1999-wq/posta-windows/releases/latest) the `.deb`, `.rpm` or Arch package, or the AppImage for the others (Ubuntu 22.04, Debian 12 or newer).
- **Windows**: [download the installer](https://github.com/andrea1999-wq/posta-windows/releases/latest). The signature is self-made, so SmartScreen warns on first start.
- **Android**: [download the APK](https://github.com/andrea1999-wq/posta-android/releases/latest) and allow your browser to install apps.

On first start they ask for the address of your server: they contain no address, no account and no key. The Windows and Linux ones then update themselves from
those pages. So does the Android one: from Android 12 it installs new versions by itself, on Wi-Fi and while you are not using it (the first time Android may ask you to confirm; it can be turned off). On older versions it asks first. Holding "Check for updates" in the settings lets
you choose another repo, private ones included. All of them install only what is signed with this project's key.

Without the apps you can still install Posta from the browser ("Add to Home Screen"), notifications included.

**iPhone and iPad**: there is no App Store app, the web version is made for them. Open Posta in Safari, tap Share, then "Add to Home Screen", and turn on notifications in the settings from there (iOS 16.4 or later; Apple doesn't allow them for a page open in Safari). It opens full screen; on iPad the list and the message sit side by side, and attachments are saved with the iOS sheet.

## Development

`server/` is the server in Rust, `webui/` the interface, `docs/api` every call of the API; each folder has its README.
`cargo test` tests the parts of the server, `npm run test:e2e` the whole program against a fake mail server
(variables `POSTA_BIN`, `JAVA`, `GREENMAIL_JAR`; `RADICALE` for calendars), attacks included (`attacks.test.ts`).

The texts in the code are in Italian and are the keys of their translations, in `server/src/base/i18n.json`
and `webui/web/src/core/i18n`; the tests fail if one is missing.

## License

AGPL-3.0: you may use, change and redistribute it, also commercially, under the same license. Whoever offers a modified version
to others, even just over a network, must also offer its source code.

Derived from [Ratatoskr](https://github.com/magnuspihl/Ratatoskr): the interface is an adaptation of it, the server was rewritten.
The signatures with pictures and templates, the calendar reminders, the documentation of the API, the tests on GitHub, the PNG sender pictures and DuckDuckGo fallback, the built-in antivirus, attachment warnings, automatic opening detection, subscription and reader improvements, the categories, the menu of each message, the search filters, the recent searches, part of the fraud check, the adjustable interface size, the coloured mailbox boxes, the zoom of the message the update notice on Android and the native app for Windows and Linux come from the work of [vinciraia99](https://github.com/vinciraia99), who maintains [a version of their own](https://github.com/vinciraia99/posta-webui).

---

<div align="center">

<img src="docs/icon.svg" width="96" alt="">

# Posta, in italiano

**Tutte le tue caselle in una webmail veloce e privata, sul tuo server.**

[![Latest release](https://img.shields.io/github/v/release/andrea1999-wq/posta-webui?label=release&color=0a64f0)](https://github.com/andrea1999-wq/posta-webui/releases/latest)
[![Build](https://github.com/andrea1999-wq/posta-webui/actions/workflows/build.yml/badge.svg)](https://github.com/andrea1999-wq/posta-webui/actions/workflows/build.yml)
![Rust](https://img.shields.io/badge/server-Rust-b7410e)
![Docker](https://img.shields.io/badge/Docker-ready-2496ed)
![English, German, Italian](https://img.shields.io/badge/languages-EN%20%C2%B7%20DE%20%C2%B7%20IT-2e7d32)
[![AGPL-3.0](https://img.shields.io/badge/license-AGPL--3.0-lightgrey)](LICENSE)

[English](#posta) · **Italiano**

<img src="docs/desktop.png" width="840" alt="Tutte le caselle con una conversazione aperta">

<img src="docs/dark.png" width="600" alt="L’aspetto scuro"> <img src="docs/phone.png" width="184" alt="Sul telefono">

<sub>La posta nelle immagini è inventata.</sub>

</div>

Posta elettronica personale per PC e telefono, dal browser o installata come app. Funziona con qualsiasi casella IMAP/SMTP: Gmail, Outlook,
iCloud, Yahoo, il proprio dominio. La posta resta dov'è; Posta la legge, la ordina e la mostra.

| | |
|---|---|
| 📥 **Tutte le caselle insieme** | posta in arrivo, inviati, contrassegnate e bozze, in conversazioni; persone, notifiche e newsletter separate |
| 🔎 **Ricerca comoda** | filtri con un pulsante o scritti, contatti mentre si scrive, ultime ricerche su ogni dispositivo |
| ✍️ **Scrivere è facile** | annulla e «Invia ora», invio programmato, posticipo, indirizzi suggeriti, firme |
| 🛡️ **Privata** | i pixel di tracciamento restano fuori, le immagini remote le decidi tu, virus e truffe si controllano sul tuo server |
| 📎 **Apre tutto da sé** | PDF, `.eml` e PEC, fatture elettroniche, appuntamenti |
| 📅 **Calendari** | Google, iCloud, Nextcloud e altri: promemoria, inviti, trascinamento, ricerca |
| 📱 **Su ogni dispositivo** | browser, Windows, Linux, Android, iPhone e iPad, con le stesse impostazioni |
| 🪶 **Leggera** | un solo programma in Rust: bastano 384 MB di memoria |

| La famiglia | |
|---|---|
| **posta-webui** | server e interfaccia insieme, con la guida all’installazione (questa) |
| [posta-windows](https://github.com/andrea1999-wq/posta-windows) | l’app per Windows e Linux · [scarica](https://github.com/andrea1999-wq/posta-windows/releases/latest) |
| [posta-android](https://github.com/andrea1999-wq/posta-android) | l’app per Android · [scarica](https://github.com/andrea1999-wq/posta-android/releases/latest) |
| [posta-ios](https://github.com/andrea1999-wq/posta-ios) | la versione per iPhone e iPad: da Safari alla schermata Home · [come si installa](https://github.com/andrea1999-wq/posta-ios#installazione) |

**Per provarla sul PC**, con Docker, i comandi sono [quelli qui sopra](#posta); poi si apre <http://localhost:8090> e ci si registra con il codice
scritto dall'ultimo. Per usarla davvero c'è la [guida completa](#installazione).

> Pagine, errori, avvisi e app seguono la lingua del dispositivo (italiano, inglese, tedesco), e nelle impostazioni se ne può scegliere un'altra.

[Tutto quello che fa](#tutto-quello-che-fa) · [Sicurezza](#sicurezza) · [Installazione](#installazione) · [App](#app-per-windows-linux-e-android) · [Sviluppo](#sviluppo) · [Licenza](#licenza)

## Tutto quello che fa

- **Posta smart**: persone, notifiche e newsletter separate; si può correggere il gruppo di un mittente.
- Vista unica di tutte le caselle (posta in arrivo e inviati), conversazioni, gesti sul telefono, aspetto chiaro e scuro in stile iOS e One UI. Tutta l'interfaccia si può rimpicciolire o ingrandire, dall'80% al 130%, su ogni dispositivo.
- **Ricerca**: le ultime ricerche, uguali su ogni dispositivo, e i contatti mentre si scrive. I filtri sono pulsanti o si scrivono: `da:anna@example.com oggetto:ciao ha:allegato è:nonletto dopo:2026-12-01`, in italiano, inglese e tedesco insieme. `dopo:` comprende il suo giorno, `prima:` no; se sono invertite, un tasto le scambia.
- **Lettura senza server**: ogni versione tiene sul dispositivo la posta degli ultimi 90 giorni, da leggere e cercare quando manca il server o la connessione. È sempre accesa e si aggiorna ogni ora;
  nelle impostazioni si sceglie quanto spazio può occupare (di serie 1 GB). Per spedire, spostare e cancellare serve il server.
- **Annulla invio**: i messaggi aspettano prima di partire, fino a 10 minuti a scelta (di serie 10 secondi, oppure niente attesa), con un conto alla rovescia per fermarli oppure "Invia ora". **Invio programmato**, posticipo dei messaggi, bozze, testo salvato mentre si scrive, allegati.
- **Firme**: quante ne servono, ognuna con un nome, per tutte le caselle o per una sola, e una diversa per le risposte. Con foto, disposizioni pronte, modelli propri e icone dei social.
- **Firme per tutti**: le decide in un solo posto chi gestisce il server (Impostazioni → Firme): al posto di quella personale o sotto, per certi mittenti, solo verso l'esterno o solo nei messaggi nuovi, fra due date.
  Nome, ruolo e telefono di ognuno li mette il server, da una tabella che si può caricare in CSV. Entrano quando il messaggio parte, da qualunque dispositivo sia scritto.
- **Sapere se un messaggio è stato aperto**, se lo si chiede: l'occhio a sinistra nella barra in fondo a un messaggio nuovo apre la scelta, solo per quel messaggio;
  nelle impostazioni si può farselo chiedere a ogni invio. Di serie è spento. È un indizio, non una prova: vedi [come funziona](#sapere-se-un-messaggio-è-stato-aperto).
- **PEC e file `.eml`**: il messaggio originale si apre dentro la busta, con i suoi allegati, e le ricevute vengono riconosciute. I file `.eml` allegati
  si aprono allo stesso modo. Posta non verifica la firma del gestore.
- **File grandi**: ciò che non entra in un messaggio va sul proprio Google Drive o OneDrive, e nel messaggio c'è un link in sola lettura. Il file passa dal server senza essere scritto sul suo disco. Serve l'[accesso con Google o Microsoft](#accesso-con-google-e-microsoft-facoltativo).
- **Categorie**: lavoro, acquisti, banca, bollette, viaggi e altre si riempiono da sole sul server e stanno nel menu, accanto alle cartelle; le mail restano dove sono.
  Si può correggere un messaggio, aggiungere, rinominare, nascondere o eliminare le categorie, dare loro delle regole, o spegnerle. Il server impara dalle tue mail e dalle tue correzioni, e niente esce da lì.
- **Allegati**: un clic apre PDF, fatture e messaggi allegati; «Scarica tutti» li mette in una cartella con il nome dell'oggetto. Android e l'app per PC aprono il PDF scaricato
  con il lettore predefinito e lasciano scegliere dove salvare; nell'app per PC il tasto destro offre Scarica e Scarica in una cartella.
- **Fatture elettroniche**: XRechnung (UBL e CII), ZUGFeRD / Factur-X (il PDF con i dati dentro), la FatturaPA italiana, ordinaria e semplificata, anche firmata (`.p7m`),
  la spagnola Facturae, la polacca KSeF, l'austriaca ebInterface, la finlandese Finvoice, ISDOC, NAV ed e-arve si aprono
  come una pagina leggibile, da stampare o salvare in PDF. Sono mostrate come sono scritte: conti, mittente, firma e IBAN non vengono controllati.
- **Appuntamenti ricevuti per posta (`.ics`)**: vanno in un calendario in cui si può scrivere o si aprono con un'altra app, come si sceglie nelle impostazioni.
  Se uno viene spostato o annullato, l'evento si aggiorna o si toglie dal messaggio. Si può rispondere sì, forse o no: la risposta parte solo quando la si sceglie.
- **Lettore PDF**: i PDF allegati si aprono dentro Posta, con ingrandimento, collegamenti e file protetti da password. Sul web e nell'app per PC è PDF.js di Mozilla, che arriva con Posta (l'app per PC può invece lasciare i PDF al programma del computer: Impostazioni → Lettura); su Android il motore del telefono (per i file con password e i collegamenti serve Android 15). I programmi dentro un PDF non vengono mai eseguiti.
- **Importa ed esporta**: in Impostazioni → Lettura, un'intera casella diventa uno ZIP con un file MBOX per cartella, leggibile da Thunderbird e da quasi tutti i programmi di posta. In importazione vanno bene ZIP, MBOX ed EML, anche di Thunderbird e Google Takeout; cartelle, date, letto e stella restano, e i messaggi già presenti vengono saltati. Il file si può proteggere con una password (AES-256; i nomi delle cartelle restano leggibili), altrimenti tienilo in un posto sicuro. Durante l'importazione il server ha bisogno di spazio libero per il file caricato.
- **Stampa e PDF** in cima a ogni messaggio (sul telefono nel suo menu). Il PDF finisce subito fra i file scaricati, con il testo che si può cercare e copiare. Dove il browser non lo permette (Safari) si apre invece la finestra di stampa.
- **Codici monouso** (accesso, verifica in due passaggi, numeri o lettere): stanno sopra il messaggio, con un pulsante per copiarli.
- **Destinatari**: basta uno spazio dopo un indirizzo intero per passare al successivo. Mentre si scrive, Posta suggerisce le persone a cui si è scritto e
  quelle che hanno scritto, da un [indice](#sicurezza) preparato in background.
- **Disiscrizione** dalle newsletter che la permettono, dopo averlo chiesto. La pagina **Iscrizioni** elenca chi ne manda in tutte le
  caselle, quante e da quando, e sposta nel cestino tutto ciò che ha mandato un mittente.
- Notifiche push cifrate con mittente, oggetto e prime parole; a scelta dicono soltanto che è arrivato qualcosa.
- **Continua con Google** e **Continua con Microsoft**: si entra dal loro sito, senza password per le app. Le app lo aprono in una finestra privata, così l'account non resta nel browser; il sito ti dà il link per aprirla.
- Aggiungere una casella è facile: basta l'indirizzo. I servizi più usati sono già pronti (Gmail, Outlook, Microsoft 365,
  iCloud, Yahoo, Libero, Aruba, PEC di Poste, GMX…), per gli altri domini trova da sola i server; si possono anche scrivere a mano.
- **Calendari**: Google con lo stesso pulsante e CalDAV (iCloud, Infomaniak, Nextcloud, GMX…), da leggere e modificare; indirizzi
  iCal (Outlook e altri) in sola lettura. I promemoria arrivano come avvisi; si invitano persone, si trascinano gli eventi per spostarli o allungarli, si cercano, si entra in una riunione online, si apre un luogo sulla mappa,
  e da un messaggio si crea un appuntamento: Posta propone titolo, giorno e ora dal testo.
- **Assistenti**: Claude e altri possono usare posta e calendari via MCP, ognuno con la sua chiave e i suoi permessi.
- **Controllo**: ogni messaggio si controlla da solo quando lo apri: segni di truffa (marchi e indirizzi imitati, collegamenti che portano altrove, messaggi che mettono fretta, IBAN cambiati, pagine allegate che chiedono una password)
  e virus, se accendi un [antivirus](#antivirus-facoltativo). Con lo scudo arancione o rosso l'avviso si apre da solo, con i motivi.
- **Avvisi e newsletter sbagliati**: «Avviso sbagliato» e «Non è una newsletter» valgono subito per quel messaggio, quel file, quel mittente. Un piccolo modello solo tuo, cifrato sul server, si riaddestra su quello che hai detto e non sbaglia più nemmeno con la posta simile. Un virus conosciuto non si scusa mai per somiglianza, e una segnalazione si può ritirare.
- **Più persone sullo stesso server**: ognuna con le sue caselle, i suoi calendari e le sue impostazioni. Il proprietario e i gestori scelti da lui [invitano gli altri](#più-persone-sullo-stesso-server) con un collegamento.
- **Impronta o volto**: passkey nel browser, blocco dell'app su Android, Windows Hello su Windows.
- App per Windows, Linux e Android, con avvisi presi direttamente dal proprio server.
- **Versione per iPhone e iPad**: la versione web adattata a loro, aggiunta alla schermata Home da Safari, con le notifiche. [Com'è fatta](https://github.com/andrea1999-wq/posta-ios#comè-fatta).
- Le stesse impostazioni ovunque: stanno sul server. La posta resta nella casella di origine.

## Sicurezza

- **Accesso**: password (scrypt, quelle ovvie sono rifiutate), verifica in due passaggi con codici di recupero, limiti ai
  tentativi contati prima della verifica. Un dispositivo esce da solo dopo 30 giorni senza uso, e comunque dopo 90.
- **Attività recente**: ogni accesso, tentativo fallito e modifica alla sicurezza è in elenco, con dispositivo e indirizzo. I
  propri dispositivi ricevono un avviso per accessi nuovi, password cambiate e per chi ha la password giusta ma non il codice.
- **Passkey** (WebAuthn): valgono solo per questo indirizzo, quindi un sito che lo imita non le può usare. Il dispositivo
  deve verificare chi lo usa, perciò sostituiscono anche i due passaggi; per crearle servono password e codice.
- **Blocco delle app**: dopo un minuto (Android) o cinque (Windows) senza usarle; su Linux non c'è. Ferma chi prende in mano un dispositivo già
  sbloccato, non chi ne controlla il sistema.
- **Controllo dei messaggi**: niente va a servizi esterni e nessun collegamento viene aperto. Riconosce virus noti e trucchi
  comuni: un esito buono non è una garanzia. Che il mittente sia vero lo dice la casella; se la casella non fa questo
  controllo, chi spedisce può provare a scriverlo da sé, e non sempre lo si riconosce.
- **Dati**: password delle caselle, segreto 2FA e posta in uscita sono cifrati (AES-256-GCM). I messaggi aperti
  o appena arrivati, le immagini al loro interno e gli ultimi elenchi restano anche su disco, cifrati, così si aprono subito: 150 MB in tutto, se non si sceglie altro (`POSTA_CACHE_MB`), e se ne va prima ciò che non si apre da più tempo.
  Questa copia perde ciò che si elimina, sparisce quando si scollega una casella e resta fuori dalle copie di sicurezza. Le ultime 50 ricerche restano cifrate, finché non si tolgono. Chi ha sia la cartella dei dati sia la chiave può leggere tutto:
  vanno conservate separate.
- **Indice delle persone**: per i suggerimenti, Posta conserva sul server nomi e indirizzi delle persone nei messaggi, cifrati e separati per ogni utente, leggendo
  solo le intestazioni. Restano fuori spam, cestino, newsletter, notifiche e mittenti con i controlli falliti.
- **Copia sul dispositivo**: su Android è cifrata con una chiave custodita dal telefono; nell'app per PC con una chiave che Windows protegge per il tuo utente, o che su Linux sta nel portachiavi del sistema (senza portachiavi l'accesso sta in un file che solo il tuo utente può leggere, e i messaggi tenuti durano finché Posta non si chiude); nel browser la protegge solo il blocco del dispositivo. Si cancella quando si esce, e appena il dispositivo sa dal server che l'accesso è stato tolto. Riempirla non segna i messaggi come letti e non carica immagini remote.
- **Messaggi**: ogni mail è considerata ostile. L'HTML viene ripulito in un processo a parte, senza chiavi e con
  limiti di tempo e memoria; quel processo non può aprire file, usare la rete o avviare programmi (seccomp). Il risultato
  si vede in un riquadro isolato senza programmi e senza rete.
- **Immagini remote** bloccate; da Impostazioni → Lettura si possono mostrare sempre, tranne nello spam, nel cestino e quando il mittente sembra falso. Se le si vuole, le scarica il server: il mittente non vede indirizzo né dispositivo, ma può
  capire lo stesso che il messaggio è stato aperto, perché un'immagine può essere fatta apposta per un solo destinatario.
- **Avviso di spam**: un messaggio in arrivo che sembra spam lo dice, con il motivo; non viene mai spostato. Posta guarda i controlli del
  mittente falliti e i mittenti travestiti, e impara da ciò che segni con "È spam" e "Non è spam" (quello che archivi vale come posta buona).
  Usa solo mittente, oggetto e anteprima, separatamente per ogni utente, e niente esce dal server. Quello che ha imparato resta su disco come
  impronte con chiave, non come parole: chi ha sia i dati sia la chiave potrebbe comunque controllare se una certa parola c'è. Ciò che spostano
  gli assistenti non gli insegna niente. Si spegne o si azzera da Impostazioni → Filtri.
- **Categorie**: di ogni mail ricevuta il server tiene su disco dove si trova e in quale categoria sta, mai il contenuto. Quello che ha imparato è cifrato, separato per ogni utente,
  e spegnendo le categorie il lavoro si ferma.
- **Pixel di tracciamento** (Amazon, Google, Meta, Mailchimp, SendGrid e altri, più le immagini chiaramente invisibili): non si scaricano, nemmeno
  mostrando le immagini, e il messaggio aperto dice chi c'era dietro. Acceso di serie, si spegne in Impostazioni → Lettura. Se si mostrano le immagini, una che
  non dichiara la misura si riconosce solo dopo averla caricata: allora Posta avvisa che è passata. Un'immagine visibile di un
  servizio sconosciuto non si distingue da una foto, e i link che passano da un indirizzo di tracciamento restano come sono.
- **Messaggi aperti**: solo per i messaggi che si scelgono, Posta conserva quando e quante volte sono stati aperti, mai da chi né da
  dove. Vedi [come funziona](#sapere-se-un-messaggio-è-stato-aperto).
- **Calendari**: gli eventi non vengono scritti su disco; password e indirizzi segreti sono cifrati e le credenziali vanno
  solo al servizio per cui sono state date.
- **Assistenti**: le chiavi si creano con la password, sono salvate solo come impronta e si revocano una per una (tutte,
  cambiando password). Spedire è un permesso a parte: i propri dispositivi ricevono un avviso e c'è un minuto per fermarlo.
  Non possono eliminare messaggi per sempre; con il permesso di modificare i calendari possono eliminare eventi. Nelle impostazioni c'è che cosa ha fatto ogni assistente, senza oggetti né testi. Ciò che un assistente legge arriva a chi lo gestisce, e una mail ostile può provare a dargli ordini.
- **Rete**: solo TLS con certificati validi, niente indirizzi interni, CSP severa, difese CSRF, rifiutate le richieste che
  partono da altri siti.

Trovato un problema? Vedi [SECURITY.md](SECURITY.md).

Limiti noti: è un progetto personale, senza una revisione esterna; le newsletter perdono gli elementi sovrapposti
(`position`). iCloud, Yahoo e altri vogliono una "password per le app". I pulsanti di Google e Microsoft compaiono quando chi
gestisce il server [li accende](#accesso-con-google-e-microsoft-facoltativo); un'azienda può non permetterli. L'app di Google resta
"non verificata": avvisa una volta per casella e una per i calendari, e vale fino a 100 account. Con Gmail va bene anche la password per le app.
Nei calendari le regole più complesse di "ogni giorno, settimana, mese o anno" si possono tenere o
sostituire, non modificare.

## Installazione

**È la prima volta? [SETUP.md](SETUP.md) va passo per passo**, dal server vuoto alla prima casella. Qui sotto, lo stesso in breve.

Servono un server Linux (x86_64 o ARM), un indirizzo proprio (per esempio `posta.example.com`) che punta lì e un proxy
HTTPS. La casella resta dov'è: Posta la legge via IMAP e spedisce via SMTP, non è un server di posta.

### Con Docker

    mkdir posta && cd posta
    curl -fLO https://raw.githubusercontent.com/andrea1999-wq/posta-webui/main/compose.yml
    curl -fL -o .env https://raw.githubusercontent.com/andrea1999-wq/posta-webui/main/.env.example   # e si scrive il proprio indirizzo in POSTA_ADDRESS
    mkdir -p dati segreti
    head -c 48 /dev/urandom | base64 > segreti/chiave
    sudo chown -R 10001:10001 dati segreti
    sudo chmod 700 dati segreti && sudo chmod 400 segreti/chiave
    sudo docker compose pull && sudo docker compose up -d

Bastano 384 MB di RAM. L'immagine la costruisce GitHub da questo codice; per compilarla da sé si prende il codice con
`git clone` e si usa `sudo docker compose up -d --build` (alcuni minuti e qualche GB di RAM).

1. **Proxy**: Posta ascolta solo su `127.0.0.1:8090`. Davanti va un proxy sulla stessa macchina che faccia HTTPS, inoltri
   i WebSocket, mantenga `Host` e scriva `X-Forwarded-For`. Con Caddy bastano due righe:

       posta.example.com {
           reverse_proxy 127.0.0.1:8090
       }

   Un esempio più completo è in `deploy/proxy/`, con uno scenario per CrowdSec. Il proxy deve essere uno solo.
2. **Primo utente**: si apre l'indirizzo e ci si registra con il codice scritto nel registro. Poi la registrazione si chiude: gli altri entrano con un invito da Impostazioni, Utenti.

       sudo docker compose logs posta | grep 'codice di avvio'

3. **Caselle**: si aggiungono dall'interfaccia. Gmail, iCloud, Yahoo e altri vogliono una "password per le app".
4. **Accesso**: in Impostazioni conviene attivare subito la verifica in due passaggi o una passkey.

**Copie**: servono il database e `segreti/chiave`, conservati in due posti diversi. Senza la chiave le password delle caselle
non si aprono più; chi ha entrambi può leggere tutto. Questi comandi fanno una copia completa mentre Posta è in funzione (il file
non deve esistere già) e controllano che si apra davvero con la chiave di adesso:

    sudo docker compose exec posta /posta copy /dati/copia.db
    sudo docker compose exec posta /posta verify /dati/copia.db

Per ripristinarla, a Posta ferma (i dati di prima restano accanto, come `posta.db.prima-…`). I messaggi che aspettavano di
partire possono essere partiti dopo la copia, quindi non ripartono da soli: si trovano in "In uscita".

    sudo docker compose stop
    sudo docker compose run --rm posta restore /dati/copia.db
    sudo docker compose up -d

**Aggiornare**: `sudo docker compose pull && sudo docker compose up -d`, dopo aver fatto una copia.

Per provarla sul proprio PC senza proxy si mette `POSTA_ADDRESS=http://localhost:8090`.

### Su Proxmox, senza Docker

Si apre `posta-server.tgz` dell'[ultima versione](https://github.com/andrea1999-wq/posta-webui/releases/latest) in una cartella vuota sull'host e lì si esegue
`create.sh` (in cima al file c'è come; fino alla 0.24 gli script si chiamano `crea.sh`, `dentro.sh` e `prova.sh`). Per aggiornare si copia il nuovo `posta-server.tgz` nel contenitore come `/root/posta-nuova.tgz` e lì si esegue
`aggiorna.sh <versione>`, che è nello stesso pacchetto: se la versione nuova non risponde, torna quella di prima con i suoi dati. `create.sh` crea un contenitore Debian con Posta come servizio ristretto, nginx per HTTPS e un firewall che la isola dal
resto della rete: la raggiunge solo il proxy. `test.sh`, da eseguire nel contenitore, la verifica con dati finti.

### Passare al server di vinciraia99 e tornare

I due server tengono gli stessi dati con la stessa chiave: si passa dall'uno all'altro senza perdere utenti, caselle, firme, regole e assistenti.
Con Docker, nella cartella con `compose.yml`:

    curl -fLO https://raw.githubusercontent.com/andrea1999-wq/posta-webui/main/deploy/switch.sh
    sudo bash switch.sh andrea1999-wq     # oppure: vinciraia99

Mette da parte dati, chiave e `compose.yml`, cambia l'immagine e aspetta che risponda; se non risponde, rimette da solo tutto com'era. Indirizzo, utenti e password restano gli stessi e le app si ricollegano da sole.
Senza Docker: questo server apre da solo i dati dell'altro. Per tornare, `posta copy <file> vinciraia99` scrive i dati come li legge lui (dalla 1.28), e là `posta ripristina <file>` li mette al loro posto, con la stessa chiave.

Da sapere: le firme per tutti da lui non ci sono, quindi restano fuori; l'antivirus integrato da lui è acceso finché non si spegne, qui è il contrario (`POSTA_VIRUS`).
Esporta e Importa nelle impostazioni spostano un'altra cosa, solo la posta di una casella, e funzionano con tutti e due i server.

### Antivirus (facoltativo)

Il motore integrato opzionale (`POSTA_VIRUS=1`, spento di serie) scarica ogni giorno le regole YARA Forge e controlla gli allegati in locale, inclusi archivi, macro Office e script PDF. ClamAV resta indipendente. Se viene rilevato un virus il lettore chiede conferma; l’assenza di avvisi non è una garanzia.

Nel contenitore Proxmox, o su qualsiasi Debian con lo stesso servizio, `antivirus.sh` aggiunge ClamAV senza rete e senza
privilegi: vuole circa 2,5 GB di RAM (`pct set <id> --memory 2560`). Con Docker si collega il socket di un `clamd` proprio e si
imposta `POSTA_ANTIVIRUS`. Senza antivirus il pulsante "Controlla" guarda solo i segni di truffa.

### Accesso con Google e Microsoft (facoltativo)

Lo fa una volta sola chi gestisce il server, con il proprio account Google o Microsoft; è gratis. Chi usa Posta vede poi solo i
pulsanti "Continua con Google" e "Continua con Microsoft". Nei passi, al posto di `posta.example.com` va il proprio indirizzo.

**Google**

1. Si apre [Google Auth Platform](https://console.cloud.google.com/auth/overview) con il proprio account Google, si crea un progetto
   (nome a piacere) e si preme "Inizia".
2. Nome dell'app: per esempio `Posta`. Email per l'assistenza e dati di contatto: **il proprio indirizzo**. Quello per l'assistenza
   Google lo mostra a chi entra, quindi meglio uno che si può far vedere. Va scritto solo lì, mai nei file di Posta. Pubblico: **Esterno**.
3. **Branding**: niente logo (obbligherebbe alla verifica), e si compilano
   - pagina iniziale `https://posta.example.com/informazioni`
   - norme sulla privacy `https://posta.example.com/privacy`
   - termini di servizio `https://posta.example.com/condizioni`
   - dominio autorizzato `example.com`, senza la parte prima

   Le tre pagine ci sono già, le mostra Posta.
4. **Pubblico**: si preme "Pubblica app" e si conferma. Finché resta in prova, Google scollega le caselle ogni 7 giorni.
   Per sé e poche persone che si conoscono la verifica non serve, fino a 100 account.
5. **Client**: "Crea client", tipo **Applicazione web**, URI di reindirizzamento autorizzato
   `https://posta.example.com/auth/google/ritorno`. Si crea e si scarica subito il file JSON: Google mostra il segreto una volta sola.
   Va custodito come una password.
6. Per i calendari si attivano due API nello stesso progetto: [Google Calendar API](https://console.cloud.google.com/apis/library/calendar-json.googleapis.com)
   e [CalDAV API](https://console.cloud.google.com/apis/library/caldav.googleapis.com). Per la posta non servono. Per mandare i file grandi con un link si attiva anche la
   [Google Drive API](https://console.cloud.google.com/apis/library/drive.googleapis.com): Posta vede solo i file che carica lei.

**Microsoft** (non ancora provato con un account vero)

1. Si apre [Entra, Registrazioni app](https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade) e si preme
   "Nuova registrazione". Serve un account di lavoro che possa farlo, o uno personale con Azure attivo.
2. Tipi di account: **qualsiasi directory dell'organizzazione e account Microsoft personali**. Si registra.
3. **Autenticazione**: si aggiunge la piattaforma **Applicazioni per dispositivi mobili e desktop** (non "Web") con
   `https://posta.example.com/auth/microsoft/ritorno`.
4. **Autorizzazioni API**: da Microsoft Graph, "delegate", si aggiungono `IMAP.AccessAsUser.All`, `SMTP.Send` e `offline_access`; per i file grandi anche `Files.ReadWrite`.
5. Dalla panoramica si copia l'ID applicazione (client). Non c'è nessun segreto.

**Accenderli, con Docker**

1. Il file di Google va accanto alla chiave:

       sudo install -o 10001 -g 10001 -m 400 client_secret_*.json segreti/google.json

2. Accanto a `compose.yml` si crea questo file, togliendo ciò che non serve:

   ```yaml
   # compose.override.yml
   services:
     posta:
       environment:
         POSTA_GOOGLE_FILE: /run/secrets/posta_google
         POSTA_MICROSOFT_ID: 00000000-0000-0000-0000-000000000000
       volumes:
         - ./segreti/google.json:/run/secrets/posta_google:ro
   ```

3. `sudo docker compose up -d`

**Accenderli, nel contenitore Proxmox**

1. Dall'host: `pct push <id> client_secret_….json /etc/posta/google.json --perms 400`. L'ID di Microsoft va in
   `/etc/posta/ambiente`, come `POSTA_MICROSOFT_ID=…`.
2. Nel contenitore, `systemctl edit posta` e si aggiunge:

   ```ini
   [Service]
   LoadCredential=google:/etc/posta/google.json
   Environment=POSTA_GOOGLE_FILE=%d/google
   ```

3. `systemctl restart posta`

Poi si cancella il file scaricato.

**Entrare**: Caselle, nuova casella, "Continua con Google". Google avvisa che l'app non è verificata, perché è la propria: "Avanzate",
poi "Apri Posta". Si lasciano tutte le spunte. Succede una volta per casella, e di nuovo se si cambia la password di Google.

**Calendari**: Calendario, "Collega un calendario", Google, "Continua con Google". È un permesso a parte, quindi viene chiesto anche
se la casella è già collegata. I calendari che Google non offre via CalDAV, come certe festività, restano fuori.

**Se Posta dice che non è impostato bene**, o Google e Microsoft si fermano prima:

| Codice | Che cosa correggere |
|---|---|
| `redirect_uri_mismatch`, `AADSTS50011` | l'URI di reindirizzamento manca o non è identico |
| `AADSTS7000218` | l'URI è sotto "Web" invece che sotto "Applicazioni per dispositivi mobili e desktop" |
| `invalid_client`, `AADSTS700016` | ID o segreto sbagliato, o l'app non accetta ogni tipo di account |
| `accessNotConfigured` | le due API dei calendari sono spente; appena accese possono volerci alcuni minuti |

### Impostazioni

| Variabile | Significato | Di serie |
|---|---|---|
| `POSTA_ADDRESS` | indirizzo pubblico, `https://…` | `http://localhost:porta` |
| `POSTA_KEY_FILE` / `POSTA_KEY` | chiave principale, almeno 32 caratteri casuali | obbligatoria |
| `POSTA_LISTEN` | indirizzo e porta di ascolto | `127.0.0.1:8080` |
| `POSTA_DATA`, `POSTA_WEB` | cartella dei dati, cartella dell'interfaccia | `./dati`, `./dist/web` |
| `POSTA_REGISTRATION` | `closed` (chiusa), `first` (solo il primo utente, con codice), `open` (aperta) | `closed` |
| `POSTA_PROXY` | `1` se davanti c'è un solo proxy fidato | no |
| `POSTA_INTERNAL_HOSTS` | `1` per permettere server di posta nella rete interna | no |
| `POSTA_ANTIVIRUS` | socket di `clamd` | nessuno |
| `POSTA_VIRUS` | motore YARA locale facoltativo | 0 |
| `POSTA_ABUSE_KEY` | chiave gratuita di auth.abuse.ch: virus noti e siti che li diffondono | nessuna |
| `POSTA_PLACES` | dove si cercano i luoghi per il calendario; `0`: da nessuna parte | Photon, su OpenStreetMap |
| `POSTA_GOOGLE_FILE`, `POSTA_MICROSOFT_ID` | accendono [l'accesso con Google e Microsoft](#accesso-con-google-e-microsoft-facoltativo) | spento |
| `POSTA_MAX_MESSAGE_MB`, `POSTA_MAX_ATTACHMENTS_MB` | misure massime | 50, 25 |
| `POSTA_CACHE_MB` | copia cifrata degli ultimi messaggi su disco; 0: nessuna | 150 |
| `POSTA_BACKGROUND_MAILBOXES` | caselle lette insieme quando nessuno aspetta: con meno, un server piccolo fatica meno; 0: tutte insieme | 4 |
| `POSTA_PUSH_CONTACT` | contatto dato ai servizi di notifica dei browser, `https://…` o `mailto:…` | l'indirizzo pubblico |
| `POSTA_LOG` | `debug` per un registro più dettagliato | normale |

Fino alla 1.34 questi nomi, i loro valori e i comandi qui sotto erano in italiano (`POSTA_INDIRIZZO`, `primo`, `posta copia`…). Funzionano ancora, quindi su un server già installato non c'è niente da cambiare; se ci sono tutti e due, vale il nome vecchio.

`posta reset <utente>` crea una nuova password e toglie secondo fattore e passkey a chi resta chiuso fuori;
`posta copy <file>` copia il database, `posta verify <file>` controlla una copia, `posta restore <file>` la rimette.

## Più persone sullo stesso server

La registrazione resta chiusa: si entra su invito. Chi gestisce il server fa tutto da Impostazioni → Utenti, su ogni dispositivo.

- **Proprietario e gestori**: il primo utente è il proprietario, che può scegliere dei gestori e cedere il server a un altro. I gestori invitano, ridanno l'accesso, mettono limiti ed eliminano utenti, ma non toccano gli altri gestori né il proprietario.
- **Limiti**: quante caselle, quanti messaggi al giorno (uno per ogni destinatario) e quanto spazio sul disco del server, per tutti o per una persona sola. All'inizio 5 caselle, 200 messaggi e 50 MB; nessuno per il proprietario.
- **Invitare**: «Invita qualcuno» crea un collegamento che vale una volta sola, per 7 giorni. Chi lo apre sceglie nome utente e password; nell'app per Android
  il collegamento si incolla al posto dell'indirizzo del server. Un invito non ancora usato si può togliere.
- **Password persa**: «Ha perso la password» crea un collegamento che vale 24 ore. L'utente riceve un avviso sui dispositivi ancora collegati, e finché non lo
  usa non cambia nulla; poi la vecchia password, la verifica in due passaggi, le passkey, i dispositivi e gli assistenti di prima non valgono più.
- **Eliminare un utente**: spariscono dal server le sue caselle, i contatti, le regole e i messaggi non ancora spediti. La posta resta nelle sue caselle.
- **Che cosa vede chi gestisce**: nome utente, ultimo uso, quante caselle e se ha la verifica in due passaggi. Mai posta, indirizzi o calendari. Questo vale per
  l'interfaccia: chi controlla la macchina ha sia i dati sia la chiave, e può anche crearsi un modo per entrare nell'utente di un altro. Conviene invitare chi si fida.

Il segreto del collegamento sta dopo il `#`, quindi non arriva nei registri del proxy, e il database ne conserva solo l'impronta. Per creare un rientro o eliminare un utente serve la password di chi gestisce.

## Sapere se un messaggio è stato aperto

Di serie è spento. Si accende per un solo messaggio con l'occhio a sinistra nella barra in fondo, scegliendo se avvisare o no il destinatario con una riga, oppure facendoselo chiedere a ogni invio, da Impostazioni →
Scrittura. In Inviati l'occhio aperto dice che il messaggio è stato aperto, quello barrato che non risulta; dentro il messaggio c'è quando e quante volte.

**Come funziona.** Il messaggio porta un'immagine invisibile di 1×1 (un "tracking pixel") con un indirizzo casuale tutto suo sul proprio
server, `https://posta.example.com/i/….gif`. Quando il programma del destinatario mostra le immagini la chiede al server, e Posta segna l'ora.
Conserva solo quando e quante volte, per un anno al massimo: niente indirizzo di rete e niente programma. Il proxy può comunque scriverli nel suo registro.

**Chiedere prima.** Nell'Unione Europea di regola serve il consenso del destinatario *prima* di mandargli un'immagine del genere; avvisarlo
non basta. Le [linee guida europee](https://www.edpb.europa.eu/system/files/2024-10/edpb_guidelines_202302_technical_scope_art_53_eprivacydirective_v2_en_0.pdf)
citano proprio i tracking pixel nelle mail, e così il [Garante italiano](https://www.garanteprivacy.it/temi/tracking-pixel); in Germania la regola è il
[§ 25 TDDDG](https://www.gesetze-im-internet.de/ttdsg/__25.html). Un'eccezione chiara per i privati non l'abbiamo trovata. Non è un parere legale:
chi usa la funzione ne risponde.

**Che cosa non può dire.** È un indizio, non una prova:

- chi blocca le immagini non risulta, anche se ha letto;
- Posta stima i download automatici in base a tempo, rete, programma e apertura di un link invisibile (.htm) attorno all’immagine. Anche una lettura rapida può essere scambiata per un automatismo;
- l'immagine è una per messaggio: con più destinatari si sa che qualcuno ha aperto, non chi;
- rileggere la propria copia in Posta non conta, in un altro programma (Gmail, Spark…) sì;
- Posta blocca queste immagini per chi la usa: un messaggio letto in una casella dello stesso server non risulta mai aperto.

**Il proxy.** `/i/*` deve essere raggiungibile da ovunque. Se il proxy lascia entrare solo alcuni paesi serve un'eccezione per quel percorso:
Gmail e altri scaricano le immagini dai loro server, che spesso stanno altrove. Lì non c'è altro, e un indirizzo inventato riceve la stessa
immagine vuota. In Caddy, dentro il filtro che lascia fuori gli altri:

    not path_regexp ^/i/[A-Za-z0-9_-]{22}\.(gif|htm)$

**Correttezza.** Il destinatario non vede l'immagine ma può scoprirla. Per la posta di lavoro la legge può chiedere di dirglielo o di avere
prima il suo consenso (nell'Unione europea, per esempio): nel dubbio, lasciarlo spento.

## Assistenti (MCP)

L'indirizzo è `https://…/mcp`; la chiave si crea in Impostazioni, Assistenti, e si manda come `Authorization: Bearer posta_…`.
Per usarlo da claude.ai il proxy deve lasciar entrare [gli indirizzi di Anthropic](https://platform.claude.com/docs/en/api/ip-addresses),
solo su quel percorso. Da Claude Code:

    claude mcp add --transport http posta https://…/mcp --header "Authorization: Bearer posta_…"

**Aiuto per scrivere**: il tasto "AI" di un messaggio che si sta scrivendo prepara una risposta o riformula il testo. In Posta non c'è nessun servizio di AI né chiave:
la richiesta aspetta sul server, si apre Claude con la domanda pronta e l'assistente collegato lascia il testo via MCP. Lo si legge, poi si usa o no.
Alla chiave serve il permesso "Preparare bozze"; un assistente collegato prima della 1.29 va ricollegato per vedere gli strumenti nuovi.

## App per Windows, Linux e Android

Tengono un collegamento aperto per gli avvisi: niente Google o Microsoft in mezzo. Sono native, in Rust con Slint per Windows e Linux
e in Kotlin per Android: hanno schermate loro e prendono dal server solo i dati. Un certificato fatto in casa si accetta solo dopo averne confrontato l'impronta.

- **Linux**: [si scarica](https://github.com/andrea1999-wq/posta-windows/releases/latest) il pacchetto `.deb`, `.rpm` o Arch, oppure l'AppImage per gli altri (Ubuntu 22.04, Debian 12 o più recenti).
- **Windows**: [si scarica l'installer](https://github.com/andrea1999-wq/posta-windows/releases/latest). La firma è fatta in casa, quindi SmartScreen avvisa alla prima apertura.
- **Android**: [si scarica l'APK](https://github.com/andrea1999-wq/posta-android/releases/latest) e si permette al browser di installare app.

All'avvio chiedono l'indirizzo del proprio server: dentro non hanno indirizzi, account né chiavi. Quelle per Windows e Linux poi si aggiornano da sole
da quelle pagine. Così fa anche quella per Android: da Android 12 installa da sola le versioni nuove, con il Wi-Fi e mentre non la usi (la prima volta Android può chiedere conferma; si può spegnere). Sulle versioni precedenti chiede prima. Tenendo premuto "Cerca aggiornamenti"
nelle impostazioni si sceglie un'altra repo, anche privata. Tutte installano solo ciò che è firmato con la chiave di questo progetto.

Senza app si può comunque installare Posta dal browser ("Aggiungi a schermata Home"), notifiche comprese.

**iPhone e iPad**: non c'è un'app nell'App Store, la versione web è fatta anche per loro. Apri Posta in Safari, tocca Condividi e poi "Aggiungi alla schermata Home", e da lì attiva le notifiche nelle impostazioni (da iOS 16.4; Apple non le permette a una pagina aperta in Safari). Si apre a tutto schermo; su iPad l'elenco e il messaggio stanno affiancati, e gli allegati si salvano con il foglio di iOS.

## Sviluppo

`server/` è il server in Rust, `webui/` l'interfaccia, `docs/api` tutte le chiamate dell'API; ogni cartella ha il suo README.
`cargo test` prova le parti del server, `npm run test:e2e` il programma intero contro un server di posta finto
(variabili `POSTA_BIN`, `JAVA`, `GREENMAIL_JAR`; `RADICALE` per i calendari), attacchi compresi (`attacks.test.ts`).

I testi nel codice sono in italiano e fanno da chiave per le traduzioni, in `server/src/base/i18n.json`
e `webui/web/src/core/i18n`; se ne manca una, le prove non passano.

## Licenza

AGPL-3.0: si può usare, modificare e ridistribuire, anche a scopo commerciale, con la stessa licenza. Chi offre ad altri una
versione modificata, anche solo in rete, deve offrirne anche il codice.

Deriva da [Ratatoskr](https://github.com/magnuspihl/Ratatoskr): l'interfaccia ne è un adattamento, il server è stato riscritto.
Le firme con foto e modelli, i promemoria del calendario, la documentazione delle API, le prove su GitHub, le immagini dei mittenti in PNG e la ricerca su DuckDuckGo, l’antivirus integrato, gli avvisi sugli allegati, il riconoscimento delle aperture automatiche, i miglioramenti a iscrizioni e lettura, le categorie, il menu di ogni messaggio, i filtri e le ultime ricerche, parte del controllo antitruffa, la dimensione dell’interfaccia, i riquadri colorati delle caselle, l’ingrandimento del messaggio e l’avviso di aggiornamento su Android e l'app nativa per Windows e Linux vengono dal lavoro di [vinciraia99](https://github.com/vinciraia99), che mantiene [una propria versione](https://github.com/vinciraia99/posta-webui).
