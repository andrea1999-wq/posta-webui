// Types shared between the server API and the web client.

export type TlsMode = 'tls' | 'starttls' | 'none';

export interface AccountInput {
  name: string;
  displayName: string;
  email: string;
  color: string;
  imap: { host: string; port: number; tls: TlsMode; user: string; password?: string };
  smtp: { host: string; port: number; tls: TlsMode; user: string; password?: string };
  appendSent: boolean;
}

export type OauthProvider = 'google' | 'microsoft';

/** Account as returned to the browser. Never contains passwords. */
export interface AccountView {
  id: string;
  name: string;
  displayName: string;
  email: string;
  color: string;
  imap: { host: string; port: number; tls: TlsMode; user: string };
  smtp: { host: string; port: number; tls: TlsMode; user: string };
  appendSent: boolean;
  /** Signs in on Google's or Microsoft's site, without a password. */
  oauth: OauthProvider | null;
}

/**
 * What the "Add account" form starts with for this user: the admin's defaults with tokens such as
 * {username} already filled in. Fields without a default are empty.
 */
/** Servers found from the address alone (server/src/discover.rs). */
export interface DiscoveredServers {
  imap: { host: string; port: number; tls: TlsMode; user: string };
  smtp: { host: string; port: number; tls: TlsMode; user: string };
  source: 'domain' | 'thunderbird' | 'dns' | 'guess';
  /** The server belongs to another domain and only DNS says so: the reader must check it. */
  check: boolean;
  /** The service no longer accepts passwords from mail programs. */
  oauthOnly: boolean;
}

export interface AccountDefaults {
  name: string;
  displayName: string;
  email: string;
  imap: { host: string; port: number; tls: TlsMode; user: string };
  smtp: { host: string; port: number; tls: TlsMode; user: string };
  /**
   * The admin set a default password. It never reaches the browser: a blank password on a new
   * account is replaced by it on the server, but only while the server is the default one.
   */
  password: boolean;
}

export type SpecialUse = 'inbox' | 'sent' | 'drafts' | 'trash' | 'archive' | 'junk' | 'all' | 'flagged' | 'snoozed';

export interface FolderView {
  path: string;
  name: string;
  delimiter: string;
  parentPath: string;
  specialUse: SpecialUse | null;
  selectable: boolean;
  unread: number | null;
  total: number | null;
}

export interface AccountFolders {
  accountId: string;
  folders: FolderView[];
  error?: string;
}

export interface Address {
  name: string;
  address: string;
}

/** Openings of a message sent asking to know about them. */
export interface Reads {
  opens: number;
  first: string | null;
  last: string | null;
  /** The image was also requested by a program that does so by itself, without anyone reading. */
  auto: boolean;
}

/** A message sent asking to know whether it gets opened. */
export interface TrackedMessage {
  accountId: string;
  messageId: string;
  /** null: no longer in Sent, so nothing else is known. */
  subject: string | null;
  to: Address[];
  /** In the future if it still has to leave. */
  sentAt: string;
  reads: Reads;
}

export interface MessageSummary {
  accountId: string;
  folder: string;
  uid: number;
  uidValidity: string;
  messageId: string | null;
  /** Parent's Message-ID; with `references`, what ties the message to its conversation. */
  inReplyTo: string | null;
  references: string[];
  subject: string;
  from: Address[];
  to: Address[];
  date: string;
  snippet: string;
  seen: boolean;
  flagged: boolean;
  answered: boolean;
  draft: boolean;
  hasAttachments: boolean;
  size: number;
  /** When it reached the mailbox (ms): what merged lists are ordered by. */
  arrived: number;
  /** Smart mail group. */
  category: Category;
  /** Id of the category it was put in, if any (see Topic). */
  topic?: string;
  reads?: Reads;
  /** Why it looks like spam, if it does: only in the inbox, and the message stays where it is. */
  spam?: string[];
  /** ISO time the message returns to the inbox, while it waits in the Snoozed folder. */
  snoozedUntil?: string;
}

