import { useSyncExternalStore } from 'react';
import { tr } from '../core/language';

/**
 * Text size, chosen on each device: a phone and a computer rarely want the same one.
 * Every `font-size` in the style sheet is multiplied by `--testo`: the build does it (scaleFonts.ts),
 * so the sheet stays written in plain pixels like the original's.
 */
export const SIZES = { piccolo: 0.9, normale: 1, grande: 1.15, molto: 1.3 } as const;
export type SizeChoice = keyof typeof SIZES;
export const SIZE_NAMES: Record<SizeChoice, () => string> = {
  piccolo: () => tr`Piccolo`,
  normale: () => tr`Normale`,
  grande: () => tr`Grande`,
  molto: () => tr`Massimo`,
};

const KEY = 'posta-testo';
const listen = new Set<() => void>();

export const validate = (v: string | null): SizeChoice =>
  v !== null && Object.hasOwn(SIZES, v) ? (v as SizeChoice) : 'normale';
export const sizeChoice = (): SizeChoice => validate(localStorage.getItem(KEY));

export function applySize(): void {
  document.documentElement.style.setProperty('--testo', String(SIZES[sizeChoice()]));
}
export function chooseSize(d: SizeChoice): void {
  localStorage.setItem(KEY, d);
  applySize();
  for (const f of listen) f();
}
export const useSizeChoice = (): SizeChoice =>
  useSyncExternalStore(
    (f) => {
      listen.add(f);
      return () => void listen.delete(f);
    },
    sizeChoice,
    () => 'normale',
  );
