import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { TrackedMessage } from '../../shared/types';
import { OpeningsDialog, scegliTracciate } from '../src/writing/components/OpeningsDialog';

const m = (messageId: string, altro: Partial<TrackedMessage> = {}): TrackedMessage => ({
  accountId: 'a', messageId, subject: `Oggetto ${messageId}`, to: [{ name: 'Anna', address: 'anna@example.com' }], sentAt: '2026-01-02T10:00:00.000Z', reads: { opens: 0, first: null, last: null, auto: false }, ...altro,
});
const aperta = m('1', { reads: { opens: 2, first: '2026-01-02T11:00:00.000Z', last: '2026-01-03T11:00:00.000Z', auto: false } });
const disegna = (messages: TrackedMessage[]) => {
  const qc = new QueryClient();
  qc.setQueryData(['tracked'], { messages });
  return renderToStaticMarkup(createElement(QueryClientProvider, { client: qc }, createElement(OpeningsDialog, { accounts: new Map(), onShow: () => {}, onClose: () => {} })));
};

describe('pixel di lettura', () => {
  it('divide le mail aperte dalle altre', () => {
    const l = [aperta, m('2')];
    expect([scegliTracciate(l, 'tutte'), scegliTracciate(l, 'aperte'), scegliTracciate(l, 'chiuse')].map((x) => x.map((y) => y.messageId))).toEqual([['1', '2'], ['1'], ['2']]);
  });
  it('dice a chi, se è stata aperta e quante volte, senza dare per certo quello che non lo è', () => {
    const html = disegna([aperta, m('2'), m('3', { reads: { opens: 0, first: null, last: null, auto: true } }), m('4', { subject: null, to: [] }), m('5', { sentAt: '2999-01-01T00:00:00.000Z' })]);
    expect(html).toContain('Oggetto 1');
    expect(html).toContain('A: Anna');
    expect(html).toContain('2 volte');
    expect([...html.matchAll(/apertura-esito[^>]*>([^<]*)</g)].map((x) => x[1])).toEqual(['Probabilmente letta', 'Non risulta aperta', 'Scaricata in automatico, forse non letta', 'Non risulta aperta', 'Deve partire']);
    expect(html).toContain('(non è più negli inviati)');
  });
  it('senza niente spiega da dove si comincia', () => expect(disegna([])).toContain('Posta ti chiede se vuoi sapere'));
});
