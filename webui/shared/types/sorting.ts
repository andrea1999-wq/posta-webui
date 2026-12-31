import type { MessageRef } from './messages.js';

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
  /** False if the server doesn't keep the mail on disk. */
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
  /** Whether the user said the warnings are wrong; missing if there is none, or on a server that can't learn it. */
  reported?: boolean;
}

/** click: the server asks; mail: a message to send; pagina: a site to open. */
export type Unsubscribe =
  { kind: 'clic'; host: string } | { kind: 'mail'; mailto: string } | { kind: 'pagina'; url: string; host: string };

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
  mailboxes: {
    accountId: string;
    scanned: number;
    total: number;
    scanning: boolean;
    complete: boolean;
    limited: boolean;
    error: string | null;
  }[];
}

/** What was marked read with "Mark all as read". */
export interface ReadAllResult {
  /** It takes long: it goes on by itself, and `readAll` tells when it's done. */
  pending?: boolean;
  marked: { accountId: string; folder: string; uidValidity: string; uids: number[] }[];
  errors: { accountId: string; error: string }[];
}
