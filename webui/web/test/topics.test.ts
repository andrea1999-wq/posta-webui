import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { Topic, TopicsResponse } from '../../shared/types';
import { arrivate, sparite } from '../src/list/arrivals';
import { ScelteCategoria, visibili } from '../src/sorting/components/Topics';
import { buildUrl, cartellaCategoria, categoriaDi, daAprire, HOME, openMessageFolder, parseLocation } from '../src/core/routing';

const tema = (id: string, builtin: boolean, total: number): Topic => ({ id, name: `Nome ${id}`, builtin, rules: [], total, unread: 0 });
const risposta = (topics: Topic[], on = true): TopicsResponse => ({ on, available: true, topics, suggestions: [], removed: 0 });

describe('categorie', () => {
  it('nel menu solo quelle con della posta e quelle aggiunte a mano', () => {
    const l = [tema('bills', true, 3), tema('travel', true, 0), tema('mia', false, 0)];
    expect(visibili(risposta(l)).map((t) => t.id)).toEqual(['bills', 'mia']);
    expect(visibili(risposta([{ ...l[0]!, hidden: true }, l[2]!])).map((t) => t.id)).toEqual(['mia']);
    expect(visibili(risposta(l, false))).toEqual([]);
    expect(visibili(undefined)).toEqual([]);
  });
  it('hanno un indirizzo, e il messaggio aperto porta la sua cartella', () => {
    const r = { ...HOME, folder: cartellaCategoria('bills') };
    expect(buildUrl(r)).toBe('/category/bills');
    expect(parseLocation('/category/bills', '')).toEqual(r);
    const open = { ...r, open: daAprire(r, { accountId: 'a', folder: 'Archivio/2026', uidValidity: '1', uid: 7 }) };
    const url = new URL(buildUrl(open), 'http://x');
    expect(parseLocation(url.pathname, url.search)).toEqual(open);
    expect(openMessageFolder(open)).toBe('Archivio/2026');
    expect(parseLocation('/category/bills', '?open=a.1.7').open).toBeNull();
    expect(parseLocation('/category/a%2Fb', '')).toEqual(HOME);
    expect(categoriaDi('INBOX')).toBeUndefined();
  });
  it('correggendo un messaggio si vede dov’è adesso', () => {
    const h = renderToStaticMarkup(createElement(ScelteCategoria, { topics: [tema('bills', true, 1), tema('bank', true, 1)], attuale: 'bank', onPick: () => {} }));
    expect(h).toMatch(/aria-checked="false"[^>]*>(?:(?!<button).)*Nome bills/);
    expect(h).toMatch(/aria-checked="true"[^>]*>(?:(?!<button).)*Nome bank/);
    expect(h).toContain('Nessuna categoria');
  });
});
describe('posta che arriva e che se ne va', () => {
  it('chi sparisce dall’elenco va via in dissolvenza, un elenco intero no', () => {
    expect(sparite(['c', 'b', 'a'], ['c', 'a'])).toEqual(['b']);
    expect(sparite(['a'], [])).toEqual(['a']);
    expect(sparite(['b', 'a'], ['c', 'b', 'a'])).toEqual([]);
    expect(sparite(Array.from({ length: 50 }, (_, i) => `v${i}`), ['z'])).toEqual([]);
  });
  it('si anima solo ciò che entra sopra le righe già viste', () => {
    expect(arrivate(['c', 'b', 'a'], ['e', 'd', 'c', 'b', 'a'])).toEqual(['e', 'd']);
    // Older ones added while scrolling, one that went away, the first list and a completely different one.
    expect(arrivate(['c', 'b'], ['c', 'b', 'a'])).toEqual([]);
    expect(arrivate(['c', 'b', 'a'], ['c', 'a'])).toEqual([]);
    expect(arrivate([], ['a'])).toEqual([]);
    expect(arrivate(['z'], Array.from({ length: 20 }, (_, i) => `n${i}`).concat('z'))).toEqual([]);
  });
});
