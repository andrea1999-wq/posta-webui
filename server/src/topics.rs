//! Categories ("Lavoro", "Banca", "Bollette"…): which one each received message belongs to. In order: what the user said about
//! that message, their rules, what they said about the sender, the built-in clues, and finally a Bayesian model for what the
//! clues don't recognise. The model learns from the messages the first four are sure about, is made again from the mail on disk
//! (`store.rs`) and lives in memory only: on disk there are just the user's choices, encrypted.
use crate::{db::Archivio, error::{Errore, Esito}, mailbox::Posta, rules::{Regola, piana}, spam, store::Deposito, types::{Categoria, Rif, Riepilogo}};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::{HashMap, HashSet}, hash::{DefaultHasher, Hash, Hasher}, sync::{Arc, LazyLock, Mutex, MutexGuard}, time::{Duration, Instant}};

pub const MASSIMO: usize = 40;
/// What the user said, remembered at most: the oldest go.
const MAX_DETTI: usize = 3000;
/// The model is made again after this long.
const RIFARE: Duration = Duration::from_secs(12 * 3600);
/// The page doesn't wait longer than this: the first time there may be tens of thousands of messages to read.
const ATTESA: Duration = Duration::from_secs(4);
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
fn conta(p: &str) -> u32 { let mut h = DefaultHasher::new(); p.hash(&mut h); h.finish() as u32 }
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

/// Multinomial Bayes over the same clues as the spam filter. Class 0 is "none".
#[derive(Default)]
struct Modello { classi: Vec<String>, quanti: Vec<f32>, parole: HashMap<u32, Vec<(u16, f32)>> }
impl Modello {
    fn nuovo(l: &[Argomento]) -> Self {
        let classi: Vec<String> = std::iter::once(String::new()).chain(l.iter().map(|t| t.id.clone())).collect();
        Modello { quanti: vec![0.0; classi.len()], classi, parole: HashMap::new() }
    }
    fn parole_di(r: &Riepilogo) -> Vec<u32> { spam::indizi(r).iter().map(|p| conta(p)).chain([conta(&format!("v:{}", dominio(r)))]).collect() }
    fn impara(&mut self, classe: &str, parole: &[u32], peso: f32) {
        let Some(c) = self.classi.iter().position(|x| x == classe) else { return };
        self.quanti[c] += peso;
        for p in parole {
            let l = self.parole.entry(*p).or_default();
            match l.iter_mut().find(|x| x.0 as usize == c) { Some(x) => x.1 += peso, None => l.push((c as u16, peso)) }
        }
    }
    /// Words seen only once say nothing and take most of the room.
    fn asciuga(&mut self) { self.parole.retain(|_, l| l.iter().map(|x| x.1).sum::<f32>() >= 2.0); self.parole.shrink_to_fit() }
    fn dice(&self, parole: &[u32]) -> Option<&str> {
        let tutti: f32 = self.quanti.iter().sum();
        let note: Vec<(f32, &Vec<(u16, f32)>)> = parole.iter().filter_map(|p| self.parole.get(p)).map(|w| (w.iter().map(|x| x.1).sum::<f32>() / tutti, w)).collect();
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
        (primo > 0 && p >= SICURO && sue * 3 >= note.len() * 2).then(|| self.classi[primo].as_str())
    }
}

fn corta(i: &[u8]) -> u64 { i.iter().take(8).fold(0, |n, b| n << 8 | *b as u64) }
/// The same from how it is written among the choices.
fn corta_da(s: &str) -> u64 { s.get(..16).and_then(|s| u64::from_str_radix(s, 16).ok()).unwrap_or(0) }