/** Smart mail groups: people, automatic notifications, newsletters. */
export type Category = 'person' | 'notification' | 'newsletter';

/** Per-account position in a mailbox stream. */
export interface AccountCursor {
  uidValidity: string;
  /** Messages with UID strictly below this value have not been returned yet. */
  beforeUid: number;
  /** Only in folders listed by date, after an import: when that message arrived. */
  beforeArrived?: number;
  done: boolean;
}

export interface ListResponse {
  messages: MessageSummary[];
  /**
   * More messages of the listed messages' conversations that are not in `messages`: your replies
   * in the Sent folder, and older ones from the listed folder.
   */
  related: MessageSummary[];
  /** Opaque cursor for the next page, or null when every source is exhausted. */
  cursor: string | null;
  /** Accounts that could not be queried, with a human-readable reason. */
  errors: { accountId: string; error: string }[];
  /** True if the server noticed a UIDVALIDITY change and the client should reload. */
  reset: boolean;
  /** Remembered from last time to have something to show at once: ask again for the real one. */
  stale?: boolean;
  /** Accounts too slow for this page: their messages come with the next one. Only when asked to be fast. */
  pending?: string[];
}

export interface AttachmentView {
  index: number;
  /**
   * IMAP body part number, set when the message was opened without downloading it whole (see
   * MessageDetail.partial): the attachment is then fetched by part instead of by index.
   */
  part?: string;
  filename: string;
  mimeType: string;
  /** Bytes; an estimate when `part` is set. */
  size: number;
  inline: boolean;
  contentId: string | null;
  /** An electronic invoice (or, from its name, probably one): it can be read here. */
  invoice?: boolean;
}

export type HtmlStyle = 'simple' | 'designed';

/** Italian certified mail, as the provider's envelope declares itself: the signature is not verified. */
export type Pec =
  /** The real message is the attached `postacert.eml`. */
  | { kind: 'message' }
  /** Ordinary mail that reached a certified mailbox: what is inside isn't certified. */
  | { kind: 'anomaly' }
  /** `X-Ricevuta`, e.g. "avvenuta-consegna". */
  | { kind: 'receipt'; receipt: string };

/** The message inside an attached .eml. */
export interface EmlDetail extends Pick<MessageDetail, 'subject' | 'from' | 'to' | 'cc' | 'text' | 'html' | 'css' | 'htmlStyle' | 'remoteContentBlocked' | 'remoteContentLoaded' | 'attachments'> {
  date: string | null;
  /** Not a message but an electronic invoice turned into a page: no sender nor date. */
  invoice?: boolean;
}

export interface MessageDetail {
  /** How to unsubscribe from a newsletter. */
  unsubscribe?: Unsubscribe;
  /** The sender check failed: warn before asking to unsubscribe. */
  unsubscribeForged?: true;
  /** Already asked to this sender, and too soon to say they didn't listen. */
  unsubscribedAt?: string;
  accountId: string;
  folder: string;
  uid: number;
  uidValidity: string;
  messageId: string | null;
  inReplyTo: string | null;
  references: string[];
  subject: string;
  from: Address[];
  to: Address[];
  cc: Address[];
  /** Only present on drafts and sent copies that kept the header. */
  bcc: Address[];
  replyTo: Address[];
  date: string;
  seen: boolean;
  flagged: boolean;
  text: string | null;
  /** Sanitized HTML document body, safe to put in a sandboxed iframe srcdoc. */
  html: string | null;
  /** Sanitized stylesheet from the message's own <style> elements. */
  css: string;
  htmlStyle: HtmlStyle | null;
  remoteContentBlocked: number;
  remoteContentLoaded: boolean;
  /** Domain of the From address, if it has a valid one. */
  senderDomain: DomainName | null;
  /** Allowlisted domain that made remote images load automatically. */
  imagesAllowedBy: DomainName | null;
  /** Images would load by themselves (allowlist or `alwaysShowImages`), but the message failed DMARC so images were not loaded automatically. */
  allowlistSkipped: 'dmarc-fail' | null;
  /** Tracking pixels found in the message, if any: they don't count in `remoteContentBlocked` when blocked. */
  trackers?: Trackers;
  attachments: AttachmentView[];
  /**
   * The message is large, so only its headers and text were downloaded: attachments are fetched
   * by part, and inline images in `html` are <img data-posta-part="…"> placeholders that the
   * browser fills in (from the attachment with that part) once they have loaded.
   */
  partial?: boolean;
  pec?: Pec;
  /** The one-time code found in it (verification, sign-in), ready to be pasted. */
  code?: string;
  reads?: Reads;
  /** Why it looks like spam, if it does: only in the inbox, and the message stays where it is. */
  spam?: string[];
  /** ISO time the message returns to the inbox, while it waits in the Snoozed folder. */
  snoozedUntil?: string;
}

