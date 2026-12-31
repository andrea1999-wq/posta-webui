import type { Trackers } from '../../../shared/types';
import { tr } from '../core/language';

/** Notice about tracking pixels: who is behind them and what became of them. */
const firsts = (n: string[]) => n.slice(0, 3).join(', ') + (n.length > 3 ? '…' : '');
export const pixelPassed = (t: Trackers): string =>
  tr`Un pixel di tracciamento è passato (${firsts(t.passed)}): si è riconosciuto solo dopo averlo caricato, quindi chi l'ha mandato può sapere che hai aperto il messaggio.`;
export function pixelNotice(t: Trackers, images: boolean): string {
  const who = firsts(t.names);
  if (t.blocked) return tr`Pixel di tracciamento bloccato (${who}): serviva a sapere se e quando apri il messaggio.`;
  return images
    ? tr`Questo messaggio ha un pixel di tracciamento (${who}): chi l'ha mandato può sapere che l'hai aperto.`
    : tr`Questo messaggio ha un pixel di tracciamento (${who}): si attiva se mostri le immagini.`;
}
