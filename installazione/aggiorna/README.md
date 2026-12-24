# Aggiornamenti dal proprio GitLab

    node scripts/pubblica.mjs 1.2.3   # prova, compila, firma e carica server e app

L'ultimo file caricato è un avviso firmato (ECDSA P-256): server e app installano solo ciò che è firmato con quella chiave,
corrisponde all'impronta ed è più nuovo. GitLab non deve essere esposto in rete: se non si raggiunge, non succede nulla.

- **Server**: gira sull'host Proxmox, così il contenitore non vede la rete interna. Se la versione nuova non risponde tornano
  da soli programma e dati di prima. Finché non è confermata la versione nuova non spedisce e non accetta richieste, così
  tornare indietro non fa partire due volte un messaggio.
- **Windows**: cerca ogni mezz'ora e si installa da sola quando la finestra è chiusa e non c'è un messaggio a metà.
- **Android**: la prima volta chiede conferma, poi fa da sola quando l'app non è in uso.
- Per farlo subito: Impostazioni, Aspetto, "Cerca aggiornamenti" (si vede solo dentro le app).

## Chi pubblica

Un progetto GitLab con il registro dei pacchetti attivo e due "deploy token": uno con `write_package_registry` e
`read_package_registry` per pubblicare, uno con il solo `read_package_registry` per server e app (finisce dentro le app).

In `../posta-strumenti/segreti` (o `POSTA_SEGRETI`), sempre fuori dal repo:

- `gettoni`, una voce per riga: `GITLAB=https://gitlab.example.com`, `PACCHETTI_ID=` numero del progetto, `PUBBLICA=` primo gettone,
  `LEGGI=` secondo gettone e, se il ramo non va su `origin`, `REMOTO=` nome del remoto git.
- `gitlab.crt`: il certificato di GitLab. Le app ne ricordano la chiave: se cambia, vanno ricompilate.
- `aggiornamenti.key`: `openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256 -out aggiornamenti.key`.
  Chi ha questa chiave decide che cosa gira sul server e sui dispositivi: se ne tiene una copia al sicuro.

In `../posta-strumenti` servono anche `ambiente.sh` e `ambiente-app.sh`, che preparano i compilatori (anche vuoti, se sono già nel
`PATH`), `greenmail.jar` e `radicale/` per le prove, oltre agli strumenti delle app (vedi il README principale).

## Host Proxmox

    install -d -m 700 /root/posta-aggiorna
    # dentro: gettone, gitlab.crt, chiave.pub (openssl pkey -in aggiornamenti.key -pubout), dentro.sh
    install -m 755 posta-aggiorna.py /usr/local/sbin/posta-aggiorna
    cp posta-aggiorna.service posta-aggiorna.timer /etc/systemd/system/
    systemctl daemon-reload && systemctl enable --now posta-aggiorna.timer

`gettone` (permessi 600) contiene `GITLAB=`, `PACCHETTI_ID=`, `LEGGI=` come sopra e `CT=` con il numero del contenitore.
