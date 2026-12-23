#!/bin/bash
# Istanza usa e getta dentro al contenitore: stesse restrizioni e stesso nginx, dati finti, poi sparisce.
cd /run; U=/run/systemd/system; A=https://127.0.0.1:8444
fine() { systemctl stop posta-prova posta-pulisci 2>/dev/null; rm -rf $U/posta-prova.service $U/posta-pulisci.service /etc/nginx/conf.d/prova.conf /var/lib/private/posta-prova /var/lib/posta-prova /run/prova; systemctl daemon-reload; systemctl reload nginx; }
trap fine EXIT
mkdir -p /run/prova $U; echo "POSTA_INDIRIZZO=$A" > /run/prova/ambiente; head -c 48 /dev/urandom | base64 > /run/prova/chiave
sed -e 's#127.0.0.1:8080#127.0.0.1:8081#; s#/var/lib/posta#/var/lib/posta-prova#; s#^StateDirectory=posta#StateDirectory=posta-prova#; s#/etc/posta/#/run/prova/#g' /etc/systemd/system/posta.service > $U/posta-prova.service
echo '{"Arrivo":{"html":"<p onclick=\"x()\">Ciao <b>Anna</b><script>alert(1)</script></p>","fonti":{"remote":false,"scaricate":{},"cid":{}}}}' > /run/prova/in.json; chmod -R a+rX /run/prova
sed -e 's#^ExecStart=.*#ExecStart=/opt/posta/posta pulisci\nStandardInput=file:/run/prova/in.json\nType=oneshot#; /^Restart/d; s#^StateDirectory=posta#StateDirectory=posta-prova#; s#/etc/posta/#/run/prova/#g' /etc/systemd/system/posta.service > $U/posta-pulisci.service
sed -e 's#listen 443 ssl default_server#listen 127.0.0.1:8444 ssl#; s#8080#8081#; s#\$collegamento#$collegamento2#g' /etc/nginx/sites-available/posta > /etc/nginx/conf.d/prova.conf
systemctl daemon-reload; systemctl reload nginx; systemctl start posta-prova; sleep 3
echo "== pulizia"; systemctl start posta-pulisci; journalctl -u posta-pulisci -n 6 -o cat --no-pager
C=$(journalctl -u posta-prova -o cat --no-pager | grep -o 'utente: [^ ]*' | tail -1 | cut -d' ' -f2)
echo "== accesso"; curl -sk -c /run/prova/c -o /dev/null -w '%{http_code}\n' -H 'x-posta: 1' -H 'content-type: application/json' -d "{\"username\":\"prova\",\"password\":\"cavallo-batteria-graffetta\",\"code\":\"$C\"}" $A/auth/password/register
echo "== avvisi (SSE)"; curl -skN -m 3 -b /run/prova/c -H 'x-posta: 1' $A/api/notifications | head -3
W=(-sk --http1.1 -m 3 -o /dev/null -w '%{http_code}\n' -H 'Connection: Upgrade' -H 'Upgrade: websocket' -H 'Sec-WebSocket-Version: 13' -H 'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==')
echo "== dal vivo: giusto, da altro sito"; curl "${W[@]}" -b /run/prova/c -H "Origin: $A" $A/api/ws; curl "${W[@]}" -b /run/prova/c -H "Origin: https://altro.example" $A/api/ws
echo "== ricerca server"; curl -sk -b /run/prova/c -H 'x-posta: 1' -H 'content-type: application/json' -d '{"email":"prova@gmail.com"}' $A/api/accounts/discover; echo
