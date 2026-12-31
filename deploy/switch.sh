#!/bin/bash
# Moves an installation with Docker from this server to vinciraia99's, or from there to here, keeping everything: users, mailboxes, signatures,
# rules, assistants. Run it in the folder with compose.yml:
#   sudo ./switch.sh andrea1999-wq        or        sudo ./switch.sh vinciraia99
# First it sets aside data, key and compose.yml; if the new server doesn't answer, it puts everything back by itself.
# Sposta un'installazione con Docker da questo server a quello di vinciraia99, o da lì a qui, senza perdere niente. Va eseguito nella cartella
# con compose.yml. Prima mette da parte dati, chiave e compose.yml; se il server nuovo non risponde, rimette tutto com'era.
set -euo pipefail
A=${1:-}; V=${2:-latest}
case $A in andrea1999-wq | vinciraia99) ;; *) echo "sudo ./switch.sh andrea1999-wq | vinciraia99 [version]"; exit 2 ;; esac
[ "$(id -u)" = 0 ] || { echo "Serve sudo / sudo is needed"; exit 2; }
[ -f compose.yml ] && [ -f dati/posta.db ] && [ -f segreti/chiave ] || { echo "Qui non c'è Posta: servono compose.yml, dati e segreti / no Posta here"; exit 2; }
CURRENT=$(sed -nE 's#^ *image: *ghcr\.io/([^/]+)/posta-webui.*#\1#p' compose.yml | head -1)
[ -n "$CURRENT" ] || { echo "In compose.yml non trovo l'immagine di Posta / no Posta image in compose.yml"; exit 2; }
[ "$CURRENT" != "$A" ] || { echo "È già il server di $A / already there"; exit 0; }
IMAGE="ghcr.io/$A/posta-webui:$V"; PORT=$(sed -nE 's/^POSTA_PORTA?=([0-9]+).*/\1/p' .env 2> /dev/null | tail -1); PORT=${PORT:-8090}
answers() { for _ in $(seq 60); do curl -sf -m 3 "http://127.0.0.1:$PORT/healthz" | grep -q '"ok":true' && return 0; sleep 1; done; return 1; }

# The tests bring their own image, not yet on ghcr.io.
[ -n "${POSTA_SKIP_PULL:-}" ] || { echo "== Scarico $IMAGE"; docker pull -q "$IMAGE"; }
S="prima-del-passaggio-$(date +%Y%m%d-%H%M%S)"; mkdir -m 700 "$S"
CHANGED=
FILES=compose.yml; [ ! -f compose.override.yml ] || FILES="$FILES compose.override.yml"
go_back() {
  trap - ERR INT TERM; set +e
  echo "== Non è andata: rimetto tutto com'era / putting everything back"
  docker compose stop
  for f in $FILES; do cp -a "$S/$f" "$f"; done
  # Only if the data was touched. What the new server left isn't thrown away.
  if [ -n "$CHANGED" ]; then mv dati "$S/dati-non-riusciti"; cp -a "$S/dati" dati; fi
  docker compose up -d --no-build && answers && echo "Torna a rispondere il server di prima / the previous server answers again"
  exit 1
}
trap go_back ERR INT TERM
echo "== Fermo Posta e metto da parte i dati in $S"
docker compose stop
cp -a dati "$S/dati"; cp -a segreti "$S/segreti"; for f in $FILES; do cp -a "$f" "$S/$f"; done
if [ "$A" = vinciraia99 ]; then
  # Only this server knows how to write the data the way the other reads it. The command by its old name, which every version knows.
  echo "== Preparo i dati per l'altro server"
  docker compose run --rm -T posta copia /dati/per-vinciraia99.db vinciraia99
  CHANGED=1
  rm -f dati/posta.db-wal dati/posta.db-shm; mv dati/per-vinciraia99.db dati/posta.db
  # The other server knows the settings by the names they had here up to 1.34. This one still understands those, so coming back changes nothing.
  REGISTRATION=$(docker compose config | sed -nE 's/^ *POSTA_REGISTRATION: *"?([a-z]+)"?.*/\1/p' | head -1)
  case $REGISTRATION in open) REGISTRATION=aperta ;; first) REGISTRATION=primo ;; closed) REGISTRATION=chiusa ;; esac
  for f in $FILES; do
    [ -z "$REGISTRATION" ] || sed -i -E "s/^( *(- *)?)POSTA_REGISTRATION([:=] *).*/\1POSTA_REGISTRAZIONE\3$REGISTRATION/" "$f"
    while read -r new old; do sed -i -E "s/^( *(- *)?)POSTA_$new([:=])/\1POSTA_$old\3/" "$f"; done << 'X'
ADDRESS INDIRIZZO
KEY CHIAVE
KEY_FILE CHIAVE_FILE
LISTEN ASCOLTO
DATA DATI
INTERNAL_HOSTS HOST_INTERNI
ABUSE_KEY ABUSE_CHIAVE
PLACES LUOGHI
MAX_MESSAGE_MB MAX_MESSAGGIO_MB
MAX_ATTACHMENTS_MB MAX_ALLEGATI_MB
PUSH_CONTACT PUSH_CONTATTO
LOG DIARIO
X
  done
fi
CHANGED=1
sed -i -E "s#^( *image: *)ghcr\.io/[^/]+/posta-webui[^ ]*#\1$IMAGE#" compose.yml
echo "== Accendo il server di $A"
docker compose up -d --no-build
answers
docker compose exec -T posta /posta copia /dati/prova-passaggio.db; docker compose exec -T posta /posta verifica /dati/prova-passaggio.db; rm -f dati/prova-passaggio.db
trap - ERR INT TERM
echo "Fatto. Le app si ricollegano da sole: indirizzo, utenti e password sono gli stessi."
echo "Quando è tutto a posto elimina $S: dentro ci sono i dati e la chiave di prima. / When all is well delete $S: it holds the previous data and key."
