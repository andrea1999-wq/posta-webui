import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import type { CalendarView, Invite } from '../../shared/types';
import { daFare, destinazione, InviteCard, isIcs, quandoInvito } from '../src/components/Invite';

type Voce = Invite['events'][number];
const e = (altro: Partial<Voce> = {}): Voce => ({ uid: 'a', title: 'Visita <b>', start: '2026-07-02T09:00:00.000Z', end: '2026-07-02T09:30:00.000Z', allDay: false, location: 'Via Roma 1', description: '', recurring: false, organizer: null, cancelled: false, saved: null, ...altro });
const gia = (same: boolean) => ({ calendarId: 'c', calendar: 'Casa', start: '2026-07-01T09:00:00.000Z', end: '2026-07-01T09:30:00.000Z', allDay: false, same });
const inv = (...events: Voce[]): Invite => ({ checked: true, events });
const casa: CalendarView = { id: 'c', name: 'Casa', color: '#123456', visible: true, writable: true };
const niente = async () => {};
const disegna = (invito: Invite, scelta: string | null = null, calendari = [casa]) =>
  renderToStaticMarkup(createElement(InviteCard, { invito, cerca: false, calendari, scelta, onAccetta: async () => ({ added: 1, updated: 0, removed: 0 }), onApp: niente, onRicorda: () => {} }));

describe('appuntamenti ricevuti per posta', () => {
  it('riconosce gli .ics dal tipo o dal nome', () => {
    expect([['invite.ICS', 'application/octet-stream'], ['x', 'text/calendar'], ['a.pdf', 'application/pdf']].map(([filename, mimeType]) => isIcs({ filename: filename!, mimeType: mimeType! }))).toEqual([true, true, false]);
  });
  it('sa che cosa resta da fare', () => {
    expect([inv(e()), inv(e({ saved: gia(true) })), inv(e({ saved: gia(false) })), inv(e({ cancelled: true })), inv(e({ cancelled: true, saved: gia(false) })), inv(e({ saved: gia(true) }), e({ uid: 'b' }))].map(daFare)).toEqual(['add', null, 'update', null, 'remove', 'add']);
  });
  it('segue le impostazioni, e se il calendario scelto non c\'è più torna a chiedere', () => {
    expect(['', 'app', 'c', 'sparito'].map((inviteTarget) => destinazione({ inviteTarget }, [casa]))).toEqual([null, 'app', 'c', null]);
    expect(destinazione(undefined, [casa])).toBeNull();
  });
  it('mostra il pulsante giusto', () => {
    expect(disegna(inv(e()))).toContain('Aggiungi al calendario');
    expect(disegna(inv(e()))).toContain('Visita &lt;b&gt;');
    expect(disegna(inv(e()), 'app')).toContain('Apri con un&#x27;altra app');
    expect(disegna(inv(e()), null, [])).toContain('Apri con un&#x27;altra app');
    expect(disegna(inv(e({ saved: gia(false) })), 'app')).toContain('Aggiorna nel calendario');
    expect(disegna(inv(e({ saved: gia(false) })))).toContain('In Casa è segnato così');
    expect(disegna(inv(e({ saved: gia(true) })))).toContain('È già in Casa');
    expect(disegna(inv(e({ saved: gia(true) })))).not.toContain('<button');
    expect(disegna(inv(e({ cancelled: true, saved: gia(true) })))).toContain('Togli dal calendario');
    expect(disegna(inv(e({ cancelled: true })))).not.toContain('<button');
  });
  it('scrive giorno e ora, anche senza fine o per tutto il giorno', () => {
    expect(quandoInvito({ start: '2026-07-02', end: '2026-07-03', allDay: true })).toMatch(/2 luglio 2026 · Tutto il giorno/);
    expect(quandoInvito({ start: '2026-07-02T09:00:00.000Z', end: '2026-07-02T09:00:00.000Z', allDay: false })).not.toContain('–');
  });
});
