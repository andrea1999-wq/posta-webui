import { describe, expect, it } from 'vitest';
import type { Away, Awaited } from '../../shared/types';
import { HOME_AGAIN, period } from '../src/answers/away';
import { REPLY_FIELDS } from '../src/answers/replies';
import { answerBy, daysName, waitingFor } from '../src/answers/waiting';
import { toAwaited } from '../src/core/routing';
import { lastDays } from '../src/signatures/office';
import { imported } from '../src/transfer/transferText';

describe('answers', () => {
  it('waits from when the message leaves, or not at all', () => {
    expect(answerBy(Date.parse('2026-12-30T10:00:00Z'), 3)).toBe('2027-01-02T10:00:00.000Z');
    expect(answerBy(0, 0)).toBeNull();
    expect([1, 3, 7].map(daysName)).toEqual(['Un giorno', '3 giorni', 'Una settimana']);
    const w = { until: '2027-01-02T10:00:00.000Z', late: false } as Awaited;
    expect(waitingFor(w)).not.toBe(waitingFor({ ...w, late: true }));
    expect([toAwaited('?awaited=1'), toAwaited('?awaited=0'), toAwaited('')]).toEqual([true, false, false]);
  });
  it('says when an automatic answer holds', () => {
    const a: Away = { ...HOME_AGAIN, on: true };
    expect(period(a)).toBe('finché non la spegni');
    expect(period({ ...a, from: '2026-12-24', until: '2027-01-06' })).toMatch(/^dal .+ al .+$/);
    expect(period({ ...a, until: '2027-01-06' })).toMatch(/^fino al /);
  });
  it('offers the details the server knows', () => {
    expect(REPLY_FIELDS.map(([, m]) => m).slice(0, 5)).toEqual([
      '{{destinatario}}',
      '{{oggetto}}',
      '{{oggi}}',
      '{{nome}}',
      '{{ruolo}}',
    ]);
    expect(new Set(REPLY_FIELDS.map(([, m]) => m)).size).toBe(REPLY_FIELDS.length);
  });
  it('shows also the days without clicks', () => {
    expect(lastDays('2026-12-30', 3, [{ day: '2026-12-31', clicks: 4 }])).toEqual([
      { day: '2026-12-30', clicks: 0 },
      { day: '2026-12-31', clicks: 4 },
      { day: '2027-01-01', clicks: 0 },
    ]);
  });
  it('tells what a settings file brought, and which mailboxes are missing', () => {
    const none = {
      signatures: 0,
      rules: 0,
      topics: 0,
      senders: 0,
      replies: 0,
      away: false,
      office: 0,
      preferences: false,
      missing: [],
    };
    expect(imported(none)).toEqual(['Non c’era niente di nuovo da aggiungere.']);
    const r = imported({ ...none, preferences: true, signatures: 2, missing: ['anna@example.com'] });
    expect(r[0]).toBe('Riprese: preferenze, firme 2.');
    expect(r[1]).toContain('anna@example.com');
  });
});
