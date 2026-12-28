//! Categories ("Lavoro", "Banca", "Bollette"…): which one each received message belongs to. In order: what the user said about
//! that message, their rules, what they said about the sender, the built-in clues, and finally a Bayesian model for what the
//! clues don't recognise. Each message is read once, when it arrives or when the server has nothing better to do
//! (`aggiorna_argomenti` in `mailbox.rs`); what stays is the link between message and category (`links.rs`) and what the model
//! learned from it, never the message.
use crate::{cache::aspetta, crypto::Chiavi, db::Archivio, error::{Errore, Esito}, links::{self, Legame, Noto, Nuovo}, mailbox::Posta, rules::{Regola, piana}, spam, types::{Categoria, Rif, Riepilogo}};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, sync::{Arc, LazyLock, Mutex, MutexGuard}};

pub const MASSIMO: usize = 40;
/// What the user said, remembered at most: the oldest go.
const MAX_DETTI: usize = 3000;
/// Words the model remembers at most: past these the rarest go.
const MAX_PAROLE: usize = 30_000;
/// After learning from this many messages, those left without a clear category are looked at once more.
const SCUOLA: u32 = 2000;
/// Senders without a category that are remembered, to propose one.
const MAX_SOLI: usize = 400;
/// After a change of rules, this many messages are looked at right away, if their rows are at hand.
const SUBITO: usize = 1000;
/// A message the user moved by hand counts as this many.
const DI_MANO: f32 = 6.0;
/// The folder that means "the messages of this category", followed by its id.
pub const CARTELLA: &str = "\\Topic:";
/// How sure the clues must be to decide, and to teach the model.
const DECIDE: f32 = 2.0;
const INSEGNA: f32 = 3.0;
/// How sure the model must be.
const SICURO: f32 = 0.85;

/// A built-in category. `forti`: on their own they are enough; `deboli`: they add up; `domini`: pieces of the sender's domain.
struct Serie { id: &'static str, forti: &'static str, deboli: &'static str, domini: &'static str }
/// Beginnings of words, without accents, separated by `|`.
const SERIE: &[Serie] = &[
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
fn nome_di(id: &str) -> Option<String> {
    Some(match id {
        "work" => tr!("Lavoro"), "orders" => tr!("Acquisti e spedizioni"), "market" => tr!("Annunci e vendite"), "bank" => tr!("Banca e pagamenti"), "bills" => tr!("Bollette e fatture"), "payslip" => tr!("Busta paga"),
        "security" => tr!("Sicurezza e codici"), "social" => tr!("Social"), "promo" => tr!("Promozioni"), "travel" => tr!("Viaggi"), "events" => tr!("Appuntamenti"),
        "paperwork" => tr!("Documenti e pratiche"), "tech" => tr!("Avvisi tecnici"), "games" => tr!("Giochi e svago"), _ => return None,
    })
}

/// `name` empty: a built-in category with its own name, in the reader's language.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Argomento { pub id: String, #[serde(default)] pub name: String, #[serde(default)] pub rules: Vec<Regola>, /** Kept, but out of the menu. */ #[serde(default)] pub hidden: bool }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scelte {
    pub on: bool,
    pub topics: Vec<Argomento>,
    /// Fingerprint of a message or of a sender -> category; empty: none.
    #[serde(default)]
    pub said: Vec<(String, String)>,
}
impl Default for Scelte {
    fn default() -> Self { Scelte { on: true, topics: SERIE.iter().map(|s| Argomento { id: s.id.into(), name: String::new(), rules: vec![], hidden: false }).collect(), said: vec![] } }
}
impl Scelte {
    /// Built-in categories that were deleted come back, where they were at first; the others stay.
    fn rimetti(&mut self) {
        let (mut nuove, mut mie): (Vec<_>, Vec<_>) = (Scelte::default().topics, std::mem::take(&mut self.topics));
        for n in &mut nuove { if let Some(i) = mie.iter().position(|m| m.id == n.id) { *n = mie.remove(i) } }
        nuove.extend(mie);
        self.topics = nuove;
    }
    fn dice(&mut self, chi: String, cosa: &str) {
        self.said.retain(|x| x.0 != chi);
        self.said.push((chi, cosa.into()));
        let troppe = self.said.len().saturating_sub(MAX_DETTI);
        self.said.drain(..troppe);
    }
}

fn esa(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
/// FNV-1a. What was learned stays on disk: it must give the same number forever, which the standard library doesn't promise.
fn conta(p: &str) -> u32 { let h = p.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)); (h ^ (h >> 32)) as u32 }
/// Where a message really comes from: forwarding services hide it inside the address ("news_at_shop.example_x-y-z@duck.com").
fn dominio(r: &Riepilogo) -> String {
    let a = r.from.first().map(|a| a.address.to_lowercase()).unwrap_or_default();
    let (nome, d) = a.rsplit_once('@').unwrap_or(("", ""));
    match nome.split_once("_at_").and_then(|(_, x)| x.split('_').next()).filter(|x| x.contains('.')) { Some(vero) => vero.into(), None => d.into() }
}
fn inizia(t: &str, p: &str) -> bool { crate::rules::contiene(t, p) }

