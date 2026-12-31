import { useSyncExternalStore } from 'react';
import { tr } from '../core/language';

/**
 * How a computer's screen is divided, chosen in each browser: menu, list and message side by side, or only two
 * columns, where the open message takes the place of the list. A button changes it for the moment.
 */
export const COLUMNS = { tre: tr`Tre colonne`, due: tr`Due colonne` } as const;
export type Columns = keyof typeof COLUMNS;

const KEY = 'posta-colonne';
const listen = new Set<() => void>();
const notify = () => {
  for (const f of listen) f();
};
const subscribe = (f: () => void) => {
  listen.add(f);
  return () => void listen.delete(f);
};

export const validColumns = (v: string | null): Columns => (v === 'due' ? 'due' : 'tre');
const savedColumns = (): Columns => validColumns(localStorage.getItem(KEY));
/** The button's choice, until the page is reloaded. null: as in the settings. */
let current: Columns | null = null;

export function chooseColumns(c: Columns): void {
  localStorage.setItem(KEY, c);
  current = null;
  notify();
}
export function changeColumns(): void {
  current = (current ?? savedColumns()) === 'due' ? 'tre' : 'due';
  notify();
}
export const useDefaultColumns = (): Columns => useSyncExternalStore(subscribe, savedColumns, () => 'tre');
export const useColumns = (): Columns =>
  useSyncExternalStore(
    subscribe,
    () => current ?? savedColumns(),
    () => 'tre',
  );
/** Which of the two shares the screen with the menu. Undefined: both. */
export const paneOnly = (c: Columns, calendar: boolean, isOpen: boolean): 'elenco' | 'messaggio' | undefined =>
  c === 'tre' || calendar ? undefined : isOpen ? 'messaggio' : 'elenco';
/** Side by side, one button is enough: over the list. The message has it only while the list is hidden, to bring it back. */
export const showsColumnsButton = (c: Columns, inMessage: boolean): boolean => !inMessage || c === 'due';
