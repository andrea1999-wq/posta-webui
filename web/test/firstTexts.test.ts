import { readFileSync } from 'node:fs';
import { expect, it, vi } from 'vitest';

// What main.tsx imports is loaded before the language is: a text asked for there, while loading, would stay in Italian for everyone.
it('niente testi prima della lingua', async () => {
  const main = readFileSync(new URL('../src/main.tsx', import.meta.url), 'utf8');
  const files = [...main.matchAll(/^import .* from '\.\/(\w+)';$/gm)].map((m) => m[1]!).filter((f) => f !== 'language');
  expect(files).toContain('textSize');
  const early: string[] = [];
  const store = { getItem: () => null, setItem() {}, removeItem() {} };
  vi.stubGlobal('localStorage', store);
  vi.stubGlobal('sessionStorage', store);
  vi.doMock('../src/language', async (original) => ({ ...(await original<object>()), tr: (t: TemplateStringsArray) => (early.push(t.join('…')), '') }));
  for (const f of files) await import(`../src/${f}.ts`);
  expect(early).toEqual([]);
  vi.unstubAllGlobals();
});
