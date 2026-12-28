import type { Reads } from '../../../shared/types';
import { tr } from '../core/language';
import { formatFullDate } from '../core/util';

/** What is known about a sent message. There's a single image: with several recipients we can't tell who opened it. */
export function aperture(r: Reads, piu: boolean): string {
  if (r.opens && r.first) {
    const quando = formatFullDate(r.first);
    const prima = piu ? tr`Probabilmente letto da almeno un destinatario: ${quando}` : tr`Probabilmente letto: ${quando}`;
    return r.opens > 1 && r.last ? `${prima} · ${tr`${r.opens} volte, l'ultima ${formatFullDate(r.last)}`}` : prima;
  }
  if (r.auto) return tr`Scaricato in automatico da un programma: forse non è stato letto.`;
  return tr`Non risulta aperto. Se il destinatario blocca le immagini, non si può sapere.`;
}
