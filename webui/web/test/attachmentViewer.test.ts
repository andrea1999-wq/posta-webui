import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { AttachmentView, MessageRef } from '../../shared/types';
import { api } from '../src/core/api';
import { Elenco, lettorePer } from '../src/reading/components/AttachmentViewer';
import { FatturaLetta, fatturaDaStampare } from '../src/reading/components/InvoiceView';
import { paginaDelPdf } from '../src/reading/openAfter';
import { MessageMenu, type Comandi } from '../src/reading/components/MessageMenu';
import { AttachmentChip } from '../src/reading/components/AttachmentChip';
import { nomeStampa, paginaDaStampare, type Stampabile } from '../src/reading/print';

const ref: MessageRef = { accountId: 'a1', folder: 'INBOX', uid: 7, uidValidity: '1' };
const file = (filename: string, mimeType = 'application/octet-stream'): AttachmentView => ({ index: 2, filename, mimeType, size: 1200, inline: false, contentId: null });

describe('allegati che si leggono qui', () => {
  it('messaggi e PDF ovunque, il resto si scarica', () => {
    expect([file('Inoltro.EML'), file('x', 'message/rfc822'), file('conto.pdf'), file('x', 'application/pdf'), file('foto.jpg', 'image/jpeg')].map((f) => lettorePer(f))).toEqual(['eml', 'eml', 'pdf', 'pdf', null]);
    // Turned off in the settings: a PDF is downloaded, an invoice inside it can still be read.
    expect(lettorePer(file('conto.pdf'), false)).toBeNull();
    expect(lettorePer({ ...file('conto.pdf'), invoice: true }, false)).toBe('fattura');
  });
  it('le fatture si leggono qui, e quelle dentro un PDF hanno un pulsante loro', () => {
    const f = (nome: string) => ({ ...file(nome), invoice: true });
    expect(lettorePer(f('IT01_1.xml.p7m'))).toBe('fattura');
    expect(lettorePer(f('conto.pdf'))).toBe('pdf');
    expect(lettorePer(file('dati.xml'))).toBeNull();
    const fattura = { title: 'Fattura <1>', date: '27/12/2026', total: '122,00 €', format: 'FatturaPA', signed: true, sections: [{ title: 'Voci', lines: true, rows: [{ label: 'Tavolo <b>', note: '2 × 50,00 €', value: '100,00 €' }] }] };
    const schermo = renderToStaticMarkup(createElement(FatturaLetta, { f: fattura }));
    for (const x of ['Fattura &lt;1&gt;', '122,00 €', 'Tavolo &lt;b&gt;', '2 × 50,00 €', 'firma non verificata']) expect(schermo).toContain(x);
    expect(fatturaDaStampare(fattura)).toContain('Tavolo &lt;b&gt;');
    expect(fatturaDaStampare(fattura)).not.toContain('<b>');
  });
  it('un PDF scaricato si apre da solo, se c’è un lettore e lo si vuole', () => {
    const u = '/api/attachment?x=1';
    expect(paginaDelPdf(u, file('conto.PDF'), true, true)).toBe(`${u}&view=pdf`);
    for (const [a, lettore, vuole] of [[file('conto.pdf'), false, true], [file('conto.pdf'), true, false], [file('foto.jpg'), true, true]] as const) expect(paginaDelPdf(u, a, lettore, vuole)).toBeNull();
    expect(paginaDelPdf('https://altrove.example/x.pdf', file('x.pdf'), true, true)).toBeNull();
  });
  it('da due allegati in su si scaricano tutti insieme', () => {
    const l = [file('a.jpg'), { ...file('b.jpg'), part: '2.1' }];
    expect(api.attachmentsZipUrl(ref, l, 'Foto & gita')).toBe('/api/attachments/zip?accountId=a1&folder=INBOX&uid=7&uidValidity=1&all=2%2Cp2.1&name=Foto%20%26%20gita');
    const elenco = (list: AttachmentView[]) => renderToStaticMarkup(createElement(Elenco, { list, url: () => '/x', onApri: () => {}, tutti: { url: '/tutti', nome: 'Foto' } }));
    expect(elenco(l)).toMatch(/href="\/tutti" download="Foto\.zip"/);
    expect(elenco(l)).toContain('Scarica tutti');
    expect(elenco(l.slice(0, 1))).not.toContain('Scarica tutti');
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
    const fattura = renderToStaticMarkup(createElement(AttachmentChip, { url: '/x', attachment: file('a.pdf'), onApri: () => {}, onFattura: () => {} }));
    expect(fattura).toContain('aria-label="Vedi la fattura"');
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
