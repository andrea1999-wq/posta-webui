import { describe, expect, it } from 'vitest';
import { writePdf, pdfString, pageCuts, type Sheet } from '../src/reading/pdf';

describe('PDF di un messaggio', () => {
  it('taglia le pagine fra una riga e l’altra', () => {
    const rows = Array.from({ length: 100 }, (_, i) => ({ top: i * 30, bottom: i * 30 + 20 }));
    const l = pageCuts(3000, 1000, rows);
    expect(l).toEqual([0, 990, 1980, 2970]);
    for (const a of l) expect(rows.some((r) => r.top < a && r.bottom > a)).toBe(false);
    expect(pageCuts(900, 1000, rows)).toEqual([0]);
    // A picture that would be cut goes whole on the next sheet; one taller than the sheet can't.
    expect(pageCuts(1500, 1000, [{ top: 700, bottom: 1200 }])).toEqual([0, 700]);
    expect(pageCuts(2500, 1000, [{ top: 0, bottom: 2500 }])).toEqual([0, 1000, 2000]);
  });
  it('scrive il testo con le lettere accentate, e salta ciò che il carattere non ha', () => {
    expect(pdfString('a(b)\\')).toBe('(a\\(b\\)\\\\)');
    expect(pdfString('è €')).toBe('(\\350 \\200)');
    expect(pdfString('日本')).toBeNull();
    expect(pdfString('?')).toBe('(?)');
  });
  it('il file ha un foglio per pagina e gli oggetti dove dice l’indice', () => {
    const f: Sheet = {
      jpeg: new Uint8Array([255, 216, 255, 217]),
      wideOnes: 10,
      heights: 14,
      w: 794,
      h: 1123,
      words: [{ text: 'Ciao', x: 10, y: 10, w: 30, h: 18, base: 2 }],
      link: [{ x: 1, y: 1, w: 5, h: 5, url: 'https://example.com/(a)' }],
    };
    const b = writePdf([f, f], 'Città');
    const t = new TextDecoder('latin1').decode(b);
    expect(t.startsWith('%PDF-1.4')).toBe(true);
    expect(t).toContain('/Count 2');
    expect(t).toContain('/URI (https://example.com/\\(a\\))');
    const xref = Number(/startxref\n(\d+)/.exec(t)![1]);
    expect(t.slice(xref, xref + 4)).toBe('xref');
    const rows = t
      .slice(xref)
      .split('\n')
      .filter((r) => / 00000 n $/.test(r));
    expect(rows).toHaveLength(10);
    rows.forEach((r, i) => expect(t.slice(Number(r.slice(0, 10))).startsWith(`${i + 1} 0 obj`)).toBe(true));
  });
});