/** Images that only serve to tell the sender whether and when the message is opened. */
export interface Trackers {
  count: number;
  /** Who is behind it: the service's name, if known, or its server. */
  names: string[];
  /** False only if blocking is off in the settings. */
  blocked: boolean;
  /** Discovered only after loading them, by their real size: the sender may already know. */
  passed: string[];
  /** The address or domain the user allows to know when messages are opened, if that's why it isn't blocked. */
  allowedBy: string | null;
}

/** A domain in its stored ASCII (punycode) form and its human-readable form. */
export interface DomainName {
  domain: string;
  display: string;
}

export type MessageAction =
  | { type: 'seen'; value: boolean }
  | { type: 'flagged'; value: boolean }
  | { type: 'move'; destination: string }
  | { type: 'archive' }
  | { type: 'delete' }
  /** Move to the Snoozed folder until `until` (ISO time), then back to the inbox. Again on a snoozed message: change the time. */
  | { type: 'snooze'; until: string }
  /** Back to the inbox right away. */
  | { type: 'unsnooze' };

/** Where moved messages ended up, so the move can be undone by moving them back. */
export interface UndoInfo {
  accountId: string;
  folder: string;
  uidValidity: string;
  uids: number[];
  restoreTo: string;
}

export interface ActionResult {
  undo: UndoInfo[];
  /** True if messages were permanently deleted (expunged from Trash). */
  permanent: boolean;
  /** Folders that had to be created (e.g. a missing Archive). */
  createdFolders: string[];
}

export type SwipeAction = 'none' | 'delete' | 'archive' | 'toggleRead' | 'toggleFlag' | 'snooze';

export interface MessageRef {
  accountId: string;
  folder: string;
  uid: number;
  uidValidity: string;
}

export interface ComposePayload {
  accountId: string;
  to: string;
  cc: string;
  bcc: string;
  subject: string;
  html: string;
  inReplyTo: string | null;
  references: string[];
  /** Attachments carried over from an existing message (forward / draft edit). */
  forwardFrom: (MessageRef & { indices: number[]; parts?: string[] }) | null;
  /** Existing draft to replace when saving or sending. */
  replaceDraft: MessageRef | null;
  /** Message being replied to; flagged as answered after sending. */
  answering: MessageRef | null;
  /** Scheduled send: ISO time. */
  sendAt?: string | null;
  /** Seconds during which the send can still be cancelled. */
  undoSeconds?: number;
  /** This message's autosave, no longer needed from here on. */
  autosave?: string;
  /** Asks to know whether it's opened. */
  track?: boolean;
  /** With `track`: a line at the bottom of the message tells the recipient. */
  trackNotice?: boolean;
}

/** A message being written, saved automatically. Of attached files there's only the name. */
export interface Autosave {
  accountId: string;
  to: string;
  cc: string;
  bcc: string;
  subject: string;
  html: string;
  inReplyTo: string | null;
  references: string[];
  forwardFrom: MessageRef | null;
  forwardAttachments: AttachmentView[];
  replaceDraft: MessageRef | null;
  answering: MessageRef | null;
  files: string[];
}
export interface AutosaveInfo {
  id: string;
  updatedAt: string;
  subject: string;
  to: string;
}

