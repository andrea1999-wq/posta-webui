import { describe, expect, it } from 'vitest';
import { appParameter } from '../src/sign-in/connectApp';

describe("richiesta dell'app per telefono", () => {
  it("prende solo un'impronta vera e la toglie dall'indirizzo", () => {
    const i = 'a'.repeat(42) + '_';
    expect(appParameter('')).toBeNull();
    expect(appParameter(`?app=${i}&settings=sicurezza`)).toEqual({ fingerprint: i, search: '?settings=sicurezza' });
    for (const x of ['', 'x', i + 'a', '<script>', i.slice(1) + '%0a'])
      expect(appParameter(`?app=${x}`)?.fingerprint, x).toBeNull();
  });
});
