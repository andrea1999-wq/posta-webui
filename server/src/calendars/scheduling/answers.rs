//! The answer to someone else's invitation.
use super::*;

impl Centro {
    /// Yes, no or maybe to an invitation. First the calendar, then the answer: if the calendar doesn't respond one can try again without writing twice.
    pub async fn rispondi_invito(&self, utente: &str, casella: &str, ics: String, come: &str, calendario: Option<&str>, tz: &str) -> Esito<Value> {
        if !calendar::risposta_valida(come) { return Err(Errore::Dati(tr!("Richiesta non valida"))) }
        let c = self.db.casella(utente, casella)?;
        let i = { let (t, z) = (ics.clone(), tz.to_string()); language::fuori(move || calendar::inviti(&t, &z)).await.map_err(|_| Errore::Dati(tr!("In questo allegato non c'è un appuntamento")))?? };
        let Some(e) = i.into_iter().find(|i| i.asks) else { return Err(Errore::Dati(tr!("L'invito non dice a chi rispondere"))) };
        let caselle: Vec<Account> = self.db.caselle(utente)?;
        // Invited at another of one's own addresses: the answer leaves from that one, or it wouldn't be recognised.
        let invitata = |a: &Account| e.evento.guests.iter().any(|g| g.address.eq_ignore_ascii_case(&a.email));
        let c = if invitata(&c) { c } else { match caselle.iter().find(|a| invitata(a)) { Some(a) => self.db.casella(utente, &a.id)?, None => c } };
        let (org, titolo, corpo) = calendar::risposta(&ics, &Indirizzo { name: c.display_name.clone(), address: c.email.clone() }, come)?;
        let esito = match (come, calendario) {
            ("declined", _) => self.calendari.rifiuta(utente, ics, tz).await?,
            (_, Some(k)) => self.calendari.accetta(utente, ics, k, tz, come == "tentative").await?,
            _ => json!({"added": 0, "updated": 0, "removed": 0}),
        };
        let (oggetto, frase) = match come { "accepted" => (tr!("Accettato: {0}", titolo), tr!("Ci sarò.")), "declined" => (tr!("Rifiutato: {0}", titolo), tr!("Non potrò esserci.")), _ => (tr!("Forse: {0}", titolo), tr!("Non so ancora se potrò esserci.")) };
        let html = format!("<p>{}</p><p><b>{}</b><br>{}</p>", scappa(&frase), scappa(&titolo), scappa(&quando(&e.evento.start, &e.evento.end, calendar::fuso(tz)?)));
        self.manda_ics(utente, &c, &org, oggetto, html, &corpo, "REPLY")?;
        self.db.segna_risposta_invito(utente, &e.evento.uid, come)?;
        Ok(esito)
    }
}
