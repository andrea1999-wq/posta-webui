import { useSyncExternalStore } from 'react';
import { tr } from '../core/language';

/** Where the menu keeps what belongs to every mailbox (all of them, starred, calendar…): above the mailboxes or below. Chosen on each device. */
export const PLACES = { sopra: tr`Sopra le caselle`, sotto: tr`Sotto le caselle` } as const;
export type MenuPlace = keyof typeof PLACES;

const KEY = 'posta-menu';
const listen = new Set<() => void>();

export const validPlace = (v: string | null): MenuPlace => (v === 'sotto' ? 'sotto' : 'sopra');
export function choosePlace(p: MenuPlace): void {
  localStorage.setItem(KEY, p);
  for (const f of listen) f();
}
export const usePlace = (): MenuPlace =>
  useSyncExternalStore(
    (f) => {
      listen.add(f);
      return () => void listen.delete(f);
    },
    () => validPlace(localStorage.getItem(KEY)),
    () => validPlace(localStorage.getItem(KEY)),
  );
