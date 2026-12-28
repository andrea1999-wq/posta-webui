import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { AddressInput, Destinatari, Dettagli, TestoDestinatario } from '../src/writing/components/Recipients';
import { chiusoDaSpazio, indirizzi, leggiIndirizzo, sembraValido } from '../src/writing/recipients';

const p = (name: string, address: string) => ({ name, address });
const caselle = (h: string) => [...h.matchAll(/<(?:span|button) class="dest"[^>]*>(.*?)<\/(?:span|button)>/g)].map((m) => m[1]!.replace(/<[^>]*>/g, ''));

describe('destinatari', () => {
  it('le virgole dentro nomi e parentesi non dividono', () => {
    expect(indirizzi('"Rossi, Anna" <anna@example.com>, bruno@example.com; Carla <carla@example.com>,')).toEqual(['"Rossi, Anna" <anna@example.com>', 'bruno@example.com', 'Carla <carla@example.com>']);
    expect(indirizzi(' , ')).toEqual([]);
    expect(leggiIndirizzo('"Rossi, \\"Anna\\"" <anna@example.com>')).toEqual(p('Rossi, "Anna"', 'anna@example.com'));
    expect(leggiIndirizzo(' bruno@example.com ')).toEqual(p('', 'bruno@example.com'));
    expect([sembraValido('bruno@example.com'), sembraValido('bruno'), sembraValido('a b@example.com')]).toEqual([true, false, false]);
  });
  it('in lettura A, Cc e Ccn hanno ognuno la sua riga, solo se c’è qualcuno', () => {
    const h = renderToStaticMarkup(createElement(Destinatari, { to: [p('Anna', 'anna@example.com')], cc: [p('', 'bruno@example.com')], bcc: [p('Carla', 'carla@example.com')] }));
    expect([...h.matchAll(/class="dest-nome">(.*?)</g)].map((m) => m[1])).toEqual(['A', 'Cc', 'Ccn']);
    expect(caselle(h)).toEqual(['Anna', 'bruno@example.com', 'Carla']);
    const solo = renderToStaticMarkup(createElement(Destinatari, { to: [], cc: [] }));
    expect([...solo.matchAll(/class="dest-nome">(.*?)</g)].map((m) => m[1])).toEqual(['A']);
    expect(solo).toContain('(nascosti)');
  });
  it('di tanti destinatari ne mostra pochi, aperta li mostra tutti con l’indirizzo', () => {
    const to = Array.from({ length: 8 }, (_, i) => p(`P${i}`, `p${i}@example.com`));
    expect(caselle(renderToStaticMarkup(createElement(Destinatari, { to, cc: [] })))).toEqual(['P0', 'P1', 'P2', 'P3', 'P4', '+3']);
    const h = renderToStaticMarkup(createElement(Dettagli, { from: [p('Ada', 'ada@example.com')], to, cc: [], data: 'oggi', casella: { email: 'io@example.com', name: 'Io', color: '#112233' } }));
    expect(h.match(/class="det-persona"/g)).toHaveLength(9);
    expect([...h.matchAll(/<dt>(.*?)</g)].map((m) => m[1])).toEqual(['Da', 'A', 'Data', 'Casella']);
    expect(h).toContain('p7@example.com');
    expect(h).toContain('io@example.com');
  });
  it('in scrittura ogni indirizzo è un riquadro con la sua ×, e quello sbagliato si nota', () => {
    const h = renderToStaticMarkup(createElement(AddressInput, { label: 'A', value: '"Rossi, Anna" <anna@example.com>, bruno', onChange: () => {} }));
    expect([...h.matchAll(/class="dest-testo"[^>]*>(.*?)</g)].map((m) => m[1])).toEqual(['Rossi, Anna', 'bruno']);
    expect(h.match(/class="dest-via"/g)).toHaveLength(2);
    expect(h.match(/sbagliato/g)).toHaveLength(1);
  });
  it('lo spazio chiude un indirizzo completo, non un nome', () => {
    for (const x of ['anna@example.com ', 'Anna Rossi <anna@example.com> ', ' anna@example.com\u00a0']) expect(chiusoDaSpazio(x), x).toBe(true);
    for (const x of ['anna@example.com', 'Anna ', 'Anna Rossi ', 'anna@ ', '"Rossi, Anna" ', ' ', '']) expect(chiusoDaSpazio(x), x).toBe(false);
  });
});
it('un riquadro mostra il nome oppure, toccato, l’indirizzo che nasconde', () => {
  const testo = (a: { name: string; address: string }, aperto: boolean) => renderToStaticMarkup(createElement(TestoDestinatario, { a, aperto, onApri: () => {}, onCorreggi: () => {} }));
  expect(testo(p('Anna', 'anna@example.com'), false)).toMatch(/class="dest-testo"[^>]*>Anna</);
  expect(testo(p('Anna', 'anna@example.com'), true)).toMatch(/class="dest-testo"[^>]*>anna@example.com</);
  expect(testo(p('', 'bruno@example.com'), true)).toContain('>bruno@example.com<');
});
