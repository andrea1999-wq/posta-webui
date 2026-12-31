import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { AttachmentView, MessageRef } from '../../shared/types';
import { api } from '../src/core/api';
import { MessageList, readerFor } from '../src/reading/components/AttachmentViewer';
import { ReadInvoice, invoiceToPrint } from '../src/reading/components/InvoiceView';
import { pdfPage } from '../src/reading/openAfter';
import { MessageMenu, type Commands } from '../src/reading/components/MessageMenu';
import { AttachmentChip } from '../src/reading/components/AttachmentChip';
import { printName, pageToPrint, type Printable } from '../src/reading/print';

const ref: MessageRef = { accountId: 'a1', folder: 'INBOX', uid: 7, uidValidity: '1' };
const file = (filename: string, mimeType = 'application/octet-stream'): AttachmentView => ({
  index: 2,
  filename,
  mimeType,
  size: 1200,
  inline: false,
  contentId: null,
});

describe('allegati che si leggono qui', () => {
  it('messaggi e PDF ovunque, il resto si scarica', () => {
    expect(
      [
        file('Inoltro.EML'),
        file('x', 'message/rfc822'),
        file('conto.pdf'),
        file('x', 'application/pdf'),
        file('foto.jpg', 'image/jpeg'),
      ].map((f) => readerFor(f)),
    ).toEqual(['eml', 'eml', 'pdf', 'pdf', null]);
    // Turned off in the settings: a PDF is downloaded, an invoice inside it can still be read.
    expect(readerFor(file('conto.pdf'), false)).toBeNull();
    expect(readerFor({ ...file('conto.pdf'), invoice: true }, false)).toBe('fattura');
  });
  it('le fatture si leggono qui, e quelle dentro un PDF hanno un pulsante loro', () => {
    const f = (name: string) => ({ ...file(name), invoice: true });
    expect(readerFor(f('IT01_1.xml.p7m'))).toBe('fattura');
    expect(readerFor(f('conto.pdf'))).toBe('pdf');
    expect(readerFor(file('dati.xml'))).toBeNull();
    const invoice = {
      title: 'Fattura <1>',
      date: '27/12/2026',
      total: '122,00 €',
      format: 'FatturaPA',
      signed: true,
      sections: [
        { title: 'Voci', lines: true, rows: [{ label: 'Tavolo <b>', note: '2 × 50,00 €', value: '100,00 €' }] },
      ],
    };
    const screen = renderToStaticMarkup(createElement(ReadInvoice, { f: invoice }));
    for (const x of ['Fattura &lt;1&gt;', '122,00 €', 'Tavolo &lt;b&gt;', '2 × 50,00 €', 'firma non verificata'])
      expect(screen).toContain(x);
    expect(invoiceToPrint(invoice)).toContain('Tavolo &lt;b&gt;');
    expect(invoiceToPrint(invoice)).not.toContain('<b>');
  });
  it('un PDF scaricato si apre da solo, se c’è un lettore e lo si vuole', () => {
    const u = '/api/attachment?x=1';
    expect(pdfPage(u, file('conto.PDF'), true, true)).toBe(`${u}&view=pdf`);
    for (const [a, reader, wants] of [
      [file('conto.pdf'), false, true],
      [file('conto.pdf'), true, false],
      [file('foto.jpg'), true, true],
    ] as const)
      expect(pdfPage(u, a, reader, wants)).toBeNull();
    expect(pdfPage('https://altrove.example/x.pdf', file('x.pdf'), true, true)).toBeNull();
  });
  it('da due allegati in su si scaricano tutti insieme', () => {
    const l = [file('a.jpg'), { ...file('b.jpg'), part: '2.1' }];
    expect(api.attachmentsZipUrl(ref, l, 'Foto & gita')).toBe(
      '/api/attachments/zip?accountId=a1&folder=INBOX&uid=7&uidValidity=1&all=2%2Cp2.1&name=Foto%20%26%20gita',
    );
    const listing = (list: AttachmentView[]) =>
      renderToStaticMarkup(
        createElement(MessageList, { list, url: () => '/x', onOpen: () => {}, all: { url: '/tutti', name: 'Foto' } }),
      );
    expect(listing(l)).toMatch(/href="\/tutti" download="Foto\.zip"/);
    expect(listing(l)).toContain('Scarica tutti');
    expect(listing(l.slice(0, 1))).not.toContain('Scarica tutti');
  });
  it('l’indirizzo porta la strada fino all’allegato di un allegato', () => {
    expect(api.attachmentUrl(ref, file('a.eml'))).toBe(
      '/api/attachment?accountId=a1&folder=INBOX&uid=7&uidValidity=1&index=2',
    );
    expect(api.attachmentUrl(ref, file('a.eml'), [0, 3])).toBe(
      '/api/attachment?accountId=a1&folder=INBOX&uid=7&uidValidity=1&index=2&inside=0.3',
    );
  });
  it('chi si può leggere ha due pulsanti: aprire e scaricare', () => {
    const chip = (onOpen?: () => void) =>
      renderToStaticMarkup(
        createElement(AttachmentChip, { url: '/api/attachment?i=2', attachment: file('a.eml'), onOpen }),
      );
    expect(chip(() => {})).toContain('title="Apri a.eml"');
    expect(chip(() => {})).toMatch(/<a [^>]*href="\/api\/attachment\?i=2"[^>]*aria-label="Scarica"/);
    expect(chip()).not.toContain('<button');
    const invoice = renderToStaticMarkup(
      createElement(AttachmentChip, { url: '/x', attachment: file('a.pdf'), onOpen: () => {}, onInvoice: () => {} }),
    );
    expect(invoice).toContain('aria-label="Vedi la fattura"');
  });
  it('in "Altro" ci sono i comandi del messaggio, la stampa, il PDF e le versioni se sono due', () => {
    const c: Commands = {
      seen: true,
      flagged: false,
      perform: () => {},
      onForward: () => {},
      account: undefined,
      folder: 'INBOX',
      spam: { spam: true, action: { type: 'move', destination: 'Spam' } },
      sender: { name: 'Anna', address: 'anna@example.com' },
      onCategory: () => {},
    };
    const menu = (p: object) =>
      renderToStaticMarkup(createElement(MessageMenu, { onPrint: () => {}, onPdf: () => {}, isOpen: true, ...p }));
    const items = (h: string) => [...h.matchAll(/<span class="grow">(.*?)<\/span>/g)].map((m) => m[1]);
    const commands = [
      'Inoltra',
      'Segna da leggere',
      'Contrassegna',
      'Archivia',
      'Posticipa',
      'Sposta in…',
      'Gruppo del mittente',
      'È spam',
      'Elimina',
    ];
    expect(items(menu({ commands: c }))).toEqual([...commands, 'Stampa', 'Esporta in PDF']);
    const two = menu({ commands: c, text: false, onText: () => {} });
    expect(items(two)).toEqual([...commands, 'Stampa', 'Esporta in PDF']);
    // The two versions share one row, above everything else, with the current one marked.
    const versions = [...two.matchAll(/role="menuitemradio" aria-checked="(\w+)" aria-label="([^"]+)"[^>]*><svg/g)].map(
      (m) => [m[2], m[1]],
    );
    expect(versions).toEqual([
      ['Versione HTML', 'true'],
      ['Solo testo', 'false'],
    ]);
    expect(two.lastIndexOf('menuitemradio')).toBeLessThan(two.indexOf('role="menuitem"'));
    expect(menu({ commands: c })).not.toContain('menuitemradio');
    // Every command keeps its icon.
    expect(menu({ commands: c }).match(/role="menuitem"[^>]*><svg/g)).toHaveLength(11);
    expect(
      items(
        menu({ commands: { ...c, seen: false, flagged: true, onForward: undefined, spam: null, sender: undefined } }),
      ).slice(0, 6),
    ).toEqual(['Segna letto', 'Togli il contrassegno', 'Archivia', 'Posticipa', 'Sposta in…', 'Elimina']);
  });
  it('prima che il messaggio arrivi i comandi stanno in alto, poi accanto al messaggio', () => {
    const empty = renderToStaticMarkup(createElement(MessageMenu, { commands: undefined }));
    expect(empty).toContain('title="Altro"');
    expect(empty).not.toContain('role="menuitem"');
  });
});

describe('stampa di un messaggio', () => {
  const m: Printable = {
    subject: 'Conto <b>di</b> marzo',
    from: [{ name: 'Anna & C.', address: 'anna@example.com' }],
    to: [{ name: '', address: 'bruno@example.com' }],
    cc: [],
    date: '2026-03-03T09:00:00.000Z',
    html: '<p class="x">Ciao</p>',
    css: '.x{color:red}',
    htmlStyle: 'designed',
    text: 'Ciao',
    attachments: [file('conto.pdf')],
  };
  it('in testa oggetto, persone, data e allegati, poi il messaggio; niente può eseguirsi', () => {
    const h = pageToPrint(m);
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
    const h = pageToPrint({ ...m, html: null, text: 'uno\n<i>due</i>' });
    expect(h).toContain('uno\n&lt;i&gt;due&lt;/i&gt;');
    expect(h).not.toContain('.x{color:red}');
  });
  it('il nome proposto per il file non ha caratteri vietati', () => {
    expect(printName('Re: conto 3/2026 "finale"?')).toBe('Re conto 3 2026 finale');
    expect(printName(' ')).toBe('Posta');
  });
});
