//! Types exchanged with the web interface (same names as `shared/types.ts`).
use crate::language::Language;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tls {
    Tls,
    Starttls,
    None,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub tls: Tls,
    pub user: String,
    /// Comes in from the browser, never goes back.
    #[serde(default, skip_serializing)]
    pub password: String,
    /// Google or Microsoft mailbox: `password` is the refresh token (see oauth.rs). Only inside the server.
    #[serde(skip)]
    pub oauth: Option<crate::oauth::Client>,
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
    /// Signs in on Google's or Microsoft's site: the server decides, not the writer.
    #[serde(default, skip_deserializing)]
    pub oauth: Option<crate::oauth::Provider>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MailAddress {
    pub name: String,
    pub address: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FolderUse {
    Inbox,
    Sent,
    Drafts,
    Trash,
    Archive,
    Junk,
    All,
    Flagged,
    Snoozed,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub path: String,
    pub name: String,
    pub delimiter: String,
    pub parent_path: String,
    pub special_use: Option<FolderUse>,
    pub selectable: bool,
    pub unread: Option<u32>,
    pub total: Option<u32>,
}

/// Smart mail group.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Person,
    Notification,
    Newsletter,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Thread {
    pub message_id: Option<String>,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub account_id: String,
    pub folder: String,
    pub uid: u32,
    pub uid_validity: String,
    #[serde(flatten)]
    pub thread: Thread,
    pub subject: String,
    pub from: Vec<MailAddress>,
    pub to: Vec<MailAddress>,
    pub date: String,
    pub snippet: String,
    pub seen: bool,
    pub flagged: bool,
    pub answered: bool,
    pub draft: bool,
    pub has_attachments: bool,
    pub size: u64,
    pub category: Category,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snoozed_until: Option<String>,
    /// Why it looks like spam, if it does (see spam.rs).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spam: Option<Vec<String>>,
    /// The category it belongs to (see topics.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic: Option<String>,
    #[serde(skip)]
    pub reply_to: Option<MailAddress>,
    /// The sender check failed, and not because it went through a list.
    #[serde(skip)]
    pub forged: bool,
    /// Arrival time (ms): orders unified lists.
    #[serde(rename = "arrived")]
    pub arrival: i64,
}

/// A row that lists, conversations and memory share, instead of each having a copy.
pub type Row = std::sync::Arc<Summary>;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    /// Empty: the mailbox hasn't answered even once yet.
    pub uid_validity: String,
    pub before_uid: u32,
    pub done: bool,
    /// In folders listed by date the bookmark is this too (see `Mail::by_date`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_arrived: Option<i64>,
    /// A page already went out without this mailbox: from the next one we wait for it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[serde(rename = "tardi")]
    pub late: bool,
}
pub type Cursor = HashMap<String, Position>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Ref {
    pub account_id: String,
    pub folder: String,
    pub uid: u32,
    pub uid_validity: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Action {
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
pub struct Cancel {
    pub account_id: String,
    pub folder: String,
    pub uid_validity: String,
    pub uids: Vec<u32>,
    pub restore_to: String,
}

#[derive(Default, Debug)]
pub struct ActionOutcome {
    pub undo: Option<Cancel>,
    pub permanent: bool,
    pub created: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Forward {
    #[serde(flatten)]
    pub reference: Ref,
    #[serde(default)]
    pub indices: Vec<usize>,
    #[serde(default)]
    pub parts: Vec<String>,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub account_id: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub html: String,
    pub in_reply_to: Option<String>,
    #[serde(default)]
    pub references: Vec<String>,
    pub forward_from: Option<Forward>,
    pub replace_draft: Option<Ref>,
    pub answering: Option<Ref>,
    /// Scheduled send (ISO time).
    #[serde(default)]
    pub send_at: Option<String>,
    /// Seconds during which the send can still be cancelled.
    #[serde(default)]
    pub undo_seconds: u32,
    /// This message's autosave: from here on it's no longer needed.
    #[serde(default)]
    pub autosave: Option<String>,
    /// Wants to know whether it's opened (see openings.rs).
    #[serde(default)]
    pub track: bool,
    /// With `track`: tells the recipient too, with a line at the bottom of the message.
    #[serde(default)]
    pub track_notice: bool,
    /// If nobody has answered by then, the writer is told (ISO time).
    #[serde(default)]
    pub await_until: Option<String>,
}
/// A message being written, as the compose window knows it. Of attached files there's only the name.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HalfDone {
    pub account_id: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub subject: String,
    pub html: String,
    pub in_reply_to: Option<String>,
    pub references: Vec<String>,
    pub forward_from: Option<Ref>,
    pub forward_attachments: serde_json::Value,
    pub replace_draft: Option<Ref>,
    pub answering: Option<Ref>,
    pub files: Vec<String>,
    #[serde(default)]
    pub track: bool,
}

/// A Drive or OneDrive connected for big files.
pub struct Storage {
    pub email: String,
    pub renewal: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scroll {
    None,
    Delete,
    Archive,
    ToggleRead,
    ToggleFlag,
    Snooze,
}

/// Preferences: cautious defaults (no contact photos, notifications without content).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preferences {
    pub theme: String,
    /// Colour of buttons and icons.
    pub accent: String,
    /// Chosen in the settings; `None`: the device's.
    pub language: Option<String>,
    pub page_size: u32,
    pub mark_read_on_open: bool,
    pub swipe_left: Scroll,
    pub swipe_right: Scroll,
    pub notification_content: String,
    pub contact_photos: bool,
    /// External images are shown right away, except in spam and trash and with a forged sender.
    pub always_show_images: bool,
    /// With the one above: also in spam and trash, and when the sender looks forged.
    pub images_everywhere: bool,
    /// Tracking pixels are never downloaded, not even when showing images.
    pub block_trackers: bool,
    /// Warns if an incoming message looks like spam, and learns from what is moved to Spam.
    pub spam_filter: bool,
    pub undo_send_seconds: u32,
    pub smart_inbox: bool,
    /// For new messages asks by default to know whether they are opened.
    pub track_opens: bool,
    /// "Send" asks about the reading pixel; otherwise it's turned on with a button while writing.
    pub ask_tracking: bool,
    /// Notifications of new mail; those of the calendar are apart (`calendar_alerts`).
    pub mail_alerts: bool,
    /// Notifications only for messages written by people.
    pub notify_people_only: bool,
    /// Mailbox -> sound of its new mail (`sounds.rs`). One that is missing sounds as the device decides.
    pub account_sounds: HashMap<String, String>,
    /// What the assistant writes goes straight into the message, without being proposed first.
    pub assistant_direct: bool,
    /// Plain text, for the apps that don't know `signature_use` yet: the server keeps it equal to the signature chosen there.
    pub signature: String,
    /// Different signatures for single mailboxes (id -> text). Empty = no signature; if missing `signature` applies.
    pub signatures: HashMap<String, String>,
    /// Which signature goes where. `None`: from when they were only text, or written by an app that doesn't know them.
    pub signature_use: Option<crate::signatures::SignatureUse>,
    /// Where appointments received by mail go: a calendar's id, `app` for another app, empty to be asked.
    pub invite_target: String,
    /// The notices of the appointments. `None`: written by an app that doesn't know them, which must not reset them.
    pub calendar_alerts: Option<crate::calendar_alerts::CalendarAlerts>,
}
/// The longest a message can wait after "Send", in seconds; beyond that there's scheduled sending.
pub const MAX_WAIT: u32 = 600;
impl Default for Preferences {
    fn default() -> Self {
        Preferences {
            theme: "system".into(),
            accent: "blue".into(),
            language: None,
            page_size: 50,
            mark_read_on_open: true,
            swipe_left: Scroll::Delete,
            swipe_right: Scroll::Archive,
            notification_content: "preview".into(),
            contact_photos: false,
            always_show_images: false,
            images_everywhere: false,
            block_trackers: true,
            spam_filter: true,
            undo_send_seconds: 10,
            smart_inbox: true,
            track_opens: false,
            ask_tracking: false,
            mail_alerts: true,
            notify_people_only: false,
            account_sounds: HashMap::new(),
            assistant_direct: true,
            signature: String::new(),
            signatures: HashMap::new(),
            signature_use: None,
            invite_target: String::new(),
            calendar_alerts: None,
        }
    }
}
/// Whose external images are shown without being asked.
#[derive(Clone, Copy, PartialEq)]
pub enum Images {
    /** Only the domains chosen. */
    Trusted,
    /** Everyone's, except in spam and trash and with a forged sender. */
    Most,
    All,
}
impl Preferences {
    pub fn images(&self) -> Images {
        match (self.always_show_images, self.images_everywhere) {
            (false, _) => Images::Trusted,
            (_, false) => Images::Most,
            _ => Images::All,
        }
    }
    pub fn valid(&self) -> bool {
        ["system", "light", "white", "sepia", "dark", "amoled", "gray", "darcula", "dracula", "nord"]
            .contains(&self.theme.as_str())
            && ["blue", "teal", "green", "orange", "red", "pink", "purple", "graphite"].contains(&self.accent.as_str())
            && self.language.as_ref().is_none_or(|l| Language::from(l).is_some())
            && (10..=200).contains(&self.page_size)
            && ["preview", "full", "minimal"].contains(&self.notification_content.as_str())
            && self.undo_send_seconds <= MAX_WAIT
            && self.calendar_alerts.as_ref().is_none_or(|a| a.valid())
            && self.signature_use.as_ref().is_none_or(|u| u.valid())
            && self.invite_target.len() <= 64
            && crate::sounds::valid(&self.account_sounds)
            && self.signature.len() <= 5000
            && self.signatures.len() <= 100
            && self.signatures.iter().all(|(c, f)| c.len() <= 64 && f.len() <= 5000)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PushKeys {
    pub p256dh: String,
    pub auth: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PushSubscription {
    pub endpoint: String,
    pub keys: PushKeys,
}

/// ISO time in UTC with milliseconds, like `Date.toISOString()`.
pub fn iso(ms: i64) -> String {
    let t = time::OffsetDateTime::from_unix_timestamp_nanos(ms as i128 * 1_000_000)
        .unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        t.year(),
        t.month() as u8,
        t.day(),
        t.hour(),
        t.minute(),
        t.second(),
        t.millisecond()
    )
}
pub fn from_iso(s: &str) -> Option<i64> {
    let t = time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339).ok()?;
    Some((t.unix_timestamp_nanos() / 1_000_000) as i64)
}
pub fn right_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}
