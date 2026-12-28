# Setting up Posta, step by step

**English** · [Italiano](#installare-posta-passo-per-passo)

From an empty server to your first mailbox, with Docker. In the commands and files replace `posta.example.com` with your own address.

1. [What you need](#1-what-you-need)
2. [Download and settings](#2-download-and-settings)
3. [Start](#3-start)
4. [HTTPS](#4-https)
5. [First user](#5-first-user)
6. [Add your mailboxes](#6-add-your-mailboxes)
7. [Backups](#7-backups)
8. [Updating](#8-updating)
9. [If something doesn't work](#9-if-something-doesnt-work)

## 1. What you need

- A Linux server, x86_64 (ARM has never been tested), with [Docker](https://docs.docker.com/engine/install/) and `git`. Posta runs in 384 MB of RAM.
  Building it takes a few GB: if your server is small, see [below](#small-server).
- An address, such as `posta.example.com`, whose DNS points to the server.
- Ports 80 and 443 open towards the server, for HTTPS.

Posta is not a mail server: your mailboxes stay where they are.

## 2. Download and settings

```sh
git clone https://github.com/vinciraia99/posta-webui posta
cd posta
cp .env.example .env
nano .env
```

In `.env` write your address, with `https://`:

```
POSTA_INDIRIZZO=https://posta.example.com
```

Now create the data folder and the key that encrypts the passwords of your mailboxes. **Do this only once**: with another key
the saved passwords can't be read any more.

```sh
mkdir -p dati segreti
head -c 48 /dev/urandom | base64 > segreti/chiave
sudo chown -R 10001:10001 dati segreti
sudo chmod 700 dati segreti
sudo chmod 400 segreti/chiave
```

**Copy the key somewhere safe right away**, for example into a password manager:

```sh
sudo cat segreti/chiave
```

## 3. Start

```sh
sudo docker compose up -d --build
curl http://127.0.0.1:8090/healthz
```

The first time takes several minutes. When it's ready, the second command answers `{"ok":true}`.

### Small server

Build on another x86_64 computer with Docker, then move the image:

```sh
# on the computer, in a copy of the repo
echo 'POSTA_INDIRIZZO=https://posta.example.com' > .env
docker compose build
docker save $(docker compose config --images) | gzip > posta.tgz
scp posta.tgz user@server:

# on the server, in the posta folder
sudo docker load < ~/posta.tgz
sudo docker compose up -d
```

## 4. HTTPS

Posta only answers on the server itself, on port 8090. A proxy in front of it handles HTTPS. Use **one** of these two.

### Caddy (the simplest)

[Install it](https://caddyserver.com/docs/install), then put this in `/etc/caddy/Caddyfile`. It gets the certificate by itself.

```
posta.example.com {
    reverse_proxy 127.0.0.1:8090
}
```

```sh
sudo systemctl reload caddy
```

### nginx

For those who already use it. You need a certificate, for example from [certbot](https://certbot.eff.org/).

```nginx
map $http_upgrade $posta_upgrade { default upgrade; '' ''; }

server {
    listen 443 ssl;
    server_name posta.example.com;
    ssl_certificate     /etc/letsencrypt/live/posta.example.com/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/posta.example.com/privkey.pem;

    client_max_body_size 60m;

    location / {
        proxy_pass http://127.0.0.1:8090;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $remote_addr;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection $posta_upgrade;
        proxy_buffering off;
        proxy_request_buffering off;
        proxy_read_timeout 1h;
        proxy_send_timeout 1h;
    }
}
```

```sh
sudo nginx -t && sudo systemctl reload nginx
```

## 5. First user

Read the start code in the log:

```sh
sudo docker compose logs posta | grep 'codice di avvio'
```

Open `https://posta.example.com`, sign up and enter the code. From then on nobody else can sign up.
Then turn on two-step verification or a passkey, in Settings, Security.

**To add another person**: in Settings, Users, press "Invite someone" and send them the link. It works once, for 7 days; registration stays closed.
From the same page you can make someone a manager, hand the server over, set limits, or let back in whoever lost their password.

## 6. Add your mailboxes

From the page, with address and password. Gmail, iCloud, Yahoo and others don't accept the usual password: create an "app password"
on their site and use that.

If you want the "Continue with Google" and "Continue with Microsoft" buttons, follow
[this part of the README](README.md#google-and-microsoft-sign-in-optional).

## 7. Backups

You need two things, **kept in two different places**: a copy of the database and the key from step 2. Whoever has both can read everything.

```sh
sudo docker compose exec posta /posta copia /dati/copy-1.db
sudo docker compose exec posta /posta verifica /dati/copy-1.db
```

The first command makes the copy while Posta is running, the second checks that it opens. You find it in `dati/copy-1.db`: take it off the server.
Use a new name each time, because existing files are not overwritten.

**To restore**, put the copy in `dati` and the same key in `segreti/chiave`, with the permissions of step 2. Then:

```sh
sudo docker compose stop
sudo docker compose run --rm posta ripristina /dati/copy-1.db
sudo docker compose up -d
```

## 8. Updating

Make a [backup](#7-backups) first, then:

```sh
git pull
sudo docker compose up -d --build
```

On a small server build the image elsewhere again, as in step 3, and run `git pull` on the server too before starting.

## 9. If something doesn't work

Start from the log: `sudo docker compose logs --tail 50 posta`

| What you see | What to do |
|---|---|
| `POSTA_INDIRIZZO deve essere https` | the address in `.env` must start with `https://` |
| `POSTA_CHIAVE … almeno 32 caratteri` | `segreti/chiave` is empty: create it as in step 2 |
| `POSTA_CHIAVE_FILE: … denied` | the permissions are wrong: repeat the `chown` and `chmod` of step 2 |
| `POSTA_CHIAVE_FILE: … directory` | Posta was started before creating the key and Docker made a folder: `sudo docker compose down`, `sudo rmdir segreti/chiave`, then step 2 |
| the browser says 502 | Posta isn't running, or the proxy doesn't point to `127.0.0.1:8090` |
| new mail only shows after reloading | the proxy doesn't forward WebSockets: compare it with step 4 |
| the start code isn't there | there is already a user, or `POSTA_REGISTRAZIONE` is not `primo` |
| a mail server on your own network is refused | write `POSTA_HOST_INTERNI=1` in `.env` and run `sudo docker compose up -d` |
| you can't sign in any more | `sudo docker compose exec posta /posta reimposta USERNAME` prints a new password and removes two-step verification and passkeys |

All the settings are [in the README](README.md#settings). For Proxmox without Docker see [`deploy/`](deploy/README.md).

---

# Installare Posta, passo per passo

[English](#setting-up-posta-step-by-step) · **Italiano**

Da un server vuoto alla prima casella, con Docker. Nei comandi e nei file metti il tuo indirizzo al posto di `posta.example.com`.

1. [Cosa serve](#1-cosa-serve)
2. [Scaricare e impostare](#2-scaricare-e-impostare)
3. [Avviare](#3-avviare)
4. [HTTPS](#4-https-1)
5. [Primo utente](#5-primo-utente)
6. [Aggiungere le caselle](#6-aggiungere-le-caselle)
7. [Copie di sicurezza](#7-copie-di-sicurezza)
8. [Aggiornare](#8-aggiornare)
9. [Se qualcosa non va](#9-se-qualcosa-non-va)

## 1. Cosa serve

- Un server Linux x86_64 (su ARM non è mai stato provato), con [Docker](https://docs.docker.com/engine/install/) e `git`. A Posta bastano 384 MB di RAM.
  Per compilarla servono alcuni GB: se il server è piccolo, vedi [più sotto](#server-piccolo).
- Un indirizzo, per esempio `posta.example.com`, con il DNS che punta al server.
- Le porte 80 e 443 aperte verso il server, per HTTPS.

Posta non è un server di posta: le caselle restano dove sono.

## 2. Scaricare e impostare

```sh
git clone https://github.com/vinciraia99/posta-webui posta
cd posta
cp .env.example .env
nano .env
```

In `.env` scrivi il tuo indirizzo, con `https://`:

```
POSTA_INDIRIZZO=https://posta.example.com
```

Ora crea la cartella dei dati e la chiave che cifra le password delle caselle. **Si fa una volta sola**: con un'altra chiave le password
salvate non si leggono più.

```sh
mkdir -p dati segreti
head -c 48 /dev/urandom | base64 > segreti/chiave
sudo chown -R 10001:10001 dati segreti
sudo chmod 700 dati segreti
sudo chmod 400 segreti/chiave
```

**Copia subito la chiave in un posto sicuro**, per esempio in un gestore di password:

```sh
sudo cat segreti/chiave
```

## 3. Avviare

```sh
sudo docker compose up -d --build
curl http://127.0.0.1:8090/healthz
```

La prima volta ci vogliono parecchi minuti. Quando è pronta, il secondo comando risponde `{"ok":true}`.

### Server piccolo

Compila su un altro computer x86_64 con Docker, poi sposta l'immagine:

```sh
# sul computer, in una copia della repo
echo 'POSTA_INDIRIZZO=https://posta.example.com' > .env
docker compose build
docker save $(docker compose config --images) | gzip > posta.tgz
scp posta.tgz utente@server:

# sul server, nella cartella posta
sudo docker load < ~/posta.tgz
sudo docker compose up -d
```

## 4. HTTPS

Posta risponde solo dentro al server, sulla porta 8090. Davanti ci va un proxy che si occupa di HTTPS. Usa **uno** di questi due.

### Caddy (il più semplice)

[Installalo](https://caddyserver.com/docs/install), poi metti questo in `/etc/caddy/Caddyfile`. Il certificato lo chiede da solo.

```
posta.example.com {
    reverse_proxy 127.0.0.1:8090
}
```

```sh
sudo systemctl reload caddy
```

### nginx, se lo usi già

Serve un certificato, per esempio con [certbot](https://certbot.eff.org/).

```nginx
map $http_upgrade $posta_upgrade { default upgrade; '' ''; }

server {
    listen 443 ssl;
    server_name posta.example.com;
    ssl_certificate     /etc/letsencrypt/live/posta.example.com/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/posta.example.com/privkey.pem;

    client_max_body_size 60m;

    location / {
        proxy_pass http://127.0.0.1:8090;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $remote_addr;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection $posta_upgrade;
        proxy_buffering off;
        proxy_request_buffering off;
        proxy_read_timeout 1h;
        proxy_send_timeout 1h;
    }
}
```

```sh
sudo nginx -t && sudo systemctl reload nginx
```

## 5. Primo utente

Leggi il codice di avvio nel registro:

```sh
sudo docker compose logs posta | grep 'codice di avvio'
```

Apri `https://posta.example.com`, registrati e scrivi il codice. Da quel momento nessun altro può registrarsi.
Poi attiva la verifica in due passaggi o una passkey, in Impostazioni, Sicurezza.

**Per aggiungere un'altra persona**: in Impostazioni, Utenti, premi "Invita qualcuno" e mandale il collegamento. Vale una volta sola, per 7 giorni; la registrazione resta chiusa.
Dalla stessa pagina puoi nominare un gestore, cedere il server, mettere limiti e far rientrare chi ha perso la password.

## 6. Aggiungere le caselle

Dalla pagina, con indirizzo e password. Gmail, iCloud, Yahoo e altri non accettano la password di sempre: crea una "password per le app"
sul loro sito e usa quella.

Se vuoi i pulsanti "Continua con Google" e "Continua con Microsoft", segui
[questa parte del README](README.md#accesso-con-google-e-microsoft-facoltativo).

## 7. Copie di sicurezza

Servono due cose, **tenute in due posti diversi**: una copia del database e la chiave del passo 2. Chi le ha entrambe può leggere tutto.

```sh
sudo docker compose exec posta /posta copia /dati/copia-1.db
sudo docker compose exec posta /posta verifica /dati/copia-1.db
```

Il primo comando fa la copia mentre Posta è accesa, il secondo controlla che si apra. La trovi in `dati/copia-1.db`: portala fuori dal server.
Usa ogni volta un nome nuovo, perché i file che ci sono già non vengono sovrascritti.

**Per ripristinare**, metti la copia in `dati` e la stessa chiave in `segreti/chiave`, con i permessi del passo 2. Poi:

```sh
sudo docker compose stop
sudo docker compose run --rm posta ripristina /dati/copia-1.db
sudo docker compose up -d
```

## 8. Aggiornare

Prima fai una [copia](#7-copie-di-sicurezza), poi:

```sh
git pull
sudo docker compose up -d --build
```

Su un server piccolo ricompila l'immagine altrove, come al passo 3, e prima di avviare dai `git pull` anche sul server.

## 9. Se qualcosa non va

Parti dal registro: `sudo docker compose logs --tail 50 posta`

| Cosa vedi | Cosa fare |
|---|---|
| `POSTA_INDIRIZZO deve essere https` | l'indirizzo in `.env` deve cominciare con `https://` |
| `POSTA_CHIAVE … almeno 32 caratteri` | `segreti/chiave` è vuoto: crealo come al passo 2 |
| `POSTA_CHIAVE_FILE: … denied` | i permessi sono sbagliati: ripeti `chown` e `chmod` del passo 2 |
| `POSTA_CHIAVE_FILE: … directory` | Posta è partita prima di creare la chiave e Docker ha fatto una cartella: `sudo docker compose down`, `sudo rmdir segreti/chiave`, poi il passo 2 |
| il browser dice 502 | Posta è spenta, o il proxy non punta a `127.0.0.1:8090` |
| la posta nuova si vede solo ricaricando | il proxy non fa passare i WebSocket: confrontalo col passo 4 |
| il codice di avvio non c'è | c'è già un utente, o `POSTA_REGISTRAZIONE` non è `primo` |
| un server di posta della tua rete viene rifiutato | scrivi `POSTA_HOST_INTERNI=1` in `.env` e dai `sudo docker compose up -d` |
| non riesci più a entrare | `sudo docker compose exec posta /posta reimposta NOMEUTENTE` scrive una password nuova e toglie verifica in due passaggi e passkey |

Tutte le impostazioni sono [nel README](README.md#impostazioni). Per Proxmox senza Docker vedi [`deploy/`](deploy/README.md).
