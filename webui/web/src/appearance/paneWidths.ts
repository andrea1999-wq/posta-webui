import { useSyncExternalStore } from 'react';

/** Widths of the menu and of the list, chosen on each device by dragging their edge. The message takes the rest. */
export const LIMITS = { menu: { min: 180, max: 420 }, lista: { min: 280, max: 800 } } as const;
export type Pane = keyof typeof LIMITS;
export type Widths = Partial<Record<Pane, number>>;

const KEY = 'posta-larghezze';
const NONE: Widths = {};
const listen = new Set<() => void>();

export const within = (r: Pane, px: number): number => Math.round(Math.min(LIMITS[r].max, Math.max(LIMITS[r].min, px)));

export function readWidths(v: string | null): Widths {
  try {
    const x = JSON.parse(v ?? '{}') as Record<string, unknown> | null;
    const l: Widths = {};
    for (const r of Object.keys(LIMITS) as Pane[]) {
      const px = x?.[r];
      if (typeof px === 'number' && Number.isFinite(px)) l[r] = within(r, px);
    }
    return l;
  } catch {
    return {};
  }
}

let choices: Widths = NONE;
const show = (r: Pane, px: number | undefined) =>
  px === undefined
    ? document.documentElement.style.removeProperty(`--larghezza-${r}`)
    : document.documentElement.style.setProperty(`--larghezza-${r}`, `${px}px`);

export function applyWidths(): void {
  choices = readWidths(localStorage.getItem(KEY));
  for (const r of Object.keys(LIMITS) as Pane[]) show(r, choices[r]);
}
/** While dragging: on screen, not yet remembered. */
export const tryWidth = (r: Pane, px: number): void => void show(r, within(r, px));
/** null: back to the usual width. */
export function chooseWidth(r: Pane, px: number | null): void {
  const { [r]: _, ...rest } = choices;
  choices = px === null ? rest : { ...rest, [r]: within(r, px) };
  if (Object.keys(choices).length) localStorage.setItem(KEY, JSON.stringify(choices));
  else localStorage.removeItem(KEY);
  show(r, choices[r]);
  for (const f of listen) f();
}
export const useWidths = (): Widths =>
  useSyncExternalStore(
    (f) => {
      listen.add(f);
      return () => void listen.delete(f);
    },
    () => choices,
    () => NONE,
  );
