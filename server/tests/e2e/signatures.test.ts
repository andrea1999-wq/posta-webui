import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AccountView, Me, Signature } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';

/** Signatures with a name: from the old plain text, by mailbox, and what the older apps still see. */
const gm = inject('greenmail');
const PIXEL = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=';
let ctx: Motore;
let cookie = '';
let box = '';
async function api<T>(method: string, url: string, body?: unknown): Promise<{ status: number; json: T }> {
  const r = await ctx.inject({ method, url, headers: { cookie, 'x-posta': '1', ...(body !== undefined ? { 'content-type': 'application/json' } : {}) }, payload: body === undefined ? undefined : JSON.stringify(body) });
  return { status: r.statusCode, json: JSON.parse(r.body) as T };
}
const prefs = async () => (await api<Me>('GET', '/api/me')).json.preferences;

beforeAll(async () => {
  ctx = new Motore({});
  await ctx.avvia();
  cookie = await ctx.entra('firme');
  const s = { host: gm.host, tls: 'none', user: 'firme@example.com', password: 'x' };
  const r = await api<AccountView>('POST', '/api/accounts', { name: 'Lavoro', displayName: 'Anna', email: 'firme@example.com', color: '#4965d6', appendSent: true, imap: { ...s, port: gm.imapPort }, smtp: { ...s, port: gm.smtpPort } });
  expect(r.status).toBe(200);
  box = r.json.id;
});
afterAll(() => ctx?.close());

describe('firme', () => {
  it('quelle di prima, solo testo, prendono un nome e restano dov’erano', async () => {
    const { signatureUse: _, ...old } = await prefs();
    expect((await api('PUT', '/api/preferences', { ...old, signature: 'Anna <3\nTorino', signatures: { [box]: 'Ufficio' } })).status).toBe(200);
    const l = (await api<Signature[]>('GET', '/api/signatures')).json;
    expect(l.map((s) => [s.html, s.accountId, s.template])).toEqual([['<div>Anna &lt;3<br>Torino</div>', null, false], ['<div>Ufficio</div>', box, false]]);
    expect(l[1]!.name).toBe('Lavoro');
    expect((await prefs()).signatureUse).toMatchObject({ line: true, boxes: { '': { fresh: l[0]!.id }, [box]: { fresh: l[1]!.id } } });
    expect((await api<Signature[]>('GET', '/api/signatures')).json).toEqual(l);
  });
  it('una firma con foto resta com’è, senza ciò che non deve esserci', async () => {
    const html = `<table><tbody><tr><td><img src="${PIXEL}" width="120" align="left" style="float:left"></td><td><b>Anna</b><script>x()</script></td></tr></tbody></table>`;
    const r = await api<Signature>('POST', '/api/signatures', { name: '  Completa  ', html, accountId: null, design: { layout: 'side' } });
    expect(r.status).toBe(200);
    expect(r.json).toMatchObject({ name: 'Completa', accountId: null, template: false, design: { layout: 'side' } });
    expect(r.json.html).toContain(PIXEL);
    expect(r.json.html).toContain('float: left');
    expect(r.json.html).not.toContain('script');
    // Chosen for all the mailboxes: the apps that only know the text follow.
    const p = await prefs();
    const boxes = { ...p.signatureUse!.boxes, '': { fresh: r.json.id, reply: '' } };
    await api('PUT', '/api/preferences', { ...p, signatureUse: { ...p.signatureUse!, boxes } });
    expect(await prefs()).toMatchObject({ signature: 'Anna', signatures: { [box]: 'Ufficio' } });
    // An older app saves its own preferences: the choices stay, and so does the text it wrote.
    const { signatureUse, ...old } = await prefs();
    await api('PUT', '/api/preferences', { ...old, signature: 'Dal telefono' });
    expect(await prefs()).toMatchObject({ signature: 'Dal telefono', signatureUse });
  });
  it('si sposta, si copia e si elimina', async () => {
    const [, own] = (await api<Signature[]>('GET', '/api/signatures')).json;
    expect((await api<Signature>('PUT', `/api/signatures/${own!.id}`, { ...own, accountId: null })).json.accountId).toBeNull();
    const copy = (await api<Signature>('POST', '/api/signatures', { ...own, accountId: box })).json;
    expect(copy).toMatchObject({ accountId: box, html: own!.html });
    expect(copy.id).not.toBe(own!.id);
    expect((await api('POST', '/api/signatures', { ...own, accountId: 'di-un-altro' })).status).toBe(404);
    expect((await api('POST', '/api/signatures', { ...own, name: ' ' })).status).toBe(400);
    expect((await api('DELETE', `/api/signatures/${own!.id}`)).status).toBe(200);
    expect((await api('PUT', `/api/signatures/${own!.id}`, own)).status).toBe(404);
    // Its mailbox goes back to the one for all.
    expect((await prefs()).signatures).toEqual({});
  });
  it('di un altro utente non si vede e non si tocca niente', async () => {
    const [mine] = (await api<Signature[]>('GET', '/api/signatures')).json;
    const before = cookie;
    cookie = await ctx.entra('altro');
    expect((await api<Signature[]>('GET', '/api/signatures')).json).toEqual([]);
    expect((await api('DELETE', `/api/signatures/${mine!.id}`)).status).toBe(404);
    cookie = before;
  });
});