/// What is needed of a message to choose its category, kept in memory: after a correction all of them are chosen again without reading the mail.
struct Voce {
    uid: u32, arrivo: i64, dominio: Box<str>,
    /// Fingerprints of the message and of its sender, as in what the user said.
    questo: u64, mittente: u64,
    mio: bool, risposto: bool,
    /// Categories given by a rule or, for those added by hand without rules, by their name in the subject.
    regola: Option<Box<str>>, nome: Option<Box<str>>,
    indizio: Option<(u8, f32, f32)>, parole: Box<[u32]>,
    argomento: Option<Box<str>>,
}
/// Everything known about a user's categories.
pub struct Stato { scelte: Scelte, detti: HashMap<u64, String>, modello: Modello, miei: HashSet<String>, voci: HashMap<i64, Voce>, quando: Instant, /** The last ones saved. */ numeri: Option<HashMap<String, (usize, usize)>> }
impl Stato {
    fn nuovo(scelte: Scelte, miei: HashSet<String>) -> Self {
        Stato { detti: Self::detti(&scelte), modello: Modello::nuovo(&scelte.topics), scelte, miei, voci: HashMap::new(), quando: Instant::now(), numeri: None }
    }
    fn detti(s: &Scelte) -> HashMap<u64, String> { s.said.iter().map(|x| (corta_da(&x.0), x.1.clone())).collect() }
    fn voce(&self, db: &Archivio, u: &str, r: &Riepilogo) -> Voce {
        let mio = r.draft || r.from.first().is_some_and(|a| self.miei.contains(&a.address.to_lowercase()));
        let d = dominio(r);
        let (regola, nome) = self.regole(r);
        Voce {
            uid: r.uid, arrivo: r.arrivo, mio, risposto: r.answered && r.category == Categoria::Person, questo: corta(&spam::quale(db.chiavi(), u, r)), mittente: spam::mittente(db.chiavi(), u, r).map_or(0, |m| corta(&m)),
            regola, nome, indizio: if mio { None } else { indizi(r, &d) }, parole: if mio { Box::default() } else { Modello::parole_di(r).into() }, dominio: d.into(), argomento: None,
        }
    }
    fn regole(&self, r: &Riepilogo) -> (Option<Box<str>>, Option<Box<str>>) {
        if !self.scelte.topics.iter().any(Argomento::guarda) { return (None, None) }
        let (oggetto, testo) = (piana(&r.subject), piana(&r.snippet));
        (self.scelte.topics.iter().find(|t| t.rules.iter().any(|x| x.vale(r, Some(&testo)) == Some(true))).map(|t| t.id.as_str().into()),
            self.scelte.topics.iter().find(|t| t.per_nome() && inizia(&oggetto, &piana(&t.name))).map(|t| t.id.as_str().into()))
    }
    /// What the user said, or what the rules say. `Some(None)`: said to be in none.
    fn deciso<'a>(&'a self, v: &'a Voce) -> Option<Option<&'a str>> {
        let detto = |k: u64| self.detti.get(&k).and_then(|t| if t.is_empty() { Some(None) } else { self.scelte.topics.iter().any(|x| x.id == *t).then_some(Some(t.as_str())) });
        detto(v.questo).or_else(|| v.regola.as_deref().map(Some)).or_else(|| detto(v.mittente)).or_else(|| v.nome.as_deref().map(Some))
    }
    fn scegli(&self, v: &Voce) -> Option<Box<str>> {
        if v.mio { return None }
        if let Some(x) = self.deciso(v) { return x.map(Into::into) }
        // One the user deleted still takes its messages: they must not end up in the second best.
        let i = v.indizio.map(|(s, n, stacco)| (SERIE[s as usize].id, n, stacco));
        let ce = |id: &str| self.scelte.topics.iter().any(|t| t.id == id).then(|| id.into());
        if let Some((id, n, stacco)) = i && n >= INSEGNA && stacco >= 1.0 { return ce(id) }
        // Someone writing in person isn't put away on a hunch.
        if v.risposto { return None }
        self.modello.dice(&v.parole).map(Into::into).or_else(|| i.filter(|(_, n, stacco)| *n >= DECIDE && *stacco > 0.5).and_then(|x| ce(x.0)))
    }
    fn classifica(&self, db: &Archivio, u: &str, r: &Riepilogo) -> Option<String> { self.scegli(&self.voce(db, u, r)).map(Into::into) }
    /// Learns again from what is sure, then chooses for every message.
    fn ripensa(&mut self) {
        let mut m = Modello::nuovo(&self.scelte.topics);
        for v in self.voci.values().filter(|v| !v.mio) {
            match (self.deciso(v), v.indizio) {
                (Some(t), _) => m.impara(t.unwrap_or_default(), &v.parole, DI_MANO),
                (None, Some((s, n, stacco))) if n >= INSEGNA && stacco >= 1.0 => m.impara(SERIE[s as usize].id, &v.parole, 1.0),
                // Hardly any clue: probably none of these. It counts less, it may just be a category not recognised yet.
                (None, None | Some((_, ..1.0, _))) => m.impara("", &v.parole, 0.4),
                _ => {}
            }
        }
        m.asciuga();
        self.modello = m;
        self.quando = Instant::now();
        let mut voci = std::mem::take(&mut self.voci);
        for v in voci.values_mut() { v.argomento = self.scegli(v) }
        self.voci = voci;
    }
}
impl Argomento {
    /// A category added by hand works by its name too, until it has rules.
    fn per_nome(&self) -> bool { self.rules.is_empty() && nome_di(&self.id).is_none() && self.name.chars().count() >= 4 }
    fn guarda(&self) -> bool { !self.rules.is_empty() || self.per_nome() }
}

