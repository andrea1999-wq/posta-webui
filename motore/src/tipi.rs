//! Tipi scambiati con l'interfaccia web (stessi nomi di `shared/types.ts`).
use crate::lingua::Lingua;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tls { Tls, Starttls, None }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub tls: Tls,
    pub user: String,
    /// Entra dal browser, non torna mai indietro.
    #[serde(default, skip_serializing)]
    pub password: String,
    /// Casella Google o Microsoft: `password` è il gettone di rinnovo (vedi oauth.rs). Solo dentro il server.
    #[serde(skip)]
    pub oauth: Option<crate::oauth::Cliente>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    #[serde(default, skip_deserializing)]
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub email: String,
    pub color: String,
    pub imap: Server,
    pub smtp: Server,
    pub append_sent: bool,
    /// Si entra dal sito di Google o Microsoft: lo decide il server, non chi scrive.
    #[serde(default, skip_deserializing)]
    pub oauth: Option<crate::oauth::Chi>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Indirizzo { pub name: String, pub address: String }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Uso { Inbox, Sent, Drafts, Trash, Archive, Junk, All, Flagged, Snoozed }

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cartella {
    pub path: String,
    pub name: String,
    pub delimiter: String,
    pub parent_path: String,
    pub special_use: Option<Uso>,
    pub selectable: bool,
    pub unread: Option<u32>,
    pub total: Option<u32>,
}

