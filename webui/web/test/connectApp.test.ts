import { describe, expect, it } from 'vitest';
import { parametroApp } from '../src/sign-in/connectApp';

describe('richiesta dell\'app per telefono', () => {
  it('prende solo un\'impronta vera e la toglie dall\'indirizzo', () => {
    const i = 'a'.repeat(42) + '_';
    expect(parametroApp('')).toBeNull();
    expect(parametroApp(`?app=${i}&settings=sicurezza`)).toEqual({ impronta: i, search: '?settings=sicurezza' });
    for (const x of ['', 'x', i + 'a', '<script>', i.slice(1) + '%0a']) expect(parametroApp(`?app=${x}`)?.impronta, x).toBeNull();
  });
});
