import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { Topic } from '../../shared/types';
import { MessageMenu, type Comandi } from '../src/components/MessageMenu';

const c: Comandi = { seen: true, flagged: false, fai: () => {}, onInoltra: () => {}, account: undefined, cartella: 'INBOX', spam: { spam: true, action: { type: 'move', destination: 'Spam' } }, sender: { name: 'Anna', address: 'anna@example.com' }, onCategory: () => {} };
const menu = (p: object) => renderToStaticMarkup(createElement(MessageMenu, { onStampa: () => {}, onPdf: () => {}, aperto: true, ...p }));
const voci = (h: string) => [...h.matchAll(/<span class="grow">(.*?)<\/span>/g)].map((m) => m[1]);
const comandi = ['Inoltra', 'Segna da leggere', 'Contrassegna', 'Archivia', 'Posticipa', 'Sposta in…', 'Gruppo del mittente', 'È spam', 'Elimina'];

describe('i tre puntini', () => {
  it('contengono i comandi del messaggio, la stampa e il PDF', () => {
    expect(voci(menu({ comandi: c }))).toEqual([...comandi, 'Stampa', 'Esporta in PDF']);
    expect(menu({ comandi: c }).match(/role="menuitem"[^>]*><svg/g)).toHaveLength(11);
    expect(voci(menu({ comandi: { ...c, seen: false, flagged: true, onInoltra: undefined, spam: null, sender: undefined } })).slice(0, 6)).toEqual(['Segna letto', 'Togli il contrassegno', 'Archivia', 'Posticipa', 'Sposta in…', 'Elimina']);
  });
  it('se le versioni sono due stanno in cima, con quella attuale segnata', () => {
    const due = menu({ comandi: c, testo: false, onTesto: () => {} });
    const versioni = [...due.matchAll(/role="menuitemradio" aria-checked="(\w+)" aria-label="([^"]+)"/g)].map((m) => [m[2], m[1]]);
    expect(versioni).toEqual([['Versione HTML', 'true'], ['Solo testo', 'false']]);
    expect(due.lastIndexOf('menuitemradio')).toBeLessThan(due.indexOf('role="menuitem"'));
    expect(menu({ comandi: c })).not.toContain('menuitemradio');
  });
  it('la categoria c’è solo se le categorie sono accese', () => {
    const topics: Topic[] = [{ id: 'bills', name: 'Bollette', builtin: true, rules: [], total: 1, unread: 0 }];
    expect(voci(menu({ comandi: { ...c, topics, onTopic: () => {} } }))).toContain('Categoria');
    expect(voci(menu({ comandi: { ...c, topics: [], onTopic: () => {} } }))).not.toContain('Categoria');
  });
  it('gli altri messaggi della conversazione hanno solo stampa e PDF', () => {
    expect(voci(menu({}))).toEqual(['Stampa', 'Esporta in PDF']);
  });
});
