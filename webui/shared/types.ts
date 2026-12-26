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
  /** Si entra dal sito di Google o Microsoft, senza password. */
  oauth: OauthProvider | null;
}

/**
 * What the "Add account" form starts with for this user: the admin's defaults with tokens such as
 * {username} already filled in. Fields without a default are empty.
 */
/** Server trovati dal solo indirizzo (motore/src/ricerca.rs). */
export interface DiscoveredServers {
  imap: { host: string; port: number; tls: TlsMode; user: string };
  smtp: { host: string; port: number; tls: TlsMode; user: string };
  source: 'domain' | 'thunderbird' | 'dns' | 'guess';
  /** Il server è di un altro dominio e lo dice solo il DNS: va controllato da chi legge. */
  check: boolean;
  /** Il servizio non accetta più password dai programmi di posta. */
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

/** Aperture di un messaggio spedito chiedendo di saperlo. */
export interface Reads {
  opens: number;
  first: string | null;
  last: string | null;
  /** L'immagine l'ha chiesta anche un programma che lo fa da solo, senza che nessuno legga. */
  auto: boolean;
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
  /** Gruppo della posta smart. */
  category: Category;
  reads?: Reads;
  /** Perché sembra spam, se lo sembra: solo in arrivo, e il messaggio resta dov'è. */
  spam?: string[];
  /** ISO time the message returns to the inbox, while it waits in the Snoozed folder. */
  snoozedUntil?: string;
}

/** Gruppi della posta smart: persone, notifiche automatiche, newsletter. */
export type Category = 'person' | 'notification' | 'newsletter';

/** Per-account position in a mailbox stream. */
export interface AccountCursor {
  uidValidity: string;
  /** Messages with UID strictly below this value have not been returned yet. */
  beforeUid: number;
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
}

export type HtmlStyle = 'simple' | 'designed';

export interface MessageDetail {
  /** Come disiscriversi da una newsletter; manca se il mittente risulta falso. */
  unsubscribe?: Unsubscribe;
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
  /** Pixel di tracciamento trovati nel messaggio, se ce ne sono: non contano in `remoteContentBlocked` quando sono bloccati. */
  trackers?: Trackers;
  attachments: AttachmentView[];
  /**
   * The message is large, so only its headers and text were downloaded: attachments are fetched
   * by part, and inline images in `html` are <img data-posta-part="…"> placeholders that the
   * browser fills in (from the attachment with that part) once they have loaded.
   */
  partial?: boolean;
  reads?: Reads;
  /** Perché sembra spam, se lo sembra: solo in arrivo, e il messaggio resta dov'è. */
  spam?: string[];
  /** ISO time the message returns to the inbox, while it waits in the Snoozed folder. */
  snoozedUntil?: string;
}

/** Immagini che servono solo a far sapere a chi ha spedito se e quando il messaggio viene aperto. */
export interface Trackers {
  count: number;
  /** Chi c'è dietro: il nome del servizio, se è noto, o il suo server. */
  names: string[];
  /** Falso solo se il blocco è spento nelle impostazioni. */
  blocked: boolean;
  /** Scoperti solo dopo averli caricati, dalla misura vera: chi ha spedito può già saperlo. */
  passed: string[];
  /** L'indirizzo o il dominio a cui l'utente permette di sapere quando apre i messaggi, se è per quello che non è bloccato. */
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
  /** Invio programmato: ora ISO. */
  sendAt?: string | null;
  /** Secondi in cui l'invio si può ancora annullare. */
  undoSeconds?: number;
  /** Il salvataggio automatico di questo messaggio, che da qui in poi non serve più. */
  autosave?: string;
  /** Chiede di sapere se viene aperto. */
  track?: boolean;
  /** Con `track`: una riga in fondo al messaggio lo dice a chi riceve. */
  trackNotice?: boolean;
}

/** Un messaggio che si sta scrivendo, salvato da solo. Dei file allegati c'è solo il nome. */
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
  /** Il messaggio aspetta nella posta in uscita: per essere annullabile o perché programmato. */
  queued?: { id: string; sendAt: string; scheduled: boolean };
}

/** Un messaggio nella posta in uscita (GET /api/outbox). */
export interface OutboxItem {
  id: string;
  accountId: string;
  sendAt: string;
  scheduled: boolean;
  /** saving, sent: già partito, manca la copia in Inviati (si riprova da soli, senza rispedire). */
  state: 'waiting' | 'sending' | 'failed' | 'saving' | 'sent';
  attempts: number;
  error: string | null;
  subject: string;
  to: Address[];
  /** Nome dell'assistente che l'ha scritto. */
  assistant: string | null;
}

