import { tr } from '../core/language';
import { formatSize } from '../core/util';

type Weight = { name: string; size: number };
const sum = (l: Weight[]) => l.reduce((n, f) => n + f.size, 0);

/** Which of the chosen files still fit, in order, with `used` bytes already taken; and what to say about the others. */
export function fitting<T extends Weight>(
  chosen: T[],
  used: number,
  limit: number | null,
): { inside: T[]; outside: T[]; error: string | null } {
  if (limit === null) return { inside: chosen, outside: [], error: null };
  const inside: T[] = [];
  const outside: T[] = [];
  for (const f of chosen) (used + sum(inside) + f.size <= limit ? inside : outside).push(f);
  const huge = outside.find((f) => f.size > limit);
  const error = huge
    ? tr`“${huge.name}” pesa ${formatSize(huge.size)}: con questa casella gli allegati possono pesare al massimo ${formatSize(limit)} in tutto.`
    : outside.length
      ? tr`Non c’è più posto per ${outside.map((f) => `“${f.name}”`).join(', ')}: con questa casella gli allegati possono pesare al massimo ${formatSize(limit)} in tutto.`
      : null;
  return { inside, outside, error };
}
/** Says that the message leaves with its files; nothing to say if there are none. */
export const withAttachments = (howMany: number, weight: number) =>
  howMany === 0
    ? ''
    : howMany === 1
      ? tr`con 1 allegato (${formatSize(weight)})`
      : tr`con ${howMany} allegati (${formatSize(weight)})`;
/** With another mailbox chosen, what was fine before may be too much. */
export const tooMuch = (weight: number, limit: number | null) =>
  limit !== null && weight > limit
    ? tr`Gli allegati pesano ${formatSize(weight)}: con questa casella possono pesare al massimo ${formatSize(limit)} in tutto.`
    : null;
