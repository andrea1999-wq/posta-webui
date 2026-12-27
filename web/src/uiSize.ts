import { useSyncExternalStore } from 'react';

/** Size of the whole interface, in hundredths: icons, spaces and text together. On this device only, like in the Android app. */
export const SCALA = { min: 80, max: 130, passo: 5 } as const;
const CHIAVE = 'posta-scala';
const ascolta = new Set<() => void>();

export const scalaValida = (v: string | null): number => {
  const n = Number(v);
  return v && Number.isInteger(n) && n >= SCALA.min && n <= SCALA.max ? n : 100;
};
export const scalaOra = (): number => scalaValida(localStorage.getItem(CHIAVE));
/** Pointer positions are in screen pixels; what we write in a style is enlarged by the page. */
export const daSchermo = (px: number): number => px / (scalaOra() / 100);

/** Chrome enlarges the measures of the screen (dvh, vw) with everything else, Safari doesn't: how much, here. */
function misureIngrandite(n: number): number {
  const riga = (stile: string) => {
    const e = document.createElement('div');
    e.style.cssText = `position:fixed;top:0;width:0;visibility:hidden;${stile}`;
    document.body.append(e);
    const alta = e.getBoundingClientRect().height;
    e.remove();
    return alta;
  };
  const rapporto = riga('height:100dvh') / riga('bottom:0');
  return Math.abs(rapporto - n) < Math.abs(rapporto - 1) ? n : 1;
}
export function applicaScala(): void {
  const e = document.documentElement;
  const n = scalaOra() / 100;
  e.toggleAttribute('data-ingrandita', n > 1);
  for (const k of ['--scala', '--scala-vista']) e.style.removeProperty(k);
  if (n === 1) return;
  e.style.setProperty('--scala', String(n));
  e.style.setProperty('--scala-vista', String(misureIngrandite(n)));
}
export function scegliScala(n: number): void {
  if (n === 100) localStorage.removeItem(CHIAVE);
  else localStorage.setItem(CHIAVE, String(n));
  applicaScala();
  for (const f of ascolta) f();
}
export const useScala = (): number =>
  useSyncExternalStore((f) => {
    ascolta.add(f);
    return () => void ascolta.delete(f);
  }, scalaOra, () => 100);