export interface SendResult {
  messageId: string;
  savedToSent: boolean;
  warning: string | null;
  /** The message waits in the outbox: to be cancellable or because it's scheduled. */
  queued?: { id: string; sendAt: string; scheduled: boolean };
}

/** A message in the outbox (GET /api/outbox). */
export interface OutboxItem {
  id: string;
  accountId: string;
  sendAt: string;
  scheduled: boolean;
  /** saving, sent: already left, the copy in Sent is missing (retried automatically, without resending). */
  state: 'waiting' | 'sending' | 'failed' | 'saving' | 'sent';
  attempts: number;
  error: string | null;
  subject: string;
  to: Address[];
  /** Name of the assistant that wrote it. */
  assistant: string | null;
}

export interface DraftResult {
  draft: MessageRef | null;
}

/** full: sender and subject in phone notifications; minimal: only "New message" and the account. */
export type NotificationContent = 'preview' | 'full' | 'minimal';

/** Colour of buttons and icons. */
export type AccentColor = 'blue' | 'teal' | 'green' | 'orange' | 'red' | 'pink' | 'purple' | 'graphite';

export interface Preferences {
  theme: 'system' | 'light' | 'white' | 'sepia' | 'dark' | 'amoled' | 'gray' | 'darcula' | 'dracula' | 'nord';
  accent: AccentColor;
  /** null: the device's language. */
  language: 'it' | 'en' | 'de' | null;
  pageSize: number;
  markReadOnOpen: boolean;
  swipeLeft: SwipeAction;
  swipeRight: SwipeAction;
  notificationContent: NotificationContent;
  /** Show senders' pictures (Gravatar, Libravatar, their domain's icon) instead of initials. */
  contactPhotos: boolean;
  /** External images are shown right away, except in spam and trash and with a forged sender. */
  alwaysShowImages: boolean;
  /** Warns if an incoming message looks like spam and learns from what is moved to Spam. */
  spamFilter: boolean;
  /** Tracking pixels are never downloaded, not even when showing images. */
  blockTrackers: boolean;
  /** Seconds to cancel a send (0 = leaves right away). */
  undoSendSeconds: number;
  /** Groups the inbox into people, notifications and newsletters. */
  smartInbox: boolean;
  /** No longer used here: asked at every send. Kept for the apps. */
  trackOpens: boolean;
  /** Notifications only for messages written by people. */
  notifyPeopleOnly: boolean;
  /** Plain text signature, added to new messages and replies. */
  signature: string;
  /** Different signatures for single mailboxes; empty = none. Where missing `signature` applies. */
  signatures: Record<string, string>;
  /** Where appointments received by mail go: id of a calendar, `app` for another program, empty = ask. */
  inviteTarget: string;
  /** Warns before the events that ask for it. */
  eventReminders: boolean;
}

/** Google Drive and OneDrive, for files too big for a message. `available`: services that can be connected here. */
export interface Drives {
  drives: { id: string; kind: OauthProvider; email: string }[];
  available: OauthProvider[];
}

/** A browser's Web Push subscription, as produced by PushSubscription.toJSON(). */
export interface PushSubscriptionInput {
  endpoint: string;
  keys: { p256dh: string; auth: string };
}

export interface Me {
  id: string;
  name: string;
  email: string;
  preferences: Preferences;
  /** Signs in with a username and password, so can change it in Settings. */
  hasPassword: boolean;
  /** Verifica in due passaggi attiva. */
  twoFactor: boolean;
  /** Server version: the PC and Android apps come out together, with the same number. */
  version: string;
  /** Hands out messages to keep on the device (GET /api/offline/message). */
  offline?: boolean;
  /** Where one can sign in without a password: the server's manager decides. */
  oauth: OauthProvider[];
  /** Manages the server: its owner, or a manager. */
  manager: boolean;
  role: ServerRole;
  /** Starting values for a new mail account. */
  accountDefaults: AccountDefaults;
}

