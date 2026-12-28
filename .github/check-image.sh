#!/bin/bash
# Starts the image given, checks that it answers and that a copy of its data can be read, and leaves it running as "posta".
set -e
mkdir -p dati segreti; head -c 48 /dev/urandom | base64 > segreti/chiave
sudo chown -R 10001:10001 dati segreti; sudo chmod 400 segreti/chiave
docker run -d --name posta --read-only --cap-drop ALL --security-opt no-new-privileges:true -p 127.0.0.1:8090:8080 \
  -e POSTA_INDIRIZZO=https://posta.example.com -e POSTA_REGISTRAZIONE=primo -e POSTA_PROXY=1 \
  -v "$PWD/dati:/dati" -v "$PWD/segreti/chiave:/run/secrets/posta_chiave:ro" "$1"
for _ in $(seq 30); do curl -sf http://127.0.0.1:8090/healthz && break; sleep 1; done
curl -sf http://127.0.0.1:8090/healthz | grep -q '"ok":true'
curl -sf -H 'Host: posta.example.com' http://127.0.0.1:8090/ | grep -qi '<title>'
docker exec posta /posta copia /dati/copia.db
docker exec posta /posta verifica /dati/copia.db
