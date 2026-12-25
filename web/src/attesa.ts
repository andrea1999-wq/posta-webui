import { tr } from './lingua';

/** Attese proposte dopo "Invia", in secondi. Il server ne accetta fino a 600. */
export const ATTESE = [0, 5, 10, 20, 30, 40, 50, 60, 120, 300, 600];

/** Un'attesa nelle impostazioni: "30 secondi", "2 minuti". */
export const nomeAttesa = (s: number): string =>
  s === 0 ? tr`Non aspettare: parte subito` : s === 60 ? tr`1 minuto` : s > 60 && s % 60 === 0 ? tr`${s / 60} minuti` : tr`${s} secondi`;

/** Quanto manca alla partenza, come lo dice l'avviso dopo "Invia". */
export function partenza(ms: number): string {
  const s = Math.ceil(ms / 1000);
  if (s <= 0) return tr`Sta partendo…`;
  if (s === 1) return tr`Parte fra 1 secondo`;
  return s <= 60 ? tr`Parte fra ${s} secondi` : tr`Parte fra ${`${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`} minuti`;
}
