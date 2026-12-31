import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { Me } from '../../../webui/shared/types.js';
import { Engine } from './engine.js';

/** Addresses suggested while writing, read in the background from the mail already there. */
const gm = inject('greenmail');
const EVA = 'eva.rubrica@example.com';
let ctx: Engine;
let cookie = '';
const head = { 'x-posta': '1', 'content-type': 'application/json' };
const search = async (q: string, c = cookie) =>
  JSON.parse(
    (
      await ctx.inject({
        method: 'GET',
        url: `/api/recipients?q=${encodeURIComponent(q)}`,
        headers: { cookie: c, 'x-posta': '1' },
      })
    ).body,
  ) as { name: string; address: string }[];

describe('indirizzi suggeriti', () => {
  beforeAll(async () => {
    ctx = new Engine({});
    await ctx.startUp();
    cookie = await ctx.enter('eva');
    const c = new ImapFlow({
      host: gm.host,
      port: gm.imapPort,
      secure: false,
      doSTARTTLS: false,
      auth: { user: EVA, pass: 'x' },
      logger: false,
    });
    await c.connect();
    await c.mailboxCreate('Sent');
    const put = (folder: string, rows: string) =>
      c.append(
        folder,
        Buffer.from(
          `${rows}\nSubject: Prova\nDate: ${new Date().toUTCString()}\nContent-Type: text/plain\n\nciao\n`.replaceAll(
            '\n',
            '\r\n',
          ),
        ),
      );
    await put('INBOX', `From: Marco Rossetti <marco@example.net>\nTo: ${EVA}`);
    await put('INBOX', `From: Marco Rossetti <marco@example.net>\nTo: ${EVA}`);
    await put(
      'INBOX',
      `From: Rossetti Offerte <news@example.net>\nTo: ${EVA}\nList-Id: <offerte.example.net>\nList-Unsubscribe: <https://example.net/via>`,
    );
    await put('Sent', `From: ${EVA}\nTo: "Rossetti, Anna" <anna@example.net>\nCc: Teo <teo@example.net>`);
    await c.logout();
    const server = (port: number) => ({ host: gm.host, port, tls: 'none', user: EVA, password: 'x' });
    const r = await ctx.inject({
      method: 'POST',
      url: '/api/accounts',
      headers: { ...head, cookie },
      payload: JSON.stringify({
        name: 'Eva',
        displayName: 'Eva',
        email: EVA,
        color: '#3b82f6',
        imap: server(gm.imapPort),
        smtp: server(gm.smtpPort),
        appendSent: true,
      }),
    });
    expect(r.statusCode).toBe(200);
  });
  afterAll(() => ctx?.close());

  it('arrivano da soli dalla posta ricevuta e inviata, senza newsletter', async () => {
    // The first round starts 15 seconds after the server does.
    await expect.poll(async () => (await search('rosset')).length, { timeout: 50_000, interval: 500 }).toBe(2);
    // Whom one writes to comes before who writes, even if they wrote more.
    expect(await search('rosset')).toEqual([
      { name: 'Rossetti, Anna', address: 'anna@example.net' },
      { name: 'Marco Rossetti', address: 'marco@example.net' },
    ]);
    expect((await search('teo')).map((x) => x.address)).toEqual(['teo@example.net']);
  }, 60_000);
  it('sono cifrati nel database e solo di chi li ha', async () => {
    const data = ctx
      .rows('SELECT data FROM contacts')
      .map((r) => Buffer.from(Object.values(r as object)[0] as Uint8Array).toString('latin1'))
      .join();
    expect(data.length).toBeGreaterThan(0);
    expect(data).not.toMatch(/anna|marco|rossetti/i);
    expect(await search('rosset', await ctx.enter('ugo'))).toEqual([]);
  });
  it('la domanda sul pixel è spenta di serie e si può accendere', async () => {
    const me = async () =>
      (
        JSON.parse(
          (await ctx.inject({ method: 'GET', url: '/api/me', headers: { cookie, 'x-posta': '1' } })).body,
        ) as Me
      ).preferences;
    const p = await me();
    expect(p.askTracking).toBe(false);
    expect(
      (
        await ctx.inject({
          method: 'PUT',
          url: '/api/preferences',
          headers: { ...head, cookie },
          payload: JSON.stringify({ ...p, askTracking: true }),
        })
      ).statusCode,
    ).toBeLessThan(300);
    expect((await me()).askTracking).toBe(true);
    // An app that doesn't know the choice yet doesn't send it: it goes back to not asking.
    const { askTracking: _, ...older } = p;
    await ctx.inject({
      method: 'PUT',
      url: '/api/preferences',
      headers: { ...head, cookie },
      payload: JSON.stringify(older),
    });
    expect((await me()).askTracking).toBe(false);
  });
});
