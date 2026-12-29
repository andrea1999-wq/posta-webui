import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { Me } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';

/** Addresses suggested while writing, read in the background from the mail already there. */
const gm = inject('greenmail');
const EVA = 'eva.rubrica@example.com';
let ctx: Motore;
let cookie = '';
const testa = { 'x-posta': '1', 'content-type': 'application/json' };
const cerca = async (q: string, c = cookie) => JSON.parse((await ctx.inject({ method: 'GET', url: `/api/recipients?q=${encodeURIComponent(q)}`, headers: { cookie: c, 'x-posta': '1' } })).body) as { name: string; address: string }[];

describe('indirizzi suggeriti', () => {
  beforeAll(async () => {
    ctx = new Motore({});
    await ctx.avvia();
    cookie = await ctx.entra('eva');
    const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: EVA, pass: 'x' }, logger: false });
    await c.connect();
    await c.mailboxCreate('Sent');
    const metti = (cartella: string, righe: string) => c.append(cartella, Buffer.from(`${righe}\nSubject: Prova\nDate: ${new Date().toUTCString()}\nContent-Type: text/plain\n\nciao\n`.replaceAll('\n', '\r\n')));
    await metti('INBOX', `From: Marco Rossetti <marco@example.net>\nTo: ${EVA}`);
    await metti('INBOX', `From: Marco Rossetti <marco@example.net>\nTo: ${EVA}`);
    await metti('INBOX', `From: Rossetti Offerte <news@example.net>\nTo: ${EVA}\nList-Id: <offerte.example.net>\nList-Unsubscribe: <https://example.net/via>`);
    await metti('Sent', `From: ${EVA}\nTo: "Rossetti, Anna" <anna@example.net>\nCc: Teo <teo@example.net>`);
    await c.logout();
    const server = (port: number) => ({ host: gm.host, port, tls: 'none', user: EVA, password: 'x' });
    const r = await ctx.inject({ method: 'POST', url: '/api/accounts', headers: { ...testa, cookie }, payload: JSON.stringify({ name: 'Eva', displayName: 'Eva', email: EVA, color: '#3b82f6', imap: server(gm.imapPort), smtp: server(gm.smtpPort), appendSent: true }) });
    expect(r.statusCode).toBe(200);
  });
  afterAll(() => ctx?.close());

  it('arrivano da soli dalla posta ricevuta e inviata, senza newsletter', async () => {
    // The first round starts 15 seconds after the server does.
    await expect.poll(async () => (await cerca('rosset')).length, { timeout: 50_000, interval: 500 }).toBe(2);
    // Whom one writes to comes before who writes, even if they wrote more.
    expect(await cerca('rosset')).toEqual([{ name: 'Rossetti, Anna', address: 'anna@example.net' }, { name: 'Marco Rossetti', address: 'marco@example.net' }]);
    expect((await cerca('teo')).map((x) => x.address)).toEqual(['teo@example.net']);
  }, 60_000);
  it('sono cifrati nel database e solo di chi li ha', async () => {
    const dati = ctx.righe('SELECT data FROM contacts').map((r) => Buffer.from(Object.values(r as object)[0] as Uint8Array).toString('latin1')).join();
    expect(dati.length).toBeGreaterThan(0);
    expect(dati).not.toMatch(/anna|marco|rossetti/i);
    expect(await cerca('rosset', await ctx.entra('ugo'))).toEqual([]);
  });
  it('la domanda sul pixel è spenta di serie e si può accendere', async () => {
    const me = async () => (JSON.parse((await ctx.inject({ method: 'GET', url: '/api/me', headers: { cookie, 'x-posta': '1' } })).body) as Me).preferences;
    const p = await me();
    expect(p.askTracking).toBe(false);
    expect((await ctx.inject({ method: 'PUT', url: '/api/preferences', headers: { ...testa, cookie }, payload: JSON.stringify({ ...p, askTracking: true }) })).statusCode).toBeLessThan(300);
    expect((await me()).askTracking).toBe(true);
    // An app that doesn't know the choice yet doesn't send it: it goes back to not asking.
    const { askTracking: _, ...vecchie } = p;
    await ctx.inject({ method: 'PUT', url: '/api/preferences', headers: { ...testa, cookie }, payload: JSON.stringify(vecchie) });
    expect((await me()).askTracking).toBe(false);
  });
});
