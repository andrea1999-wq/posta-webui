import type { AccountDefaults, OauthProvider } from './mailboxes.js';
import type { SwipeAction } from './messages.js';
import type { ServerRole } from './server.js';
import type { SignatureUse } from './signatures.js';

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
  /** With the one above: also in spam and trash, and when the sender looks forged. */
  imagesEverywhere: boolean;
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
  /** "Send" asks about the reading pixel; otherwise a button in the composer turns it on. */
  askTracking: boolean;
  /** Notifications of new mail, on every device; those of the calendar are apart. */
  mailAlerts: boolean;
  /** Notifications only for messages written by people. */
  notifyPeopleOnly: boolean;
  /** The sound of new mail, by mailbox id; one that is missing sounds as the device decides. */
  accountSounds: Record<string, Sound>;
  /** What the assistant writes goes straight into the message, without being proposed first. */
  assistantDirect: boolean;
  /** Plain text, for the apps: the server keeps it equal to the signature chosen in `signatureUse`. */
  signature: string;
  /** Different signatures for single mailboxes; empty = none. Where missing `signature` applies. */
  signatures: Record<string, string>;
  /** Which signature goes where. null: /api/signatures has never been asked, and prepares it. */
  signatureUse: SignatureUse | null;
  /** Where appointments received by mail go: a calendar's id, `app` for another app, empty to be asked. */
  inviteTarget: string;
  calendarAlerts: CalendarAlerts;
}

/** As in server/src/alerts/sounds.rs: files of ours in web/public/sounds, except `none`. */
export type Sound = 'none' | 'bell' | 'chime' | 'drop' | 'marimba' | 'knock' | 'pop';

/** The notices of the appointments: separate from those of the mail. */
export interface CalendarAlerts {
  enabled: boolean;
  /** `minimal`: only that there is an appointment, without saying which. */
  content: 'full' | 'minimal';
  /** Usual reminders of a new event, in minutes before the start. */
  timed: number[];
  /** The same for whole days, counted from midnight; negative: during the day itself. */
  allDay: number[];
  /** The usual ones also for events written elsewhere without any. */
  forAll: boolean;
  /** Calendars that never give notice. */
  muted: string[];
  /** How late a notice is still given, if the server was off at the right time. */
  lateMinutes: number;
  /** How often the calendars are read again. */
  refreshMinutes: number;
}

/** Google Drive and OneDrive, for files too big for a message. `available`: services that can be connected here. */
export interface Drives {
  drives: { id: string; kind: OauthProvider; email: string }[];
  available: OauthProvider[];
}
/** Google Drive for big files: `off` the API isn't enabled, `missing` not connected yet, `unknown` can't tell now. */
export type DriveState = 'ok' | 'off' | 'missing' | 'unknown';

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
  /** Where one can sign in without a password: the server's manager decides. */
  oauth: OauthProvider[];
  /** Manages the server: its owner, or a manager. */
  manager: boolean;
  role: ServerRole;
  /** Starting values for a new mail account. */
  accountDefaults: AccountDefaults;
}
