#!/bin/bash
# Dentro al contenitore: mette la versione nuova e, se non risponde, rimette programma e dati di prima.
# La copia di prima resta in /opt/posta.prima e /var/lib/posta.prima fino all'aggiornamento seguente.
set -euo pipefail
umask 077
P=/root/posta-nuova.tgz N=/opt/posta.nuova
trap 'rm -rf "$N" "$P" /root/posta-dentro.sh' EXIT
rm -rf "$N"; mkdir -m 755 "$N"
tar -xzf "$P" -C "$N" --no-same-owner --no-same-permissions
[ -z "$(find "$N" ! -type f ! -type d)" ]; [ -f "$N/posta" ]; [ -f "$N/web/index.html" ]
chown -R root:root "$N"; chmod -R u=rwX,go=rX "$N"; chmod 755 "$N/posta"
viva() { for _ in $(seq 40); do curl -sf -m 3 -o /dev/null http://127.0.0.1:8080/healthz && return 0; sleep 1; done; return 1; }
indietro() {
  systemctl stop posta || true
  rm -rf /opt/posta /var/lib/posta/*
  cp -a /opt/posta.prima /opt/posta; cp -a /var/lib/posta.prima/. /var/lib/posta/
  systemctl reset-failed posta || true; systemctl start posta; viva && echo "tornata la versione di prima" || echo "ATTENZIONE: anche la versione di prima non risponde"
}
trap 'systemctl start posta; exit 1' ERR
systemctl stop posta
rm -rf /opt/posta.prima /var/lib/posta.prima
cp -a /opt/posta /opt/posta.prima; cp -a /var/lib/posta /var/lib/posta.prima
trap 'indietro; rm -rf "$N" "$P" /root/posta-dentro.sh; exit 1' ERR
rm -rf /opt/posta; mv "$N" /opt/posta
systemctl start posta
viva
sleep 5; systemctl is-active -q posta; viva
trap - ERR
echo "in funzione la $1"