/** One owner, who can hand the server over; the managers are chosen by the owner. */
export type ServerRole = 'owner' | 'manager' | 'user';
/** 0: as much as they like. Null, in a single user: like everyone else. */
export interface UserLimits {
  accounts: number | null;
  /** Messages in a day. */
  sends: number | null;
  /** MB of mail kept ready on the server. */
  cache: number | null;
}
/** Someone on this server, as whoever manages it sees them (GET /api/users). */
export interface ServerUser {
  id: string;
  name: string;
  createdAt: string;
  /** Null: no device signed in. */
  lastSeen: string | null;
  twoFactor: boolean;
  role: ServerRole;
  me: boolean;
  accounts: number;
  /** Today. */
  sends: number;
  /** In bytes. */
  cache: number;
  /** What applies to them. */
  limits: UserLimits;
  /** What was chosen for them alone. */
  ownLimits: UserLimits;
}
export interface ServerUsers {
  users: ServerUser[];
  /** Not used yet. The link itself is only seen when created. */
  invites: { id: string; note: string; createdAt: string; expiresAt: string }[];
  /** For whoever has none of their own. */
  limits: UserLimits;
}

/** The app registered with Google or Microsoft by the server's manager (GET /api/server/oauth). */
export interface ServerOauth {
  provider: OauthProvider;
  /** Null: there isn't one yet. */
  clientId: string | null;
  /** Comes from the server's configuration: can't be changed from here. */
  fixed: boolean;
  /** The address Google or Microsoft must return to. */
  redirect: string;
}

/** Login options shown on the sign-in page (GET /auth/methods). */
export interface AuthMethods {
  password: boolean;
  /** A new password account can be created right now. */
  registration: boolean;
  /** The first user needs the startup code written in the server's log. */
  registrationCode: boolean;
  /** Someone created a passkey: one can sign in with fingerprint, face or PIN. */
  passkey: boolean;
  oidc: { label: string } | null;
  dev: boolean;
}

export type ServerEvent =
  | { type: 'mailbox'; accountId: string; folder: string }
  | { type: 'reset'; accountId: string; folder: string }
  /** An assistant changed something in the mail. */
  | { type: 'changed' }
  /** The rest of some conversations arrived after the list that needed it. */
  | { type: 'threads' }
  /** A snoozed message is back in the inbox (uid is null if the server couldn't tell). */
  | { type: 'snoozeEnded'; accountId: string; uidValidity: string; uid: number | null; from: string; subject: string }
  /** The outbox changed; `sent` or `failed` tell which message left or didn't, `assistant` who just queued one. */
  | { type: 'outbox'; assistant?: string; sent?: string; warning?: string | null; failed?: string; error?: string }
  /** A sent message was opened. */
  | { type: 'reads'; accountId: string; messageId: string; reads: Reads }
  /** "Mark all as read" that took too long to wait for has finished. */
  | { type: 'readAll'; marked: number; errors: { accountId: string; error: string }[] }
  /** An event about to start; `join`: the address of the online meeting. */
  | { type: 'reminder'; title: string; body: string; url: string; join: string | null }
  | { type: 'hello' };

/**
 * Sent by the browser over the WebSocket: whether the app is in front of the user right now
 * (visible and focused). Phone notifications are skipped while any session is active.
 */
export type ClientEvent = { type: 'presence'; active: boolean };

export interface Passkey {
  id: string;
  name: string;
  createdAt: string;
  lastUsed: string | null;
}

/** One condition of a rule: words in the subject, in the text, in either or in the sender. */
export interface StarCondition {
  in: 'any' | 'subject' | 'text' | 'from';
  words: string;
}
/** Stars arriving messages by itself (GET /api/star-rules). `all`: every condition must hold, otherwise one is enough. */
export interface StarRule {
  id: string;
  all: boolean;
  conditions: StarCondition[];
}

