import type { AttachedMessage, MessageDetail, MessageRef } from '../../../shared/types';
import { orCopy } from './connection';
import { trim } from './room';
import { cutoff, offlineOn } from './settings';
import { keyOf, look, now, type Size, write } from './store';

/** With the message inside a certified envelope, which is an attachment of its own. */
type Kept = MessageDetail & { original?: AttachedMessage };

export async function rememberBody(r: MessageRef, m: Kept, mine = now()): Promise<void> {
  const at = Date.parse(m.date) || 0;
  if (!offlineOn() || at < cutoff()) return;
  // Read again without it: the one already kept stays good.
  const original = m.original ?? (m.pec && (await look<Kept>('bodies', keyOf(r)))?.original);
  const d: Kept = original ? { ...m, original } : m;
  const size: Size = { size: JSON.stringify(d).length, at };
  await Promise.all([write(mine, 'bodies', [[keyOf(r), d]]), write(mine, 'sizes', [[keyOf(r), size]])]);
}
/** The real one came after its copy was shown. */
export const lateMessages = new Set<(r: MessageRef, d: MessageDetail) => void>();
/** `own`: as the preferences want it, not with images asked for this once. */
export function message(r: MessageRef, own: boolean, ask: () => Promise<MessageDetail>): Promise<MessageDetail> {
  const mine = now();
  return orCopy(async () => {
    const d = await ask();
    if (own) void rememberBody(r, d, mine).then(trim);
    return d;
  }, () => look<MessageDetail>('bodies', keyOf(r)), own ? (d) => lateMessages.forEach((f) => f(r, d)) : undefined);
}
/** The message inside a certified envelope, kept together with it. */
export function certified(r: MessageRef, d: Kept, ask: () => Promise<AttachedMessage>): Promise<AttachedMessage> {
  const mine = now();
  return orCopy(async () => {
    const original = await ask();
    void rememberBody(r, { ...d, original }, mine).then(trim);
    return original;
  }, async () => (await look<Kept>('bodies', keyOf(r)))?.original);
}
