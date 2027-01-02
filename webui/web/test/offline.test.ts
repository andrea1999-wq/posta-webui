import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type {
  AccountFolders,
  ListResponse,
  Me,
  AttachedMessage,
  MessageDetail,
  MessageSummary,
} from '../../shared/types';
import { answer, arrived, isAway, TIMES, whoAmI } from '../src/offline/connection';
import { acted, list, rememberRows } from '../src/offline/lists';
import { certified, lateMessages, message, rememberBody } from '../src/offline/messages';
import { tooMuch, trim, usage } from '../src/offline/room';
import { dayOf } from '../src/list/filters';
import { pick } from '../src/offline/search';
import { canKeep, offlineRoom, setRoom } from '../src/offline/settings';
import { forget, keyOf, type Part, type Store, useStore } from '../src/offline/store';

const row = (uid: number, more: Partial<MessageSummary> = {}): MessageSummary => ({
  accountId: 'a',
  folder: 'INBOX',
  uid,
  uidValidity: '1',
  messageId: `<${uid}@example.com>`,
  inReplyTo: null,
  references: [],
  subject: `Oggetto ${uid}`,
  from: [{ name: 'Anna', address: 'anna@example.com' }],
  to: [{ name: '', address: 'io@example.com' }],
  date: new Date(Date.now() - uid * 60_000).toISOString(),
  snippet: '',
  seen: true,
  flagged: false,
  answered: false,
  draft: false,
  hasAttachments: false,
  size: 1,
  arrived: Date.now() - uid * 60_000,
  category: 'person',
  ...more,
});
const page = (messages: MessageSummary[], more: Partial<ListResponse> = {}): ListResponse => ({
  messages,
  related: [],
  cursor: null,
  errors: [],
  reset: false,
  ...more,
});
const gone = () => Promise.reject(new TypeError('Failed to fetch'));
const INBOX = { accountId: null, folder: 'INBOX' };

let data: Record<Part, Map<string, unknown>>;
function memory(): Store {
  data = { answers: new Map(), rows: new Map(), bodies: new Map(), sizes: new Map() };
  return {
    get: async (p, k) => data[p].get(k),
    all: async (p) => [...data[p].values()],
    keys: async (p) => [...data[p].keys()],
    put: async (p, l) => l.forEach(([k, v]) => data[p].set(k, v)),
    del: async (p, l) => l.forEach((k) => data[p].delete(k)),
    clear: async () => Object.values(data).forEach((m) => m.clear()),
  };
}
const TIMES_BEFORE = { ...TIMES };
beforeEach(() => {
  const l = new Map<string, string>();
  vi.stubGlobal('localStorage', {
    getItem: (k: string) => l.get(k) ?? null,
    setItem: (k: string, v: string) => void l.set(k, v),
    removeItem: (k: string) => void l.delete(k),
  });
  vi.stubGlobal('indexedDB', {});
  vi.stubGlobal('window', { isSecureContext: true });
  Object.assign(TIMES, { away: 30, again: 1, second: 10 });
  useStore(memory());
});
afterEach(() => {
  arrived();
  Object.assign(TIMES, TIMES_BEFORE);
  useStore(null);
  vi.unstubAllGlobals();
});

