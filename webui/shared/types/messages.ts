import type { Address } from './mailboxes.js';
import type { Unsubscribe } from './sorting.js';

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
  /** It can be read as an electronic invoice. Large messages only say so for XML files. */
  invoice?: boolean;
}

export interface InvoiceRow {
  label: string;
  value: string;
  /** Second line, e.g. "2 pz × 50,00 € · IVA 22%". */
  note?: string;
}
/** An electronic invoice, already in the reader's language: whoever draws it doesn't need to know the formats. */
export interface InvoiceView {
  title: string;
  date: string;
  total: string;
  format: string;
  signed: boolean;
  sections: {
    title: string;
    rows: InvoiceRow[];
    /** Rows with an amount each, not label and value. */ lines?: boolean;
  }[];
}

export type HtmlStyle = 'simple' | 'designed';

/** A message attached to another one (.eml), read without downloading it. */
export interface AttachedMessage extends Pick<
  MessageDetail,
  | 'subject'
  | 'from'
  | 'to'
  | 'cc'
  | 'text'
  | 'html'
  | 'css'
  | 'htmlStyle'
  | 'remoteContentBlocked'
  | 'remoteContentLoaded'
  | 'attachments'
> {
  date: string | null;
}
/** Italian certified mail: what the envelope says it is. The provider's signature isn't verified. */
export type Pec =
  /** The real message is the attached `postacert.eml`. */
  | { kind: 'message' }
  /** Ordinary mail that reached a certified mailbox. */
  | { kind: 'anomaly' }
  | {
      kind: 'receipt';
      receipt:
        | 'accettazione'
        | 'non-accettazione'
        | 'presa-in-carico'
        | 'avvenuta-consegna'
        | 'errore-consegna'
        | 'preavviso-errore-consegna'
        | 'rilevazione-virus';
    };

export interface MessageDetail {
  pec?: Pec;
  /** How to unsubscribe, from the headers or from the link in the text; only for newsletters, and missing if neither says it. */
  unsubscribe?: Unsubscribe;
  /** The sender check failed: warn before asking to unsubscribe. */
  unsubscribeForged?: true;
  /** Already unsubscribed: when. Missing if they still write days later, and one can ask again. */
  unsubscribedAt?: string;
  /** The sender's group, corrected by the user if they did. */
  category?: Category;
  /** One-time code found in the message, ready to copy. */
  code?: string;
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
