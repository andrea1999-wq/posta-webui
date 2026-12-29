import { describe, expect, it } from 'vitest';
import { azioni, quota, resta, usato } from '../src/settings/components/UserSettings';

describe('la pagina degli utenti', () => {
  it('ognuno agisce solo su chi sta sotto, mai su se stesso', () => {
    const u = (role: 'owner' | 'manager' | 'user', me = false) => ({ role, me });
    expect(azioni('owner', u('user'))).toEqual(['limits', 'manager', 'owner', 'reset', 'delete']);
    expect(azioni('owner', u('manager'))).toContain('manager');
    expect(azioni('owner', u('owner', true))).toEqual([]);
    expect(azioni('manager', u('user'))).toEqual(['limits', 'reset', 'delete']);
    for (const x of [u('owner'), u('manager'), u('manager', true)]) expect(azioni('manager', x)).toEqual([]);
  });
  it('quanto usa ognuno', () => {
    expect(quota(1, 5)).toBe(20);
    // Lowered below what's already there: full, not beyond.
    expect(quota(9, 5)).toBe(100);
    expect(quota(9, 0)).toBeNull();
    const u = { accounts: 2, sends: 7, cache: 13 * 1024 * 1024 + 300_000 };
    expect([usato(u, 'accounts'), usato(u, 'sends'), usato(u, 'cache')]).toEqual([2, 7, 13.3]);
  });
  it('quanto resta a un invito', () => {
    const i = { createdAt: '2026-12-01T00:00:00Z', expiresAt: '2026-12-08T00:00:00Z' };
    expect(resta(i, Date.parse('2026-12-01T00:00:00Z'))).toBe(1);
    expect(resta(i, Date.parse('2026-12-04T12:00:00Z'))).toBe(0.5);
    expect(resta(i, Date.parse('2027-01-01T00:00:00Z'))).toBe(0);
  });
});
