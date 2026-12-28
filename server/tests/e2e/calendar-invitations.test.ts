import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type { CalendarSource, EventProposal, Invite, ListResponse, MessageDetail } from '../../../webui/shared/types.js';
import { Motore } from './engine.js';
import { caller, di, ev, PW, RADICALE, startRadicale, TZ } from './radicale.js';

/** Appointments that come and go by mail. */
let ctx: Motore;
let cookie = '';
let lavoro = '';
let rad: Awaited<ReturnType<typeof startRadicale>>;
let api: ReturnType<typeof caller>['api'];
let eventi: ReturnType<typeof caller>['eventi'];

describe.skipIf(!RADICALE)('inviti per posta', () => {
  beforeAll(async () => {
    rad = await startRadicale();
    ctx = new Motore();
    await ctx.avvia();
    cookie = await ctx.entra('anna');
    ({ api, eventi } = caller(ctx, cookie));
    const [fonte] = (await api('POST', '/api/calendar-sources', { kind: 'caldav', name: 'Casa', url: rad.base, user: 'anna', password: PW })).json as CalendarSource[];
    lavoro = fonte!.calendars.find((c) => c.name.startsWith('Lavoro'))!.id;
  });
  afterAll(async () => {
    rad?.close();
    await ctx?.close();
  });
  it('un appuntamento arrivato per posta va in calendario, segue gli spostamenti e se ne va se lo annullano', async () => {
    const gm = inject('greenmail')[Number(process.env.VITEST_POOL_ID) - 1]!;
    const IO = 'inviti@example.com';
    const server = (port: number) => ({ host: gm.host, port, tls: 'none' as const, user: IO, password: 'x' });
    expect((await api('POST', '/api/accounts', { name: 'i', displayName: 'i', email: IO, color: '#3b82f6', imap: server(gm.imapPort), smtp: server(gm.smtpPort), appendSent: true })).status).toBe(200);
    const [casella] = (await api('GET', '/api/accounts')).json as [{ id: string }];
    const invito = (metodo: string, giorno: string, altro = '') => `BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:x\r\nMETHOD:${metodo}\r\nBEGIN:VEVENT\r\nUID:visita/1@example.com\r\nDTSTAMP:20260101T000000Z\r\nSUMMARY:Visita\r\nORGANIZER:mailto:ottico@example.com\r\nATTENDEE:mailto:${IO}\r\nDTSTART:202606${giorno}T080000Z\r\nDTEND:202606${giorno}T083000Z\r\n${altro}END:VEVENT\r\nEND:VCALENDAR\r\n`;
    const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: IO, pass: 'x' }, logger: false });
    await c.connect();
    const manda = async (oggetto: string, ics: string, extra = '') => {
      await c.append('INBOX', Buffer.from(`From: ottico@example.com\r\nTo: ${IO}\r\nSubject: ${oggetto}\r\nDate: ${new Date().toUTCString()}\r\nMessage-ID: <${oggetto}@example.com>\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=X\r\n\r\n--X\r\nContent-Type: multipart/alternative; boundary=Y\r\n\r\n--Y\r\nContent-Type: text/plain\r\n\r\nCiao\r\n--Y\r\nContent-Type: text/calendar; method=REQUEST\r\n\r\n${ics}\r\n--Y--\r\n--X\r\nContent-Type: application/octet-stream; name="invitation.ics"\r\nContent-Disposition: attachment; filename="invitation.ics"\r\n\r\n${ics}\r\n${extra}--X--\r\n`));
      const m = ((await api('GET', `/api/messages?accountId=${casella.id}&folder=INBOX&fresh=1`)).json as ListResponse).messages.find((x) => x.subject === oggetto)!;
      const rif = { accountId: casella.id, folder: 'INBOX', uid: m.uid, uidValidity: m.uidValidity };
      const q = new URLSearchParams({ ...rif, uid: String(m.uid) }).toString();
      const d = (await api('GET', `/api/message?${q}`)).json as MessageDetail;
      const a = d.attachments.find((x) => x.filename === 'invitation.ics')!;
      return { rif, q, d, leggi: async (altro = '&saved=1') => (await api('GET', `/api/invite?${q}&index=${a.index}&tz=${TZ}${altro}`)).json as Invite, metti: (calendarId: string, chi = cookie) => api('POST', '/api/invite', { calendarId, message: { ...rif, index: a.index, tz: TZ } }, chi) };
    };
    const uno = await manda('Conferma', invito('REQUEST', '10'));
    // Also without the attachment, the version among those of the text is there.
    expect(uno.d.attachments.some((x) => x.mimeType === 'text/calendar')).toBe(true);
    expect(await uno.leggi('')).toMatchObject({ checked: false, events: [{ title: 'Visita', start: '2026-06-10T08:00:00.000Z', organizer: 'ottico@example.com', cancelled: false, saved: null }] });
    expect(await uno.leggi()).toMatchObject({ checked: true, events: [{ saved: null }] });
    expect((await uno.metti('')).status).toBe(404);
    expect((await uno.metti(lavoro, await ctx.entra('carlo'))).status).toBe(404);
    expect((await uno.metti(lavoro)).json).toEqual({ added: 1, updated: 0, removed: 0 });
    expect((await eventi()).events).toMatchObject([{ title: 'Visita', start: '2026-06-10T08:00:00.000Z', attendees: [], organizer: null }]);
    expect(rad.file()).toHaveLength(1);
    expect(await uno.leggi()).toMatchObject({ events: [{ saved: { calendarId: lavoro, calendar: 'Lavoro & altro', same: true } }] });
    // Pressed twice: it doesn't double.
    expect((await uno.metti(lavoro)).json).toMatchObject({ added: 0, updated: 1 });
    const due = await manda('Spostato', invito('REQUEST', '12', 'SEQUENCE:1\r\nLOCATION:Via Roma\r\n'));
    expect(await due.leggi()).toMatchObject({ events: [{ start: '2026-06-12T08:00:00.000Z', saved: { start: '2026-06-10T08:00:00.000Z', same: false } }] });
    expect((await due.metti('')).json).toEqual({ added: 0, updated: 1, removed: 0 });
    expect((await eventi()).events).toMatchObject([{ start: '2026-06-12T08:00:00.000Z', location: 'Via Roma' }]);
    const tre = await manda('Annullato', invito('CANCEL', '12', 'SEQUENCE:2\r\n'));
    expect(await tre.leggi()).toMatchObject({ events: [{ cancelled: true, saved: { calendarId: lavoro } }] });
    expect((await tre.metti('')).json).toEqual({ added: 0, updated: 0, removed: 1 });
    expect(rad.file()).toEqual([]);
    expect((await tre.metti('')).json).toEqual({ added: 0, updated: 0, removed: 0 });
    await c.logout();
  });
  it('invita, riceve la risposta, avvisa di spostamenti e annullamento', async () => {
    const gm = inject('greenmail')[Number(process.env.VITEST_POOL_ID) - 1]!;
    const server = (port: number, user: string) => ({ host: gm.host, port, tls: 'none' as const, user, password: 'x' });
    const chi = { io: 'ospita@example.com', lei: 'invitata@example.com' };
    const altra = await ctx.entra('carlo');
    for (const [email, c] of [[chi.io, cookie], [chi.lei, altra]] as const) expect((await api('POST', '/api/accounts', { name: email, displayName: '', email, color: '#3b82f6', imap: server(gm.imapPort, email), smtp: server(gm.smtpPort, email), appendSent: false }, c)).status).toBe(200);
    const casella = async (email: string, c: string) => ((await api('GET', '/api/accounts', undefined, c)).json as { id: string; email: string }[]).find((x) => x.email === email)!.id;
    const [mia, sua] = [await casella(chi.io, cookie), await casella(chi.lei, altra)];
    const arriva = async (id: string, c: string, oggetto: string) => {
      for (let i = 0; i < 60; i++) {
        const m = ((await api('GET', `/api/messages?accountId=${id}&folder=INBOX&fresh=1`, undefined, c)).json as ListResponse).messages?.find((x) => x.subject === oggetto);
        if (m) {
          const rif = { accountId: id, folder: 'INBOX', uid: m.uid, uidValidity: m.uidValidity };
          const q = new URLSearchParams({ ...rif, uid: String(m.uid) }).toString();
          const d = (await api('GET', `/api/message?${q}`, undefined, c)).json as MessageDetail;
          const a = d.attachments.find((x) => x.mimeType === 'text/calendar')!;
          return { d, message: { ...rif, index: a.index, tz: TZ }, invito: ((await api('GET', `/api/invite?${q}&index=${a.index}&tz=${TZ}&saved=1`, undefined, c)).json as Invite).events[0]! };
        }
        await new Promise((r) => setTimeout(r, 250));
      }
      throw new Error(`non arrivato: ${oggetto}`);
    };
    const dati = (altro = {}) => ev('Riunione', '2026-06-18T07:00:00Z', '2026-06-18T08:00:00Z', { location: 'https://meet.google.com/abc-defg-hij', from: mia, guests: [chi.lei], reminders: [10], ...altro });
    expect((await api('POST', '/api/events', { calendarId: lavoro, event: dati({ guests: ['non un indirizzo'] }) })).status).toBe(400);
    expect((await api('POST', '/api/events', { calendarId: lavoro, event: dati() })).status).toBe(200);
    const mio = async () => (await eventi()).events.find((e) => e.title.startsWith('Riunione'));
    expect(await mio()).toMatchObject({ reminders: [10], join: 'https://meet.google.com/abc-defg-hij', guests: [{ address: chi.lei, state: 'waiting' }] });
    const a = await arriva(sua, altra, 'Invito: Riunione');
    expect(a.invito).toMatchObject({ asks: true, reply: null, answer: '', cancelled: false, organizer: chi.io, saved: null });
    expect(a.d.html).toContain('Riunione');
    // Answered without a calendar of one's own: the answer leaves anyway, and it's remembered.
    expect((await api('POST', '/api/invite/answer', { message: a.message, answer: 'boh', calendarId: null }, altra)).status).toBe(400);
    expect((await api('POST', '/api/invite/answer', { message: a.message, answer: 'accepted', calendarId: null }, altra)).status).toBe(200);
    expect((await arriva(sua, altra, 'Invito: Riunione')).invito.answer).toBe('accepted');
    const r = await arriva(mia, cookie, 'Accettato: Riunione');
    expect(r.invito).toMatchObject({ asks: false, reply: { address: chi.lei, state: 'accepted' }, saved: { calendarId: lavoro, same: false } });
    expect((await api('POST', '/api/invite', { calendarId: '', message: r.message })).json).toEqual({ added: 0, updated: 1, removed: 0 });
    let e = (await mio())!;
    expect(e.guests).toMatchObject([{ address: chi.lei, state: 'accepted' }]);
    // Only the notice changes: nobody is written to. Then it moves, and they're told; then it's removed.
    expect((await api('PUT', '/api/events', { target: di(e), event: dati({ reminders: [30] }) })).status).toBe(200);
    e = (await mio())!;
    expect(e).toMatchObject({ reminders: [30], guests: [{ state: 'accepted' }] });
    expect((await api('PUT', '/api/events', { target: di(e), event: dati({ title: 'Riunione lunga', end: '2026-06-18T10:00:00Z' }) })).status).toBe(200);
    expect((await arriva(sua, altra, 'Aggiornato: Riunione lunga')).invito).toMatchObject({ end: '2026-06-18T10:00:00.000Z' });
    expect(((await api('GET', `/api/messages?accountId=${sua}&folder=INBOX&fresh=1`, undefined, altra)).json as ListResponse).messages.filter((m) => m.subject.startsWith('Aggiornato'))).toHaveLength(1);
    expect((await api('POST', '/api/events/delete', { target: di((await mio())!), tz: TZ })).status).toBe(200);
    expect((await arriva(sua, altra, 'Annullato: Riunione lunga')).invito).toMatchObject({ cancelled: true, asks: false });
    expect(rad.file()).toEqual([]);
  });  it('ne propone uno dal testo di una mail', async () => {
    const id = ((await api('GET', '/api/accounts')).json as { id: string; email: string }[]).find((x) => x.email === 'inviti@example.com')!.id;
    const gm = inject('greenmail')[Number(process.env.VITEST_POOL_ID) - 1]!;
    const c = new ImapFlow({ host: gm.host, port: gm.imapPort, secure: false, doSTARTTLS: false, auth: { user: 'inviti@example.com', pass: 'x' }, logger: false });
    await c.connect();
    await c.append('INBOX', Buffer.from('From: a@example.com\r\nSubject: Re: Visita di controllo\r\nDate: Mon, 01 Jun 2026 08:00:00 +0000\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nLa aspettiamo gioved=C3=AC 11 giugno alle 9:30.\r\nLuogo: Via Roma 1\r\n'.replace('=C3=AC', 'ì')));
    await c.logout();
    const m = ((await api('GET', `/api/messages?accountId=${id}&folder=INBOX&fresh=1`)).json as ListResponse).messages.find((x) => x.subject === 'Re: Visita di controllo')!;
    const p = (await api('GET', `/api/message/event?${new URLSearchParams({ accountId: id, folder: 'INBOX', uid: String(m.uid), uidValidity: m.uidValidity, tz: TZ })}`)).json as EventProposal;
    expect(p).toMatchObject({ title: 'Visita di controllo', start: '2026-06-11T07:30:00.000Z', end: '2026-06-11T08:30:00.000Z', allDay: false, location: 'Via Roma 1' });
  });});