/// One state per user, made when first needed.
#[derive(Default)]
pub struct Argomenti { stati: Mutex<HashMap<String, Arc<Mutex<Option<Stato>>>>> }
fn blocca<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
impl Argomenti {
    fn di(&self, u: &str) -> Arc<Mutex<Option<Stato>>> { blocca(&self.stati).entry(u.into()).or_default().clone() }
    /// Everything was read already: an answer comes at once.
    fn pronto(&self, u: &str) -> bool { self.di(u).try_lock().is_ok_and(|s| s.is_some()) }
    /// The category of each row, if they are ready: a list doesn't wait for them.
    pub fn segna(&self, db: &Archivio, u: &str, l: &mut [Riepilogo]) {
        let s = self.di(u);
        let s = s.try_lock();
        let s = s.as_ref().ok().and_then(|s| s.as_ref()).filter(|s| s.scelte.on);
        // Already chosen for the messages on disk; the others are few.
        for r in l { r.topic = s.and_then(|s| s.classifica(db, u, r)) }
    }
}

/// Brings the state up to date with the mail on disk and with the user's choices.
fn prepara(s: &mut Option<Stato>, db: &Archivio, d: &Deposito, u: &str) -> Esito<Vec<(i64, bool)>> {
    let caselle = db.caselle(u)?;
    let scelte = db.argomenti(u)?.unwrap_or_default();
    // Turned off, they cost nothing.
    let indice = if scelte.on { d.indice(&caselle.iter().map(|c| c.id.clone()).collect::<Vec<_>>())? } else { vec![] };
    let miei: HashSet<String> = caselle.iter().map(|c| c.email.to_lowercase()).collect();
    if s.as_ref().is_some_and(|s| s.miei != miei) { *s = None }
    let nuovo = s.is_none();
    let s = s.get_or_insert_with(|| Stato::nuovo(scelte.clone(), miei));
    if !scelte.on { (s.scelte, s.voci) = (scelte, HashMap::new()); return Ok(vec![]) }
    let cambiate = s.scelte != scelte;
    if cambiate {
        let guarda = |s: &Scelte| s.topics.iter().filter(|t| t.guarda()).map(|t| Argomento { hidden: false, ..t.clone() }).collect::<Vec<_>>();
        let rileggi = guarda(&scelte) != guarda(&s.scelte);
        (s.detti, s.scelte) = (Stato::detti(&scelte), scelte);
        // Only the rules need the text again.
        if rileggi {
            let tutti: Vec<i64> = s.voci.keys().copied().collect();
            if s.scelte.topics.iter().any(Argomento::guarda) {
                for pezzo in tutti.chunks(500) { for (n, r) in d.righe_n(pezzo)? { let x = s.regole(&r); if let Some(v) = s.voci.get_mut(&n) { (v.regola, v.nome) = x } } }
            } else { for v in s.voci.values_mut() { (v.regola, v.nome) = (None, None) } }
        }
    }
    let ci: HashMap<i64, (i64, u32)> = indice.iter().map(|x| (x.0, (x.1, x.2))).collect();
    s.voci.retain(|n, v| ci.get(n) == Some(&(v.arrivo, v.uid)));
    let mancano: Vec<i64> = ci.keys().filter(|n| !s.voci.contains_key(n)).copied().collect();
    let rifare = nuovo || cambiate || mancano.len() > 500 || s.quando.elapsed() > RIFARE;
    for pezzo in mancano.chunks(500) {
        let prima = Instant::now();
        for (n, r) in d.righe_n(pezzo)? {
            let mut v = s.voce(db, u, &r);
            (v.arrivo, v.uid) = ci[&n];
            if !rifare { v.argomento = s.scegli(&v) }
            s.voci.insert(n, v);
        }
        // The first time it is all of them: whoever is reading mail comes first.
        if mancano.len() > 2000 { std::thread::sleep(crate::store::PAUSA.max(prima.elapsed()).min(crate::store::PAUSA * 20)) }
    }
    if rifare { s.ripensa() }
    Ok(indice.into_iter().map(|x| (x.0, x.3)).collect())
}

