import type { Address } from './mailboxes.js';

/** A text with a name, to put in a message (GET /api/replies). With `{{destinatario}}`, `{{nome}}`… in place of the details. */
export interface ReadyReplyInput {
  name: string;
  html: string;
  /** Of a shared one: the addresses and `@domains` it's for; empty for everybody. */
  senders?: string[];
}
export interface ReadyReply extends ReadyReplyInput {
  id: string;
  /** Of a shared one: which of one's own mailboxes it's for. */
  accounts?: string[];
}
export interface ReadyReplies {
  own: ReadyReply[];
  /** By whoever manages the server. */
  shared: ReadyReply[];
}

/** The automatic answer while away (GET /api/away). */
export interface Away {
  on: boolean;
  /** Days, `2026-12-31`. */
  from: string | null;
  until: string | null;
  /** Empty: made from that of the message received. */
  subject: string;
  text: string;
  /** Empty: all the mailboxes. */
  accounts: string[];
}
export interface AwayStatus {
  own: Away;
  /** Decided by whoever manages the server: they hold if one's own is off. */
  office: { accountId: string; away: Away }[];
  /** The mailboxes answering today. */
  active: { accountId: string; office: boolean }[];
}
export interface OfficeAway {
  email: string;
  away: Away;
}

/** A message sent, waiting for an answer (GET /api/awaited). */
export interface Awaited {
  id: string;
  accountId: string;
  messageId: string;
  until: string;
  /** The time has passed and nobody has answered. */
  late: boolean;
  subject: string;
  to: Address[];
  sentAt: string;
}

/** What came in from a settings file (POST /api/settings/import). */
export interface SettingsImported {
  signatures: number;
  rules: number;
  topics: number;
  senders: number;
  replies: number;
  away: boolean;
  office: number;
  preferences: boolean;
  /** Mailboxes of the file that aren't here. */
  missing: string[];
}