/** A category the received mail is divided into: a list of its own, whatever folder the messages are in. */
export interface Topic {
  id: string;
  name: string;
  builtin: boolean;
  /** Kept, but out of the menu. */
  hidden?: boolean;
  /** What always goes here. */
  rules: StarRule[];
  total: number;
  unread: number;
}
export interface TopicsResponse {
  on: boolean;
  /** False if the server can't divide the mail. */
  available: boolean;
  topics: Topic[];
  /** Frequent senders in no category. */
  suggestions: { name: string; words: string; count: number }[];
  /** How many built-in ones were deleted. */
  removed: number;
  /** The mail is still being read: the numbers come later. */
  preparing?: boolean;
}

/** Check of a message (POST /api/message/check): the most serious things first. */
export interface MessageCheck {
  verdict: 'ok' | 'warning' | 'danger';
  notes: { level: 'ok' | 'info' | 'warning' | 'danger'; text: string }[];
  /** Names of the attachments with a virus: opened only after asking. */
  blocked?: string[];
}

/** An open session (GET /api/sessions). */
export interface DeviceSession {
  id: string;
  current: boolean;
  createdAt: string;
  lastUsed: string;
  userAgent: string;
  ip: string;
}

export interface OauthState {
  state: 'wait' | 'done' | 'error';
  accountId?: string;
  /** Connected, but with a limit: for example it can't send. */
  warning?: string | null;
  error?: string;
}

export interface CalendarView {
  id: string;
  name: string;
  color: string;
  visible: boolean;
  writable: boolean;
}

/** A connected calendar service. Password and full address never go back to the browser. */
export interface CalendarSource {
  id: string;
  kind: 'caldav' | 'ics' | 'google';
  name: string;
  host: string;
  user: string;
  calendars: CalendarView[];
}

/** The appointments of an .ics received by mail. */
export interface Invite {
  /** Whether every calendar said if it already has them. */
  checked: boolean;
  events: (Pick<CalendarEvent, 'uid' | 'title' | 'start' | 'end' | 'allDay' | 'location' | 'description' | 'recurring' | 'organizer' | 'guests' | 'join'> & {
    /** Whoever sent the invitation takes it back. */
    cancelled: boolean;
    /** Whoever sent it expects an answer. */
    asks: boolean;
    /** It's a guest's answer to one's own invitation. */
    reply: Guest | null;
    /** What was already answered. */
    answer: InviteAnswer | '';
    /** Where it already is; `same`: nothing has changed since then. */
    saved: { calendarId: string; calendar: string; start: string; end: string; allDay: boolean; same: boolean } | null;
  })[];
}

export type InviteAnswer = 'accepted' | 'declined' | 'tentative';

export interface Guest {
  address: string;
  name: string;
  state: InviteAnswer | 'waiting';
}

/** The event a message talks about; `start` empty if it names no day. */
export type EventProposal = Pick<CalendarEvent, 'title' | 'start' | 'end' | 'allDay' | 'location' | 'description'>;

export interface InviteResult {
  added: number;
  updated: number;
  removed: number;
}

export interface CalendarSourceInput {
  kind: 'caldav' | 'ics';
  name: string;
  url: string;
  user: string;
  password: string;
}

/** A calendar entry; repeating ones already arrive one at a time. */
export interface CalendarEvent {
  calendarId: string;
  href: string;
  etag: string | null;
  editable: boolean;
  uid: string;
  title: string;
  /** ISO time, or just the date if it lasts all day (`end` is the day after the last). */
  start: string;
  end: string;
  allDay: boolean;
  location: string;
  description: string;
  tentative: boolean;
  recurring: boolean;
  /** How often; `custom` if it's a rule that can't be chosen here. */
  repeat: EventRepeat | 'custom' | null;
  repeatUntil: string | null;
  /** Ripetizione cambiata a mano: quale era in origine. */
  recurrenceId: string | null;
  organizer: string | null;
  attendees: string[];
  guests: Guest[];
  /** Minutes before the start; negative: after midnight of an all-day event. */
  reminders: number[];
  /** The address of the online meeting. */
  join: string | null;
}

export interface EventsResponse {
  events: CalendarEvent[];
  errors: { calendarId: string; name: string; error: string }[];
}

export type EventRepeat = 'daily' | 'weekly' | 'monthly' | 'yearly';

