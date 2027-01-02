//! The tools as an assistant sees them: name, description, parameters and the permission each one needs.
use super::*;

/// (permission, description). The order never changes: whoever reads them may remember them.
pub(super) fn tools() -> Vec<(&'static str, Value)> {
    let s = |permission: &'static str,
             name: &str,
             title: &str,
             explain: &str,
             fields: Value,
             are_needed: &[&str],
             (reads, destroys, outside): (bool, bool, bool)| {
        (
            permission,
            json!({
                "name": name,
                "title": title,
                "description": explain,
                "inputSchema": {
                    "type": "object",
                    "properties": fields,
                    "required": are_needed,
                    "additionalProperties": false,
                },
                "annotations": {"readOnlyHint": reads, "destructiveHint": destroys, "openWorldHint": outside},
                // For the assistants that ask for the permission by themselves: which one this tool needs.
                "securitySchemes": [{"type": "oauth2", "scopes": [permission]}],
            }),
        )
    };
    let t = |d: &str| json!({"type": "string", "description": d});
    let ids = json!({
        "type": "array",
        "items": {"type": "string"},
        "minItems": 1,
        "maxItems": 100,
        "description": "id presi da search_messages",
    });
    let letter = json!({
        "mailbox_id": t("Casella da cui scrivere (list_mailboxes)"),
        "to": t("Destinatari separati da virgole; vuoto se è una risposta: risponde al mittente"),
        "cc": t("Copia"),
        "bcc": t("Copia nascosta"),
        "subject": t("Oggetto; nelle risposte si può omettere"),
        "body": t("Testo semplice, con a capo normali"),
        "reply_to_id": t("id del messaggio a cui si risponde"),
    });
    let event = json!({
        "title": t("Titolo"),
        "start": t("Inizio: ora ISO con fuso (2026-05-01T09:00:00+02:00) o solo la data per un giorno intero"),
        "end": t("Fine, nello stesso formato. Per i giorni interi è il giorno dopo l'ultimo"),
        "timezone": t("Fuso IANA dell'utente, per esempio Europe/Berlin"),
        "location": t("Luogo"),
        "description": t("Note"),
    });
    let with = |v: &Value, others: Value| {
        let mut v = v.clone();
        for (k, x) in others.as_object().expect("campi") {
            v[k] = x.clone()
        }
        v
    };
    vec![
        (
            "mail:read",
            s(
                "mail:read",
                "list_mailboxes",
                &tr!("Caselle e cartelle"),
                "Elenca le caselle di posta con le loro cartelle e quanti messaggi sono da leggere.",
                json!({}),
                &[],
                (true, false, true),
            )
            .1,
        ),
        (
            "mail:read",
            s(
                "mail:read",
                "search_messages",
                &tr!("Cerca messaggi"),
                "Elenca o cerca i messaggi, dal più recente. Senza mailbox_id guarda la posta in arrivo di tutte le caselle.",
                json!({
                    "mailbox_id": t("Casella"),
                    "folder": t("Percorso della cartella; se manca, la posta in arrivo"),
                    "query": t("Parole da cercare in mittente, destinatari, oggetto e testo"),
                    "unread_only": {"type": "boolean"},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 50, "default": 20},
                    "cursor": t("Per continuare: il next_cursor della risposta precedente"),
                }),
                &[],
                (true, false, true),
            )
            .1,
        ),
        (
            "mail:read",
            s(
                "mail:read",
                "read_message",
                &tr!("Leggi un messaggio"),
                "Il testo di un messaggio e i nomi degli allegati; kind dice se è di una persona, un avviso o una newsletter, unsubscribe se c'è modo di disiscriversi. Non lo segna come letto.",
                json!({
                    "id": t("id preso da search_messages"),
                }),
                &["id"],
                (true, false, true),
            )
            .1,
        ),
        (
            "mail:read",
            s(
                "mail:read",
                "check_message",
                &tr!("Controlla un messaggio"),
                "Cerca virus negli allegati e segni di truffa (mittente falso, collegamenti ingannevoli, allegati pericolosi). Un esito buono non è una garanzia.",
                json!({
                    "id": t("id preso da search_messages"),
                }),
                &["id"],
                (true, false, true),
            )
            .1,
        ),
        (
            "mail:organize",
            s(
                "mail:organize",
                "update_messages",
                &tr!("Riordina messaggi"),
                "Segna, archivia, sposta o mette nel cestino. Non elimina mai in modo definitivo.",
                json!({
                    "ids": ids,
                    "action": {
                        "type": "string",
                        "enum": ["mark_read", "mark_unread", "star", "unstar", "archive", "trash", "move"],
                    },
                    "folder": t("Solo per move: percorso della cartella di arrivo"),
                }),
                &["ids", "action"],
                (false, false, true),
            )
            .1,
        ),
        (
            "mail:draft",
            s(
                "mail:draft",
                "create_draft",
                &tr!("Prepara una bozza"),
                "Salva una bozza che l'utente può rivedere e spedire da Posta.",
                letter.clone(),
                &["mailbox_id", "body"],
                (false, false, true),
            )
            .1,
        ),
        (
            "mail:send",
            s(
                "mail:send",
                "send_message",
                &tr!("Spedisci un messaggio"),
                "Spedisce un messaggio. Parte dopo un minuto: fino ad allora l'utente lo può fermare in Posta. Chiedi sempre conferma all'utente prima di usarlo.",
                letter,
                &["mailbox_id", "body"],
                (false, true, true),
            )
            .1,
        ),
        (
            "calendar:read",
            s(
                "calendar:read",
                "list_calendars",
                &tr!("Calendari"),
                "Elenca i calendari e dice in quali si può scrivere.",
                json!({}),
                &[],
                (true, false, true),
            )
            .1,
        ),
        (
            "calendar:read",
            s(
                "calendar:read",
                "list_events",
                &tr!("Eventi"),
                "Gli eventi di un periodo (al massimo un anno), ricorrenze comprese.",
                json!({
                    "from": t("Inizio, ora ISO con fuso"),
                    "to": t("Fine, ora ISO con fuso"),
                    "timezone": t("Fuso IANA dell'utente"),
                    "calendar_id": t("Un solo calendario; se manca, tutti quelli visibili"),
                }),
                &["from", "to", "timezone"],
                (true, false, true),
            )
            .1,
        ),
        (
            "calendar:write",
            s(
                "calendar:write",
                "create_event",
                &tr!("Crea un evento"),
                "Crea un evento in un calendario.",
                with(
                    &event,
                    json!({
                        "calendar_id": t("Calendario in cui si può scrivere"),
                        "repeat": {"type": "string", "enum": ["daily", "weekly", "monthly", "yearly"]},
                        "repeat_until": t("Ultimo giorno della ripetizione, 2026-12-31"),
                    }),
                ),
                &["calendar_id", "title", "start", "end", "timezone"],
                (false, false, true),
            )
            .1,
        ),
        (
            "calendar:write",
            s(
                "calendar:write",
                "update_event",
                &tr!("Cambia un evento"),
                "Riscrive titolo, orario, luogo e note di un evento. Se si ripete cambia tutta la serie. Se ci sono invitati il servizio di calendario li può avvisare.",
                with(
                    &event,
                    json!({
                        "id": t("id preso da list_events"),
                        "repeat": {
                            "type": "string",
                            "enum": ["daily", "weekly", "monthly", "yearly"],
                            "description": "Solo per cambiare ogni quanto si ripete; se manca resta com'è",
                        },
                        "repeat_until": t("Insieme a repeat: ultimo giorno della ripetizione"),
                    }),
                ),
                &["id", "title", "start", "end", "timezone"],
                (false, true, true),
            )
            .1,
        ),
        (
            "calendar:write",
            s(
                "calendar:write",
                "delete_event",
                &tr!("Elimina un evento"),
                "Elimina un evento, oppure una sola ripetizione. Se ci sono invitati il servizio di calendario li può avvisare.",
                json!({
                    "id": t("id preso da list_events"),
                    "only_this": {"type": "boolean", "description": "Solo questa ripetizione, non tutta la serie"},
                    "timezone": t("Fuso IANA dell'utente"),
                }),
                &["id", "timezone"],
                (false, true, true),
            )
            .1,
        ),
        (
            "mail:draft",
            s(
                "mail:draft",
                "get_writing_request",
                &tr!("Leggi che cosa scrivere"),
                "Quello che l'utente ha chiesto con il tasto dell'assistente in Posta: una risposta, un testo da migliorare o una conversazione da riassumere, con i messaggi che servono.",
                json!({
                    "id": t("id della richiesta; se manca, l'ultima in attesa"),
                }),
                &[],
                (true, false, true),
            )
            .1,
        ),
        (
            "mail:draft",
            s(
                "mail:draft",
                "answer_writing_request",
                &tr!("Consegna il testo"),
                "Consegna il testo per una richiesta di scrittura o di riassunto. Arriva direttamente in Posta, senza doverlo riscrivere nella chat: non spedisce e non salva niente.",
                json!({
                    "id": t("id della richiesta"),
                    "text": t("Solo il testo del messaggio o del riassunto, semplice, con a capo normali"),
                }),
                &["id", "text"],
                (false, false, false),
            )
            .1,
        ),
    ]
}
