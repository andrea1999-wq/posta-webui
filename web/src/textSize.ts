import { useSyncExternalStore } from 'react';
import { tr } from './language';

/**
 * Text size, chosen on each device: a phone and a computer rarely want the same one.
 * Every `font-size` in the style sheet is multiplied by `--testo`: the build does it (scaleFonts.ts),
 * so the sheet stays written in plain pixels like the original's.
 */
export const DIMENSIONI = { piccolo: 0.9, normale: 1, grande: 1.15, molto: 1.3 } as const;
export type Dimensione = keyof typeof DIMENSIONI;
/** Asked for when shown: this file is loaded before the language is. */
export const nomiDimensioni = (): Record<Dimensione, string> => ({ piccolo: tr`Piccolo`, normale: tr`Normale`, grande: tr`Grande`, molto: tr`Massimo` });

const CHIAVE = 'posta-testo';
const ascolta = new Set<() => void>();

export const valida = (v: string | null): Dimensione => (v !== null && Object.hasOwn(DIMENSIONI, v) ? (v as Dimensione) : 'normale');
export const dimensione = (): Dimensione => valida(localStorage.getItem(CHIAVE));

export function applicaDimensione(): void {
  document.documentElement.style.setProperty('--testo', String(DIMENSIONI[dimensione()]));
}
export function scegliDimensione(d: Dimensione): void {
  localStorage.setItem(CHIAVE, d);
  applicaDimensione();
  for (const f of ascolta) f();
}
export const useDimensione = (): Dimensione =>
  useSyncExternalStore((f) => {
    ascolta.add(f);
    return () => void ascolta.delete(f);
  }, dimensione, () => 'normale');
