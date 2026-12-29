import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { ConversationRow } from '../../shared/threads';
import type { AccountView } from '../../shared/types';
import { MessageList } from '../src/list/components/MessageList';
import { LOGHI_MONO } from '../src/mailboxes/monoLogos';

const conto = (id: string, email: string, host: string) => ({ id, name: `Casella ${id}`, email, color: '#3b82f6', imap: { host } }) as AccountView;
const conti = new Map([['g', conto('g', 'a@gmail.com', 'imap.gmail.com')], ['o', conto('o', 'a@outlook.com', 'outlook.office365.com')], ['x', conto('x', 'a@example.com', 'mail.example.com')]]);
const riga = (accountId: string, uid: number) => {
  const m = { accountId, folder: 'INBOX', uid, uidValidity: '1', from: [{ name: 'Uno', address: 'uno@example.com' }], to: [], subject: 'Ciao', date: '2026-01-01T10:00:00Z', seen: true };
  return { ...m, thread: [m] } as unknown as ConversationRow;
};
const mostra = (unified: boolean) =>
  renderToStaticMarkup(createElement(QueryClientProvider, { client: new QueryClient() }, createElement(MessageList, {
    title: '', folderTitle: '', accountTitle: '', query: '', unified, accounts: conti, messages: [riga('g', 1), riga('o', 2), riga('x', 3)],
    sections: null, errors: [], pending: [], checked: new Set<string>(), openKey: null, lastOpenKey: null, swipeLeft: 'none', swipeRight: 'none',
  } as unknown as Parameters<typeof MessageList>[0])));

describe('elenco dei messaggi', () => {
  it('in "Tutte le caselle" ogni riga ha il logo del suo servizio, nel colore della casella', () => {
    const righe = mostra(true).split('class="acct-logo"').slice(1);
    expect(righe).toHaveLength(3);
    expect(righe[0]).toContain(LOGHI_MONO.gmail![1]);
    expect(righe[1]).toContain(LOGHI_MONO.outlook![1]);
    // Under the time, not before the sender.
    expect(mostra(true)).toMatch(/class="row-date">[^<]*<\/span><\/div><div class="row-subject"><span>Ciao<\/span><span class="acct-logo"/);
    // An unknown service gets the envelope.
    expect(righe[2]).toContain('lucide-mail');
    for (const [n, id] of ['g', 'o', 'x'].entries()) expect(righe[n]).toMatch(new RegExp(`^ style="color:#3b82f6" title="Casella ${id}" role="img" aria-label="Casella ${id}"`));
  });
  it('in una casella sola resta la barretta', () => {
    const html = mostra(false);
    expect(html).not.toContain('acct-logo');
    expect(html.split('class="acct-barra"')).toHaveLength(4);
  });
});
