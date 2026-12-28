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

export function applicaScala(): void {
  const n = scalaOra();
  if (n === 100) document.documentElement.style.removeProperty('--scala');
  else document.documentElement.style.setProperty('--scala', String(n / 100));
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
