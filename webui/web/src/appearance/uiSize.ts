import { useSyncExternalStore } from 'react';

/** Size of the whole interface, in hundredths: icons, spaces and text together. On this device only, like in the Android app. */
export const SCALE = { min: 80, max: 130, step: 5 } as const;
const KEY = 'posta-scala';
const listen = new Set<() => void>();

export const validScale = (v: string | null): number => {
  const n = Number(v);
  return v && Number.isInteger(n) && n >= SCALE.min && n <= SCALE.max ? n : 100;
};
export const currentScale = (): number => validScale(localStorage.getItem(KEY));
/** Pointer positions are in screen pixels; what we write in a style is enlarged by the page. */
export const fromScreen = (px: number): number => px / (currentScale() / 100);

/** Chrome enlarges the measures of the screen (dvh, vw) with everything else, Safari doesn't: how much, here. */
function enlargedSizes(n: number): number {
  const row = (style: string) => {
    const e = document.createElement('div');
    e.style.cssText = `position:fixed;top:0;width:0;visibility:hidden;${style}`;
    document.body.append(e);
    const tall = e.getBoundingClientRect().height;
    e.remove();
    return tall;
  };
  const ratio = row('height:100dvh') / row('bottom:0');
  return Math.abs(ratio - n) < Math.abs(ratio - 1) ? n : 1;
}
export function applyScale(): void {
  const e = document.documentElement;
  const n = currentScale() / 100;
  e.toggleAttribute('data-ingrandita', n > 1);
  for (const k of ['--scala', '--scala-vista']) e.style.removeProperty(k);
  if (n === 1) return;
  e.style.setProperty('--scala', String(n));
  e.style.setProperty('--scala-vista', String(enlargedSizes(n)));
}
export function chooseScale(n: number): void {
  if (n === 100) localStorage.removeItem(KEY);
  else localStorage.setItem(KEY, String(n));
  applyScale();
  for (const f of listen) f();
}
export const useScale = (): number =>
  useSyncExternalStore(
    (f) => {
      listen.add(f);
      return () => void listen.delete(f);
    },
    currentScale,
    () => 100,
  );