export interface DraftResult {
  draft: MessageRef | null;
}

/** full: sender and subject in phone notifications; minimal: only "New message" and the account. */
export type NotificationContent = 'preview' | 'full' | 'minimal';

/** Colore di pulsanti e icone. */
export type AccentColor = 'blue' | 'teal' | 'green' | 'orange' | 'red' | 'pink' | 'purple' | 'graphite';

export interface Preferences {
  theme: 'system' | 'light' | 'white' | 'sepia' | 'dark' | 'amoled' | 'gray' | 'darcula' | 'dracula' | 'nord';
  accent: AccentColor;
  /** null: la lingua del dispositivo. */
  language: 'it' | 'en' | 'de' | null;
  pageSize: number;
  markReadOnOpen: boolean;
  swipeLeft: SwipeAction;
  swipeRight: SwipeAction;
  notificationContent: NotificationContent;
  /** Show senders' pictures (Gravatar, Libravatar, their domain's icon) instead of initials. */
  contactPhotos: boolean;
  /** Le immagini esterne si vedono subito, tranne in spam e cestino e con un mittente falso. */
  alwaysShowImages: boolean;
  /** Avvisa se un messaggio in arrivo sembra spam e impara da ciò che si sposta in Spam. */
  spamFilter: boolean;
  /** I pixel di tracciamento non si scaricano mai, nemmeno mostrando le immagini. */
  blockTrackers: boolean;
  /** Secondi per annullare un invio (0 = parte subito). */
  undoSendSeconds: number;
  /** Raggruppa la posta in arrivo in persone, notifiche e newsletter. */
  smartInbox: boolean;
  /** Non serve più qui: si chiede a ogni invio. Resta per le app. */
  trackOpens: boolean;
  /** Notifiche solo per i messaggi scritti da persone. */
  notifyPeopleOnly: boolean;
  /** Firma in testo semplice, aggiunta ai messaggi nuovi e alle risposte. */
  signature: string;
  /** Firme diverse per singole caselle; vuota = nessuna. Dove manca vale `signature`. */
  signatures: Record<string, string>;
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
  /** Versione del server: le app per PC e Android escono insieme, con lo stesso numero. */
  version: string;
  /** Da dove si può entrare senza password: lo decide chi gestisce il server. */
  oauth: OauthProvider[];
  /** Gestisce il server: è il primo che si è registrato. */
  manager: boolean;
  /** Starting values for a new mail account. */
  accountDefaults: AccountDefaults;
}

/** L'app registrata presso Google o Microsoft da chi gestisce il server (GET /api/server/oauth). */
export interface ServerOauth {
  provider: OauthProvider;
  /** Null: non c'è ancora. */
  clientId: string | null;
  /** Viene dalla configurazione del server: da qui non si cambia. */
  fixed: boolean;
  /** L'indirizzo a cui Google o Microsoft devono tornare. */
  redirect: string;
}

/** Login options shown on the sign-in page (GET /auth/methods). */
export interface AuthMethods {
  password: boolean;
  /** A new password account can be created right now. */
  registration: boolean;
  /** Per il primo utente serve il codice di avvio scritto nel registro del server. */
  registrationCode: boolean;
  /** Qualcuno ha creato una passkey: si può entrare con impronta, volto o PIN. */
  passkey: boolean;
  oidc: { label: string } | null;
  dev: boolean;
}

export type ServerEvent =
  | { type: 'mailbox'; accountId: string; folder: string }
  | { type: 'reset'; accountId: string; folder: string }
  /** Un assistente ha cambiato qualcosa nella posta. */
  | { type: 'changed' }
  /** The rest of some conversations arrived after the list that needed it. */
  | { type: 'threads' }
  /** A snoozed message is back in the inbox (uid is null if the server couldn't tell). */
  | { type: 'snoozeEnded'; accountId: string; uidValidity: string; uid: number | null; from: string; subject: string }
  /** La posta in uscita è cambiata; `sent` o `failed` dicono quale messaggio è partito o no, `assistant` chi ne ha appena messo in coda uno. */
  | { type: 'outbox'; assistant?: string; sent?: string; warning?: string | null; failed?: string; error?: string }
  /** Un messaggio spedito è stato aperto. */
  | { type: 'reads'; accountId: string; messageId: string; reads: Reads }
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

