import type { Reads } from '../../../shared/types';
import { tr } from '../core/language';
import { formatFullDate } from '../core/util';

/** What is known about a sent message. There's a single image: with several recipients we can't tell who opened it. */
export function openingsText(r: Reads, more: boolean): string {
  if (r.opens && r.first) {
    const when = formatFullDate(r.first);
    const before = more ? tr`Probabilmente letto da almeno un destinatario: ${when}` : tr`Probabilmente letto: ${when}`;
    return r.opens > 1 && r.last ? `${before} · ${tr`${r.opens} volte, l'ultima ${formatFullDate(r.last)}`}` : before;
  }
  if (r.auto) return tr`Scaricato in automatico da un programma: forse non è stato letto.`;
  return tr`Non risulta aperto. Se il destinatario blocca le immagini, non si può sapere.`;
}
