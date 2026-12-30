import type { Reads } from './messages.js';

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
  /** An appointment is about to start. */
  | { type: 'reminder'; title: string; body: string; url: string; join: string | null }
  /** The messages waiting for an answer changed; `late`: nobody answered this one in time. */
  | { type: 'awaited'; late?: string }
  /** Settings taken from a file. */
  | { type: 'settings' }
  | { type: 'hello' };

/**
 * Sent by the browser over the WebSocket: whether the app is in front of the user right now
 * (visible and focused). Phone notifications are skipped while any session is active.
 */
export type ClientEvent = { type: 'presence'; active: boolean };