/** Controllo di un messaggio (POST /api/message/check): le cose più gravi per prime. */
export interface MessageCheck {
  verdict: 'ok' | 'warning' | 'danger';
  notes: { level: 'ok' | 'info' | 'warning' | 'danger'; text: string }[];
}

/** Un accesso aperto (GET /api/sessions). */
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
  /** Collegata, ma con un limite: per esempio non può spedire. */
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

/** Un servizio di calendari collegato. Password e indirizzo completo non tornano mai al browser. */
export interface CalendarSource {
  id: string;
  kind: 'caldav' | 'ics' | 'google';
  name: string;
  host: string;
  user: string;
  calendars: CalendarView[];
}

export interface CalendarSourceInput {
  kind: 'caldav' | 'ics';
  name: string;
  url: string;
  user: string;
  password: string;
}

/** Una voce del calendario; quelle che si ripetono arrivano già una per volta. */
export interface CalendarEvent {
  calendarId: string;
  href: string;
  etag: string | null;
  editable: boolean;
  uid: string;
  title: string;
  /** Ora ISO, oppure solo la data se dura tutto il giorno (`end` è il giorno dopo l'ultimo). */
  start: string;
  end: string;
  allDay: boolean;
  location: string;
  description: string;
  tentative: boolean;
  recurring: boolean;
  /** Ogni quanto; `custom` se è una regola che qui non si può scegliere. */
  repeat: EventRepeat | 'custom' | null;
  repeatUntil: string | null;
  /** Ripetizione cambiata a mano: quale era in origine. */
  recurrenceId: string | null;
  organizer: string | null;
  attendees: string[];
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
  /** Ultimo giorno della ripetizione. */
  repeatUntil?: string | null;
  /** Su un evento che c'è già: vale la ripetizione scritta qui. Senza, resta quella che ha. */
  changeRepeat?: boolean;
}

/** Che cosa è successo all'accesso di chi guarda. */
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
  /** Inizio della ripetizione toccata. */
  occurrence: string;
}

export type AssistantScope = 'mail:read' | 'mail:organize' | 'mail:draft' | 'mail:send' | 'calendar:read' | 'calendar:write';

/** Un assistente che può usare Posta (MCP). Il gettone si vede solo quando si crea. */
export interface AssistantView {
  id: string;
  name: string;
  scopes: AssistantScope[];
  /** null = tutte le caselle, anche quelle future. */
  accounts: string[] | null;
  createdAt: string;
  expiresAt: string | null;
  lastUsed: string | null;
  lastIp: string | null;
}

/** Una riga del registro degli assistenti (GET /api/assistants/activity). */
export interface AssistantEvent {
  id: number;
  at: string;
  assistant: string;
  tool: string;
  /** Nomi delle caselle toccate; vuoto = non riguarda una casella precisa. */
  mailbox: string;
  /** Destinatari di un invio, oppure "azione:quanti". */
  detail: string;
  failed: boolean;
  times: number;
}

/** click: lo chiede il server; mail: un messaggio da spedire; pagina: un sito da aprire. */
export type Unsubscribe = { kind: 'clic'; host: string } | { kind: 'mail'; mailto: string } | { kind: 'pagina'; url: string; host: string };

/** Chi manda newsletter o liste a una casella, tra la posta in arrivo. */
export interface SubscriptionSender {
  accountId: string;
  address: string;
  name: string;
  count: number;
  last: string;
  /** Il messaggio più recente che dice come disiscriversi. */
  message: MessageRef | null;
  unsubscribe: Unsubscribe | null;
  /** Quando la richiesta di disiscrizione è stata accettata. */
  unsubscribedAt: string | null;
}
export interface SubscriptionsResponse {
  senders: SubscriptionSender[];
  /** scanning: la lettura continua, si richiede fra poco. complete: letta tutta almeno una volta. limited: i messaggi più vecchi non si guardano. */
  mailboxes: { accountId: string; scanned: number; total: number; scanning: boolean; complete: boolean; limited: boolean; error: string | null }[];
}

/** Cosa è stato segnato letto con "Segna tutto come letto". */
export interface ReadAllResult {
  marked: { accountId: string; folder: string; uidValidity: string; uids: number[] }[];
  errors: { accountId: string; error: string }[];
}
