import type { Trackers } from '../../../shared/types';
import { tr } from '../core/language';

/** Notice about tracking pixels: who is behind them and what became of them. */
const primi = (n: string[]) => n.slice(0, 3).join(', ') + (n.length > 3 ? '…' : '');
export const pixelPassato = (t: Trackers): string => tr`Un pixel di tracciamento è passato (${primi(t.passed)}): si è riconosciuto solo dopo averlo caricato, quindi chi l'ha mandato può sapere che hai aperto il messaggio.`;
export function avvisoPixel(t: Trackers, immagini: boolean): string {
  const chi = primi(t.names);
  if (t.blocked) return tr`Pixel di tracciamento bloccato (${chi}): serviva a sapere se e quando apri il messaggio.`;
  return immagini ? tr`Questo messaggio ha un pixel di tracciamento (${chi}): chi l'ha mandato può sapere che l'hai aperto.` : tr`Questo messaggio ha un pixel di tracciamento (${chi}): si attiva se mostri le immagini.`;
}