/// The clues of all categories by their first three bytes: a message is read once, not once per clue.
type Voci = HashMap<[u8; 3], Vec<(usize, bool, usize, &'static str)>>;
static INDICE: LazyLock<(Voci, usize)> = LazyLock::new(|| {
    let (mut m, mut n) = (Voci::new(), 0);
    for (i, s) in SERIE.iter().enumerate() {
        for (forte, l) in [(true, s.forti), (false, s.deboli)] {
            for p in l.split('|') { let b = p.as_bytes(); m.entry([b[0], b[1], b[2]]).or_default().push((i, forte, n, p)); n += 1 }
        }
    }
    (m, n)
});
/// "bank" is also "webank", but "ing.com" isn't "booking.com": with a dot whole pieces are compared, short names begin or end one.
fn nel_dominio(dominio: &str, d: &str) -> bool {
    let intero = format!(".{dominio}.");
    if d.contains('.') { return intero.contains(&if d.ends_with('.') { format!(".{d}") } else { format!(".{d}.") }) }
    d.len() >= 5 && dominio.contains(d) || intero.contains(&format!(".{d}")) || intero.contains(&format!("{d}."))
}
/// The built-in category with the most clues, how many and how far ahead of the second.
fn indizi(r: &Riepilogo, dominio: &str) -> Option<(u8, f32, f32)> {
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

/// Multinomial Bayes over the same clues as the spam filter. The class with an empty name is "none".
#[derive(Default, Serialize, Deserialize)]
struct Modello { classi: Vec<String>, quanti: Vec<f32>, parole: HashMap<u32, Vec<(u16, f32)>> }
impl Modello {
    fn parole_di(r: &Riepilogo) -> Vec<u32> { spam::indizi(r).iter().map(|p| conta(p)).chain([conta(&format!("v:{}", dominio(r)))]).collect() }
    /// With a negative weight it forgets.
    fn impara(&mut self, classe: &str, parole: &[u32], peso: f32) {
        let c = self.classi.iter().position(|x| x == classe).unwrap_or_else(|| { self.classi.push(classe.into()); self.quanti.push(0.0); self.classi.len() - 1 });
        self.quanti[c] = (self.quanti[c] + peso).max(0.0);
        for p in parole {
            let l = self.parole.entry(*p).or_default();
            match l.iter_mut().find(|x| x.0 as usize == c) { Some(x) => x.1 = (x.1 + peso).max(0.0), None if peso > 0.0 => l.push((c as u16, peso)), None => {} }
        }
        if self.parole.len() > MAX_PAROLE + MAX_PAROLE / 4 { self.asciuga() }
    }
    fn peso(l: &[(u16, f32)]) -> f32 { l.iter().map(|x| x.1).sum() }
    /// The rarest words say the least and take most of the room.
    fn asciuga(&mut self) {
        let mut pesi: Vec<f32> = self.parole.values().map(|l| Self::peso(l)).collect();
        pesi.sort_unstable_by(f32::total_cmp);
        let soglia = pesi[pesi.len() - MAX_PAROLE];
        self.parole.retain(|_, l| Self::peso(l) > soglia);
        self.parole.shrink_to_fit();
    }
    fn dimentica(&mut self, classe: &str) {
        let Some(c) = self.classi.iter().position(|x| x == classe) else { return };
        // Its number stays taken, by a name nobody has.
        (self.classi[c], self.quanti[c]) = ("-".into(), 0.0);
        self.parole.retain(|_, l| { l.retain(|x| x.0 as usize != c); !l.is_empty() });
    }
    fn dice(&self, parole: &[u32]) -> Option<&str> {
        let tutti: f32 = self.quanti.iter().sum();
        let note: Vec<(f32, &Vec<(u16, f32)>)> = parole.iter().filter_map(|p| self.parole.get(p)).map(|w| (Self::peso(w), w))
            // Seen only once a word says nothing yet.
            .filter(|x| x.0 >= 2.0).map(|(p, w)| (p / tutti, w)).collect();
        if note.len() < 3 { return None }
        let quante = |w: &[(u16, f32)], c: usize| w.iter().find(|x| x.0 as usize == c).map_or(0.0, |x| x.1);
        let mut l: Vec<(usize, f32)> = self.quanti.iter().enumerate().filter(|(_, q)| **q >= 3.0).map(|(c, q)| {
            // Against how common the word is everywhere: with a fixed floor the categories with few messages would take all the rest.
            let s: f32 = note.iter().map(|(p, w)| ((quante(w, c) + 2.0 * p) / ((q + 2.0) * p)).ln()).sum();
            // The words of a message go together: counted in full they would always give certainties.
            (c, (q / tutti).ln() + s * 0.35)
        }).collect();
        l.sort_by(|a, b| b.1.total_cmp(&a.1));
        let (primo, alto) = *l.first()?;
        let p = 1.0 / l.iter().map(|x| (x.1 - alto).exp()).sum::<f32>();
        // Most of its words must have been seen there: being unlike everything else isn't enough.
        let sue = note.iter().filter(|(_, w)| quante(w, primo) >= 1.0).count();
        (!self.classi[primo].is_empty() && p >= SICURO && sue * 3 >= note.len() * 2).then(|| self.classi[primo].as_str())
    }
}

fn corta(i: &[u8]) -> u64 { i.iter().take(8).fold(0, |n, b| n << 8 | *b as u64) }
/// The same from how it is written among the choices.
fn corta_da(s: &str) -> u64 { s.get(..16).and_then(|s| u64::from_str_radix(s, 16).ok()).unwrap_or(0) }

/// Category and sender as numbers, for the links. Zero is no category.
fn numero(k: &Chiavi, u: &str, id: &str) -> i64 { if id.is_empty() { 0 } else { corta(&spam::impronta(k, u, &format!("topic:{id}"))) as i64 | 1 } }
/// Common mail services: the domain says nothing about who writes.
const COMUNI: &[&str] = &["gmail.com", "outlook.com", "hotmail.com", "yahoo.com", "icloud.com", "libero.it", "duck.com", "live.com", "virgilio.it"];

/// What is needed of a message to choose its category.
struct Voce {
    dominio: String,
    /// Fingerprints of the message and of its sender, as in what the user said.
    questo: u64, mittente: u64,
    mio: bool, risposto: bool,
    /// Categories given by a rule or, for those added by hand without rules, by their name in the subject.
    regola: Option<String>, nome: Option<String>,
    indizio: Option<(u8, f32, f32)>, parole: Vec<u32>,
}
/// What stays of the messages read, for the next ones.
#[derive(Default, Serialize, Deserialize)]
struct Appreso {
    modello: Modello,
    /// Domains whose mail is in no category, and how much of it.
    soli: HashMap<String, u32>,
    lezioni: u32,
    /// The messages read when little was known were looked at once more.
    maturo: bool,
    /// All the mail has been gone through at least once.
    completo: bool,
}
/// Everything known about a user's categories.
pub struct Stato { scelte: Scelte, detti: HashMap<u64, String>, miei: HashSet<String>, appreso: Appreso, /** Something learned, not on disk yet. */ cambiato: bool }
impl Stato {
    fn nuovo(scelte: Scelte, miei: HashSet<String>, appreso: Appreso) -> Self { Stato { detti: Self::detti(&scelte), scelte, miei, appreso, cambiato: false } }
    fn detti(s: &Scelte) -> HashMap<u64, String> { s.said.iter().map(|x| (corta_da(&x.0), x.1.clone())).collect() }
    fn ce(&self, id: &str) -> bool { self.scelte.topics.iter().any(|t| t.id == id) }
    fn voce(&self, db: &Archivio, u: &str, r: &Riepilogo) -> Voce {
        let mio = r.draft || r.from.first().is_some_and(|a| self.miei.contains(&a.address.to_lowercase()));
        let d = dominio(r);
        let (regola, nome) = self.regole(r);
        Voce {
            mio, risposto: r.answered && r.category == Categoria::Person, questo: corta(&spam::quale(db.chiavi(), u, r)), mittente: spam::mittente(db.chiavi(), u, r).map_or(0, |m| corta(&m)),
            regola, nome, indizio: if mio { None } else { indizi(r, &d) }, parole: if mio { vec![] } else { Modello::parole_di(r) }, dominio: d,
        }
    }
    fn regole(&self, r: &Riepilogo) -> (Option<String>, Option<String>) {
        if !self.scelte.topics.iter().any(Argomento::guarda) { return (None, None) }
        let (oggetto, testo) = (piana(&r.subject), piana(&r.snippet));
        (self.scelte.topics.iter().find(|t| t.rules.iter().any(|x| x.vale(r, Some(&testo)) == Some(true))).map(|t| t.id.clone()),
            self.scelte.topics.iter().find(|t| t.per_nome() && inizia(&oggetto, &piana(&t.name))).map(|t| t.id.clone()))
    }
    /// What the user said, or what the rules say, and which of the two. Empty: said to be in none.
    fn deciso<'a>(&'a self, v: &'a Voce) -> Option<(&'a str, u8)> {
        let detto = |k: u64| self.detti.get(&k).filter(|t| t.is_empty() || self.ce(t)).map(String::as_str);
        detto(v.questo).map(|t| (t, links::DETTO)).or_else(|| v.regola.as_deref().map(|t| (t, links::REGOLA)))
            .or_else(|| detto(v.mittente).map(|t| (t, links::MITTENTE))).or_else(|| v.nome.as_deref().map(|t| (t, links::NOME)))
    }
    /// The category and the reason. It may be one the user deleted: it still takes its messages, which must not end up in the
    /// second best, and has them back at once if it returns. Whoever shows it checks that it's there.
    fn scegli<'a>(&'a self, v: &'a Voce) -> (&'a str, u8) {
        if v.mio { return ("", links::MIO) }
        if let Some(x) = self.deciso(v) { return x }
        let i = v.indizio.map(|(s, n, stacco)| (SERIE[s as usize].id, n, stacco));
        if let Some((id, n, stacco)) = i && n >= INSEGNA && stacco >= 1.0 { return (id, links::INDIZI) }
        // Someone writing in person isn't put away on a hunch.
        if v.risposto { return ("", links::NIENTE) }
        self.appreso.modello.dice(&v.parole).or_else(|| i.filter(|(_, n, stacco)| *n >= DECIDE && *stacco > 0.5).map(|x| x.0)).map_or(("", links::NIENTE), |t| (t, links::IPOTESI))
    }
    fn classifica(&self, db: &Archivio, u: &str, r: &Riepilogo) -> Option<String> { let v = self.voce(db, u, r); Some(self.scegli(&v).0).filter(|t| self.ce(t)).map(Into::into) }
    /// What a message teaches: only those that are sure do.
    fn lezione(&self, v: &Voce) -> Option<(String, f32)> {
        if v.mio { return None }
        match (self.deciso(v), v.indizio) {
            // A rule already says it all, and what it taught would outlive it.
            (Some((_, links::REGOLA | links::NOME)), _) => None,
            (Some((t, _)), _) => Some((t.into(), DI_MANO)),
            (None, Some((s, n, stacco))) if n >= INSEGNA && stacco >= 1.0 => Some((SERIE[s as usize].id.into(), 1.0)),
            // Hardly any clue: probably none of these. It counts less, it may just be a category not recognised yet.
            (None, None | Some((_, ..1.0, _))) => Some((String::new(), 0.4)),
            _ => None,
        }
    }
    fn impara(&mut self, v: &Voce, segno: f32) {
        let Some((t, peso)) = self.lezione(v) else { return };
        self.appreso.modello.impara(&t, &v.parole, peso * segno);
        self.cambiato = true;
    }
    /// A sender with one message more, or less, in no category.
    fn solo(&mut self, dominio: &str, uno_in_piu: bool) {
        if dominio.is_empty() || COMUNI.contains(&dominio) { return }
        let l = &mut self.appreso.soli;
        if !uno_in_piu { if let Some(n) = l.get_mut(dominio) { *n = n.saturating_sub(1) } return }
        *l.entry(dominio.into()).or_default() += 1;
        if l.len() > MAX_SOLI * 2 {
            let mut n: Vec<u32> = l.values().copied().collect();
            n.sort_unstable();
            let soglia = n[n.len() - MAX_SOLI];
            // Among the equal ones, those of the message in hand stay.
            l.retain(|d, x| *x > soglia || d == dominio);
        }
    }
    /// The link for a message, unless there is already a good one. Learns from it the first time.
    fn lega(&mut self, db: &Archivio, u: &str, r: &Riepilogo, noto: Option<Noto>) -> Option<Nuovo> {
        if noto.is_some_and(|n| !n.ancora) { return None }
        let v = self.voce(db, u, r);
        let (id, come) = { let (t, c) = self.scegli(&v); (t.to_string(), c) };
        match noto {
            None => { self.impara(&v, 1.0); self.appreso.lezioni = self.appreso.lezioni.saturating_add(1); if come == links::NIENTE { self.solo(&v.dominio, true) } }
            Some(n) => {
                // The rule that decided is gone: only now it has something to teach.
                if matches!(n.come, links::NOME | links::REGOLA) { self.impara(&v, 1.0) }
                if n.come == links::NIENTE && come != links::NIENTE { self.solo(&v.dominio, false) }
            }
        }
        Some(Nuovo { uid: r.uid, arrivo: r.arrivo, letto: r.seen, topic: numero(db.chiavi(), u, &id), mittente: v.mittente as i64, come })
    }
    /// Senders with a lot of mail in no category: one of their own can be proposed.
    fn proposte(&self) -> Vec<Value> {
        let gia = |d: &str| self.scelte.topics.iter().flat_map(|t| &t.rules).flat_map(|r| &r.conditions).any(|c| c.words.to_lowercase().contains(d));
        let mut l: Vec<(&str, u32)> = self.appreso.soli.iter().map(|(d, n)| (d.as_str(), *n)).filter(|(d, n)| *n >= 8 && !gia(d)).collect();
        l.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        l.into_iter().take(4).map(|(d, n)| {
            let pezzi: Vec<&str> = d.split('.').collect();
            let nome = pezzi[pezzi.len().saturating_sub(2)];
            let mut c = nome.chars();
            json!({"name": c.next().map(|p| p.to_uppercase().chain(c).collect::<String>()).unwrap_or_default(), "words": d, "count": n})
        }).collect()
    }
}
impl Argomento {
    /// A category added by hand works by its name too, until it has rules.
    fn per_nome(&self) -> bool { self.rules.is_empty() && nome_di(&self.id).is_none() && self.name.chars().count() >= 4 }
    fn guarda(&self) -> bool { !self.rules.is_empty() || self.per_nome() }
}

