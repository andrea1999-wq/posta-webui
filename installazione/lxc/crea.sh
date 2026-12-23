#!/bin/bash
# Crea su Proxmox un contenitore Debian 13 con Posta, isolato dal resto della rete: lo raggiunge solo il proxy HTTPS.
# Prima: installazione/pacchetto.sh, poi si copiano sull'host in una sola cartella dist/pacchetto/* e installazione/lxc/*.
# 512 MB bastano senza antivirus; con antivirus.sh ne servono 2560.
#
# Uso: ID=200 IP=10.0.0.15/24 GATEWAY=10.0.0.1 PROXY=10.0.0.10 DOMINIO=posta.example.com bash crea.sh
# Facoltativi: PONTE=vmbr0 DISCO=local-lvm DNS=1.1.1.1 MODELLO=local:vztmpl/debian-13-…  (pveam available --section system)
set -euo pipefail
cd "$(dirname "$0")"
: "${ID:?}" "${IP:?indirizzo/maschera}" "${GATEWAY:?}" "${PROXY:?indirizzo del proxy HTTPS}" "${DOMINIO:?}"
PONTE=${PONTE:-vmbr0} DISCO=${DISCO:-local-lvm} DNS=${DNS:-1.1.1.1}
MODELLO=${MODELLO:-$(pveam list local | awk '/debian-13-standard/{print $1}' | tail -1)}
[ -n "$MODELLO" ] || { echo "Manca il modello: pveam update && pveam download local debian-13-standard_…"; exit 1; }
[[ $IP == */* ]] || { echo "IP va scritto con la maschera, per esempio 10.0.0.15/24"; exit 1; }
[ -x posta ] && [ -f web/index.html ] || { echo "Qui accanto mancano i file di dist/pacchetto"; exit 1; }
pct status "$ID" >/dev/null 2>&1 && { echo "Il $ID esiste già"; exit 1; }
# Vale solo se il firewall è acceso anche per il Datacenter. Un DNS nella rete interna va permesso prima dei DROP.
cat > "/etc/pve/firewall/$ID.fw" <<R
[OPTIONS]

enable: 1
ipfilter: 1
policy_in: DROP
policy_out: ACCEPT

[RULES]

IN ACCEPT -source $PROXY -p tcp -dport 443 -log nolog # Posta: solo dal proxy
OUT DROP -dest 192.168.0.0/16 -log nolog # niente reti interne
OUT DROP -dest 10.0.0.0/8 -log nolog
OUT DROP -dest 172.16.0.0/12 -log nolog
R
pct create "$ID" "$MODELLO" --hostname posta --unprivileged 1 --features nesting=1 --cores 2 --memory 512 --swap 256 --rootfs "$DISCO:4" --net0 "name=eth0,bridge=$PONTE,firewall=1,gw=$GATEWAY,ip=$IP" --nameserver "$DNS" --onboot 1 --ostype debian --description "Posta" >/dev/null
pct start "$ID"
for _ in $(seq 40); do pct exec "$ID" -- getent hosts deb.debian.org >/dev/null 2>&1 && break; sleep 1; done
tar -cf - posta web LICENSE dentro.sh nginx.conf posta.service antivirus.sh prova.sh | pct exec "$ID" -- sh -c 'mkdir -p /root/posta && tar -C /root/posta -xf -'
pct exec "$ID" -- bash /root/posta/dentro.sh "${IP%/*}" "$DOMINIO" "$PROXY"
echo "Certificato da dare al proxy:  pct exec $ID -- cat /etc/posta/https.crt"
echo "Codice per il primo utente:    pct exec $ID -- journalctl -u posta -o cat | grep 'codice di avvio'"
echo "Copia da conservare altrove:   pct exec $ID -- cat /etc/posta/chiave"
