import { useSyncExternalStore } from 'react';
import { tr } from '../core/language';

/**
 * How a computer's screen is divided, chosen in each browser: menu, list and message side by side, or only two
 * columns, where the open message takes the place of the list. A button changes it for the moment.
 */
export const COLONNE = { tre: tr`Tre colonne`, due: tr`Due colonne` } as const;
export type Colonne = keyof typeof COLONNE;

const CHIAVE = 'posta-colonne';
const ascolta = new Set<() => void>();
const avvisa = () => {
  for (const f of ascolta) f();
};
const segui = (f: () => void) => {
  ascolta.add(f);
  return () => void ascolta.delete(f);
};

export const colonneValide = (v: string | null): Colonne => (v === 'due' ? 'due' : 'tre');
const serie = (): Colonne => colonneValide(localStorage.getItem(CHIAVE));
/** The button's choice, until the page is reloaded. null: as in the settings. */
let adesso: Colonne | null = null;

export function scegliColonne(c: Colonne): void {
  localStorage.setItem(CHIAVE, c);
  adesso = null;
  avvisa();
}
export function cambiaColonne(): void {
  adesso = (adesso ?? serie()) === 'due' ? 'tre' : 'due';
  avvisa();
}
export const useColonneDiSerie = (): Colonne => useSyncExternalStore(segui, serie, () => 'tre');
export const useColonne = (): Colonne => useSyncExternalStore(segui, () => adesso ?? serie(), () => 'tre');
/** Which of the two shares the screen with the menu. Undefined: both. */
export const soloUno = (c: Colonne, calendario: boolean, aperto: boolean): 'elenco' | 'messaggio' | undefined => (c === 'tre' || calendario ? undefined : aperto ? 'messaggio' : 'elenco');
/** Side by side, one button is enough: over the list. The message has it only while the list is hidden, to bring it back. */
export const tastoQui = (c: Colonne, nelMessaggio: boolean): boolean => !nelMessaggio || c === 'due';
