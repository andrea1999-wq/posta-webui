import type { Reads } from '../../shared/types';
import { tr } from './language';
import { formatFullDate } from './util';

/** What is known about a sent message. There's a single image: with several recipients we can't tell who opened it. */
export function aperture(r: Reads, piu: boolean): string {
  if (r.opens && r.first) {
    const quando = formatFullDate(r.first);
    const prima = piu ? tr`Aperto da almeno un destinatario: ${quando}` : tr`Aperto: ${quando}`;
    return r.opens > 1 && r.last ? `${prima} · ${tr`${r.opens} volte, l'ultima ${formatFullDate(r.last)}`}` : prima;
  }
  if (r.auto) return tr`Forse aperto: il programma del destinatario scarica le immagini da solo, quindi non si può dire.`;
  return tr`Non risulta aperto. Se il destinatario blocca le immagini, non si può sapere.`;
}
