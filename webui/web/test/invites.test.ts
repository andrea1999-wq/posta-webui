import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { CalendarView, Invite } from '../../shared/types';
import { InviteCard } from '../src/calendar/components/InviteCard';
import { toDo, destination, isIcs, whenInvite } from '../src/calendar/invites';

type EventEntry = Invite['events'][number];
const e = (other: Partial<EventEntry> = {}): EventEntry => ({
  uid: 'a',
  title: 'Visita <b>',
  start: '2026-07-02T09:00:00.000Z',
  end: '2026-07-02T09:30:00.000Z',
  allDay: false,
  location: 'Via Roma 1',
  description: '',
  recurring: false,
  organizer: null,
  guests: [],
  join: null,
  asks: false,
  reply: null,
  answer: '',
  cancelled: false,
  saved: null,
  ...other,
});
const already = (same: boolean) => ({
  calendarId: 'c',
  calendar: 'Casa',
  start: '2026-07-01T09:00:00.000Z',
  end: '2026-07-01T09:30:00.000Z',
  allDay: false,
  same,
});
const inv = (...events: EventEntry[]): Invite => ({ checked: true, events });
const home: CalendarView = { id: 'c', name: 'Casa', color: '#123456', visible: true, writable: true };
const nothing = async () => {};
const draw = (invite: Invite, choice: string | null = null, calendars = [home]) =>
  renderToStaticMarkup(
    createElement(InviteCard, {
      invite,
      search: false,
      calendars,
      choice,
      onAccept: async () => ({ added: 1, updated: 0, removed: 0 }),
      onApp: nothing,
      onAnswer: async () => ({ added: 0, updated: 0, removed: 0 }),
      onRemember: () => {},
    }),
  );

describe('appuntamenti ricevuti per posta', () => {
  it('riconosce gli .ics dal tipo o dal nome', () => {
    expect(
      [
        ['invite.ICS', 'application/octet-stream'],
        ['x', 'text/calendar'],
        ['a.pdf', 'application/pdf'],
      ].map(([filename, mimeType]) => isIcs({ filename: filename!, mimeType: mimeType! })),
    ).toEqual([true, true, false]);
  });
  it('sa che cosa resta da fare', () => {
    expect(
      [
        inv(e()),
        inv(e({ saved: already(true) })),
        inv(e({ saved: already(false) })),
        inv(e({ cancelled: true })),
        inv(e({ cancelled: true, saved: already(false) })),
        inv(e({ saved: already(true) }), e({ uid: 'b' })),
      ].map(toDo),
    ).toEqual(['add', null, 'update', null, 'remove', 'add']);
  });
  it("segue le impostazioni, e se il calendario scelto non c'è più torna a chiedere", () => {
    expect(['', 'app', 'c', 'sparito'].map((inviteTarget) => destination({ inviteTarget }, [home]))).toEqual([
      null,
      'app',
      'c',
      null,
    ]);
    expect(destination(undefined, [home])).toBeNull();
  });
  it('mostra il pulsante giusto', () => {
    expect(draw(inv(e()))).toContain('Aggiungi al calendario');
    expect(draw(inv(e()))).toContain('Visita &lt;b&gt;');
    expect(draw(inv(e()), 'app')).toContain('Apri con un&#x27;altra app');
    expect(draw(inv(e()), null, [])).toContain('Apri con un&#x27;altra app');
    expect(draw(inv(e({ saved: already(false) })), 'app')).toContain('Aggiorna nel calendario');
    expect(draw(inv(e({ saved: already(false) })))).toContain('In Casa è segnato così');
    expect(draw(inv(e({ saved: already(true) })))).toContain('È già in Casa');
    expect(draw(inv(e({ saved: already(true) })))).not.toContain('<button');
    expect(draw(inv(e({ cancelled: true, saved: already(true) })))).toContain('Togli dal calendario');
    expect(draw(inv(e({ cancelled: true })))).not.toContain('<button');
  });
  it('fa rispondere agli inviti, e segna le risposte degli altri', () => {
    const asks = draw(inv(e({ asks: true })));
    for (const x of ['Sì', 'Forse', 'No', 'Aggiungi senza rispondere']) expect(asks).toContain(x);
    expect(asks).not.toContain('aria-pressed="true"');
    expect(draw(inv(e({ asks: true, answer: 'tentative' })))).toMatch(/aria-pressed="true"[^>]*>.*?Forse/);
    const reply = { address: 'b@example.com', name: 'Bruno', state: 'declined' as const };
    expect(draw(inv(e({ reply, saved: already(false) })))).toMatch(/Bruno non ci sarà.*Segna nel calendario/);
    expect(draw(inv(e({ reply })))).not.toContain('<button');
    expect(draw(inv(e({ reply, saved: already(true) })))).not.toContain('<button');
    expect(draw(inv(e({ join: 'https://meet.google.com/abc', location: 'https://meet.google.com/abc' })))).toMatch(
      /Partecipa/,
    );
  });
  it('scrive giorno e ora, anche senza fine o per tutto il giorno', () => {
    expect(whenInvite({ start: '2026-07-02', end: '2026-07-03', allDay: true })).toMatch(
      /2 luglio 2026 · Tutto il giorno/,
    );
    expect(
      whenInvite({ start: '2026-07-02T09:00:00.000Z', end: '2026-07-02T09:00:00.000Z', allDay: false }),
    ).not.toContain('–');
  });
});
