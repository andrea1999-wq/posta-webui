import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { AccountView, SubscriptionSender, SubscriptionsResponse } from '../../shared/types';
import { progress, chooseSenders, SubscriptionsDialog } from '../src/sorting/components/SubscriptionsDialog';

const s = (address: string, other: Partial<SubscriptionSender> = {}): SubscriptionSender => ({
  accountId: 'a1',
  address,
  name: '',
  count: 3,
  last: '2026-12-20T10:00:00.000Z',
  message: { accountId: 'a1', folder: 'INBOX', uid: 1, uidValidity: '1' },
  unsubscribe: { kind: 'clic', host: 'x.it' },
  unsubscribedAt: null,
  ...other,
});
const mailbox = (other: Partial<SubscriptionsResponse['mailboxes'][0]> = {}) => ({
  accountId: 'a1',
  scanned: 10,
  total: 10,
  scanning: false,
  complete: true,
  limited: false,
  error: null,
  ...other,
});
const draw = (data: SubscriptionsResponse) => {
  const qc = new QueryClient();
  qc.setQueryData(['subscriptions'], data);
  const no = () => {};
  const p = {
    accounts: new Map([['a1', { id: 'a1', name: 'Casa', color: '#123456' } as AccountView]]),
    contactPhotos: false,
    onMailto: no,
    onShow: no,
    onTrash: async () => {},
    onToast: no,
    onClose: no,
  };
  return renderToStaticMarkup(
    createElement(QueryClientProvider, { client: qc }, createElement(SubscriptionsDialog, p)),
  );
};

describe('iscrizioni', () => {
  it('cerca per nome e indirizzo e ordina per quantità o per data', () => {
    const l = [s('news@a.it', { name: 'Negozio' }), s('info@b.it', { count: 1, last: '2026-12-23T10:00:00.000Z' })];
    expect(chooseSenders(l, ' NEGO', false).map((x) => x.address)).toEqual(['news@a.it']);
    expect(chooseSenders(l, 'b.it', false).map((x) => x.address)).toEqual(['info@b.it']);
    expect(chooseSenders(l, '', false)).toEqual(l);
    expect(chooseSenders(l, '', true).map((x) => x.address)).toEqual(['info@b.it', 'news@a.it']);
  });
  it('dice a che punto è la lettura', () => {
    expect(progress([mailbox()])).toBeNull();
    expect(progress([mailbox({ scanning: true, complete: false, scanned: 3 }), mailbox({ accountId: 'a2' })])).toBe(
      'Leggo la posta in arrivo: 3 di 10…',
    );
    // Already known, only being brought up to date: nothing to wait for.
    expect(progress([mailbox({ scanning: true })])).toBeNull();
  });
  it('un pulsante diverso per ogni modo di disiscriversi, e il cestino solo a lettura finita', () => {
    const html = draw({
      senders: [
        s('uno@x.it'),
        s('due@x.it', { unsubscribe: { kind: 'pagina', url: 'https://x.it/via', host: 'x.it' } }),
        s('tre@x.it', { unsubscribe: null, message: null }),
        s('quattro@x.it', { unsubscribedAt: '2026-12-10T09:00:00.000Z' }),
      ],
      mailboxes: [mailbox()],
    });
    expect(html.match(/>Disiscriviti</g)).toHaveLength(2);
    expect(html).toContain('href="https://x.it/via"');
    expect(html).toContain('Non lo permette');
    expect(html).toContain('Scrive ancora, dopo la richiesta');
    expect(html).not.toContain('disabled=""');
    expect(draw({ senders: [s('uno@x.it')], mailboxes: [mailbox({ scanning: true, complete: false })] })).toContain(
      'disabled="" title="Prima finisco di leggere la casella"',
    );
  });
});
