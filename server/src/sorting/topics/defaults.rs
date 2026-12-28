//! The ready-made categories, and the clues each is recognised by.
use super::*;

/// A built-in category. `forti`: on their own they are enough; `deboli`: they add up; `domini`: pieces of the sender's domain.
pub(super) struct Serie { pub(super) id: &'static str, pub(super) forti: &'static str, pub(super) deboli: &'static str, pub(super) domini: &'static str }
/// Beginnings of words, without accents, separated by `|`.
pub(super) const SERIE: &[Serie] = &[
    Serie { id: "work", forti: "offerta di lavoro|offerte di lavoro|opportunita di lavoro|opportunita professional|candidatura|candidati subito|selezione in corso|colloquio di lavoro|sta assumendo|ha assunto|curriculum|job alert|job offer|your application|we are hiring|annunci di lavoro|stellenangebot|bewerbung",
        deboli: "lavoro|colloquio|assunzion|recruiter|carriera|posizione aperta|ruolo di|ruolo|engineer|developer|sviluppatore|hiring|career|job", domini: "jobs|indeed|infojobs|monster|glassdoor|randstad|adecco|manpower|michaelpage|almalaurea|joinrs|gigroup|careers|recruit|stepstone" },
    Serie { id: "orders", forti: "il tuo ordine|conferma ordine|conferma dell'ordine|conferma d'ordine|ordine confermato|ordine n|il tuo pacco|spedizione in|e stato spedito|e stato consegnato|in consegna|numero di tracking|codice di tracking|traccia il|your order|has shipped|out for delivery|order confirm|la tua ricevuta|ricevuta di acquisto|il tuo acquisto|il tuo reso|e stato rimborsato|richiesta di rimborso|deine bestellung|ihre bestellung|sendung",
        deboli: "ordine|spedizione|consegna|pacco|corriere|reso|rimborso|ricevuta|acquisto|tracking|delivery|shipping|receipt|refund|ritiro|locker", domini: "shipping|dhl|ups.com|fedex|gls-|brt.it|sda.it|inpost|poste.it|tracking" },
    Serie { id: "market", forti: "rimesso in vendita|oggetto venduto|hai venduto|nuovo messaggio per|i tuoi annunci|il tuo annuncio|nuovo annuncio|nuovi annunci|nuovo risultato per la tua ricerca|nuovi risultati|ha inviato un messaggio relativo|ha inviato una domanda|ha fatto un'offerta|proposta d'acquisto|your listing|item sold|dein inserat|deine anzeige",
        deboli: "annuncio|annunci|venditore|acquirente|inserzion|ricerca|vendita|seller|buyer|listing|anzeige|kaufer", domini: "subito.it|vinted|wallapop|autoscout24|immobiliare.it|idealista|casa.it|bakeca|kleinanzeigen|leboncoin|members.ebay" },
    Serie { id: "bank", forti: "bonifico|addebito|accredito|estratto conto|movimento sul conto|hai inviato un pagamento|hai ricevuto un pagamento|richiesta di denaro|ricevuta del tuo pagamento|pagamento ricevuto|pagamento effettuato|carta di credito|carta di debito|carta virtuale|conto corrente|conto deposito|saldo disponibile|proposta di modifica unilaterale|payment received|bank transfer|kontoauszug|uberweisung|lastschrift",
        deboli: "banca|conto|iban|pagamento|carta|prelievo|mutuo|prestito|investiment|interessi|trading|rendiment|payment|invoice|statement", domini: "bank|banca|paypal|satispay|revolut|n26|intesasanpaolo|unicredit|nexi|bbva|ing.com|ing.it|fineco|klarna|scalable|traderepublic|directa|bper|bancobpm|credem|mediolanum|hype.it|wise.com|isybank" },
    Serie { id: "bills", forti: "bolletta|la tua fattura|nuova fattura|fattura n|fattura di|fattura elettronica|avviso di scadenza|scadenza fattura|sollecito di pagamento|lettura del contatore|autolettura|fornitura luce|fornitura gas|fornitura di energia|luce e gas|canone mensile|avviso di pagamento|utility bill|your bill|stromrechnung|ihre rechnung",
        deboli: "fattura|scadenza|utenza|fornitura|contatore|canone|luce|gas|energia|acquedotto|rata|bill|rechnung", domini: "enel|eniplenti|a2a|hera|iren|edison|acea|optimaitalia|sorgenia|octopusenergy|servizioelettrico|tim.it|vodafone|windtre|fastweb|iliad|ho-mobile|postemobile|illumia|engie" },
    Serie { id: "payslip", forti: "busta paga|buste paga|cedolino|cedolini|certificazione unica|libro unico|payslip|pay slip|salary statement|gehaltsabrechnung|lohnabrechnung|tredicesima|quattordicesima",
        deboli: "stipendio|retribuzione|tfr|welfare aziendale|note spese|payroll", domini: "zucchetti|payroll|paghe" },
    Serie { id: "security", forti: "codice di sicurezza|codice monouso|codice di verifica|codice di accesso|codice otp|otp|your code|chiave di attivazione|password change|sign in to|avviso di sicurezza|nuovo accesso|accesso all'app|accesso al conto|accesso da un nuovo|nuovo dispositivo|verifica dispositivo|reimposta la password|reimpostazione della password|password modificata|verifica in due passaggi|conferma il tuo indirizzo|conferma la tua email|conferma la tua e-mail|nuove app connesse|access token|security alert|security code|verification code|sign-in|login code|one-time|new device|password reset|reset your password|confirm your email|sicherheitscode|sicherheitswarnung|bestatigungscode",
        deboli: "sicurezza|accesso|password|verifica|codice|autenticazione|dispositivo|security|login|sicherheit", domini: "accounts.google|accountprotection|account-security" },
    Serie { id: "social", forti: "ti ha inviato un messaggio|messaggi non letti|messaggio non letto|ha pubblicato|ha condiviso un post|ha aggiunto un commento|ha commentato|ha aggiunto una reazione|suggerimento di amicizia|richiesta di amicizia|contatto suggerito|nuovo contatto nella tua rete|che potresti conoscere|hanno aggiunto storie|is in your phone contacts|nuovo follower|ha iniziato a seguirti|friend request|mentioned you|tagged you|post di",
        deboli: "commento|follower|storie|amici|gruppo|profilo|post|reel", domini: "facebook|instagram|tiktok|twitter|x.com|linkedin|pinterest|reddit|threads|snapchat|discord|telegram" },
    Serie { id: "promo", forti: "black friday|cyber monday|codice sconto|codici sconto|coupon|offerta flash|offerta lampo|sconti|di sconto|saldi|in offerta|solo per oggi|solo oggi|ultime ore|spedizione gratis|spedizione gratuita|prezzo piu basso|avviso prezzo|cashback|% extra|promo|vinci un|puoi vincere|in palio|in regalo|un regalo|% off|sale ends|last chance|free shipping|rabatt|gutschein|gratis",
        deboli: "offert|sconto|risparmi|regalo|regali|gratuit|premio|punti|esclusiv|concorso|novita|approfitta|affrettati|scopri|natale|buone feste|carrello|deal|sale|angebot", domini: "marketing|promo|newsletter|dem.|news.|email.|reply.|deals.|offers.|offerte.|selections.|newarrival.|mkt.|comms.|engage.|temuemail|aliexpress" },
    Serie { id: "travel", forti: "carta d'imbarco|check-in online|il tuo volo|la tua prenotazione|prenotazione confermata|conferma prenotazione|conferma della prenotazione|biglietto elettronico|il tuo viaggio|il tuo biglietto|boarding pass|your flight|your booking|your trip|itinerar|bordkarte|ihre buchung",
        deboli: "volo|treno|hotel|viaggio|prenotazione|biglietto|aeroporto|partenza|flight|booking|reise", domini: "booking.com|airbnb|ryanair|easyjet|trenitalia|italotreno|ita-airways|wizzair|flixbus|expedia|trainline|lufthansa|volotea|omio" },
    Serie { id: "events", forti: "notifica:|invito:|invito aggiornato|evento annullato|promemoria appuntamento|conferma appuntamento|conferma dell'appuntamento|il tuo appuntamento|convocazione|invitation:|updated invitation|appointment|terminbestatigung|einladung:",
        deboli: "appuntamento|riunione|promemoria|evento|calendario|webinar|meeting|reminder|termin", domini: "calendar|calendly|doodle|eventbrite|zoom.us" },
    Serie { id: "paperwork", forti: "conciliazione|agenzia delle entrate|cassetto fiscale|dichiarazione dei redditi|modello 730|cartella esattoriale|posta certificata|firma digitale|firma del contratto|contratto da firmare|documento da firmare|nuovo documento|nuovi documenti|pagopa|la tua pratica|numero di pratica|protocollo n|il tuo caso|diritto di recesso|udienza|bando di concorso|esito della domanda",
        deboli: "pratica|documento|contratto|modulo|certificato|istanza|ricorso|comune di|ministero|tribunale|polizza|assicurazione|adeguatezza", domini: "gov.it|agcom|inps|inail|agenziaentrate|comune.|regione.|pec.|legalmail|aruba|docusign" },
    Serie { id: "tech", forti: "run failed|build failed|pull request|deploy|monitor is|is down|is up|cron job|cronjob|workflow|dns record|ssl certificate|certificato ssl|dominio in scadenza|rinnovo del dominio|backup|uptime|incident|pipeline",
        deboli: "server|repository|commit|errore|dominio|hosting|api|issue|release|log|alert", domini: "github|gitlab|uptimerobot|cron-job|sentry|netdata|cloudflare|register.it|namesilo|godaddy|docker|digitalocean|hetzner|ovh|bitbucket|atlassian" },
    Serie { id: "games", forti: "lista dei desideri di|giochi gratis|gioco gratis|nuovo personaggio|season pass|pre-registra|free game|early access",
        deboli: "gioco|giochi|gaming|giocator|anime|manga|episodio|personaggio|steam|playstation|xbox|nintendo|game", domini: "steam|epicgames|playstation|xbox|nintendo|hoyoverse|ubisoft|ea.com|riotgames|blizzard|gog.com|instant-gaming|perfectworld|myanimelist|crunchyroll|twitch" },
];
pub(super) fn nome_di(id: &str) -> Option<String> {
    Some(match id {
        "work" => tr!("Lavoro"), "orders" => tr!("Acquisti e spedizioni"), "market" => tr!("Annunci e vendite"), "bank" => tr!("Banca e pagamenti"), "bills" => tr!("Bollette e fatture"), "payslip" => tr!("Busta paga"),
        "security" => tr!("Sicurezza e codici"), "social" => tr!("Social"), "promo" => tr!("Promozioni"), "travel" => tr!("Viaggi"), "events" => tr!("Appuntamenti"),
        "paperwork" => tr!("Documenti e pratiche"), "tech" => tr!("Avvisi tecnici"), "games" => tr!("Giochi e svago"), _ => return None,
    })
}
/// Where a message really comes from: forwarding services hide it inside the address ("news_at_shop.example_x-y-z@duck.com").
pub(super) fn dominio(r: &Riepilogo) -> String {
    let a = r.from.first().map(|a| a.address.to_lowercase()).unwrap_or_default();
    let (nome, d) = a.rsplit_once('@').unwrap_or(("", ""));
    match nome.split_once("_at_").and_then(|(_, x)| x.split('_').next()).filter(|x| x.contains('.')) { Some(vero) => vero.into(), None => d.into() }
}
pub(super) fn inizia(t: &str, p: &str) -> bool { crate::rules::contiene(t, p) }

