#!/bin/bash
# Inside the container: installs the new version and, if it doesn't answer, puts the previous program and data back.
# The new one starts on trial: it doesn't send or accept requests until confirmed, so going back neither
# resends messages already sent nor loses those written meanwhile.
# The previous copy stays in /opt/posta.prima and /var/lib/posta.prima until the next update.
set -euo pipefail
umask 077
PACKAGE=/root/posta-nuova.tgz FRESH=/opt/posta.nuova
trap 'rm -rf "$FRESH" "$PACKAGE" /root/posta-dentro.sh' EXIT
rm -rf "$FRESH"; mkdir -m 755 "$FRESH"
tar -xzf "$PACKAGE" -C "$FRESH" --no-same-owner --no-same-permissions
[ -z "$(find "$FRESH" ! -type f ! -type d)" ]; [ -f "$FRESH/posta" ]; [ -f "$FRESH/web/index.html" ]
chown -R root:root "$FRESH"; chmod -R u=rwX,go=rX "$FRESH"; chmod 755 "$FRESH/posta"
answers() { for _ in $(seq 40); do curl -sf -m 3 -o /dev/null http://127.0.0.1:8080/healthz && return 0; sleep 1; done; return 1; }
confirmed=
go_back() {
  systemctl stop posta || true
  rm -rf /opt/posta /var/lib/posta/*
  cp -a /opt/posta.prima /opt/posta; cp -a /var/lib/posta.prima/. /var/lib/posta/
  # It has already worked: what was due to leave may have left, and whoever writes must know.
  [ -z "$confirmed" ] || : > /var/lib/posta/tornata-indietro
  systemctl reset-failed posta || true; systemctl start posta; answers && echo "tornata la versione di prima" || echo "ATTENZIONE: anche la versione di prima non risponde"
}
trap 'systemctl start posta; exit 1' ERR
systemctl stop posta
rm -rf /opt/posta.prima /var/lib/posta.prima
cp -a /opt/posta /opt/posta.prima; cp -a /var/lib/posta /var/lib/posta.prima
trap 'go_back; rm -rf "$FRESH" "$PACKAGE" /root/posta-dentro.sh; exit 1' ERR
rm -rf /opt/posta; mv "$FRESH" /opt/posta
: > /var/lib/posta/in-prova
systemctl start posta
answers
sleep 5; systemctl is-active -q posta; answers
confirmed=1; rm -f /var/lib/posta/in-prova
sleep 5; systemctl is-active -q posta; answers
trap - ERR
echo "in funzione la $1"