describe('posta senza server', () => {
  it('è sempre accesa, anche per chi l’aveva spenta', async () => {
    localStorage.setItem('posta-offline', '0');
    expect(await answer('/api/x', async () => 1)).toBe(1);
    expect(await answer('/api/x', gone)).toBe(1);
  });
  it('dove il browser non può tenere dati non cambia niente', async () => {
    vi.stubGlobal('window', { isSecureContext: false });
    expect(canKeep()).toBe(false);
    expect(await answer('/api/x', async () => 1)).toBe(1);
    await expect(answer('/api/x', gone)).rejects.toThrow('Failed to fetch');
    expect(data.answers.size).toBe(0);
    expect(isAway()).toBe(false);
  });
  it('dà l’ultima risposta solo se il server non c’è', async () => {
    await answer('/api/x', async () => 'prima');
    expect(await answer('/api/x', gone)).toBe('prima');
    expect(isAway()).toBe(true);
    arrived();
    expect(
      await answer('/api/x', () => Promise.reject(Object.assign(new Error(), { status: 502, absent: true }))),
    ).toBe('prima');
    // The mailbox's own service is down, not the server: the copy is there, and nobody says the server is away.
    arrived();
    expect(await answer('/api/x', () => Promise.reject(Object.assign(new Error(), { status: 502 })))).toBe('prima');
    expect(isAway()).toBe(false);
    // An error the server says stays an error.
    await expect(
      answer('/api/x', () => Promise.reject(Object.assign(new Error('no'), { status: 500 }))),
    ).rejects.toThrow('no');
    await expect(answer('/api/mai', gone)).rejects.toThrow('Failed to fetch');
  });
  it('al risveglio la prima richiesta fallita si ripete, senza dirlo', async () => {
    let n = 0;
    expect(await answer('/api/x', () => (n++ ? Promise.resolve('sì') : gone()))).toBe('sì');
    expect(isAway()).toBe(false);
  });
  it('un server che non risponde non fa aspettare, e quando risponde si torna a lui', async () => {
    await answer('/api/x', async () => 'prima');
    let ok!: (s: string) => void;
    expect(await answer('/api/x', () => new Promise<string>((r) => (ok = r)))).toBe('prima');
    expect(isAway()).toBe(true);
    ok('dopo');
    await vi.waitFor(() => expect(isAway()).toBe(false));
    expect(data.answers.get('/api/x')).toBe('dopo');
  });
  it('un messaggio lento si legge dalla copia, poi arriva quello vero', async () => {
    const m = row(1);
    const d = { ...m, text: 'ciao', html: null } as unknown as MessageDetail;
    expect(await message(m, true, async () => d)).toEqual(d);
    const late = vi.fn();
    lateMessages.add(late);
    let ok!: (x: MessageDetail) => void;
    expect(await message(m, true, () => new Promise<MessageDetail>((r) => (ok = r)))).toEqual(d);
    // Slow doesn't mean away.
    expect(isAway()).toBe(false);
    ok({ ...d, text: 'vero' } as MessageDetail);
    await vi.waitFor(() => expect(late).toHaveBeenCalledWith(m, expect.objectContaining({ text: 'vero' })));
    lateMessages.delete(late);
    expect(await message(m, true, gone)).toMatchObject({ text: 'vero' });
    expect(isAway()).toBe(true);
  });
  it('l’elenco riparte dalla copia, e una pagina a metà non lo raddoppia', async () => {
    expect(await list(INBOX, null, '', false, async () => page([row(2), row(1)], { cursor: 'c' }))).toMatchObject({
      cursor: 'c',
    });
    expect((await list(INBOX, 'c', '', false, gone)).messages).toEqual([]);
    const l = await list(INBOX, null, '', false, gone);
    expect(l.messages.map((m) => m.uid)).toEqual([1, 2]);
    expect(l.cursor).toBeNull();
  });
  it('la copia va a pagine sue', async () => {
    await list(INBOX, null, '', false, async () => page(Array.from({ length: 130 }, (_, i) => row(i + 1))));
    const a = await list(INBOX, null, '', false, gone);
    expect([a.messages.length, a.messages[0]!.uid]).toEqual([100, 1]);
    const ask = vi.fn(gone);
    const b = await list(INBOX, a.cursor, '', false, ask);
    expect([b.messages.length, b.cursor]).toEqual([30, null]);
    expect(ask).not.toHaveBeenCalled();
  });
  it('mai raccolta non è una casella vuota', async () => {
    await expect(list(INBOX, null, '', false, gone)).rejects.toThrow('Failed to fetch');
  });
  it('tiene solo gli ultimi giorni', async () => {
    await rememberRows(page([row(1), row(2, { date: new Date(Date.now() - 91 * 86_400_000).toISOString() })]));
    expect([...data.rows.keys()]).toEqual([keyOf(row(1))]);
  });
  it('ciò che si sposta sparisce; una lettura si segna', async () => {
    await rememberRows(page([row(1, { seen: false }), row(2)]));
    data.bodies.set(keyOf(row(2)), {}).set(keyOf(row(1)), {});
    await acted([row(2)], { type: 'archive' });
    await acted([row(1)], { type: 'seen', value: true });
    expect([...data.bodies.keys()]).toEqual([keyOf(row(1))]);
    expect([...data.rows.values()]).toEqual([expect.objectContaining({ uid: 1, seen: true })]);
  });
  it('uscendo non resta niente, neanche ciò che arriva dopo', async () => {
    let ok!: (s: string) => void;
    const slow = answer('/api/x', () => new Promise<string>((r) => (ok = r)));
    await rememberRows(page([row(1)]));
    await forget();
    ok('tardi');
    await slow;
    expect([data.rows.size, data.answers.size]).toEqual([0, 0]);
    await rememberRows(page([row(1)]));
    await forget();
    expect(data.rows.size).toBe(0);
  });
  it('accesso tolto o di un altro: la copia va via', async () => {
    const me = (id: string) => ({ id }) as Me;
    await whoAmI(async () => me('u1'));
    await rememberRows(page([row(1)]));
    await whoAmI(async () => me('u1'));
    expect(data.rows.size).toBe(1);
    await whoAmI(async () => me('u2'));
    expect(data.rows.size).toBe(0);
    await rememberRows(page([row(1)]));
    await expect(whoAmI(() => Promise.reject(Object.assign(new Error(), { status: 401 })))).rejects.toThrow();
    expect([data.rows.size, data.answers.size]).toEqual([0, 0]);
  });
  it('cartelle, stelle, categorie e filtri come sul server', async () => {
    const folders = [
      {
        accountId: 'a',
        folders: [
          { path: 'INBOX', specialUse: 'inbox' },
          { path: 'Inviati', specialUse: 'sent' },
          { path: 'Cestino', specialUse: 'trash' },
        ],
      },
    ] as unknown as AccountFolders[];
    const rows = [
      row(1, { subject: 'Fattura di dicembre', hasAttachments: true }),
      row(2, { flagged: true, seen: false, topic: 't1', from: [{ name: 'Studio', address: 'studio@example.com' }] }),
      row(3, { folder: 'Inviati' }),
      row(4, { folder: 'Cestino' }),
      row(5, { accountId: 'b', snippet: 'Perché no' }),
    ];
    const accounts = [
      { id: 'a', name: 'Lavoro', email: 'io@example.com' },
      { id: 'b', name: 'Casa', email: 'casa@example.com' },
    ];
    const text = async (m: MessageSummary) => (m.uid === 5 ? 'ci vediamo in città' : '');
    const uids = async (sel: { accountId: string | null; folder: string }, q = '', unread = false) =>
      (await pick(rows, { folders, accounts }, sel, q, unread, text)).here.map((m) => m.uid);
    expect(await uids(INBOX)).toEqual([1, 2, 5]);
    expect(await uids(INBOX, '', true)).toEqual([2]);
    expect(await uids({ accountId: 'a', folder: 'INBOX' })).toEqual([1, 2]);
    expect(await uids({ accountId: null, folder: '\\Sent' })).toEqual([3]);
    expect(await uids({ accountId: null, folder: '\\Flagged' })).toEqual([2]);
    expect(await uids({ accountId: null, folder: '\\Topic:t1' })).toEqual([2]);
    for (const q of ['da:studio@example.com', 'is:starred', 'è:nonletto', 'Studio'])
      expect(await uids(INBOX, q), q).toEqual([2]);
    expect(await uids(INBOX, 'casella:casa@example.com')).toEqual([5]);
    for (const q of ['ha:allegato', 'oggetto:"fattura di"', 'FATTURA dicembre'])
      expect(await uids(INBOX, q), q).toEqual([1]);
    for (const q of ['perche', 'perché città', 'citta']) expect(await uids(INBOX, q), q).toEqual([5]);
    expect(await uids(INBOX, 'dopo:1/1/2099')).toEqual([]);
    // The bin doesn't come back in conversations.
    expect((await pick(rows, { folders, accounts }, INBOX, '', false, text)).others.map((m) => m.uid)).toEqual([3]);
  });
  it('le date come le legge il server', () => {
    const d = new Date(2026, 11, 1).getTime();
    for (const s of ['2026-12-01', '1/12/2026', '1.12.26']) expect(dayOf(s), s).toBe(d);
    for (const s of ['ieri', '31/2/2026', '', null]) expect(dayOf(s)).toBeNull();
  });
  it('1 GB finché non si sceglie; un numero assurdo non conta', () => {
    expect(offlineRoom()).toBe(1024 * 1024 * 1024);
    setRoom(500);
    expect(offlineRoom()).toBe(500 * 1024 * 1024);
    setRoom(9_999_999);
    expect(offlineRoom()).toBe(1024 * 1024 * 1024);
  });
  it('quando lo spazio finisce se ne va il più vecchio, e solo quanto basta', async () => {
    expect(
      tooMuch(
        [
          { size: 40, at: 2 },
          { size: 40, at: 1 },
          { size: 40, at: 3 },
        ],
        100,
      ),
    ).toEqual([{ size: 40, at: 1 }]);
    expect(tooMuch([{ size: 40, at: 2 }], 100)).toEqual([]);
    const big = (uid: number) => ({ ...row(uid), text: 'x'.repeat(20 << 20), html: null }) as unknown as MessageDetail;
    setRoom(50);
    for (const uid of [1, 2, 3]) await rememberBody(row(uid), big(uid));
    expect((await usage()).messages).toBeGreaterThan(60 << 20);
    await trim();
    // The lower the uid, the newer the message.
    expect([...data.bodies.keys()].sort()).toEqual([keyOf(row(1)), keyOf(row(2))]);
    expect([...data.sizes.keys()].sort()).toEqual([keyOf(row(1)), keyOf(row(2))]);
  });
  it('il messaggio dentro una busta PEC resta con la sua busta, anche se la si rilegge', async () => {
    const d = { ...row(1), pec: { kind: 'message' }, text: 'busta', html: null } as unknown as MessageDetail;
    const inside = { subject: 'Contratto', text: 'vero' } as AttachedMessage;
    await rememberBody(row(1), { ...d, original: inside });
    await rememberBody(row(1), d);
    expect(
      await certified(row(1), d, () => Promise.reject(Object.assign(new Error(), { status: 502, absent: true }))),
    ).toEqual(inside);
  });
});
