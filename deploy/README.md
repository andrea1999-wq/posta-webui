# Deployment

**English** · [Italiano](#installazione-e-aggiornamento)

For Docker nothing here is needed: see [Installation](../README.md#installation). These files are for everything else.

| Here | What it is |
|---|---|
| `proxy/Caddyfile` | example of the HTTPS proxy in front of Posta |
| `proxy/crowdsec-posta-bf.yaml` | CrowdSec scenario: blocks at the proxy whoever keeps getting passwords wrong |
| `package.sh` | builds program and interface into `dist/pacchetto`, without Docker |
| `lxc/create.sh` | creates a Debian container on Proxmox, reachable only by the proxy |
| `lxc/inside.sh`, `nginx.conf`, `posta.service` | what `create.sh` installs in the container |
| `lxc/antivirus.sh` | adds the antivirus for the "Check" button |
| `lxc/test.sh` | tests the installation with fake data, inside the container |
| `update/inside.sh` | updates; if the new version doesn't answer, the previous one comes back with its data |
| `switch.sh` | moves an installation with Docker between this server and vinciraia99’s, with a copy to go back |

Each script explains its usage at the top.

---

# Installazione e aggiornamento

[English](#deployment) · **Italiano**

Con Docker qui non serve niente: vedi [Installazione](../README.md#installazione). Questi file sono per tutto il resto.

| Qui | Che cos'è |
|---|---|
| `proxy/Caddyfile` | esempio del proxy HTTPS davanti a Posta |
| `proxy/crowdsec-posta-bf.yaml` | scenario per CrowdSec: blocca sul proxy chi continua a sbagliare password |
| `package.sh` | prepara programma e interfaccia in `dist/pacchetto`, senza Docker |
| `lxc/create.sh` | crea su Proxmox un contenitore Debian raggiungibile solo dal proxy |
| `lxc/inside.sh`, `nginx.conf`, `posta.service` | ciò che `create.sh` installa nel contenitore |
| `lxc/antivirus.sh` | aggiunge l'antivirus del pulsante "Controlla" |
| `lxc/test.sh` | prova l'installazione con dati finti, dentro al contenitore |
| `update/inside.sh` | aggiorna; se la versione nuova non risponde torna quella di prima con i suoi dati |
| `switch.sh` | passa un'installazione con Docker da questo server a quello di vinciraia99 e viceversa, con una copia per tornare indietro |

Ogni script spiega in cima come si usa.
