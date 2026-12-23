#!/bin/bash
# Antivirus per il pulsante "Controlla". Si esegue come root dentro al contenitore, che deve avere circa 2,5 GB di RAM:
# l'elenco dei virus sta tutto in memoria. Si può rilanciare. Per toglierlo: apt-get purge 'clamav*' e via
# POSTA_ANTIVIRUS da /etc/posta/ambiente.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive LC_ALL=C
apt-get update -q >/dev/null; apt-get -y -q install --no-install-recommends clamav-daemon clamav-freshclam >/dev/null; apt-get clean
C=/etc/clamav/clamd.conf
metti() { sed -i "/^$1 /d" "$C"; echo "$1 $2" >> "$C"; }
# Un messaggio può arrivare a 50 MB. Ciò che non si riesce a guardare va detto, non taciuto.
metti StreamMaxLength 60M; metti MaxFileSize 60M; metti MaxScanSize 200M; metti MaxScanTime 45000
metti AlertExceedsMax yes; metti AlertEncrypted yes; metti AlertOLE2Macros yes; metti DetectPUA no
# Durante l'aggiornamento dell'elenco non se ne tengono due copie in memoria. Il registro lo tiene systemd.
metti ConcurrentDatabaseReload no; metti MaxThreads 2; sed -i '/^LogFile /d;/^LogSyslog /d' "$C"
mkdir -p /etc/systemd/system/clamav-daemon.{service,socket}.d
# Legge file scritti da sconosciuti: niente rete, niente privilegi, scrive solo nelle sue cartelle.
cat > /etc/systemd/system/clamav-daemon.service.d/posta.conf <<'F'
[Service]
# Il pacchetto prepara la cartella da root: qui il socket lo apre systemd e non serve.
ExecStartPre=
User=clamav
Group=clamav
MemoryMax=1900M
TasksMax=50
PrivateNetwork=yes
NoNewPrivileges=yes
CapabilityBoundingSet=
ProtectSystem=strict
ReadWritePaths=/run/clamav
InaccessiblePaths=-/var/lib/posta -/etc/posta
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectControlGroups=yes
RestrictAddressFamilies=AF_UNIX
RestrictNamespaces=yes
RestrictSUIDSGID=yes
LockPersonality=yes
SystemCallArchitectures=native
Restart=on-failure
RestartSec=30
F
# Solo Posta può chiedere un controllo.
printf '[Socket]\nSocketUser=clamav\nSocketGroup=posta\nSocketMode=0660\n' > /etc/systemd/system/clamav-daemon.socket.d/posta.conf
systemctl daemon-reload
systemctl stop clamav-daemon.service clamav-daemon.socket clamav-freshclam
[ -e /var/lib/clamav/main.cvd ] || [ -e /var/lib/clamav/main.cld ] || freshclam --quiet
systemctl enable -q clamav-freshclam clamav-daemon.socket clamav-daemon.service; systemctl start clamav-freshclam clamav-daemon.socket clamav-daemon.service
grep -q '^POSTA_ANTIVIRUS=' /etc/posta/ambiente || echo 'POSTA_ANTIVIRUS=/run/clamav/clamd.ctl' >> /etc/posta/ambiente
systemctl try-restart posta
for _ in $(seq 60); do r=$(runuser -u posta -- python3 - 2>/dev/null <<'P' || true
import socket
s=socket.socket(socket.AF_UNIX); s.settimeout(20); s.connect('/run/clamav/clamd.ctl'); s.sendall(b'zINSTREAM\0')
# Il file di prova degli antivirus (EICAR), scritto a pezzi perché questo script non sembri infetto.
d=b'X5O!P%@AP[4\\PZX54(P^)7CC)7}$'+b'EICAR-STANDARD-ANTIVIRUS-TEST-FILE!$H+H*'
s.sendall(len(d).to_bytes(4,'big')+d+bytes(4)); print(s.recv(200).decode().strip('\0'))
P
); case $r in *FOUND*) echo "Antivirus pronto: $r"; exit 0;; esac; sleep 2; done
echo "L'antivirus non risponde: journalctl -u clamav-daemon"; exit 1
