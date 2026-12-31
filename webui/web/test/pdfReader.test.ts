import { describe, expect, it } from 'vitest';
import { ePdf } from '../src/reading/openAfter';
import { pageAt, step, howMany } from '../src/reading/pdfZoom';

describe('lettore PDF', () => {
  it('riconosce i PDF dal tipo o dal nome', () => {
    expect(
      [
        ['application/pdf', 'x'],
        ['application/octet-stream', 'Conto.PDF'],
        ['text/plain', 'pdf.txt'],
      ].map(([mimeType, filename]) => ePdf({ mimeType: mimeType!, filename: filename! })),
    ).toEqual([true, true, false]);
  });
  it('ingrandisce a passi e si ferma ai due capi', () => {
    expect([step(1, true), step(1, false), step(4, true), step(0.5, false)]).toEqual([1.25, 0.75, 4, 0.5]);
  });
  it('non chiede mai immagini più grandi della memoria di un telefono', () => {
    expect(howMany(400, 600, 2)).toBe(2);
    expect(howMany(400, 600, 5)).toBe(3);
    const d = howMany(4000, 6000, 3);
    expect(4000 * d * 6000 * d).toBeLessThanOrEqual(12_000_001);
  });
  it('sa a che pagina si è', () => {
    expect([0, 499, 500, 5000].map((y) => pageAt([12, 500, 1000], y))).toEqual([0, 0, 1, 2]);
  });
});
