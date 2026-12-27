import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { Topic, TopicsResponse } from '../../shared/types';
import { ScelteCategoria, visibili } from '../src/components/Topics';
import { buildUrl, cartellaCategoria, categoriaDi, daAprire, HOME, openMessageFolder, parseLocation } from '../src/routing';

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
