import type { MessageDetail, MessageRef } from '../../../shared/types';
import { orCopy } from './connection';
import { trim } from './room';
import { cutoff, offlineOn } from './settings';
import { keyOf, look, now, type Size, write } from './store';

export async function rememberBody(r: MessageRef, d: MessageDetail, mine = now()): Promise<void> {
  const at = Date.parse(d.date) || 0;
  if (!offlineOn() || at < cutoff()) return;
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
