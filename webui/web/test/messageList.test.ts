import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { ConversationRow } from '../../shared/threads';
import type { AccountView } from '../../shared/types';
import { MessageList } from '../src/list/components/MessageList';
import { MONO_LOGOS } from '../src/mailboxes/monoLogos';

const account = (id: string, email: string, host: string) =>
  ({ id, name: `Casella ${id}`, email, color: '#3b82f6', imap: { host } }) as AccountView;
const accounts = new Map([
  ['g', account('g', 'a@gmail.com', 'imap.gmail.com')],
  ['o', account('o', 'a@outlook.com', 'outlook.office365.com')],
  ['x', account('x', 'a@example.com', 'mail.example.com')],
]);
const row = (accountId: string, uid: number) => {
  const m = {
    accountId,
    folder: 'INBOX',
    uid,
    uidValidity: '1',
    from: [{ name: 'Uno', address: 'uno@example.com' }],
    to: [],
    subject: 'Ciao',
    date: '2026-01-01T10:00:00Z',
    seen: true,
  };
  return { ...m, thread: [m] } as unknown as ConversationRow;
};
const show = (unified: boolean, messages = [row('g', 1), row('o', 2), row('x', 3)], query = '') =>
  renderToStaticMarkup(
    createElement(
      QueryClientProvider,
      { client: new QueryClient() },
      createElement(MessageList, {
        title: '',
        folderTitle: '',
        accountTitle: '',
        query,
        unified,
        accounts: accounts,
        messages,
        sections: null,
        errors: [],
        pending: [],
        checked: new Set<string>(),
        openKey: null,
        lastOpenKey: null,
        swipeLeft: 'none',
        swipeRight: 'none',
      } as unknown as Parameters<typeof MessageList>[0]),
    ),
  );

describe('elenco dei messaggi', () => {
  it('in "Tutte le caselle" ogni riga ha il logo del suo servizio, nel colore della casella', () => {
    const rows = show(true).split('class="acct-logo"').slice(1);
    expect(rows).toHaveLength(3);
    expect(rows[0]).toContain(MONO_LOGOS.gmail![1]);
    expect(rows[1]).toContain(MONO_LOGOS.outlook![1]);
    // Under the time, not before the sender.
    expect(show(true)).toMatch(
      /class="row-date">[^<]*<\/span><\/div><div class="row-subject"><span>Ciao<\/span><span class="acct-logo"/,
    );
    // An unknown service gets the envelope.
    expect(rows[2]).toContain('lucide-mail');
    for (const [n, id] of ['g', 'o', 'x'].entries())
      expect(rows[n]).toMatch(
        new RegExp(`^ style="color:#3b82f6" title="Casella ${id}" role="img" aria-label="Casella ${id}"`),
      );
  });
  it('in una casella sola resta la barretta', () => {
    const html = show(false);
    expect(html).not.toContain('acct-logo');
    expect(html.split('class="acct-barra"')).toHaveLength(4);
  });
  it('con le date invertite lo dice, con il tasto per scambiarle, invece di "non trovato"', () => {
    const wrong = show(true, [], 'dopo:2027-01-02 prima:2027-01-01');
    expect(wrong).toContain('Le date sono invertite');
    expect(wrong).toContain('Scambia le date');
    expect(wrong).not.toContain('Nessun messaggio trovato');
    const right = show(true, [], 'dopo:2027-01-01 prima:2027-01-02');
    expect(right).toContain('Nessun messaggio trovato');
    expect(right).not.toContain('Scambia le date');
  });
  it('i segni accanto a un messaggio dicono che cosa sono', () => {
    const signed = { ...row('g', 1), answered: true, hasAttachments: true, flagged: true } as ConversationRow;
    const html = show(true, [signed]);
    for (const name of ['Hai risposto', 'Con allegati', 'Contrassegnato']) expect(html).toContain(`title="${name}"`);
  });
});
