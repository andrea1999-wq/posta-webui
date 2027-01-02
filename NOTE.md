# Calmer on small servers, above all after a restart

- After a restart, every mailbox that connected made the lists start being prepared all over again, even with the previous round still going. With many mailboxes a small server stayed busy for half an hour. Now each user has one round at a time.
- The lists nobody is waiting for are read a few folders at a time instead of all together. Opening a page is as quick as before.
- New setting `POSTA_BACKGROUND_MAILBOXES`: how many are read together, 4 by default; 0 is all of them, as before.

No function was removed.

---

# Più leggera sui server piccoli, soprattutto dopo un riavvio

- Dopo un riavvio ogni casella che si collegava faceva ricominciare da capo la preparazione degli elenchi, anche con il giro di prima ancora in corso. Con molte caselle un server piccolo restava occupato per mezz'ora. Ora ogni utente ha un giro alla volta.
- Gli elenchi che nessuno aspetta si leggono poche cartelle alla volta, invece che tutte insieme. Aprire la pagina è veloce come prima.
- Nuova impostazione `POSTA_BACKGROUND_MAILBOXES`: quante se ne leggono insieme, 4 di serie; 0 le legge tutte, come prima.

Nessuna funzione è stata tolta.