/// Gruppo della posta smart.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Categoria { Person, Notification, Newsletter }

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Filo {
    pub message_id: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Riepilogo {
    pub account_id: String,
    pub folder: String,
    pub uid: u32,
    pub uid_validity: String,
    #[serde(flatten)]
    pub filo: Filo,
    pub subject: String,
    pub from: Vec<Indirizzo>,
    pub to: Vec<Indirizzo>,
    pub date: String,
    pub snippet: String,
    pub seen: bool,
    pub flagged: bool,
    pub answered: bool,
    pub draft: bool,
    pub has_attachments: bool,
    pub size: u64,
    pub category: Categoria,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snoozed_until: Option<String>,
    /// Perché sembra spam, se lo sembra (vedi spam.rs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spam: Option<Vec<String>>,
    #[serde(skip)]
    pub rispondi_a: Option<Indirizzo>,
    /// Il controllo del mittente è fallito, e non perché è passato da una lista.
    #[serde(skip)]
    pub falso: bool,
    /// Ora di arrivo (ms): ordina le liste unite.
    #[serde(rename = "arrived")]
    pub arrivo: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Posizione {
    /// Vuota: la casella non ha ancora risposto nemmeno una volta.
    pub uid_validity: String, pub before_uid: u32, pub done: bool,
    /// Una pagina è già uscita senza questa casella: dalla prossima la si aspetta.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tardi: bool,
}
pub type Cursore = HashMap<String, Posizione>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Rif { pub account_id: String, pub folder: String, pub uid: u32, pub uid_validity: String }

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Azione {
    Seen { value: bool },
    Flagged { value: bool },
    Move { destination: String },
    Archive,
    Delete,
    Snooze { until: String },
    Unsnooze,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Annulla { pub account_id: String, pub folder: String, pub uid_validity: String, pub uids: Vec<u32>, pub restore_to: String }

#[derive(Default, Debug)]
pub struct EsitoAzione { pub undo: Option<Annulla>, pub permanente: bool, pub creata: Option<String> }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Inoltro {
    #[serde(flatten)]
    pub rif: Rif,
    #[serde(default)]
    pub indices: Vec<usize>,
    #[serde(default)]
    pub parts: Vec<String>,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bozza {
    pub account_id: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub html: String,
    pub in_reply_to: Option<String>,
    #[serde(default)]
    pub references: Vec<String>,
    pub forward_from: Option<Inoltro>,
    pub replace_draft: Option<Rif>,
    pub answering: Option<Rif>,
    /// Invio programmato (ora ISO).
    #[serde(default)]
    pub send_at: Option<String>,
    /// Secondi in cui l'invio si può ancora annullare.
    #[serde(default)]
    pub undo_seconds: u32,
    /// Il salvataggio automatico di questo messaggio: da qui in poi non serve più.
    #[serde(default)]
    pub autosave: Option<String>,
    /// Vuole sapere se viene aperto (vedi letture.rs).
    #[serde(default)]
    pub track: bool,
    /// Con `track`: lo dice anche a chi riceve, con una riga in fondo al messaggio.
    #[serde(default)]
    pub track_notice: bool,
}
/// Un messaggio che si sta scrivendo, come lo conosce la finestra di scrittura. Dei file allegati c'è solo il nome.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AMeta {
    pub account_id: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub html: String,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub forward_from: Option<Rif>,
    pub forward_attachments: serde_json::Value,
    pub replace_draft: Option<Rif>,
    pub answering: Option<Rif>,
    pub files: Vec<String>,
    #[serde(default)]
    pub track: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scorri { None, Delete, Archive, ToggleRead, ToggleFlag, Snooze }

/// Preferenze: valori di serie prudenti (niente foto dei contatti, notifiche senza contenuto).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferenze {
    pub theme: String,
    /// Colore di pulsanti e icone.
    pub accent: String,
    /// Scelta nelle impostazioni; `None`: quella del dispositivo.
    pub language: Option<String>,
    pub page_size: u32,
    pub mark_read_on_open: bool,
    pub swipe_left: Scorri,
    pub swipe_right: Scorri,
    pub notification_content: String,
    pub contact_photos: bool,
    /// Le immagini esterne si vedono subito, tranne in spam e cestino e con un mittente falso.
    pub always_show_images: bool,
    /// I pixel di tracciamento non si scaricano mai, nemmeno mostrando le immagini.
    pub block_trackers: bool,
    /// Avvisa se un messaggio in arrivo sembra spam, e impara da ciò che si sposta in Spam.
    pub spam_filter: bool,
    pub undo_send_seconds: u32,
    pub smart_inbox: bool,
    /// Per i messaggi nuovi chiede di serie di sapere se vengono aperti.
    pub track_opens: bool,
    /// Notifiche solo per i messaggi scritti da persone.
    pub notify_people_only: bool,
    pub signature: String,
    /// Firme diverse per singole caselle (id -> testo). Vuota = nessuna firma; se manca vale `signature`.
    pub signatures: HashMap<String, String>,
}
/// Il più a lungo che un messaggio può aspettare dopo "Invia", in secondi; oltre c'è l'invio programmato.
pub const MAX_ATTESA: u32 = 600;
impl Default for Preferenze {
    fn default() -> Self {
        Preferenze {
            theme: "system".into(), accent: "blue".into(), language: None, page_size: 50, mark_read_on_open: true, swipe_left: Scorri::Delete, swipe_right: Scorri::Archive,
            notification_content: "minimal".into(), contact_photos: false, always_show_images: true, block_trackers: true, spam_filter: true, undo_send_seconds: 10, smart_inbox: true, track_opens: false, notify_people_only: false, signature: String::new(), signatures: HashMap::new(),
        }
    }
}
impl Preferenze {
    pub fn valide(&self) -> bool {
        ["system", "light", "white", "sepia", "dark", "amoled", "gray", "darcula", "dracula", "nord"].contains(&self.theme.as_str())
            && ["blue", "teal", "green", "orange", "red", "pink", "purple", "graphite"].contains(&self.accent.as_str())
            && self.language.as_ref().is_none_or(|l| Lingua::da(l).is_some())
            && (10..=200).contains(&self.page_size)
            && ["preview", "full", "minimal"].contains(&self.notification_content.as_str())
            && self.undo_send_seconds <= MAX_ATTESA
            && self.signature.len() <= 5000
            && self.signatures.len() <= 100
            && self.signatures.iter().all(|(c, f)| c.len() <= 64 && f.len() <= 5000)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChiaviPush { pub p256dh: String, pub auth: String }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Iscrizione { pub endpoint: String, pub keys: ChiaviPush }

/// Ora ISO in UTC con millisecondi, come `Date.toISOString()`.
pub fn iso(ms: i64) -> String {
    let t = time::OffsetDateTime::from_unix_timestamp_nanos(ms as i128 * 1_000_000).unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z", t.year(), t.month() as u8, t.day(), t.hour(), t.minute(), t.second(), t.millisecond())
}
pub fn da_iso(s: &str) -> Option<i64> {
    let t = time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339).ok()?;
    Some((t.unix_timestamp_nanos() / 1_000_000) as i64)
}
pub fn adesso() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
