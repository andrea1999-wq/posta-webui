#!/bin/bash
# Prepares the container. Run as root inside the container, with the files already in /root/posta.
set -euo pipefail
IP=$1 DOM=$2 PROXY=$3; export DEBIAN_FRONTEND=noninteractive LC_ALL=C
printf 'net.ipv6.conf.all.disable_ipv6=1\nnet.ipv6.conf.default.disable_ipv6=1\n' > /etc/sysctl.d/90-posta.conf; sysctl -q --system || true
apt-get update -q; apt-get -y -q purge openssh-server 'postfix*' >/dev/null || true
apt-get -y -q dist-upgrade >/dev/null; apt-get -y -q install --no-install-recommends nginx-light openssl ca-certificates unattended-upgrades >/dev/null || apt-get -y -q install --no-install-recommends nginx openssl ca-certificates unattended-upgrades >/dev/null
apt-get -y -q autoremove --purge >/dev/null; apt-get clean
printf 'APT::Periodic::Update-Package-Lists "1";\nAPT::Periodic::Unattended-Upgrade "1";\n' > /etc/apt/apt.conf.d/20auto-upgrades
id posta >/dev/null 2>&1 || useradd --system --home-dir /var/lib/posta --shell /usr/sbin/nologin posta
install -d -m 755 /opt/posta /etc/posta; rm -rf /opt/posta/*; cp -r /root/posta/{posta,web,LICENSE} /opt/posta/; chown -R root:root /opt/posta; chmod -R u=rwX,go=rX /opt/posta; chmod 755 /opt/posta/posta
# "primo" (first): only the first user signs up, with the code written in the log; then it closes by itself.
[ -e /etc/posta/ambiente ] || printf 'POSTA_INDIRIZZO=https://%s\nPOSTA_REGISTRAZIONE=primo\n' "$DOM" > /etc/posta/ambiente
[ -e /etc/posta/chiave ] || (umask 077; head -c 48 /dev/urandom | base64 > /etc/posta/chiave)
[ -e /etc/posta/https.key ] || (umask 077; openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -days 3650 -subj "/CN=Posta" -addext "subjectAltName=IP:$IP" -addext "basicConstraints=critical,CA:FALSE" -addext "extendedKeyUsage=serverAuth" -keyout /etc/posta/https.key -out /etc/posta/https.crt 2>/dev/null)
sed "s/@PROXY@/$PROXY/g" /root/posta/nginx.conf > /etc/nginx/sites-available/posta; ln -sf ../sites-available/posta /etc/nginx/sites-enabled/posta; rm -f /etc/nginx/sites-enabled/default
cp /root/posta/posta.service /etc/systemd/system/; systemctl daemon-reload; nginx -t 2>&1 | tail -1; systemctl enable -q nginx posta; systemctl restart nginx posta
ss -tlnp | awk 'NR>1{print $4,$6}'
