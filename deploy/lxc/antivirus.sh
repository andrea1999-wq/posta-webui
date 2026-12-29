#!/bin/bash
# Antivirus for the "Check" button. Run as root inside the container, which must have about 2.5 GB of RAM:
# the whole virus list stays in memory. Can be run again. To remove it: apt-get purge 'clamav*' and delete
# POSTA_ANTIVIRUS from /etc/posta/ambiente.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive LC_ALL=C
apt-get update -q >/dev/null; apt-get -y -q install --no-install-recommends clamav-daemon clamav-freshclam >/dev/null; apt-get clean
C=/etc/clamav/clamd.conf
metti() { sed -i "/^$1 /d" "$C"; echo "$1 $2" >> "$C"; }
# A message can be up to 50 MB. What can't be inspected must be reported, not kept quiet.
metti StreamMaxLength 60M; metti MaxFileSize 60M; metti MaxScanSize 200M; metti MaxScanTime 45000
metti AlertExceedsMax yes; metti AlertEncrypted yes; metti AlertOLE2Macros yes; metti DetectPUA no
# While the list updates, don't keep two copies in memory. systemd keeps the log.
metti ConcurrentDatabaseReload no; metti MaxThreads 2; sed -i '/^LogFile /d;/^LogSyslog /d' "$C"
mkdir -p /etc/systemd/system/clamav-daemon.{service,socket}.d
# It reads files written by strangers: no network, no privileges, writes only in its own folders.
cat > /etc/systemd/system/clamav-daemon.service.d/posta.conf <<'F'
[Service]
# The package prepares the folder as root: here systemd opens the socket, so it isn't needed.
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
# Only Posta can ask for a check.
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
# The antivirus test file (EICAR), written in pieces so this script doesn't look infected.
d=b'X5O!P%@AP[4\\PZX54(P^)7CC)7}$'+b'EICAR-STANDARD-ANTIVIRUS-TEST-FILE!$H+H*'
s.sendall(len(d).to_bytes(4,'big')+d+bytes(4)); print(s.recv(200).decode().strip('\0'))
P
); case $r in *FOUND*) echo "Antivirus pronto: $r"; exit 0;; esac; sleep 2; done
echo "L'antivirus non risponde: journalctl -u clamav-daemon"; exit 1