/// Senders with a lot of mail in no category: one of their own can be proposed.
fn proposte(s: &Stato) -> Vec<Value> {
    const COMUNI: &[&str] = &["gmail.com", "outlook.com", "hotmail.com", "yahoo.com", "icloud.com", "libero.it", "duck.com", "live.com", "virgilio.it"];
    let mut q: HashMap<&str, usize> = HashMap::new();
    for v in s.voci.values().filter(|v| v.argomento.is_none() && !v.dominio.is_empty() && !COMUNI.contains(&&*v.dominio)) { *q.entry(&v.dominio).or_default() += 1 }
    let mut l: Vec<(&str, usize)> = q.into_iter().filter(|x| x.1 >= 8).collect();
    l.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    l.into_iter().take(4).map(|(d, n)| {
        let pezzi: Vec<&str> = d.split('.').collect();
        let nome = pezzi[pezzi.len().saturating_sub(2)];
        json!({"name": nome[..1].to_uppercase() + &nome[1..], "words": d, "count": n})
    }).collect()
}

impl Posta {
    async fn con_argomenti<T: Send + 'static>(&self, u: &str, f: impl FnOnce(&mut Stato, &Archivio, &Deposito, Vec<(i64, bool)>) -> Esito<T> + Send + 'static) -> Esito<Option<T>> {
        let Some(d) = self.deposito.clone() else { return Ok(None) };
        let (a, db, u) = (self.argomenti.clone(), self.db.clone(), u.to_string());
        tokio::task::spawn_blocking(move || {
            let s = a.di(&u);
            let mut s = blocca(&s);
            let l = prepara(&mut s, &db, &d, &u)?;
            s.as_mut().map(|s| f(s, &db, &d, l)).transpose()
        }).await.map_err(|e| Errore::Interno(e.to_string()))?
    }
    /// Ready before anyone opens the menu.
    pub async fn prepara_argomenti(&self, u: &str) { if let Err(e) = self.con_argomenti(u, |_, _, _, _| Ok(())).await { tracing::warn!(errore = %e, "categorie non preparate") } }
    pub async fn argomenti_di(&self, u: &str) -> Esito<Value> {
        let v = if self.deposito.is_some() && !self.argomenti.pronto(u) && self.argomenti.di(u).try_lock().is_err() { None } else {
            let chi = u.to_string();
            tokio::time::timeout(ATTESA, self.con_argomenti(u, move |s, _, d, l| {
                let mut n: HashMap<String, (usize, usize)> = HashMap::new();
                for (k, letto) in &l { if let Some(t) = s.voci.get(k).and_then(|v| v.argomento.as_deref()) { let x = n.entry(t.into()).or_default(); x.0 += 1; x.1 += usize::from(!letto); } }
                // Written only when they change.
                if s.numeri.as_ref() != Some(&n) { d.tieni_numeri(&chi, &n)?; s.numeri = Some(n.clone()) }
                Ok((s.scelte.clone(), n, proposte(s)))
            })).await.ok().transpose()?
        };
        // Still reading, and it goes on by itself: meanwhile there are the choices, with the last numbers known.
        let preparing = v.is_none();
        let v = match v { Some(v) => v, None => Some((self.db.argomenti(u)?.unwrap_or_default(), self.deposito.as_ref().and_then(|d| d.numeri(u)).unwrap_or_default(), vec![])) };
        // The names are written here: the language of the request isn't known where the work is done.
        let Some((s, n, p)) = v else { return Ok(json!({"on": false, "available": false, "topics": [], "suggestions": [], "removed": 0})) };
        let topics: Vec<Value> = s.topics.iter().map(|t| {
            let (tutti, nuovi) = n.get(&t.id).copied().unwrap_or_default();
            json!({"id": t.id, "name": if t.name.is_empty() { nome_di(&t.id).unwrap_or_default() } else { t.name.clone() }, "builtin": nome_di(&t.id).is_some(), "hidden": t.hidden, "rules": t.rules, "total": tutti, "unread": nuovi})
        }).collect();
        let tolte = SERIE.iter().filter(|x| !s.topics.iter().any(|t| t.id == x.id)).count();
        Ok(json!({"on": s.on, "available": true, "topics": topics, "suggestions": p, "removed": tolte, "preparing": preparing}))
    }
    /// The messages of a category, from all mailboxes, newest first.
    pub async fn di_argomento(&self, u: &str, quale: String, cursore: Option<&str>, limite: usize, non_letti: bool, testo: &str) -> Esito<Value> {
        let prima: Option<(i64, i64)> = match cursore { None => None, Some(c) => Some(c.split_once(':').and_then(|(a, n)| Some((a.parse().ok()?, n.parse().ok()?))).ok_or_else(|| Errore::Dati(tr!("Richiesta non valida")))?) };
        let cerca = testo.trim().to_lowercase();
        let (mut m, altri) = self.con_argomenti(u, move |s, _, d, l| {
            let mut l: Vec<(i64, i64)> = l.into_iter().filter(|x| !(non_letti && x.1)).filter_map(|(n, _)| s.voci.get(&n).filter(|v| v.argomento.as_deref() == Some(&quale)).map(|v| (v.arrivo, n))).filter(|x| prima.is_none_or(|p| *x < p)).collect();
            l.sort_unstable_by(|a, b| b.cmp(a));
            if !cerca.is_empty() {
                let mut trovate = HashSet::new();
                for pezzo in l.chunks(200) {
                    if trovate.len() > limite { break }
                    for (n, r) in d.righe_n(&pezzo.iter().map(|x| x.1).collect::<Vec<_>>())? {
                        let t = format!("{}\n{}\n{}", r.subject, r.snippet, r.from.iter().flat_map(|a| [a.name.as_str(), a.address.as_str()]).collect::<Vec<_>>().join("\n")).to_lowercase();
                        if t.contains(&cerca) { trovate.insert(n); }
                    }
                }
                l.retain(|x| trovate.contains(&x.1));
            }
            let altri = l.get(limite).and_then(|_| l.get(limite - 1)).map(|x| format!("{}:{}", x.0, x.1));
            l.truncate(limite);
            let mut m: Vec<Riepilogo> = d.righe_n(&l.iter().map(|x| x.1).collect::<Vec<_>>())?.into_iter().map(|x| x.1).collect();
            m.sort_by_key(|r| std::cmp::Reverse(r.arrivo));
            Ok((m, altri))
        }).await?.unwrap_or_default();
        self.rifinisci(u, &mut m)?;
        Ok(json!({"messages": m, "related": [], "cursor": altri, "errors": [], "reset": false}))
    }
    /// The unread messages of a category, the newest first.
    pub async fn da_leggere_di(&self, u: &str, quale: String) -> Esito<Vec<Rif>> {
        Ok(self.con_argomenti(u, move |s, _, d, l| {
            let mut l: Vec<i64> = l.into_iter().filter(|(n, letto)| !letto && s.voci.get(n).is_some_and(|v| v.argomento.as_deref() == Some(&quale))).map(|x| x.0).collect();
            l.sort_unstable_by(|a, b| b.cmp(a));
            l.truncate(1000);
            Ok(d.righe_n(&l)?.into_iter().map(|(_, r)| Rif { account_id: r.account_id, folder: r.folder, uid: r.uid, uid_validity: r.uid_validity }).collect())
        }).await?.unwrap_or_default())
    }
    /// Changes the user's choices and starts again from them.
    pub async fn cambia_argomenti(&self, u: &str, f: impl FnOnce(&mut Scelte) -> Esito<()>) -> Esito<Value> {
        let mut s = self.db.argomenti(u)?.unwrap_or_default();
        f(&mut s)?;
        self.db.imposta_argomenti(u, &s)?;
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
        let Some(d) = self.deposito.clone() else { return Err(Errore::Dati(tr!("Richiesta non valida"))) };
        let mut righe = vec![];
        for r in l.iter().take(200) {
            self.db.possiede(u, &r.account_id)?;
            righe.extend(d.righe(&r.account_id, &r.folder, &r.uid_validity, &[r.uid])?.into_values());
        }
        if righe.is_empty() { return Err(Errore::Dati(tr!("Questo messaggio non è ancora stato salvato sul server: riprova fra poco"))) }
        self.cambia_argomenti(u, |s| {
            let quale = quale.unwrap_or_default();
            if !quale.is_empty() && !s.topics.iter().any(|t| t.id == quale) { return Err(Errore::Dati(tr!("Questa categoria non c'è più"))) }
            let k = self.db.chiavi();
            for r in &righe {
                s.dice(esa(&spam::quale(k, u, r)), &quale);
                if mittente && let Some(m) = spam::mittente(k, u, r) { s.dice(esa(&m), &quale) }
            }
            Ok(())
        }).await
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
    fn stato(s: Scelte) -> Stato { Stato::nuovo(s, HashSet::from(["io@example.org".into()])) }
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
            s.modello.impara("work", &Modello::parole_di(&riga(n, "Portale <avvisi@portale.example>", "Nuova offerta di lavoro", "Leggi la proposta per te")), 1.0);
            s.modello.impara("bank", &Modello::parole_di(&riga(50 + n, "Cassa <info@cassa.example>", "Bonifico eseguito", "Il movimento")), 1.0);
            s.modello.impara("", &Modello::parole_di(&riga(100 + n, "Marta <marta@example.com>", "Ciao", "Ci vediamo domani")), 0.4);
        }
        s.modello.asciuga();
        // No clue in the words, but the sender always writes about the same thing.
        assert_eq!(s.classifica(&db, &u, &riga(200, "Portale <avvisi@portale.example>", "Leggi la proposta", "")).as_deref(), Some("work"));
        assert_eq!(s.classifica(&db, &u, &riga(201, "Marta <marta@example.com>", "Ciao", "Ci vediamo sabato")), None);
        assert_eq!(s.classifica(&db, &u, &riga(202, "Ugo <ugo@example.net>", "Domanda", "Hai tempo?")), None);
    }
    #[test]
    fn poche_mail_non_ne_attirano_altre() {
        let (db, u) = archivio();
        let mut s = stato(Scelte::default());
        for n in 0..300 { let r = riga(n, &format!("Ditta{n} <a{n}@ditta{n}.example>"), &format!("Avviso numero{n}"), "Gentile cliente, la informiamo che"); s.voci.insert(n.into(), s.voce(&db, &u, &r)); }
        for n in 300..306 { let r = riga(n, "Luce <info@luce.example>", "La tua bolletta", "Gentile cliente, importo da pagare"); s.voci.insert(n.into(), s.voce(&db, &u, &r)); }
        s.ripensa();
        assert_eq!(s.voci.values().filter(|v| v.argomento.as_deref() == Some("bills")).count(), 6);
        assert_eq!(s.classifica(&db, &u, &riga(400, "Altra <x@altra.example>", "Gentile cliente", "La informiamo che cambia tutto")), None);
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
