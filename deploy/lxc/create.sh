#!/bin/bash
# Creates a Debian 13 container with Posta on Proxmox, isolated from the rest of the network: only the HTTPS proxy reaches it.
# First: deploy/package.sh, then copy dist/pacchetto/* and deploy/lxc/* to a single folder on the host.
# 512 MB are enough without antivirus; with antivirus.sh it takes 2560.
#
# Usage: ID=200 IP=10.0.0.15/24 GATEWAY=10.0.0.1 PROXY=10.0.0.10 DOMAIN=posta.example.com bash create.sh
# Optional: BRIDGE=vmbr0 DISK=local-lvm DNS=1.1.1.1 TEMPLATE=local:vztmpl/debian-13-…  (pveam available --section system)
set -euo pipefail
cd "$(dirname "$0")"
: "${ID:?}" "${IP:?indirizzo/maschera}" "${GATEWAY:?}" "${PROXY:?indirizzo del proxy HTTPS}" "${DOMAIN:?}"
BRIDGE=${BRIDGE:-vmbr0} DISK=${DISK:-local-lvm} DNS=${DNS:-1.1.1.1}
TEMPLATE=${TEMPLATE:-$(pveam list local | awk '/debian-13-standard/{print $1}' | tail -1)}
[ -n "$TEMPLATE" ] || { echo "Manca il modello: pveam update && pveam download local debian-13-standard_…"; exit 1; }
[[ $IP == */* ]] || { echo "IP va scritto con la maschera, per esempio 10.0.0.15/24"; exit 1; }
[ -x posta ] && [ -f web/index.html ] || { echo "Qui accanto mancano i file di dist/pacchetto"; exit 1; }
pct status "$ID" >/dev/null 2>&1 && { echo "Il $ID esiste già"; exit 1; }
# Only works if the firewall is also on for the Datacenter. A DNS on the internal network must be allowed before the DROPs.
cat > "/etc/pve/firewall/$ID.fw" <<R
[OPTIONS]

enable: 1
ipfilter: 1
policy_in: DROP
policy_out: ACCEPT

[RULES]

IN ACCEPT -source $PROXY -p tcp -dport 443 -log nolog # Posta: only from the proxy
OUT DROP -dest 192.168.0.0/16 -log nolog # no internal networks
OUT DROP -dest 10.0.0.0/8 -log nolog
OUT DROP -dest 172.16.0.0/12 -log nolog
R
pct create "$ID" "$TEMPLATE" --hostname posta --unprivileged 1 --features nesting=1 --cores 2 --memory 512 --swap 256 --rootfs "$DISK:4" --net0 "name=eth0,bridge=$BRIDGE,firewall=1,gw=$GATEWAY,ip=$IP" --nameserver "$DNS" --onboot 1 --ostype debian --description "Posta" >/dev/null
pct start "$ID"
for _ in $(seq 40); do pct exec "$ID" -- getent hosts deb.debian.org >/dev/null 2>&1 && break; sleep 1; done
tar -cf - posta web LICENSE inside.sh nginx.conf posta.service antivirus.sh test.sh | pct exec "$ID" -- sh -c 'mkdir -p /root/posta && tar -C /root/posta -xf -'
pct exec "$ID" -- bash /root/posta/inside.sh "${IP%/*}" "$DOMAIN" "$PROXY"
echo "Certificato da dare al proxy:  pct exec $ID -- cat /etc/posta/https.crt"
echo "Codice per il primo utente:    pct exec $ID -- journalctl -u posta -o cat | grep 'codice di avvio'"
echo "Copia da conservare altrove:   pct exec $ID -- cat /etc/posta/chiave"
