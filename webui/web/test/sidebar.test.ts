import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { beforeAll, describe, expect, it } from 'vitest';
import type { AccountView } from '../../shared/types';
import { Sidebar } from '../src/list/components/Sidebar';
import { postoValido } from '../src/appearance/menuPlace';

beforeAll(() => {
  (globalThis as { localStorage?: unknown }).localStorage ??= { getItem: () => null, setItem: () => {} };
});

const account = { id: 'a1', name: 'Work', color: '#3b82f6' } as AccountView;
const noop = () => {};

function render(folders: Parameters<typeof Sidebar>[0]['folders'], accounts = [account], starredUnread = 0) {
  return renderToStaticMarkup(
    createElement(QueryClientProvider, { client: new QueryClient() }, createElement(Sidebar, {
      accounts,
      folders,
      starredUnread,
      sel: { accountId: 'a1', folder: 'INBOX' },
      onSelect: noop,
      onCompose: noop,
      onAccounts: noop,
      onSettings: noop,
      accent: 'blue',
      onAccent: noop,
      outbox: { count: 0, failed: false },
      onOutbox: noop,
      onLogout: noop,
      userLabel: 'me',
    })),
  );
}

describe('Sidebar', () => {
  it('le contrassegnate da leggere si notano: numero in evidenza accanto al nome', () => {
    const voce = (n: number) => /<button class="nav-item([^"]*)"[^>]*title="Contrassegnate">.*?<\/button>/.exec(render([], [account], n))!;
    expect(voce(3)[1]).toMatch(/unread stelle/);
    expect(voce(3)[0]).toContain('<span class="count">3</span>');
    expect(voce(0)[1]).not.toContain('unread');
    expect(voce(0)[0]).not.toContain('count');
  });
  it('le voci comuni stanno sopra o sotto le caselle, come scelto', () => {
    const vero = localStorage.getItem;
    const primaComuni = () => { const h = render([]); return h.indexOf('title="Contrassegnate"') < h.indexOf('nav-account'); };
    expect(primaComuni()).toBe(true);
    localStorage.getItem = (k: string) => (k === 'posta-menu' ? 'sotto' : null);
    try { expect(primaComuni()).toBe(false); } finally { localStorage.getItem = vero; }
    expect([null, '', 'altro', 'sotto'].map(postoValido)).toEqual(['sopra', 'sopra', 'sopra', 'sotto']);
  });
  it('shows a spinner instead of loading text while an account\'s folders load', () => {
    const html = render(undefined);
    expect(html).toContain('class="nav-loading"');
    expect(html).toContain('class="spinner"');
    expect(html).not.toContain('>Carico');
  });

  it('con più caselle ha lo spam di tutte insieme, con quanti sono da leggere', () => {
    const junk = (accountId: string, unread: number) => ({ accountId, folders: [{ path: 'Junk', name: 'Junk', specialUse: 'junk', selectable: true, unread, delimiter: '/', parentPath: '' }] });
    const cartelle = [junk('a1', 2), junk('a2', 3)] as never;
    expect(render(cartelle, [account, { ...account, id: 'a2' }])).toMatch(/title="Tutto lo spam">.*?<span class="count">5<\/span>/);
    expect(render(cartelle)).not.toContain('Tutto lo spam');
    expect(render(cartelle)).not.toContain('Tutto il cestino');
    expect(render(cartelle)).not.toContain('Tutte le bozze');
    expect(render(cartelle)).toContain('Contrassegnate');
    expect(render(cartelle, [account, { ...account, id: 'a2' }])).toContain('Tutto il cestino');
    expect(render(cartelle, [account, { ...account, id: 'a2' }])).toContain('Tutte le bozze');
    expect(render(cartelle)).toContain('Pixel di lettura');
  });

  it('stretto chiude le cartelle, allargato le ritrova come erano', () => {
    const cartelle = [{ accountId: 'a1', folders: [{ path: 'INBOX', name: 'INBOX', specialUse: 'inbox', selectable: true, unread: 2, delimiter: '/', parentPath: '' }] }] as never;
    const con = (m: Record<string, string>) => {
      const vero = localStorage.getItem;
      localStorage.getItem = (k: string) => m[k] ?? null;
      try { return render(cartelle).includes('Posta in arrivo'); } finally { localStorage.getItem = vero; }
    };
    expect(con({})).toBe(true);
    expect(con({ navRail: '1' })).toBe(false);
    expect(con({ 'posta-caselle-chiuse': '{"a1":true}' })).toBe(false);
    expect(con({ 'posta-caselle-chiuse': '{"a1":false}' })).toBe(true);
    expect(con({ 'posta-caselle-chiuse': 'rotto' })).toBe(true);
  });

  it('hides the spinner once the folders have arrived', () => {
    const html = render([{ accountId: 'a1', folders: [] }] as never);
    expect(html).not.toContain('nav-loading');
  });
});
