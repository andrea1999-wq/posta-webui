import { describe, expect, it } from 'vitest';
import { actions, share, leftOver, used } from '../src/settings/components/UserSettings';

describe('la pagina degli utenti', () => {
  it('ognuno agisce solo su chi sta sotto, mai su se stesso', () => {
    const u = (role: 'owner' | 'manager' | 'user', me = false) => ({ role, me });
    expect(actions('owner', u('user'))).toEqual(['limits', 'manager', 'owner', 'reset', 'delete']);
    expect(actions('owner', u('manager'))).toContain('manager');
    expect(actions('owner', u('owner', true))).toEqual([]);
    expect(actions('manager', u('user'))).toEqual(['limits', 'reset', 'delete']);
    for (const x of [u('owner'), u('manager'), u('manager', true)]) expect(actions('manager', x)).toEqual([]);
  });
  it('quanto usa ognuno', () => {
    expect(share(1, 5)).toBe(20);
    // Lowered below what's already there: full, not beyond.
    expect(share(9, 5)).toBe(100);
    expect(share(9, 0)).toBeNull();
    const u = { accounts: 2, sends: 7, cache: 13 * 1024 * 1024 + 300_000 };
    expect([used(u, 'accounts'), used(u, 'sends'), used(u, 'cache')]).toEqual([2, 7, 13.3]);
  });
  it('quanto resta a un invito', () => {
    const i = { createdAt: '2026-12-01T00:00:00Z', expiresAt: '2026-12-08T00:00:00Z' };
    expect(leftOver(i, Date.parse('2026-12-01T00:00:00Z'))).toBe(1);
    expect(leftOver(i, Date.parse('2026-12-04T12:00:00Z'))).toBe(0.5);
    expect(leftOver(i, Date.parse('2027-01-01T00:00:00Z'))).toBe(0);
  });
});