/// The clues of all categories by their first three bytes: a message is read once, not once per clue.
pub(super) type Voci = HashMap<[u8; 3], Vec<(usize, bool, usize, &'static str)>>;
pub(super) static INDICE: LazyLock<(Voci, usize)> = LazyLock::new(|| {
    let (mut m, mut n) = (Voci::new(), 0);
    for (i, s) in SERIE.iter().enumerate() {
        for (forte, l) in [(true, s.forti), (false, s.deboli)] {
            for p in l.split('|') { let b = p.as_bytes(); m.entry([b[0], b[1], b[2]]).or_default().push((i, forte, n, p)); n += 1 }
        }
    }
    (m, n)
});
/// "bank" is also "webank", but "ing.com" isn't "booking.com": with a dot whole pieces are compared, short names begin or end one.
pub(super) fn nel_dominio(dominio: &str, d: &str) -> bool {
    let intero = format!(".{dominio}.");
    if d.contains('.') { return intero.contains(&if d.ends_with('.') { format!(".{d}") } else { format!(".{d}.") }) }
    d.len() >= 5 && dominio.contains(d) || intero.contains(&format!(".{d}")) || intero.contains(&format!("{d}."))
}
/// The built-in category with the most clues, how many and how far ahead of the second.
pub(super) fn indizi(r: &Riepilogo, dominio: &str) -> Option<(u8, f32, f32)> {
    let (voci, quante) = &*INDICE;
    let mut punti = vec![(0.0f32, 0.0f32); SERIE.len()];
    let mut visti = vec![false; *quante];
    let oggetto = piana(&r.subject);
    for (t, vale) in [(oggetto.as_str(), 1.0), (&piana(&r.snippet), 0.4)] {
        let mut prima = ' ';
        for (i, c) in t.char_indices() {
            if (!c.is_alphanumeric() || !prima.is_alphanumeric()) && let Some(b) = t.as_bytes().get(i..i + 3) && let Some(l) = voci.get(b) {
                for &(serie, forte, n, p) in l {
                    if !visti[n] && t[i..].starts_with(p) { visti[n] = true; if forte { punti[serie].0 += 3.0 * vale } else { punti[serie].1 += vale } }
                }
            }
            prima = c;
        }
    }
    let nome = r.from.first().and_then(|a| a.address.split('@').next()).unwrap_or("").to_lowercase();
    let mut l: Vec<(u8, f32)> = SERIE.iter().enumerate().map(|(i, s)| {
        let mut n = punti[i].0.min(5.0) + punti[i].1.min(2.0);
        if s.domini.split('|').any(|d| nel_dominio(dominio, d) || d.len() > 3 && nome.starts_with(d)) { n += if s.id == "promo" { 1.0 } else { 2.0 } }
        // A newsletter is more often an advertisement than a matter of the bank or of the shop that sent it.
        if s.id == "promo" && n > 0.0 { if r.category == Categoria::Newsletter { n += 1.5 } if oggetto.contains(['%', '🎁', '🔥', '🚨', '⏰']) { n += 1.0 } }
        (i as u8, n)
    }).collect();
    l.sort_by(|a, b| b.1.total_cmp(&a.1));
    (l[0].1 > 0.0).then(|| (l[0].0, l[0].1, l[0].1 - l[1].1))
}
