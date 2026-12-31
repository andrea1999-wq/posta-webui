import { tr } from '../core/language';

/** Waits offered after "Send", in seconds. The server accepts up to 600. */
export const WAITS = [0, 5, 10, 20, 30, 40, 50, 60, 120, 300, 600];

/** A wait in the settings: "30 seconds", "2 minutes". */
export const waitName = (s: number): string =>
  s === 0
    ? tr`Non aspettare: parte subito`
    : s === 60
      ? tr`1 minuto`
      : s > 60 && s % 60 === 0
        ? tr`${s / 60} minuti`
        : tr`${s} secondi`;

/** How long until it leaves, as the notice after "Send" puts it. */
export function departure(ms: number): string {
  const s = Math.ceil(ms / 1000);
  if (s <= 0) return tr`Sta partendo…`;
  if (s === 1) return tr`Parte fra 1 secondo`;
  return s <= 60
    ? tr`Parte fra ${s} secondi`
    : tr`Parte fra ${`${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`} minuti`;
}
