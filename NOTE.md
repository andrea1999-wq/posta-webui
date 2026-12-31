Server settings and commands in English

- **Settings**: the names in `.env`, `compose.yml` and the system service are in English, and so are their values: `POSTA_ADDRESS`, `POSTA_KEY`, `POSTA_REGISTRATION=first`, `POSTA_INTERNAL_HOSTS`… The README lists them all.
- **Commands**: `posta copy`, `verify`, `restore` and `reset`.
- **Nothing to do on servers already installed**: the previous names, values and commands keep working, and if both are there the previous one counts.
- **`switch.sh`** writes the settings with the names the other server knows when you move to it, and also puts `compose.yml` back if something goes wrong.

Folders stay where they are (`dati`, `segreti`), so no data moves. No function was removed.

---

Impostazioni e comandi del server in inglese

- **Impostazioni**: i nomi in `.env`, `compose.yml` e nel servizio di sistema sono in inglese, e così i loro valori: `POSTA_ADDRESS`, `POSTA_KEY`, `POSTA_REGISTRATION=first`, `POSTA_INTERNAL_HOSTS`… Il README li elenca tutti.
- **Comandi**: `posta copy`, `verify`, `restore` e `reset`.
- **Niente da fare sui server già installati**: nomi, valori e comandi di prima continuano a funzionare, e se ci sono tutti e due conta quello di prima.
- **`switch.sh`**, quando si passa all'altro server, scrive le impostazioni con i nomi che conosce lui, e se qualcosa va storto rimette a posto anche `compose.yml`.

Le cartelle restano dove sono (`dati`, `segreti`), quindi nessun dato si sposta. Nessuna funzione è stata tolta.
