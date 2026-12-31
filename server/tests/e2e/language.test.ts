import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { AccountView } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';

/** Errors, pages and alerts in the reader's language. */
const gm = inject('greenmail');
let ctx: Engine;
let cookie = '';
let account: AccountView;

const api = async (method: string, url: string, body?: unknown, headers: Record<string, string> = {}) => {
  const r = await ctx.inject({
    method,
    url,
    headers: {
      cookie,
      'x-posta': '1',
      ...(body !== undefined ? { 'content-type': 'application/json' } : {}),
      ...headers,
    },
    payload: body === undefined ? undefined : JSON.stringify(body),
  });
  return { status: r.statusCode, json: JSON.parse(r.body) };
};
const language = () => ctx.rows('SELECT lingua FROM users')[0]!.lingua;

beforeAll(async () => {
  ctx = new Engine();
  await ctx.startUp();
  cookie = await ctx.enter('lia');
  const server = (port: number) => ({ host: gm.host, port, tls: 'none', user: 'lia@example.com', password: 'x' });
  const r = await api('POST', '/api/accounts', {
    name: 'Lia',
    displayName: 'Lia',
    email: 'lia@example.com',
    color: '#123456',
    imap: server(gm.imapPort),
    smtp: server(gm.smtpPort),
    appendSent: true,
  });
  expect(r.status).toBe(200);
  account = r.json;
});
afterAll(() => ctx?.close());

describe('lingua', () => {
  it('gli errori seguono interfaccia, scelta e browser, in quest’ordine', async () => {
    const error = async (h: Record<string, string>) =>
      (await api('PUT', '/api/preferences', { theme: 'viola' }, h)).json.error;
    expect(await error({})).toBe('Preferenze non valide');
    expect(await error({ 'accept-language': 'fr-FR,de;q=0.8' })).toBe('Ungültige Einstellungen');
    expect(await error({ 'accept-language': 'de', cookie: `${cookie}; posta_lingua=it` })).toBe(
      'Preferenze non valide',
    );
    expect(await error({ 'x-lingua': 'en', cookie: `${cookie}; posta_lingua=it` })).toBe('Invalid preferences');
  });
  it('la preferenza accetta solo lingue che ci sono', async () => {
    const p = (await api('GET', '/api/me')).json.preferences;
    expect(p.language).toBeNull();
    expect((await api('PUT', '/api/preferences', { ...p, language: 'de' })).json.language).toBe('de');
    expect((await api('PUT', '/api/preferences', { ...p, language: 'fr' })).status).toBe(400);
    expect(p.accent).toBe('blue');
    expect((await api('PUT', '/api/preferences', { ...p, accent: 'red' })).json.accent).toBe('red');
    expect((await api('PUT', '/api/preferences', { ...p, accent: 'x"}' })).status).toBe(400);
    expect((await api('PUT', '/api/preferences', { ...p, language: null })).json.language).toBeNull();
  });
  it('gli avvisi parlano la lingua dell’ultimo dispositivo che ha aperto Posta', async () => {
    expect(language()).toBe('it');
    await api('GET', '/api/me', undefined, { 'x-lingua': 'xx' });
    expect(language()).toBe('it');
    await api('GET', '/api/me', undefined, { 'x-lingua': 'de' });
    expect(language()).toBe('de');
    // A request that doesn't state the language (a program, an alert) doesn't change it.
    await api('GET', '/api/me');
    expect(language()).toBe('de');
  });
  it('un invio programmato che fallisce lo spiega nella lingua dell’utente', async () => {
    await ctx.stop();
    ctx.write("UPDATE accounts SET smtp = json_set(smtp, '$.port', 1)");
    await ctx.startUp();
    const f = new FormData();
    f.append(
      'payload',
      JSON.stringify({
        accountId: account.id,
        to: 'x@example.com',
        cc: '',
        bcc: '',
        subject: 'prova',
        html: '<p>ciao</p>',
        inReplyTo: null,
        references: [],
        forwardFrom: null,
        replaceDraft: null,
        answering: null,
        sendAt: new Date(Date.now() + 1500).toISOString(),
      }),
    );
    const r = await fetch(`${ctx.base.replace('localhost', '127.0.0.1')}/api/send`, {
      method: 'POST',
      headers: { cookie, 'x-posta': '1' },
      body: f,
    });
    expect(r.status).toBe(200);
    await expect
      .poll(async () => (await api('GET', '/api/outbox')).json[0]?.error ?? '', { timeout: 20_000 })
      .toContain('keine Verbindung möglich');
  });
  it('le pagine pubbliche', async () => {
    for (const [l, t] of [
      ['it', 'Che cosa conserva'],
      ['en-US,en', 'What it stores'],
      ['de-CH', 'Was gespeichert wird'],
    ] as const) {
      const r = await ctx.inject({ method: 'GET', url: '/privacy', headers: { 'accept-language': l } });
      expect(r.body).toContain(t);
      expect(r.body).toContain('Limited Use');
      expect(r.body).toContain(`<html lang="${l.slice(0, 2)}">`);
      expect(r.headers.vary).toContain('accept-language');
    }
  });
});
