import { describe, expect, it } from 'vitest';
import { scriviPdf, stringaPdf, tagli, type Foglio } from '../src/reading/pdf';

describe('PDF di un messaggio', () => {
  it('taglia le pagine fra una riga e l’altra', () => {
    const righe = Array.from({ length: 100 }, (_, i) => ({ su: i * 30, giu: i * 30 + 20 }));
    const l = tagli(3000, 1000, righe);
    expect(l).toEqual([0, 990, 1980, 2970]);
    for (const a of l) expect(righe.some((r) => r.su < a && r.giu > a)).toBe(false);
    expect(tagli(900, 1000, righe)).toEqual([0]);
    // A picture that would be cut goes whole on the next sheet; one taller than the sheet can't.
    expect(tagli(1500, 1000, [{ su: 700, giu: 1200 }])).toEqual([0, 700]);
    expect(tagli(2500, 1000, [{ su: 0, giu: 2500 }])).toEqual([0, 1000, 2000]);
  });
  it('scrive il testo con le lettere accentate, e salta ciò che il carattere non ha', () => {
    expect(stringaPdf('a(b)\\')).toBe('(a\\(b\\)\\\\)');
    expect(stringaPdf('è €')).toBe('(\\350 \\200)');
    expect(stringaPdf('日本')).toBeNull();
    expect(stringaPdf('?')).toBe('(?)');
  });
  it('il file ha un foglio per pagina e gli oggetti dove dice l’indice', () => {
    const f: Foglio = { jpeg: new Uint8Array([255, 216, 255, 217]), larghi: 10, alti: 14, w: 794, h: 1123, parole: [{ testo: 'Ciao', x: 10, y: 10, w: 30, h: 18, base: 2 }], link: [{ x: 1, y: 1, w: 5, h: 5, url: 'https://example.com/(a)' }] };
    const b = scriviPdf([f, f], 'Città');
    const t = new TextDecoder('latin1').decode(b);
    expect(t.startsWith('%PDF-1.4')).toBe(true);
    expect(t).toContain('/Count 2');
    expect(t).toContain('/URI (https://example.com/\\(a\\))');
    const xref = Number(/startxref\n(\d+)/.exec(t)![1]);
    expect(t.slice(xref, xref + 4)).toBe('xref');
    const righe = t.slice(xref).split('\n').filter((r) => / 00000 n $/.test(r));
    expect(righe).toHaveLength(10);
    righe.forEach((r, i) => expect(t.slice(Number(r.slice(0, 10))).startsWith(`${i + 1} 0 obj`)).toBe(true));
  });
});
