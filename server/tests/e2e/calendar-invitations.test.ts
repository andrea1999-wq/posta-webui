import { ImapFlow } from 'imapflow';
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest';
import type {
  CalendarSource,
  EventProposal,
  Invite,
  ListResponse,
  MessageDetail,
} from '../../../webui/shared/types.js';
import { Engine } from './engine.js';
import { caller, targetOf, ev, PW, RADICALE, startRadicale, TZ } from './radicale.js';

/** Appointments that come and go by mail. */
let ctx: Engine;
let cookie = '';
let job = '';
let rad: Awaited<ReturnType<typeof startRadicale>>;
let api: ReturnType<typeof caller>['api'];
let events: ReturnType<typeof caller>['events'];

describe.skipIf(!RADICALE)('inviti per posta', () => {
  beforeAll(async () => {
    rad = await startRadicale();
    ctx = new Engine();
    await ctx.startUp();
    cookie = await ctx.enter('anna');
    ({ api, events } = caller(ctx, cookie));
    const [source] = (
      await api('POST', '/api/calendar-sources', {
        kind: 'caldav',
        name: 'Casa',
        url: rad.base,
        user: 'anna',
        password: PW,
      })
    ).json as CalendarSource[];
    job = source!.calendars.find((c) => c.name.startsWith('Lavoro'))!.id;
  });
  afterAll(async () => {
    rad?.close();
    await ctx?.close();
  });
  it('un appuntamento arrivato per posta va in calendario, segue gli spostamenti e se ne va se lo annullano', async () => {
    const gm = inject('greenmail');
    const IO = 'inviti@example.com';
    const server = (port: number) => ({ host: gm.host, port, tls: 'none' as const, user: IO, password: 'x' });
    expect(
      (
        await api('POST', '/api/accounts', {
          name: 'i',
          displayName: 'i',
          email: IO,
          color: '#3b82f6',
          imap: server(gm.imapPort),
          smtp: server(gm.smtpPort),
          appendSent: true,
        })
      ).status,
    ).toBe(200);
    const [mailbox] = (await api('GET', '/api/accounts')).json as [{ id: string }];
    const invite = (method: string, day: string, other = '') =>
      `BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:x\r\nMETHOD:${method}\r\nBEGIN:VEVENT\r\nUID:visita/1@example.com\r\nDTSTAMP:20260101T000000Z\r\nSUMMARY:Visita\r\nORGANIZER:mailto:ottico@example.com\r\nATTENDEE:mailto:${IO}\r\nDTSTART:202606${day}T080000Z\r\nDTEND:202606${day}T083000Z\r\n${other}END:VEVENT\r\nEND:VCALENDAR\r\n`;
    const c = new ImapFlow({
      host: gm.host,
      port: gm.imapPort,
      secure: false,
      doSTARTTLS: false,
      auth: { user: IO, pass: 'x' },
      logger: false,
    });
    await c.connect();
    const sendInvite = async (subject: string, ics: string, extra = '') => {
      await c.append(
        'INBOX',
        Buffer.from(
          `From: ottico@example.com\r\nTo: ${IO}\r\nSubject: ${subject}\r\nDate: ${new Date().toUTCString()}\r\nMessage-ID: <${subject}@example.com>\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=X\r\n\r\n--X\r\nContent-Type: multipart/alternative; boundary=Y\r\n\r\n--Y\r\nContent-Type: text/plain\r\n\r\nCiao\r\n--Y\r\nContent-Type: text/calendar; method=REQUEST\r\n\r\n${ics}\r\n--Y--\r\n--X\r\nContent-Type: application/octet-stream; name="invitation.ics"\r\nContent-Disposition: attachment; filename="invitation.ics"\r\n\r\n${ics}\r\n${extra}--X--\r\n`,
        ),
      );
      const m = (
        (await api('GET', `/api/messages?accountId=${mailbox.id}&folder=INBOX&fresh=1`)).json as ListResponse
      ).messages.find((x) => x.subject === subject)!;
      const reference = { accountId: mailbox.id, folder: 'INBOX', uid: m.uid, uidValidity: m.uidValidity };
      const q = new URLSearchParams({ ...reference, uid: String(m.uid) }).toString();
      const d = (await api('GET', `/api/message?${q}`)).json as MessageDetail;
      const a = d.attachments.find((x) => x.filename === 'invitation.ics')!;
      return {
        reference,
        q,
        d,
        read: async (other = '&saved=1') =>
          (await api('GET', `/api/invite?${q}&index=${a.index}&tz=${TZ}${other}`)).json as Invite,
        put: (calendarId: string, who = cookie) =>
          api('POST', '/api/invite', { calendarId, message: { ...reference, index: a.index, tz: TZ } }, who),
      };
    };
    const single = await sendInvite('Conferma', invite('REQUEST', '10'));
    // Also without the attachment, the version among those of the text is there.
    expect(single.d.attachments.some((x) => x.mimeType === 'text/calendar')).toBe(true);
    expect(await single.read('')).toMatchObject({
      checked: false,
      events: [
        {
          title: 'Visita',
          start: '2026-06-10T08:00:00.000Z',
          organizer: 'ottico@example.com',
          cancelled: false,
          saved: null,
        },
      ],
    });
    expect(await single.read()).toMatchObject({ checked: true, events: [{ saved: null }] });
    expect((await single.put('')).status).toBe(404);
    expect((await single.put(job, await ctx.enter('carlo'))).status).toBe(404);
    expect((await single.put(job)).json).toEqual({ added: 1, updated: 0, removed: 0 });
    expect((await events()).events).toMatchObject([
      { title: 'Visita', start: '2026-06-10T08:00:00.000Z', attendees: [], organizer: null },
    ]);
    expect(rad.file()).toHaveLength(1);
    expect(await single.read()).toMatchObject({
      events: [{ saved: { calendarId: job, calendar: 'Lavoro & altro', same: true } }],
    });
    // Pressed twice: it doesn't double.
    expect((await single.put(job)).json).toMatchObject({ added: 0, updated: 1 });
    const two = await sendInvite('Spostato', invite('REQUEST', '12', 'SEQUENCE:1\r\nLOCATION:Via Roma\r\n'));
    expect(await two.read()).toMatchObject({
      events: [{ start: '2026-06-12T08:00:00.000Z', saved: { start: '2026-06-10T08:00:00.000Z', same: false } }],
    });
    expect((await two.put('')).json).toEqual({ added: 0, updated: 1, removed: 0 });
    expect((await events()).events).toMatchObject([{ start: '2026-06-12T08:00:00.000Z', location: 'Via Roma' }]);
    const three = await sendInvite('Annullato', invite('CANCEL', '12', 'SEQUENCE:2\r\n'));
    expect(await three.read()).toMatchObject({ events: [{ cancelled: true, saved: { calendarId: job } }] });
    expect((await three.put('')).json).toEqual({ added: 0, updated: 0, removed: 1 });
    expect(rad.file()).toEqual([]);
    expect((await three.put('')).json).toEqual({ added: 0, updated: 0, removed: 0 });
    await c.logout();
  });
  it('invita, riceve la risposta, avvisa di spostamenti e annullamento', async () => {
    const gm = inject('greenmail');
    const server = (port: number, user: string) => ({ host: gm.host, port, tls: 'none' as const, user, password: 'x' });
    const who = { me: 'ospita@example.com', her: 'invitata@example.com' };
    const herCookie = await ctx.enter('carlo');
    for (const [email, c] of [
      [who.me, cookie],
      [who.her, herCookie],
    ] as const)
      expect(
        (
          await api(
            'POST',
            '/api/accounts',
            {
              name: email,
              displayName: '',
              email,
              color: '#3b82f6',
              imap: server(gm.imapPort, email),
              smtp: server(gm.smtpPort, email),
              appendSent: false,
            },
            c,
          )
        ).status,
      ).toBe(200);
    const mailbox = async (email: string, c: string) =>
      ((await api('GET', '/api/accounts', undefined, c)).json as { id: string; email: string }[]).find(
        (x) => x.email === email,
      )!.id;
    const [mine, hers] = [await mailbox(who.me, cookie), await mailbox(who.her, herCookie)];
    const arrives = async (id: string, c: string, subject: string) => {
      for (let i = 0; i < 60; i++) {
        const m = (
          (await api('GET', `/api/messages?accountId=${id}&folder=INBOX&fresh=1`, undefined, c)).json as ListResponse
        ).messages?.find((x) => x.subject === subject);
        if (m) {
          const reference = { accountId: id, folder: 'INBOX', uid: m.uid, uidValidity: m.uidValidity };
          const q = new URLSearchParams({ ...reference, uid: String(m.uid) }).toString();
          const d = (await api('GET', `/api/message?${q}`, undefined, c)).json as MessageDetail;
          const a = d.attachments.find((x) => x.mimeType === 'text/calendar')!;
          return {
            d,
            message: { ...reference, index: a.index, tz: TZ },
            invite: (
              (await api('GET', `/api/invite?${q}&index=${a.index}&tz=${TZ}&saved=1`, undefined, c)).json as Invite
            ).events[0]!,
          };
        }
        await new Promise((r) => setTimeout(r, 250));
      }
      throw new Error(`non arrivato: ${subject}`);
    };
    const data = (other = {}) =>
      ev('Riunione', '2026-06-18T07:00:00Z', '2026-06-18T08:00:00Z', {
        location: 'https://meet.google.com/abc-defg-hij',
        from: mine,
        guests: [who.her],
        reminders: [10],
        ...other,
      });
    expect(
      (await api('POST', '/api/events', { calendarId: job, event: data({ guests: ['non un indirizzo'] }) })).status,
    ).toBe(400);
    expect((await api('POST', '/api/events', { calendarId: job, event: data() })).status).toBe(200);
    const own = async () => (await events()).events.find((e) => e.title.startsWith('Riunione'));
    expect(await own()).toMatchObject({
      reminders: [10],
      join: 'https://meet.google.com/abc-defg-hij',
      guests: [{ address: who.her, state: 'waiting' }],
    });
    const a = await arrives(hers, herCookie, 'Invito: Riunione');
    expect(a.invite).toMatchObject({
      asks: true,
      reply: null,
      answer: '',
      cancelled: false,
      organizer: who.me,
      saved: null,
    });
    expect(a.d.html).toContain('Riunione');
    // Answered without a calendar of one's own: the answer leaves anyway, and it's remembered.
    expect(
      (await api('POST', '/api/invite/answer', { message: a.message, answer: 'boh', calendarId: null }, herCookie))
        .status,
    ).toBe(400);
    expect(
      (await api('POST', '/api/invite/answer', { message: a.message, answer: 'accepted', calendarId: null }, herCookie))
        .status,
    ).toBe(200);
    expect((await arrives(hers, herCookie, 'Invito: Riunione')).invite.answer).toBe('accepted');
    const r = await arrives(mine, cookie, 'Accettato: Riunione');
    expect(r.invite).toMatchObject({
      asks: false,
      reply: { address: who.her, state: 'accepted' },
      saved: { calendarId: job, same: false },
    });
    expect((await api('POST', '/api/invite', { calendarId: '', message: r.message })).json).toEqual({
      added: 0,
      updated: 1,
      removed: 0,
    });
    let e = (await own())!;
    expect(e.guests).toMatchObject([{ address: who.her, state: 'accepted' }]);
    // Only the notice changes: nobody is written to. Then it moves, and they're told; then it's removed.
    expect((await api('PUT', '/api/events', { target: targetOf(e), event: data({ reminders: [30] }) })).status).toBe(
      200,
    );
    e = (await own())!;
    expect(e).toMatchObject({ reminders: [30], guests: [{ state: 'accepted' }] });
    expect(
      (
        await api('PUT', '/api/events', {
          target: targetOf(e),
          event: data({ title: 'Riunione lunga', end: '2026-06-18T10:00:00Z' }),
        })
      ).status,
    ).toBe(200);
    expect((await arrives(hers, herCookie, 'Aggiornato: Riunione lunga')).invite).toMatchObject({
      end: '2026-06-18T10:00:00.000Z',
    });
    expect(
      (
        (await api('GET', `/api/messages?accountId=${hers}&folder=INBOX&fresh=1`, undefined, herCookie))
          .json as ListResponse
      ).messages.filter((m) => m.subject.startsWith('Aggiornato')),
    ).toHaveLength(1);
    expect((await api('POST', '/api/events/delete', { target: targetOf((await own())!), tz: TZ })).status).toBe(200);
    expect((await arrives(hers, herCookie, 'Annullato: Riunione lunga')).invite).toMatchObject({
      cancelled: true,
      asks: false,
    });
    expect(rad.file()).toEqual([]);
  });
  it('un file .ics aperto dal dispositivo va in calendario senza passare dalla posta', async () => {
    const file = (time: string) =>
      `\ufeffBEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:x\r\nMETHOD:REQUEST\r\nBEGIN:VEVENT\r\nUID:concerto@example.com\r\nDTSTAMP:20260101T000000Z\r\nSUMMARY:Concerto\r\nORGANIZER:mailto:teatro@example.com\r\nATTENDEE:mailto:altri@example.com\r\nDTSTART:20260620T${time}Z\r\nDTEND:20260620T210000Z\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n`;
    const read = async (content: string, who = cookie) =>
      api('POST', '/api/invite/file', { content, tz: TZ, saved: true }, who);
    const put = (content: string, calendarId: string, who = cookie) =>
      api('POST', '/api/invite/file/keep', { content, tz: TZ, calendarId }, who);
    // Nobody to answer: the file doesn't say for which mailbox it is.
    expect((await read(file('190000'))).json).toMatchObject({
      checked: true,
      events: [{ title: 'Concerto', start: '2026-06-20T19:00:00.000Z', asks: false, saved: null }],
    });
    expect((await put(file('190000'), job, await ctx.enter('carlo'))).status).toBe(404);
    expect((await put(file('190000'), job)).json).toEqual({ added: 1, updated: 0, removed: 0 });
    // The same file with another time: it's updated where it is.
    expect((await read(file('193000'))).json).toMatchObject({ events: [{ saved: { calendarId: job, same: false } }] });
    expect((await put(file('193000'), '')).json).toEqual({ added: 0, updated: 1, removed: 0 });
    expect((await put(file('193000').replace('METHOD:REQUEST', 'METHOD:CANCEL'), '')).json).toMatchObject({
      removed: 1,
    });
    expect((await read('Ciao')).status).toBe(400);
    expect((await api('POST', '/api/invite/file', { content: file('190000') }, '')).status).toBe(401);
  });
  it('ne propone uno dal testo di una mail', async () => {
    const id = ((await api('GET', '/api/accounts')).json as { id: string; email: string }[]).find(
      (x) => x.email === 'inviti@example.com',
    )!.id;
    const gm = inject('greenmail');
    const c = new ImapFlow({
      host: gm.host,
      port: gm.imapPort,
      secure: false,
      doSTARTTLS: false,
      auth: { user: 'inviti@example.com', pass: 'x' },
      logger: false,
    });
    await c.connect();
    await c.append(
      'INBOX',
      Buffer.from(
        'From: a@example.com\r\nSubject: Re: Visita di controllo\r\nDate: Mon, 01 Jun 2026 08:00:00 +0000\r\nMIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nLa aspettiamo gioved=C3=AC 11 giugno alle 9:30.\r\nLuogo: Via Roma 1\r\n'.replace(
          '=C3=AC',
          'ì',
        ),
      ),
    );
    await c.logout();
    const m = (
      (await api('GET', `/api/messages?accountId=${id}&folder=INBOX&fresh=1`)).json as ListResponse
    ).messages.find((x) => x.subject === 'Re: Visita di controllo')!;
    const p = (
      await api(
        'GET',
        `/api/message/event?${new URLSearchParams({ accountId: id, folder: 'INBOX', uid: String(m.uid), uidValidity: m.uidValidity, tz: TZ })}`,
      )
    ).json as EventProposal;
    expect(p).toMatchObject({
      title: 'Visita di controllo',
      start: '2026-06-11T07:30:00.000Z',
      end: '2026-06-11T08:30:00.000Z',
      allDay: false,
      location: 'Via Roma 1',
    });
  });
});
