//! The ready-made categories, and the clues each is recognised by.
use super::*;

/// A built-in category. `strong`: on their own they are enough; `weak`: they add up; `domains`: pieces of the sender's domain.
pub(super) struct DefaultTopic {
    pub(super) id: &'static str,
    pub(super) strong: &'static str,
    pub(super) weak: &'static str,
    pub(super) domains: &'static str,
}
/// Beginnings of words, without accents, separated by `|`.
pub(super) const DEFAULTS: &[DefaultTopic] = &[
    DefaultTopic {
        id: "work",
        strong: "offerta di lavoro|offerte di lavoro|opportunita di lavoro|opportunita professional|candidatura|candidati subito|selezione in corso|colloquio di lavoro|sta assumendo|ha assunto|curriculum|job alert|job offer|your application|we are hiring|annunci di lavoro|stellenangebot|bewerbung",
        weak: "lavoro|colloquio|assunzion|recruiter|carriera|posizione aperta|ruolo di|ruolo|engineer|developer|sviluppatore|hiring|career|job",
        domains: "jobs|indeed|infojobs|monster|glassdoor|randstad|adecco|manpower|michaelpage|almalaurea|joinrs|gigroup|careers|recruit|stepstone",
    },
    DefaultTopic {
        id: "orders",
        strong: "il tuo ordine|conferma ordine|conferma dell'ordine|conferma d'ordine|ordine confermato|ordine n|il tuo pacco|spedizione in|e stato spedito|e stato consegnato|in consegna|numero di tracking|codice di tracking|traccia il|your order|has shipped|out for delivery|order confirm|la tua ricevuta|ricevuta di acquisto|il tuo acquisto|il tuo reso|e stato rimborsato|richiesta di rimborso|deine bestellung|ihre bestellung|sendung",
        weak: "ordine|spedizione|consegna|pacco|corriere|reso|rimborso|ricevuta|acquisto|tracking|delivery|shipping|receipt|refund|ritiro|locker",
        domains: "shipping|dhl|ups.com|fedex|gls-|brt.it|sda.it|inpost|poste.it|tracking",
    },
    DefaultTopic {
        id: "market",
        strong: "rimesso in vendita|oggetto venduto|hai venduto|nuovo messaggio per|i tuoi annunci|il tuo annuncio|nuovo annuncio|nuovi annunci|nuovo risultato per la tua ricerca|nuovi risultati|ha inviato un messaggio relativo|ha inviato una domanda|ha fatto un'offerta|proposta d'acquisto|your listing|item sold|dein inserat|deine anzeige",
        weak: "annuncio|annunci|venditore|acquirente|inserzion|ricerca|vendita|seller|buyer|listing|anzeige|kaufer",
        domains: "subito.it|vinted|wallapop|autoscout24|immobiliare.it|idealista|casa.it|bakeca|kleinanzeigen|leboncoin|members.ebay",
    },
    DefaultTopic {
        id: "bank",
        strong: "bonifico|addebito|accredito|estratto conto|movimento sul conto|hai inviato un pagamento|hai ricevuto un pagamento|richiesta di denaro|ricevuta del tuo pagamento|pagamento ricevuto|pagamento effettuato|carta di credito|carta di debito|carta virtuale|conto corrente|conto deposito|saldo disponibile|proposta di modifica unilaterale|payment received|bank transfer|kontoauszug|uberweisung|lastschrift",
        weak: "banca|conto|iban|pagamento|carta|prelievo|mutuo|prestito|investiment|interessi|trading|rendiment|payment|invoice|statement",
        domains: "bank|banca|paypal|satispay|revolut|n26|intesasanpaolo|unicredit|nexi|bbva|ing.com|ing.it|fineco|klarna|scalable|traderepublic|directa|bper|bancobpm|credem|mediolanum|hype.it|wise.com|isybank",
    },
    DefaultTopic {
        id: "bills",
        strong: "bolletta|la tua fattura|nuova fattura|fattura n|fattura di|fattura elettronica|avviso di scadenza|scadenza fattura|sollecito di pagamento|lettura del contatore|autolettura|fornitura luce|fornitura gas|fornitura di energia|luce e gas|canone mensile|avviso di pagamento|utility bill|your bill|stromrechnung|ihre rechnung",
        weak: "fattura|scadenza|utenza|fornitura|contatore|canone|luce|gas|energia|acquedotto|rata|bill|rechnung",
        domains: "enel|eniplenti|a2a|hera|iren|edison|acea|optimaitalia|sorgenia|octopusenergy|servizioelettrico|tim.it|vodafone|windtre|fastweb|iliad|ho-mobile|postemobile|illumia|engie",
    },
    DefaultTopic {
        id: "payslip",
        strong: "busta paga|buste paga|cedolino|cedolini|certificazione unica|libro unico|payslip|pay slip|salary statement|gehaltsabrechnung|lohnabrechnung|tredicesima|quattordicesima",
        weak: "stipendio|retribuzione|tfr|welfare aziendale|note spese|payroll",
        domains: "zucchetti|payroll|paghe",
    },
    DefaultTopic {
        id: "security",
        strong: "codice di sicurezza|codice monouso|codice di verifica|codice di accesso|codice otp|otp|your code|chiave di attivazione|password change|sign in to|avviso di sicurezza|nuovo accesso|accesso all'app|accesso al conto|accesso da un nuovo|nuovo dispositivo|verifica dispositivo|reimposta la password|reimpostazione della password|password modificata|verifica in due passaggi|conferma il tuo indirizzo|conferma la tua email|conferma la tua e-mail|nuove app connesse|access token|security alert|security code|verification code|sign-in|login code|one-time|new device|password reset|reset your password|confirm your email|sicherheitscode|sicherheitswarnung|bestatigungscode",
        weak: "sicurezza|accesso|password|verifica|codice|autenticazione|dispositivo|security|login|sicherheit",
        domains: "accounts.google|accountprotection|account-security",
    },
    DefaultTopic {
        id: "social",
        strong: "ti ha inviato un messaggio|messaggi non letti|messaggio non letto|ha pubblicato|ha condiviso un post|ha aggiunto un commento|ha commentato|ha aggiunto una reazione|suggerimento di amicizia|richiesta di amicizia|contatto suggerito|nuovo contatto nella tua rete|che potresti conoscere|hanno aggiunto storie|is in your phone contacts|nuovo follower|ha iniziato a seguirti|friend request|mentioned you|tagged you|post di",
        weak: "commento|follower|storie|amici|gruppo|profilo|post|reel",
        domains: "facebook|instagram|tiktok|twitter|x.com|linkedin|pinterest|reddit|threads|snapchat|discord|telegram",
    },
    DefaultTopic {
        id: "promo",
        strong: "black friday|cyber monday|codice sconto|codici sconto|coupon|offerta flash|offerta lampo|sconti|di sconto|saldi|in offerta|solo per oggi|solo oggi|ultime ore|spedizione gratis|spedizione gratuita|prezzo piu basso|avviso prezzo|cashback|% extra|promo|vinci un|puoi vincere|in palio|in regalo|un regalo|% off|sale ends|last chance|free shipping|rabatt|gutschein|gratis",
        weak: "offert|sconto|risparmi|regalo|regali|gratuit|premio|punti|esclusiv|concorso|novita|approfitta|affrettati|scopri|natale|buone feste|carrello|deal|sale|angebot",
        domains: "marketing|promo|newsletter|dem.|news.|email.|reply.|deals.|offers.|offerte.|selections.|newarrival.|mkt.|comms.|engage.|temuemail|aliexpress",
    },
    DefaultTopic {
        id: "travel",
        strong: "carta d'imbarco|check-in online|il tuo volo|la tua prenotazione|prenotazione confermata|conferma prenotazione|conferma della prenotazione|biglietto elettronico|il tuo viaggio|il tuo biglietto|boarding pass|your flight|your booking|your trip|itinerar|bordkarte|ihre buchung",
        weak: "volo|treno|hotel|viaggio|prenotazione|biglietto|aeroporto|partenza|flight|booking|reise",
        domains: "booking.com|airbnb|ryanair|easyjet|trenitalia|italotreno|ita-airways|wizzair|flixbus|expedia|trainline|lufthansa|volotea|omio",
    },
    DefaultTopic {
        id: "events",
        strong: "notifica:|invito:|invito aggiornato|evento annullato|promemoria appuntamento|conferma appuntamento|conferma dell'appuntamento|il tuo appuntamento|convocazione|invitation:|updated invitation|appointment|terminbestatigung|einladung:",
        weak: "appuntamento|riunione|promemoria|evento|calendario|webinar|meeting|reminder|termin",
        domains: "calendar|calendly|doodle|eventbrite|zoom.us",
    },
    DefaultTopic {
        id: "paperwork",
        strong: "conciliazione|agenzia delle entrate|cassetto fiscale|dichiarazione dei redditi|modello 730|cartella esattoriale|posta certificata|firma digitale|firma del contratto|contratto da firmare|documento da firmare|nuovo documento|nuovi documenti|pagopa|la tua pratica|numero di pratica|protocollo n|il tuo caso|diritto di recesso|udienza|bando di concorso|esito della domanda",
        weak: "pratica|documento|contratto|modulo|certificato|istanza|ricorso|comune di|ministero|tribunale|polizza|assicurazione|adeguatezza",
        domains: "gov.it|agcom|inps|inail|agenziaentrate|comune.|regione.|pec.|legalmail|aruba|docusign",
    },
    DefaultTopic {
        id: "tech",
        strong: "run failed|build failed|pull request|deploy|monitor is|is down|is up|cron job|cronjob|workflow|dns record|ssl certificate|certificato ssl|dominio in scadenza|rinnovo del dominio|backup|uptime|incident|pipeline",
        weak: "server|repository|commit|errore|dominio|hosting|api|issue|release|log|alert",
        domains: "github|gitlab|uptimerobot|cron-job|sentry|netdata|cloudflare|register.it|namesilo|godaddy|docker|digitalocean|hetzner|ovh|bitbucket|atlassian",
    },
    DefaultTopic {
        id: "games",
        strong: "lista dei desideri di|giochi gratis|gioco gratis|nuovo personaggio|season pass|pre-registra|free game|early access",
        weak: "gioco|giochi|gaming|giocator|anime|manga|episodio|personaggio|steam|playstation|xbox|nintendo|game",
        domains: "steam|epicgames|playstation|xbox|nintendo|hoyoverse|ubisoft|ea.com|riotgames|blizzard|gog.com|instant-gaming|perfectworld|myanimelist|crunchyroll|twitch",
    },
];
pub(super) fn name_of(id: &str) -> Option<String> {
    Some(match id {
        "work" => tr!("Lavoro"),
        "orders" => tr!("Acquisti e spedizioni"),
        "market" => tr!("Annunci e vendite"),
        "bank" => tr!("Banca e pagamenti"),
        "bills" => tr!("Bollette e fatture"),
        "payslip" => tr!("Busta paga"),
        "security" => tr!("Sicurezza e codici"),
        "social" => tr!("Social"),
        "promo" => tr!("Promozioni"),
        "travel" => tr!("Viaggi"),
        "events" => tr!("Appuntamenti"),
        "paperwork" => tr!("Documenti e pratiche"),
        "tech" => tr!("Avvisi tecnici"),
        "games" => tr!("Giochi e svago"),
        _ => return None,
    })
}
/// Where a message really comes from: forwarding services hide it inside the address ("news_at_shop.example_x-y-z@duck.com").
pub(super) fn domain(r: &Summary) -> String {
    let a = r.from.first().map(|a| a.address.to_lowercase()).unwrap_or_default();
    let (name, d) = a.rsplit_once('@').unwrap_or(("", ""));
    match name.split_once("_at_").and_then(|(_, x)| x.split('_').next()).filter(|x| x.contains('.')) {
        Some(real) => real.into(),
        None => d.into(),
    }
}
pub(super) fn starts_with_words(t: &str, p: &str) -> bool {
    crate::rules::contains_word(t, p)
}

