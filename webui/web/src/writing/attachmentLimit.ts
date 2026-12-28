import { tr } from '../core/language';
import { formatSize } from '../core/util';

type Peso = { name: string; size: number };
const somma = (l: Peso[]) => l.reduce((n, f) => n + f.size, 0);

/** Which of the chosen files still fit, in order, with `usati` bytes already taken; and what to say about the others. */
export function entrano<T extends Peso>(scelti: T[], usati: number, limite: number | null): { dentro: T[]; fuori: T[]; errore: string | null } {
  if (limite === null) return { dentro: scelti, fuori: [], errore: null };
  const dentro: T[] = [];
  const fuori: T[] = [];
  for (const f of scelti) (usati + somma(dentro) + f.size <= limite ? dentro : fuori).push(f);
  const enorme = fuori.find((f) => f.size > limite);
  const errore = enorme
    ? tr`“${enorme.name}” pesa ${formatSize(enorme.size)}: con questa casella gli allegati possono pesare al massimo ${formatSize(limite)} in tutto.`
    : fuori.length
      ? tr`Non c’è più posto per ${fuori.map((f) => `“${f.name}”`).join(', ')}: con questa casella gli allegati possono pesare al massimo ${formatSize(limite)} in tutto.`
      : null;
  return { dentro, fuori, errore };
}
/** Says that the message leaves with its files; nothing to say if there are none. */
export const conAllegati = (quanti: number, peso: number) => (quanti === 0 ? '' : quanti === 1 ? tr`con 1 allegato (${formatSize(peso)})` : tr`con ${quanti} allegati (${formatSize(peso)})`);
/** With another mailbox chosen, what was fine before may be too much. */
export const troppo = (peso: number, limite: number | null) =>
  limite !== null && peso > limite ? tr`Gli allegati pesano ${formatSize(peso)}: con questa casella possono pesare al massimo ${formatSize(limite)} in tutto.` : null;
