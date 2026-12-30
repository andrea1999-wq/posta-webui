import type { Address } from './mailboxes.js';
import type { AttachmentView, MessageRef } from './messages.js';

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
  /** ISO time: nobody has answered by then, and the writer is told. */
  awaitUntil?: string | null;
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