/// The clues of all categories by their first three bytes: a message is read once, not once per clue.
pub(super) type Entries = HashMap<[u8; 3], Vec<(usize, bool, usize, &'static str)>>;
pub(super) static INDEX: LazyLock<(Entries, usize)> = LazyLock::new(|| {
    let (mut m, mut n) = (Entries::new(), 0);
    for (i, s) in DEFAULTS.iter().enumerate() {
        for (strong, l) in [(true, s.strong), (false, s.weak)] {
            for p in l.split('|') {
                let b = p.as_bytes();
                m.entry([b[0], b[1], b[2]]).or_default().push((i, strong, n, p));
                n += 1
            }
        }
    }
    (m, n)
});
/// "bank" is also "webank", but "ing.com" isn't "booking.com": with a dot whole pieces are compared, short names begin or end one.
pub(super) fn in_domain(domain: &str, d: &str) -> bool {
    let entire = format!(".{domain}.");
    if d.contains('.') {
        return entire.contains(&if d.ends_with('.') { format!(".{d}") } else { format!(".{d}.") });
    }
    d.len() >= 5 && domain.contains(d) || entire.contains(&format!(".{d}")) || entire.contains(&format!("{d}."))
}
/// The built-in category with the most clues, how many and how far ahead of the second.
pub(super) fn hints(r: &Summary, domain: &str) -> Option<(u8, f32, f32)> {
    let (items, how_many) = &*INDEX;
    let mut points = vec![(0.0f32, 0.0f32); DEFAULTS.len()];
    let mut counted = vec![false; *how_many];
    let subject = fold(&r.subject);
    for (t, worth) in [(subject.as_str(), 1.0), (&fold(&r.snippet), 0.4)] {
        let mut before = ' ';
        for (i, c) in t.char_indices() {
            if (!c.is_alphanumeric() || !before.is_alphanumeric())
                && let Some(b) = t.as_bytes().get(i..i + 3)
                && let Some(l) = items.get(b)
            {
                for &(topic, strong, n, p) in l {
                    if !counted[n] && t[i..].starts_with(p) {
                        counted[n] = true;
                        if strong { points[topic].0 += 3.0 * worth } else { points[topic].1 += worth }
                    }
                }
            }
            before = c;
        }
    }
    let name = r.from.first().and_then(|a| a.address.split('@').next()).unwrap_or("").to_lowercase();
    let mut l: Vec<(u8, f32)> = DEFAULTS
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut n = points[i].0.min(5.0) + points[i].1.min(2.0);
            if s.domains.split('|').any(|d| in_domain(domain, d) || d.len() > 3 && name.starts_with(d)) {
                n += if s.id == "promo" { 1.0 } else { 2.0 }
            }
            // A newsletter is more often an advertisement than a matter of the bank or of the shop that sent it.
            if s.id == "promo" && n > 0.0 {
                if r.category == Category::Newsletter {
                    n += 1.5
                }
                if subject.contains(['%', '🎁', '🔥', '🚨', '⏰']) {
                    n += 1.0
                }
            }
            (i as u8, n)
        })
        .collect();
    l.sort_by(|a, b| b.1.total_cmp(&a.1));
    (l[0].1 > 0.0).then(|| (l[0].0, l[0].1, l[0].1 - l[1].1))
}
