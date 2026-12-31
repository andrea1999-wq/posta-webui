/** Sizes of the PDF reader, apart from PDF.js so they can be tested. */
export const ZOOM = [0.5, 0.75, 1, 1.25, 1.5, 2, 3, 4];

/** The next step up or down; at the ends, the same. */
export const step = (z: number, up: boolean): number =>
  (up ? ZOOM.find((x) => x > z + 0.01) : ZOOM.findLast((x) => x < z - 0.01)) ?? z;

/** Points of the image per CSS pixel: sharp, but never beyond what phones can hold in memory. */
export const howMany = (w: number, h: number, screen: number, maximum = 12_000_000): number =>
  Math.min(Math.max(1, screen), 3, Math.sqrt(maximum / Math.max(1, w * h)));

/** Which page is at height `y`, given where each one starts. */
export function pageAt(starts: number[], y: number): number {
  let n = 0;
  while (n + 1 < starts.length && starts[n + 1]! <= y) n++;
  return n;
}
