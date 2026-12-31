import { beforeEach, describe, expect, it, vi } from 'vitest';

const confirm = vi.fn(async (..._: unknown[]) => false);
vi.mock('../src/core/dialogs', async (real) => ({ ...(await real<object>()), confirm }));
const { askIfBlocked } = await import('../src/reading/components/MessageCheck');

describe('allegati con un virus', () => {
  beforeEach(() => confirm.mockClear());
  it('quelli puliti, o non ancora controllati, si aprono senza chiedere', async () => {
    expect(await askIfBlocked(undefined, ['a.pdf'])).toBe(true);
    expect(await askIfBlocked({}, ['a.pdf'])).toBe(true);
    expect(await askIfBlocked({ blocked: ['b.doc'] }, ['a.pdf'])).toBe(true);
    expect(confirm).not.toHaveBeenCalled();
  });
  it('per gli altri serve un sì, anche scaricando tutto insieme', async () => {
    expect(await askIfBlocked({ blocked: ['b.doc'] }, ['a.pdf', 'b.doc'])).toBe(false);
    expect(JSON.stringify(confirm.mock.calls[0])).toContain('b.doc');
    confirm.mockResolvedValueOnce(true);
    expect(await askIfBlocked({ blocked: ['b.doc'] }, ['b.doc'])).toBe(true);
  });
});