/// One state per user, made when first needed. Whoever holds it may ask the store, never the other way round.
#[derive(Default)]
pub struct Argomenti { stati: Mutex<HashMap<String, Arc<Mutex<Option<Stato>>>>> }
fn blocca<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
fn miei(db: &Archivio, u: &str) -> Esito<HashSet<String>> { Ok(db.caselle(u)?.iter().map(|c| c.email.to_lowercase()).collect()) }
type Cartella = (String, String, String);
fn per_cartella<'a>(l: impl Iterator<Item = &'a Riepilogo>) -> HashMap<Cartella, Vec<&'a Riepilogo>> {
    let mut o: HashMap<Cartella, Vec<&Riepilogo>> = HashMap::new();
    for r in l { o.entry((r.account_id.clone(), r.folder.clone(), r.uid_validity.clone())).or_default().push(r) }
    o
}
impl Argomenti {
    fn con<T>(&self, db: &Archivio, u: &str, f: impl FnOnce(&mut Stato) -> Esito<T>) -> Esito<T> { aspetta(|| {
        let s = blocca(&self.stati).entry(u.into()).or_default().clone();
        let mut s = blocca(&s);
        if s.is_none() { *s = Some(Stato::nuovo(db.argomenti(u)?.unwrap_or_default(), miei(db, u)?, db.appreso(u).unwrap_or_default())) }
        f(s.as_mut().expect("appena fatto"))
    }) }
    /// The category of each row: the one it was given, or for those not looked at yet the one it would get.
    pub fn segna(&self, db: &Archivio, u: &str, l: &mut [Riepilogo]) -> Esito<()> { self.con(db, u, |s| {
        if !s.scelte.on || l.is_empty() { return Ok(()) }
        let nomi: HashMap<i64, &str> = s.scelte.topics.iter().map(|t| (numero(db.chiavi(), u, &t.id), t.id.as_str())).collect();
        let mut noti: HashMap<(String, String, u32), i64> = HashMap::new();
        for ((c, f, v), righe) in per_cartella(l.iter()) {
            let Some(n) = db.luogo(&c, &f, &v)? else { continue };
            for (uid, x) in db.legami(n, &righe.iter().map(|r| r.uid).collect::<Vec<_>>())? { noti.insert((c.clone(), f.clone(), uid), x.topic); }
        }
        for r in l {
            r.topic = match noti.get(&(r.account_id.clone(), r.folder.clone(), r.uid)) { Some(t) => nomi.get(t).map(|t| t.to_string()), None => s.classifica(db, u, r) };
        }
        Ok(())
    }) }
    /// Rows just read: those in a folder that is being sorted get their link.
    pub fn arrivate(&self, db: &Archivio, u: &str, l: &[Riepilogo]) -> Esito<()> { self.con(db, u, |s| {
        if !s.scelte.on { return Ok(()) }
        for ((c, f, v), righe) in per_cartella(l.iter()) {
            let Some(n) = db.luogo(&c, &f, &v)? else { continue };
            let noti = db.legami(n, &righe.iter().map(|r| r.uid).collect::<Vec<_>>())?;
            let nuovi: Vec<Nuovo> = righe.iter().filter_map(|r| s.lega(db, u, r, noti.get(&r.uid).copied())).collect();
            db.metti_legami(n, &nuovi)?;
        }
        Ok(())
    }) }
    /// Turned on? Its own addresses may have changed since the last time.
    pub fn accese(&self, db: &Archivio, u: &str) -> Esito<bool> { self.con(db, u, |s| { s.miei = miei(db, u)?; Ok(s.scelte.on) }) }
    /// Those read when little was known have to be looked at again, once: true if this is the moment. `finita`: there is nothing left to read.
    pub fn matura(&self, db: &Archivio, u: &str, finita: bool) -> Esito<bool> { self.con(db, u, |s| {
        if s.appreso.maturo || !finita && s.appreso.lezioni < SCUOLA { return Ok(false) }
        db.riguarda(u, links::NIENTE, links::IPOTESI)?;
        (s.appreso.maturo, s.cambiato) = (true, true);
        Ok(true)
    }) }
    /// What was learned goes to disk, if there is something new.
    pub fn tieni(&self, db: &Archivio, u: &str, finita: bool) -> Esito<()> { self.con(db, u, |s| {
        if finita && !s.appreso.completo { (s.appreso.completo, s.cambiato) = (true, true) }
        if s.cambiato { db.salva_appreso(u, &s.appreso)?; s.cambiato = false }
        Ok(())
    }) }
}