export interface EventInput {
  title: string;
  start: string;
  end: string;
  allDay: boolean;
  tz: string;
  location: string;
  description: string;
  repeat?: EventRepeat | null;
  /** Last day of the repetition. */
  repeatUntil?: string | null;
  /** On an existing event: the repetition written here applies. Without it, it keeps the one it has. */
  changeRepeat?: boolean;
  /** Without it, the ones it has stay. */
  reminders?: number[];
  /** Addresses to invite; without it, the guests stay as they are. */
  guests?: string[];
  /** Mailbox the invitations leave from. */
  from?: string;
}

/** What happened to the viewer's account access. */
export interface SecurityEvent {
  id: number;
  at: string;
  kind: string;
  failed: boolean;
  ip: string;
  userAgent: string;
  detail: string;
}

export interface EventTarget {
  calendarId: string;
  href: string;
  etag: string | null;
  recurrenceId: string | null;
  /** Start of the occurrence touched. */
  occurrence: string;
}

export type AssistantScope = 'mail:read' | 'mail:organize' | 'mail:draft' | 'mail:send' | 'calendar:read' | 'calendar:write';

/** Someone on this server, as its manager sees them (GET /api/users). */
export interface ServerUser {
  id: string;
  name: string;
  createdAt: string;
  /** Null: no device signed in. */
  lastSeen: string | null;
  accounts: number;
  twoFactor: boolean;
  manager: boolean;
  me: boolean;
}
export interface ServerUsers {
  users: ServerUser[];
  /** Not used yet. The link itself is only seen when created. */
  invites: { id: string; note: string; createdAt: string; expiresAt: string }[];
}

/** An assistant that can use Posta (MCP). The token is only seen when created. */
export interface AssistantView {
  id: string;
  name: string;
  scopes: AssistantScope[];
  /** null = all mailboxes, future ones included. */
  accounts: string[] | null;
  createdAt: string;
  expiresAt: string | null;
  lastUsed: string | null;
  lastIp: string | null;
}

/** A line of the assistants' log (GET /api/assistants/activity). */
export interface AssistantEvent {
  id: number;
  at: string;
  assistant: string;
  tool: string;
  /** Names of the mailboxes touched; empty = no specific mailbox. */
  mailbox: string;
  /** Recipients of a send, or "action:how many". */
  detail: string;
  failed: boolean;
  times: number;
}

/** click: the server asks; mail: a message to send; pagina: a site to open. */
export type Unsubscribe = { kind: 'clic'; host: string } | { kind: 'mail'; mailto: string } | { kind: 'pagina'; url: string; host: string };

/** Who sends newsletters or lists to a mailbox, among inbox mail. */
export interface SubscriptionSender {
  accountId: string;
  address: string;
  name: string;
  count: number;
  last: string;
  /** The newest message telling how to unsubscribe. */
  message: MessageRef | null;
  unsubscribe: Unsubscribe | null;
  /** When the unsubscribe request was accepted. */
  unsubscribedAt: string | null;
}
export interface SubscriptionsResponse {
  senders: SubscriptionSender[];
  /** scanning: the reading goes on, ask again shortly. complete: read in full at least once. limited: the oldest messages aren't looked at. */
  mailboxes: { accountId: string; scanned: number; total: number; scanning: boolean; complete: boolean; limited: boolean; error: string | null }[];
}

/** What was marked read with "Mark all as read". */
export interface ReadAllResult {
  /** It takes long: it goes on by itself, and `readAll` tells when it's done. */
  pending?: boolean;
  marked: { accountId: string; folder: string; uidValidity: string; uids: number[] }[];
  errors: { accountId: string; error: string }[];
}

/** An export or import of a mailbox: running, or its latest outcome. */
export interface Transfer {
  id: string;
  kind: 'export' | 'import';
  accountId: string;
  /** File name. */
  name: string;
  state: 'running' | 'done' | 'failed' | 'cancelled';
  error: string | null;
  done: number;
  /** Already there. */
  skipped: number;
  failed: number;
  folder: string;
  percent: number;
}
