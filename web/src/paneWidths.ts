import { useSyncExternalStore } from 'react';

/** Widths of the menu and of the list, chosen on each device by dragging their edge. The message takes the rest. */
export const LIMITI = { menu: { min: 180, max: 420 }, lista: { min: 280, max: 800 } } as const;
export type Riquadro = keyof typeof LIMITI;
export type Larghezze = Partial<Record<Riquadro, number>>;

const CHIAVE = 'posta-larghezze';
const NESSUNA: Larghezze = {};
const ascolta = new Set<() => void>();

export const entro = (r: Riquadro, px: number): number => Math.round(Math.min(LIMITI[r].max, Math.max(LIMITI[r].min, px)));

export function leggiLarghezze(v: string | null): Larghezze {
  try {
    const x = JSON.parse(v ?? '{}') as Record<string, unknown> | null;
    const l: Larghezze = {};
    for (const r of Object.keys(LIMITI) as Riquadro[]) {
      const px = x?.[r];
      if (typeof px === 'number' && Number.isFinite(px)) l[r] = entro(r, px);
    }
    return l;
  } catch {
    return {};
  }
}

let scelte: Larghezze = NESSUNA;
const mostra = (r: Riquadro, px: number | undefined) =>
  px === undefined ? document.documentElement.style.removeProperty(`--larghezza-${r}`) : document.documentElement.style.setProperty(`--larghezza-${r}`, `${px}px`);

export function applicaLarghezze(): void {
  scelte = leggiLarghezze(localStorage.getItem(CHIAVE));
  for (const r of Object.keys(LIMITI) as Riquadro[]) mostra(r, scelte[r]);
}
/** While dragging: on screen, not yet remembered. */
export const provaLarghezza = (r: Riquadro, px: number): void => void mostra(r, entro(r, px));
/** null: back to the usual width. */
export function scegliLarghezza(r: Riquadro, px: number | null): void {
  const { [r]: _, ...altre } = scelte;
  scelte = px === null ? altre : { ...altre, [r]: entro(r, px) };
  if (Object.keys(scelte).length) localStorage.setItem(CHIAVE, JSON.stringify(scelte));
  else localStorage.removeItem(CHIAVE);
  mostra(r, scelte[r]);
  for (const f of ascolta) f();
}
export const useLarghezze = (): Larghezze =>
  useSyncExternalStore((f) => {
    ascolta.add(f);
    return () => void ascolta.delete(f);
  }, () => scelte, () => NESSUNA);
