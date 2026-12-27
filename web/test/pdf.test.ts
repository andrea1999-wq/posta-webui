import { describe, expect, it } from 'vitest';
import { componi, stringaPdf, taglio } from '../src/pdf';

describe('PDF creato qui', () => {
  it('scrive gli accenti e l\'euro, e lascia fuori ciò che i caratteri di base non hanno', () => {
    expect([stringaPdf('Aà€'), stringaPdf('(x)'), stringaPdf('日本'), stringaPdf('🔓')]).toEqual(['<41e080>', '<287829>', null, null]);
  });
  it('taglia il foglio dove non c\'è niente', () => {
    const px = new Uint8ClampedArray(4 * 4 * 5).fill(255);
    for (const r of [0, 1, 3, 4]) px[r * 16 + 4] = 0;
    expect(taglio(px, 4, 5)).toBe(2);
    expect(taglio(new Uint8ClampedArray(4 * 4 * 2).map((_, i) => (i % 8 < 4 ? 0 : 255)), 4, 2)).toBe(2);
  });
  it('mette insieme un file con indici giusti e solo rimandi innocui', () => {
    const f = (da: number, a: number) => ({ jpeg: new Uint8Array([1, 2, 3]), w: 10, h: 10, da, a });
    const r = (url: string) => ({ x: 0, y: 5, w: 10, h: 10, url });
    const s = new TextDecoder('latin1').decode(componi('Oggetto 🔓', 680, [f(0, 100), f(100, 150)], [{ x: 0, y: 110, w: 30, h: 10, naturale: 2, testo: 'Ciao' }], [r('https://example.com/a(b)'), r('javascript:alert(1)')]));
    expect(s.startsWith('%PDF-1.4')).toBe(true);
    expect(s).toContain('/Count 2');
    expect(s).toContain('(https://example.com/a\\(b\\))');
    expect(s).not.toContain('javascript');
    const righe = s.slice(Number(/startxref\n(\d+)/.exec(s)![1])).split('\n').slice(3);
    for (let n = 1; n <= 10; n++) expect(s.slice(Number(righe[n - 1]!.slice(0, 10)))).toMatch(new RegExp(`^${n} 0 obj`));
  });
});
