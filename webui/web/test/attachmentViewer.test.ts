import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { AttachmentView, MessageRef } from '../../shared/types';
import { api } from '../src/api';
import { lettorePer } from '../src/components/AttachmentViewer';
import { MessageMenu, type Comandi } from '../src/components/MessageMenu';
import { AttachmentChip } from '../src/components/Reader';
import { nomeStampa, paginaDaStampare, type Stampabile } from '../src/print';

const ref: MessageRef = { accountId: 'a1', folder: 'INBOX', uid: 7, uidValidity: '1' };
const file = (filename: string, mimeType = 'application/octet-stream'): AttachmentView => ({ index: 2, filename, mimeType, size: 1200, inline: false, contentId: null });

describe('allegati che si leggono qui', () => {
  it('messaggi ovunque, PDF solo dove c’è spazio e un lettore', () => {
    expect(lettorePer(file('Inoltro.EML'), true)).toBe('eml');
    expect(lettorePer(file('x', 'message/rfc822'), true)).toBe('eml');
    expect(lettorePer(file('conto.pdf'), false, true)).toBe('pdf');
    expect(lettorePer(file('x', 'application/pdf'), false, true)).toBe('pdf');
    expect(lettorePer(file('conto.pdf'), true, true)).toBeNull();
    expect(lettorePer(file('conto.pdf'), false, false)).toBeNull();
    expect(lettorePer(file('foto.jpg', 'image/jpeg'), false, true)).toBeNull();
  });
  it('l’indirizzo porta la strada fino all’allegato di un allegato', () => {
    expect(api.attachmentUrl(ref, file('a.eml'))).toBe('/api/attachment?accountId=a1&folder=INBOX&uid=7&uidValidity=1&index=2');
    expect(api.attachmentUrl(ref, file('a.eml'), [0, 3])).toBe('/api/attachment?accountId=a1&folder=INBOX&uid=7&uidValidity=1&index=2&inside=0.3');
  });
  it('chi si può leggere ha due pulsanti: aprire e scaricare', () => {
    const chip = (onApri?: () => void) => renderToStaticMarkup(createElement(AttachmentChip, { url: '/api/attachment?i=2', attachment: file('a.eml'), onApri }));
    expect(chip(() => {})).toContain('title="Apri a.eml"');
    expect(chip(() => {})).toMatch(/<a [^>]*href="\/api\/attachment\?i=2"[^>]*aria-label="Scarica"/);
    expect(chip()).not.toContain('<button');
  });
  it('in "Altro" ci sono i comandi del messaggio, la stampa, il PDF e le versioni se sono due', () => {
    const c: Comandi = { seen: true, flagged: false, fai: () => {}, onInoltra: () => {}, account: undefined, cartella: 'INBOX', spam: { spam: true, action: { type: 'move', destination: 'Spam' } }, sender: { name: 'Anna', address: 'anna@example.com' }, onCategory: () => {} };
    const menu = (p: object) => renderToStaticMarkup(createElement(MessageMenu, { onStampa: () => {}, onPdf: () => {}, aperto: true, ...p }));
    const voci = (h: string) => [...h.matchAll(/<span class="grow">(.*?)<\/span>/g)].map((m) => m[1]);
    const comandi = ['Inoltra', 'Segna da leggere', 'Contrassegna', 'Archivia', 'Posticipa', 'Sposta in…', 'Gruppo del mittente', 'È spam', 'Elimina'];
    expect(voci(menu({ comandi: c }))).toEqual([...comandi, 'Stampa', 'Esporta in PDF']);
    const due = menu({ comandi: c, testo: false, onTesto: () => {} });
    expect(voci(due)).toEqual([...comandi, 'Stampa', 'Esporta in PDF']);
    // The two versions share one row, above everything else, with the current one marked.
    const versioni = [...due.matchAll(/role="menuitemradio" aria-checked="(\w+)" aria-label="([^"]+)"[^>]*><svg/g)].map((m) => [m[2], m[1]]);
    expect(versioni).toEqual([['Versione HTML', 'true'], ['Solo testo', 'false']]);
    expect(due.lastIndexOf('menuitemradio')).toBeLessThan(due.indexOf('role="menuitem"'));
    expect(menu({ comandi: c })).not.toContain('menuitemradio');
    // Every command keeps its icon.
    expect(menu({ comandi: c }).match(/role="menuitem"[^>]*><svg/g)).toHaveLength(11);
    expect(voci(menu({ comandi: { ...c, seen: false, flagged: true, onInoltra: undefined, spam: null, sender: undefined } })).slice(0, 6)).toEqual(['Segna letto', 'Togli il contrassegno', 'Archivia', 'Posticipa', 'Sposta in…', 'Elimina']);
  });
  it('prima che il messaggio arrivi i comandi stanno in alto, poi accanto al messaggio', () => {
    const vuoto = renderToStaticMarkup(createElement(MessageMenu, { comandi: undefined }));
    expect(vuoto).toContain('title="Altro"');
    expect(vuoto).not.toContain('role="menuitem"');
  });
});

describe('stampa di un messaggio', () => {
  const m: Stampabile = { subject: 'Conto <b>di</b> marzo', from: [{ name: 'Anna & C.', address: 'anna@example.com' }], to: [{ name: '', address: 'bruno@example.com' }], cc: [], date: '2026-03-03T09:00:00.000Z', html: '<p class="x">Ciao</p>', css: '.x{color:red}', htmlStyle: 'designed', text: 'Ciao', attachments: [file('conto.pdf')] };
  it('in testa oggetto, persone, data e allegati, poi il messaggio; niente può eseguirsi', () => {
    const h = paginaDaStampare(m);
    expect(h).toContain('Conto &lt;b&gt;di&lt;/b&gt; marzo');
    expect(h).toContain('Anna &amp; C. &lt;anna@example.com&gt;');
    expect(h).toContain('bruno@example.com');
    expect(h).toContain('conto.pdf (');
    expect(h).not.toContain('<b>Cc:</b>');
    expect(h.indexOf('marzo')).toBeLessThan(h.indexOf('<p class="x">Ciao</p>'));
    expect(h).toContain('.x{color:red}');
    expect(h).toContain("script-src 'none'");
    expect(h).toContain('background: #ffffff');
  });
  it('un messaggio di solo testo tiene le righe e resta testo', () => {
    const h = paginaDaStampare({ ...m, html: null, text: 'uno\n<i>due</i>' });
    expect(h).toContain('uno\n&lt;i&gt;due&lt;/i&gt;');
    expect(h).not.toContain('.x{color:red}');
  });
  it('il nome proposto per il file non ha caratteri vietati', () => {
    expect(nomeStampa('Re: conto 3/2026 "finale"?')).toBe('Re conto 3 2026 finale');
    expect(nomeStampa(' ')).toBe('Posta');
  });
});
