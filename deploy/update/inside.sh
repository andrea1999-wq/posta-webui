#!/bin/bash
# Inside the container: installs the new version and, if it doesn't answer, puts the previous program and data back.
# The new one starts on trial: it doesn't send or accept requests until confirmed, so going back neither
# resends messages already sent nor loses those written meanwhile.
# The previous copy stays in /opt/posta.prima and /var/lib/posta.prima until the next update.
set -euo pipefail
umask 077
P=/root/posta-nuova.tgz N=/opt/posta.nuova
trap 'rm -rf "$N" "$P" /root/posta-dentro.sh' EXIT
rm -rf "$N"; mkdir -m 755 "$N"
tar -xzf "$P" -C "$N" --no-same-owner --no-same-permissions
[ -z "$(find "$N" ! -type f ! -type d)" ]; [ -f "$N/posta" ]; [ -f "$N/web/index.html" ]
chown -R root:root "$N"; chmod -R u=rwX,go=rX "$N"; chmod 755 "$N/posta"
viva() { for _ in $(seq 40); do curl -sf -m 3 -o /dev/null http://127.0.0.1:8080/healthz && return 0; sleep 1; done; return 1; }
confermata=
indietro() {
  systemctl stop posta || true
  rm -rf /opt/posta /var/lib/posta/*
  cp -a /opt/posta.prima /opt/posta; cp -a /var/lib/posta.prima/. /var/lib/posta/
  # It has already worked: what was due to leave may have left, and whoever writes must know.
  [ -z "$confermata" ] || : > /var/lib/posta/tornata-indietro
  systemctl reset-failed posta || true; systemctl start posta; viva && echo "tornata la versione di prima" || echo "ATTENZIONE: anche la versione di prima non risponde"
}
trap 'systemctl start posta; exit 1' ERR
systemctl stop posta
rm -rf /opt/posta.prima /var/lib/posta.prima
cp -a /opt/posta /opt/posta.prima; cp -a /var/lib/posta /var/lib/posta.prima
trap 'indietro; rm -rf "$N" "$P" /root/posta-dentro.sh; exit 1' ERR
rm -rf /opt/posta; mv "$N" /opt/posta
: > /var/lib/posta/in-prova
systemctl start posta
viva
sleep 5; systemctl is-active -q posta; viva
confermata=1; rm -f /var/lib/posta/in-prova
sleep 5; systemctl is-active -q posta; viva
trap - ERR
echo "in funzione la $1"
