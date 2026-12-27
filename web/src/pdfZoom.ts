/** Sizes of the PDF reader, apart from PDF.js so they can be tested. */
export const ZOOM = [0.5, 0.75, 1, 1.25, 1.5, 2, 3, 4];

/** The next step up or down; at the ends, the same. */
export const passo = (z: number, su: boolean): number => (su ? ZOOM.find((x) => x > z + 0.01) : ZOOM.findLast((x) => x < z - 0.01)) ?? z;

/** Points of the image per CSS pixel: sharp, but never beyond what phones can hold in memory. */
export const quanti = (w: number, h: number, schermo: number, massimo = 12_000_000): number => Math.min(Math.max(1, schermo), 3, Math.sqrt(massimo / Math.max(1, w * h)));

/** Which page is at height `y`, given where each one starts. */
export function paginaA(inizi: number[], y: number): number {
  let n = 0;
  while (n + 1 < inizi.length && inizi[n + 1]! <= y) n++;
  return n;
}