fn cursore_di(l: &Legame) -> String { format!("{}:{}:{}", l.arrivo, l.luogo, l.uid) }
fn leggi_cursore(c: &str) -> Option<links::Segno> { let mut p = c.split(':'); let o = (p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?); p.next().is_none().then_some(o) }

impl Posta {
    pub async fn argomenti_di(&self, u: &str) -> Esito<Value> {
        self.argomenti.con(&self.db, u, |s| {
            let topics = s.scelte.topics.iter().map(|t| {
                let (tutti, nuovi) = if s.scelte.on { self.db.conta_legami(numero(self.db.chiavi(), u, &t.id))? } else { (0, 0) };
                Ok(json!({"id": t.id, "name": if t.name.is_empty() { nome_di(&t.id).unwrap_or_default() } else { t.name.clone() }, "builtin": nome_di(&t.id).is_some(), "hidden": t.hidden, "rules": t.rules, "total": tutti, "unread": nuovi}))
            }).collect::<Esito<Vec<Value>>>()?;
            let tolte = SERIE.iter().filter(|x| !s.ce(x.id)).count();
            Ok(json!({"on": s.scelte.on, "available": true, "topics": topics, "suggestions": if s.scelte.on { s.proposte() } else { vec![] }, "removed": tolte, "preparing": s.scelte.on && !s.appreso.completo}))
        })
    }
    /// The number of a category, if it's there and they are on.
    fn numero_di(&self, u: &str, quale: &str) -> Esito<Option<i64>> { self.argomenti.con(&self.db, u, |s| Ok((s.scelte.on && s.ce(quale)).then(|| numero(self.db.chiavi(), u, quale)))) }
    /// The messages of a category, from all mailboxes, newest first: which ones is known here, the rows come from the mail servers.
    pub async fn di_argomento(&self, u: &str, quale: &str, cursore: Option<&str>, limite: usize, non_letti: bool, testo: &str, solo: Option<&HashSet<String>>) -> Esito<Value> {
        let mut dopo = match cursore { None => None, Some(c) => Some(leggi_cursore(c).ok_or_else(|| Errore::Dati(tr!("Richiesta non valida")))?) };
        let (mut m, mut errori, mut altri) = (vec![], vec![], None);
        let Some(n) = self.numero_di(u, quale)? else { return Ok(json!({"messages": [], "related": [], "cursor": null, "errors": [], "reset": false})) };
        // Searching, the mail servers say which messages match, folder by folder.
        let trovate = if testo.trim().is_empty() { None } else { let (t, e) = self.cerca_nei_luoghi(u, self.db.luoghi_di(n)?.into_iter().filter(|x| solo.is_none_or(|s| s.contains(&x.casella))).collect(), testo, non_letti).await; errori = e; Some(t) };
        // Deleted elsewhere, the messages of a whole page may be gone: then the next one is read.
        for _ in 0..5 {
            let mut l: Vec<Legame> = vec![];
            while l.len() <= limite {
                let quanti = if trovate.is_some() || solo.is_some() { 1000 } else { limite + 1 };
                let p = self.db.pagina_legami(n, dopo, quanti, non_letti)?;
                let ultima = p.len() < quanti;
                dopo = p.last().map(|x| (x.arrivo, x.luogo, x.uid)).or(dopo);
                l.extend(p.into_iter().filter(|x| solo.is_none_or(|s| s.contains(&x.casella)) && trovate.as_ref().is_none_or(|t| t.get(&x.luogo).is_some_and(|t| t.contains(&x.uid)))));
                if ultima || trovate.is_none() && solo.is_none() { break }
            }
            altri = l.get(limite).and_then(|_| l.get(limite - 1)).map(cursore_di);
            l.truncate(limite);
            dopo = altri.as_deref().and_then(leggi_cursore);
            let (righe, e) = self.righe_dei_legami(u, l).await;
            m = righe;
            for e in e { if !errori.contains(&e) { errori.push(e) } }
            if !m.is_empty() || altri.is_none() || !errori.is_empty() { break }
        }
        self.rifinisci(u, &mut m)?;
        Ok(json!({"messages": m, "related": [], "cursor": altri, "errors": errori, "reset": false}))
    }
    /// The unread messages of a category, the newest first.
    pub fn da_leggere_di(&self, u: &str, quale: &str) -> Esito<Vec<Rif>> {
        let Some(n) = self.numero_di(u, quale)? else { return Ok(vec![]) };
        Ok(self.db.pagina_legami(n, None, 1000, true)?.into_iter().map(|x| Rif { account_id: x.casella, folder: x.cartella, uid: x.uid, uid_validity: x.validita }).collect())
    }
    /// Changes the user's choices. What follows from them is seen at once for the latest messages; the others wait for a quiet moment.
    pub async fn cambia_argomenti(&self, u: &str, f: impl FnOnce(&mut Scelte) -> Esito<()>) -> Esito<Value> {
        let riguarda = self.argomenti.con(&self.db, u, |s| {
            let mut nuove = s.scelte.clone();
            f(&mut nuove)?;
            self.db.imposta_argomenti(u, &nuove)?;
            let prima = std::mem::replace(&mut s.scelte, nuove);
            s.detti = Stato::detti(&s.scelte);
            let guarda = |s: &Scelte| s.topics.iter().filter(|t| t.guarda()).map(|t| Argomento { hidden: false, ..t.clone() }).collect::<Vec<_>>();
            let mut riguarda = guarda(&prima) != guarda(&s.scelte);
            for t in prima.topics.iter().filter(|t| !s.scelte.topics.iter().any(|x| x.id == t.id)) {
                let serie = nome_di(&t.id).is_some();
                // What a built-in one took by its own clues stays its own, in case it comes back.
                self.db.sciogli(u, numero(self.db.chiavi(), u, &t.id), if serie { links::NOME } else { links::NIENTE })?;
                if !serie { s.appreso.modello.dimentica(&t.id); s.cambiato = true }
                riguarda = true;
            }
            if riguarda { self.db.riguarda(u, links::NIENTE, links::REGOLA)? }
            Ok(riguarda)
        })?;
        if riguarda {
            let righe = self.righe_note(&self.db.da_riguardare(u, SUBITO)?);
            self.argomenti.arrivate(&self.db, u, &righe)?;
        }
        self.argomenti_di(u).await
    }
    pub async fn argomento_nuovo(&self, u: &str, nome: String, regole: Vec<Regola>) -> Esito<Value> {
        self.cambia_argomenti(u, |s| {
            if s.topics.len() >= MASSIMO { return Err(Errore::Dati(tr!("Al massimo 40 categorie"))) }
            s.topics.push(Argomento { id: crate::crypto::nuovo_id(), name: nome_pulito(&nome)?, rules: regole_pulite(regole)?, hidden: false });
            Ok(())
        }).await
    }
    pub async fn argomento_cambiato(&self, u: &str, id: &str, nome: String, regole: Vec<Regola>) -> Esito<Value> {
        self.cambia_argomenti(u, |s| {
            let t = s.topics.iter_mut().find(|t| t.id == id).ok_or_else(|| Errore::Dati(tr!("Questa categoria non c'è più")))?;
            let nome = nome_pulito(&nome)?;
            // Unchanged, a built-in one keeps following the language.
            t.name = if nome_di(id).is_some_and(|n| n == nome) { String::new() } else { nome };
            t.rules = regole_pulite(regole)?;
            Ok(())
        }).await
    }
    /// In the menu or not: the mail goes on being sorted there.
    pub async fn argomento_nel_menu(&self, u: &str, id: &str, si: bool) -> Esito<Value> {
        self.cambia_argomenti(u, |s| { s.topics.iter_mut().find(|t| t.id == id).ok_or_else(|| Errore::Dati(tr!("Questa categoria non c'è più")))?.hidden = !si; Ok(()) }).await
    }
    pub async fn argomento_via(&self, u: &str, id: &str) -> Esito<Value> {
        self.cambia_argomenti(u, |s| { s.topics.retain(|t| t.id != id); s.said.retain(|x| x.1 != id); Ok(()) }).await
    }
    pub async fn argomenti_accesi(&self, u: &str, si: bool) -> Esito<Value> { self.cambia_argomenti(u, |s| { s.on = si; Ok(()) }).await }
    pub async fn argomenti_di_serie(&self, u: &str) -> Esito<Value> { self.cambia_argomenti(u, |s| { s.rimetti(); Ok(()) }).await }
    /// The user says where a message goes; `mittente`: from now on everything from that address.
    pub async fn argomento_detto(&self, u: &str, l: &[Rif], quale: Option<String>, mittente: bool) -> Esito<Value> {
        let mut quali: HashMap<Cartella, Vec<u32>> = HashMap::new();
        for r in l.iter().take(200) {
            self.db.possiede(u, &r.account_id)?;
            quali.entry((r.account_id.clone(), r.folder.clone(), r.uid_validity.clone())).or_default().push(r.uid);
        }
        let mut righe = vec![];
        for ((c, f, v), uids) in quali { righe.extend(self.riepiloghi(u, &Rif { account_id: c, folder: f, uid: 0, uid_validity: v }, &uids).await?) }
        if righe.is_empty() { return Err(Errore::Assente(tr!("Il messaggio non c'è più"))) }
        let quale = quale.unwrap_or_default();
        self.argomenti.con(&self.db, u, |s| {
            if !quale.is_empty() && !s.ce(&quale) { return Err(Errore::Dati(tr!("Questa categoria non c'è più"))) }
            let k = self.db.chiavi();
            let voci: Vec<Voce> = righe.iter().map(|r| s.voce(&self.db, u, r)).collect();
            // What they had taught was wrong.
            for v in &voci { s.impara(v, -1.0) }
            let mut nuove = s.scelte.clone();
            for r in &righe {
                nuove.dice(esa(&spam::quale(k, u, r)), &quale);
                if mittente && let Some(m) = spam::mittente(k, u, r) { nuove.dice(esa(&m), &quale) }
            }
            self.db.imposta_argomenti(u, &nuove)?;
            (s.detti, s.scelte) = (Stato::detti(&nuove), nuove);
            for v in &voci {
                s.impara(v, 1.0);
                if mittente && v.mittente != 0 { self.db.legami_del_mittente(u, v.mittente as i64, numero(k, u, &quale))?; }
            }
            for ((c, f, val), righe) in per_cartella(righe.iter()) {
                let Some(n) = self.db.luogo(&c, &f, &val)? else { continue };
                let nuovi: Vec<Nuovo> = righe.iter().map(|r| { let v = s.voce(&self.db, u, r); let (t, come) = s.scegli(&v); Nuovo { uid: r.uid, arrivo: r.arrivo, letto: r.seen, topic: numero(k, u, t), mittente: v.mittente as i64, come } }).collect();
                self.db.metti_legami(n, &nuovi)?;
            }
            Ok(())
        })?;
        self.argomenti_di(u).await
    }
}
fn nome_pulito(n: &str) -> Esito<String> {
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    if (1..=40).contains(&n.chars().count()) { Ok(n) } else { Err(Errore::Dati(tr!("Scrivi un nome, al massimo di 40 lettere"))) }
}
fn regole_pulite(l: Vec<Regola>) -> Esito<Vec<Regola>> {
    if l.len() > 20 { return Err(Errore::Dati(tr!("Richiesta non valida"))) }
    l.into_iter().map(|r| r.pulita().ok_or_else(|| Errore::Dati(tr!("Scrivi da 1 a 10 parole o frasi, di almeno 2 lettere")))).collect()
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::{crypto::Chiavi, message::riepilogo, rules::{Condizione, Dove}};
    use std::path::Path;

    fn riga(n: u32, da: &str, oggetto: &str, testo: &str) -> Riepilogo {
        let mut r = riepilogo(format!("From: {da}\r\nSubject: {oggetto}\r\nMessage-ID: <{n}@x>\r\n\r\n").as_bytes(), Some(1000 + n as i64), 100, None);
        (r.account_id, r.folder, r.uid, r.uid_validity, r.snippet) = ("c".into(), "INBOX".into(), n, "1".into(), testo.into());
        r
    }
    fn stato(s: Scelte) -> Stato { Stato::nuovo(s, HashSet::from(["io@example.org".into()]), Appreso::default()) }
    fn archivio() -> (Archivio, String) {
        let db = Archivio::apri(Path::new(":memory:"), Arc::new(Chiavi::nuove(&"k".repeat(40)))).unwrap();
        let u = db.crea_utente("anna", None).unwrap().unwrap();
        (db, u)
    }

    #[test]
    fn riconosce_i_casi_comuni() {
        let (db, u) = archivio();
        let s = stato(Scelte::default());
        for (da, oggetto, t) in [
            ("luce@energia.example", "La tua bolletta di marzo", "bills"), ("hr@ditta.example", "Busta paga di novembre", "payslip"), ("hr@ditta.example", "Cedolino disponibile", "payslip"),
            ("no-reply@portale.example", "Nuove offerte di lavoro per te", "work"), ("shop@negozio.example", "Il tuo ordine 123 è in consegna", "orders"),
            ("a@mercatino.example", "Nuovo messaggio per bici da corsa", "market"), ("info@banca.example", "Bonifico europeo eseguito", "bank"), ("a@servizio.example", "Il tuo codice di verifica", "security"),
            ("a@rete.example", "Anna ha commentato la tua foto", "social"), ("x@negozio.example", "Black Friday: 50% di sconto", "promo"), ("volo@aerei.example", "La tua carta d'imbarco", "travel"),
            ("a@agenda.example", "Promemoria appuntamento di lunedì", "events"), ("a@ente.example", "Conciliazione: convocazione udienza", "paperwork"), ("ci@codice.example", "Run failed: main", "tech"),
        ] { assert_eq!(s.classifica(&db, &u, &riga(1, da, oggetto, "")).as_deref(), Some(t), "{oggetto}"); }
        assert_eq!(s.classifica(&db, &u, &riga(1, "marta@example.com", "Cena di sabato", "Ci vediamo alle otto?")), None);
        // One's own messages have no category.
        assert_eq!(s.classifica(&db, &u, &riga(1, "io@example.org", "La tua bolletta", "")), None);
    }
    #[test]
    fn comanda_chi_legge() {
        let (db, u) = archivio();
        let k = db.chiavi();
        let r = riga(1, "luce@energia.example", "La tua bolletta di marzo", "");
        let mut s = Scelte::default();
        s.topics.push(Argomento { id: "casa".into(), name: "Casa".into(), rules: vec![Regola { id: String::new(), all: true, conditions: vec![Condizione { dove: Dove::From, words: "@energia.example".into() }] }], hidden: false });
        // A rule wins over the clues, what was said about the message over the rule.
        assert_eq!(stato(s.clone()).classifica(&db, &u, &r).as_deref(), Some("casa"));
        s.dice(esa(&spam::quale(k, &u, &r)), "");
        assert_eq!(stato(s.clone()).classifica(&db, &u, &r), None);
        assert_eq!(stato(s.clone()).classifica(&db, &u, &riga(2, "luce@energia.example", "Altro", "")).as_deref(), Some("casa"));
        // The sender, and a category deleted afterwards.
        let mut s = Scelte::default();
        s.dice(esa(&spam::mittente(k, &u, &r).unwrap()), "bank");
        assert_eq!(stato(s.clone()).classifica(&db, &u, &riga(3, "luce@energia.example", "Ciao", "")).as_deref(), Some("bank"));
        s.topics.retain(|t| t.id != "bank");
        assert_eq!(stato(s.clone()).classifica(&db, &u, &r).as_deref(), Some("bills"));
        // Deleting a built-in one doesn't push its messages elsewhere; it can come back.
        s.topics.retain(|t| t.id != "bills");
        assert_eq!(stato(s.clone()).classifica(&db, &u, &r), None);
        s.topics.push(Argomento { id: "mia".into(), name: "Palestra".into(), rules: vec![], hidden: false });
        s.rimetti();
        assert_eq!((s.topics.len(), s.topics.last().unwrap().id.as_str()), (SERIE.len() + 1, "mia"));
        assert_eq!(stato(s).classifica(&db, &u, &riga(4, "a@b.example", "Palestra: nuovi orari", "")).as_deref(), Some("mia"));
    }
    #[test]
    fn il_modello_impara_dai_casi_sicuri() {
        let (db, u) = archivio();
        let mut s = stato(Scelte::default());
        for n in 0..12 {
            s.appreso.modello.impara("work", &Modello::parole_di(&riga(n, "Portale <avvisi@portale.example>", "Nuova offerta di lavoro", "Leggi la proposta per te")), 1.0);
            s.appreso.modello.impara("bank", &Modello::parole_di(&riga(50 + n, "Cassa <info@cassa.example>", "Bonifico eseguito", "Il movimento")), 1.0);
            s.appreso.modello.impara("", &Modello::parole_di(&riga(100 + n, "Marta <marta@example.com>", "Ciao", "Ci vediamo domani")), 0.4);
        }
        // No clue in the words, but the sender always writes about the same thing.
        assert_eq!(s.classifica(&db, &u, &riga(200, "Portale <avvisi@portale.example>", "Leggi la proposta", "")).as_deref(), Some("work"));
        assert_eq!(s.classifica(&db, &u, &riga(201, "Marta <marta@example.com>", "Ciao", "Ci vediamo sabato")), None);
        assert_eq!(s.classifica(&db, &u, &riga(202, "Ugo <ugo@example.net>", "Domanda", "Hai tempo?")), None);
    }
    #[test]
    fn poche_mail_non_ne_attirano_altre() {
        let (db, u) = archivio();
        let mut s = stato(Scelte::default());
        for n in 0..300 { s.lega(&db, &u, &riga(n, &format!("Ditta{n} <a{n}@ditta{n}.example>"), &format!("Avviso numero{n}"), "Gentile cliente, la informiamo che"), None); }
        let l: Vec<Nuovo> = (300..306).filter_map(|n| s.lega(&db, &u, &riga(n, "Luce <info@luce.example>", "La tua bolletta", "Gentile cliente, importo da pagare"), None)).collect();
        assert!(l.len() == 6 && l.iter().all(|x| x.topic == numero(db.chiavi(), &u, "bills") && x.come == links::INDIZI));
        assert_eq!(s.classifica(&db, &u, &riga(400, "Altra <x@altra.example>", "Gentile cliente", "La informiamo che cambia tutto")), None);
    }
    #[test]
    fn ogni_messaggio_insegna_una_volta_sola() {
        let (db, u) = archivio();
        let mut s = stato(Scelte::default());
        let r = riga(1, "Luce <info@luce.example>", "La tua bolletta di marzo", "");
        let x = s.lega(&db, &u, &r, None).unwrap();
        let quanti = |s: &Stato| s.appreso.modello.quanti.iter().sum::<f32>();
        let (prima, noto) = (quanti(&s), Noto { topic: x.topic, come: x.come, letto: false, ancora: false });
        assert!(s.lega(&db, &u, &r, Some(noto)).is_none());
        assert_eq!(s.lega(&db, &u, &r, Some(Noto { ancora: true, ..noto })).unwrap().topic, x.topic);
        assert_eq!(quanti(&s), prima);
        // Forgetting undoes exactly what was learned.
        let v = s.voce(&db, &u, &r);
        s.impara(&v, -1.0);
        assert_eq!(quanti(&s), 0.0);
        // A deleted built-in category keeps its messages to itself, and nobody sees them.
        s.scelte.topics.retain(|t| t.id != "bills");
        assert_eq!((s.lega(&db, &u, &r, None).unwrap().topic, s.classifica(&db, &u, &r)), (x.topic, None));
    }
    #[test]
    fn una_regola_tolta_non_lascia_traccia() {
        let (db, u) = archivio();
        let mut s = stato(Scelte::default());
        let r = riga(1, "Marta <marta@circolo.example>", "Cena di sabato", "Alle otto da me");
        s.scelte.topics.push(Argomento { id: "mia".into(), name: "Amici".into(), rules: vec![Regola { id: String::new(), all: true, conditions: vec![Condizione { dove: Dove::From, words: "marta@".into() }] }], hidden: false });
        let x = s.lega(&db, &u, &r, None).unwrap();
        assert_eq!((x.topic, x.come), (numero(db.chiavi(), &u, "mia"), links::REGOLA));
        s.scelte.topics.last_mut().unwrap().rules.clear();
        let y = s.lega(&db, &u, &r, Some(Noto { topic: x.topic, come: x.come, letto: false, ancora: true })).unwrap();
        assert_eq!((y.topic, y.come), (0, links::NIENTE));
    }
    #[test]
    fn la_memoria_ha_un_limite_e_si_rilegge_uguale() {
        let mut m = Modello::default();
        let comuni = [1, 2, 3];
        for n in 0..5000u32 { let mut p = comuni.to_vec(); p.extend((0..10).map(|i| 1000 + n * 10 + i)); m.impara("bank", &p, 1.0); }
        assert!(m.parole.len() <= MAX_PAROLE + MAX_PAROLE / 4 && comuni.iter().all(|p| m.parole.contains_key(p)));
        m.impara("mia", &comuni, 1.0);
        let b: Modello = serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
        assert!(b.parole == m.parole && b.quanti == m.quanti && b.classi == ["bank", "mia"]);
        m.dimentica("mia");
        assert!(m.parole[&1].len() == 1 && m.quanti == [5000.0, 0.0]);
        // Written on disk: it can never change.
        assert_eq!(conta("bolletta"), conta("bolletta"));
        assert_eq!(conta(""), 0xcbf2_9ce4 ^ 0x8422_2325);
    }
    #[test]
    fn propone_chi_scrive_spesso() {
        let (db, u) = archivio();
        let mut s = stato(Scelte::default());
        for n in 0..9 { s.lega(&db, &u, &riga(n, "a@circolo.example", "Ciao", "Una cosa"), None); s.lega(&db, &u, &riga(100 + n, "ugo@gmail.com", "Ciao", "Una cosa"), None); }
        assert_eq!(s.proposte(), [json!({"name": "Circolo", "words": "circolo.example", "count": 9})]);
        s.scelte.topics.push(Argomento { id: "c".into(), name: "Circolo".into(), rules: vec![Regola { id: String::new(), all: true, conditions: vec![Condizione { dove: Dove::From, words: "circolo.example".into() }] }], hidden: false });
        assert!(s.proposte().is_empty());
        for n in 0..MAX_SOLI * 3 { s.solo(&format!("d{n}.example"), true) }
        assert!(s.appreso.soli.len() <= MAX_SOLI * 2 && s.appreso.soli["circolo.example"] == 9);
    }
    #[test]
    fn il_segno_della_pagina() {
        let l = Legame { luogo: 3, casella: String::new(), cartella: String::new(), validita: String::new(), uid: 4, arrivo: 5 };
        assert_eq!(leggi_cursore(&cursore_di(&l)), Some((5, 3, 4)));
        assert!(["x", "1:2", "1:2:3:4", "1:2:-3", ""].iter().all(|c| leggi_cursore(c).is_none()));
    }
    #[test]
    fn i_domini_si_confrontano_a_pezzi() {
        for (d, p, si) in [("webank.it", "bank", true), ("mail.ing.com", "ing.com", true), ("booking.com", "ing.com", false), ("xbox.com", "x.com", false), ("news.shop.example", "news.", true), ("gruppohera.it", "hera", true), ("cherasco.example", "hera", false), ("accounts.google.com", "accounts.google", true)] {
            assert_eq!(nel_dominio(d, p), si, "{d} {p}");
        }
        assert!(SERIE.iter().all(|s| s.forti.split('|').chain(s.deboli.split('|')).all(|p| p.len() >= 3 && piana(p) == p)));
    }
    #[test]
    fn il_mittente_vero_dietro_l_inoltro() {
        assert_eq!(dominio(&riga(1, "news_at_mail.negozio.example_uno-due-tre@duck.com", "x", "")), "mail.negozio.example");
        assert_eq!(dominio(&riga(1, "a_b@example.com", "x", "")), "example.com");
    }
    #[test]
    fn si_salvano_cifrate_e_si_puliscono() {
        let (db, u) = archivio();
        assert!(db.argomenti(&u).unwrap().is_none());
        let mut s = Scelte::default();
        s.on = false;
        for n in 0..MAX_DETTI + 5 { s.dice(n.to_string(), "bank") }
        assert_eq!((s.said.len(), s.said[0].0.as_str()), (MAX_DETTI, "5"));
        db.imposta_argomenti(&u, &s).unwrap();
        assert_eq!(db.argomenti(&u).unwrap(), Some(s));
        assert_eq!(nome_pulito("  Casa   mia ").unwrap(), "Casa mia");
        assert!(nome_pulito(" ").is_err() && nome_pulito(&"a".repeat(41)).is_err());
        assert!(SERIE.iter().all(|x| nome_di(x.id).is_some()));
    }
}
