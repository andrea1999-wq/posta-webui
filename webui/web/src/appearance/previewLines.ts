import { useSyncExternalStore } from 'react';

/** How many lines of each message's text the list shows, chosen in each browser. Not chosen: one on a computer, two on a phone, as the style sheet says. */
export const RIGHE = [0, 1, 2, 3, 4, 5] as const;

const CHIAVE = 'posta-righe';
const ascolta = new Set<() => void>();

export const righeValide = (v: string | null): number | null => (v !== null && /^[0-5]$/.test(v) ? Number(v) : null);
const righe = (): number | null => righeValide(localStorage.getItem(CHIAVE));

export function applicaRighe(): void {
  const n = righe();
  const e = document.documentElement;
  if (n === null) delete e.dataset.righe;
  else e.dataset.righe = String(n);
  e.style.setProperty('--righe', String(n ?? 1));
}
export function scegliRighe(n: number): void {
  localStorage.setItem(CHIAVE, String(n));
  applicaRighe();
  for (const f of ascolta) f();
}
/** The number in force: the chosen one, or what this screen gets by itself. */
export const useRighe = (): number =>
  useSyncExternalStore((f) => {
    ascolta.add(f);
    return () => void ascolta.delete(f);
  }, () => righe() ?? (window.matchMedia(TELEFONO).matches ? 2 : 1), () => 1);
/** The same width as in styles/list.css. */
export const TELEFONO = '(max-width: 860px)';
