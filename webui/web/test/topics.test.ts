import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { Topic, TopicsResponse } from '../../shared/types';
import { arrived, vanished } from '../src/list/arrivals';
import { TopicChoices, visible } from '../src/sorting/components/Topics';
import {
  buildUrl,
  categoryFolder,
  categoryOf,
  toOpen,
  HOME,
  openMessageFolder,
  parseLocation,
} from '../src/core/routing';

const theme = (id: string, builtin: boolean, total: number): Topic => ({
  id,
  name: `Nome ${id}`,
  builtin,
  rules: [],
  total,
  unread: 0,
});
const answer = (topics: Topic[], on = true): TopicsResponse => ({
  on,
  available: true,
  topics,
  suggestions: [],
  removed: 0,
});

describe('categorie', () => {
  it('nel menu solo quelle con della posta e quelle aggiunte a mano', () => {
    const l = [theme('bills', true, 3), theme('travel', true, 0), theme('mia', false, 0)];
    expect(visible(answer(l)).map((t) => t.id)).toEqual(['bills', 'mia']);
    expect(visible(answer([{ ...l[0]!, hidden: true }, l[2]!])).map((t) => t.id)).toEqual(['mia']);
    expect(visible(answer(l, false))).toEqual([]);
    expect(visible(undefined)).toEqual([]);
  });
  it('hanno un indirizzo, e il messaggio aperto porta la sua cartella', () => {
    const r = { ...HOME, folder: categoryFolder('bills') };
    expect(buildUrl(r)).toBe('/category/bills');
    expect(parseLocation('/category/bills', '')).toEqual(r);
    const open = { ...r, open: toOpen(r, { accountId: 'a', folder: 'Archivio/2026', uidValidity: '1', uid: 7 }) };
    const url = new URL(buildUrl(open), 'http://x');
    expect(parseLocation(url.pathname, url.search)).toEqual(open);
    expect(openMessageFolder(open)).toBe('Archivio/2026');
    expect(parseLocation('/category/bills', '?open=a.1.7').open).toBeNull();
    expect(parseLocation('/category/a%2Fb', '')).toEqual(HOME);
    expect(categoryOf('INBOX')).toBeUndefined();
  });
  it('correggendo un messaggio si vede dov’è adesso', () => {
    const h = renderToStaticMarkup(
      createElement(TopicChoices, {
        topics: [theme('bills', true, 1), theme('bank', true, 1)],
        current: 'bank',
        onPick: () => {},
      }),
    );
    expect(h).toMatch(/aria-checked="false"[^>]*>(?:(?!<button).)*Nome bills/);
    expect(h).toMatch(/aria-checked="true"[^>]*>(?:(?!<button).)*Nome bank/);
    expect(h).toContain('Nessuna categoria');
  });
});
describe('posta che arriva e che se ne va', () => {
  it('chi sparisce dall’elenco va via in dissolvenza, un elenco intero no', () => {
    expect(vanished(['c', 'b', 'a'], ['c', 'a'])).toEqual(['b']);
    expect(vanished(['a'], [])).toEqual(['a']);
    expect(vanished(['b', 'a'], ['c', 'b', 'a'])).toEqual([]);
    expect(
      vanished(
        Array.from({ length: 50 }, (_, i) => `v${i}`),
        ['z'],
      ),
    ).toEqual([]);
  });
  it('si anima solo ciò che entra sopra le righe già viste', () => {
    expect(arrived(['c', 'b', 'a'], ['e', 'd', 'c', 'b', 'a'])).toEqual(['e', 'd']);
    // Older ones added while scrolling, one that went away, the first list and a completely different one.
    expect(arrived(['c', 'b'], ['c', 'b', 'a'])).toEqual([]);
    expect(arrived(['c', 'b', 'a'], ['c', 'a'])).toEqual([]);
    expect(arrived([], ['a'])).toEqual([]);
    expect(arrived(['z'], Array.from({ length: 20 }, (_, i) => `n${i}`).concat('z'))).toEqual([]);
  });
});
