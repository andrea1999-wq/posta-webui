import { useSyncExternalStore } from 'react';

/** How many lines of each message's text the list shows, chosen in each browser. Not chosen: one on a computer, two on a phone, as the style sheet says. */
export const ROWS = [0, 1, 2, 3, 4, 5] as const;

const KEY = 'posta-righe';
const listen = new Set<() => void>();

export const validLines = (v: string | null): number | null => (v !== null && /^[0-5]$/.test(v) ? Number(v) : null);
const rows = (): number | null => validLines(localStorage.getItem(KEY));

export function applyLines(): void {
  const n = rows();
  const e = document.documentElement;
  if (n === null) delete e.dataset.righe;
  else e.dataset.righe = String(n);
  e.style.setProperty('--righe', String(n ?? 1));
}
export function chooseLines(n: number): void {
  localStorage.setItem(KEY, String(n));
  applyLines();
  for (const f of listen) f();
}
/** The number in force: the chosen one, or what this screen gets by itself. */
export const useRows = (): number =>
  useSyncExternalStore(
    (f) => {
      listen.add(f);
      return () => void listen.delete(f);
    },
    () => rows() ?? (window.matchMedia(PHONE).matches ? 2 : 1),
    () => 1,
  );
/** The same width as in styles/list.css. */
export const PHONE = '(max-width: 860px)';
