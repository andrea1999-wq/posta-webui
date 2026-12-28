import { useSyncExternalStore } from 'react';
import { tr } from '../core/language';

/** Where the menu keeps what belongs to every mailbox (all of them, starred, calendar…): above the mailboxes or below. Chosen on each device. */
export const POSTI = { sopra: tr`Sopra le caselle`, sotto: tr`Sotto le caselle` } as const;
export type PostoMenu = keyof typeof POSTI;

const CHIAVE = 'posta-menu';
const ascolta = new Set<() => void>();

export const postoValido = (v: string | null): PostoMenu => (v === 'sotto' ? 'sotto' : 'sopra');
export function scegliPosto(p: PostoMenu): void {
  localStorage.setItem(CHIAVE, p);
  for (const f of ascolta) f();
}
export const usePosto = (): PostoMenu =>
  useSyncExternalStore((f) => {
    ascolta.add(f);
    return () => void ascolta.delete(f);
  }, () => postoValido(localStorage.getItem(CHIAVE)), () => postoValido(localStorage.getItem(CHIAVE)));
