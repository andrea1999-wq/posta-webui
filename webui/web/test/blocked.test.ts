import { beforeEach, describe, expect, it, vi } from 'vitest';

const conferma = vi.fn(async (..._: unknown[]) => false);
vi.mock('../src/core/dialogs', async (vero) => ({ ...(await vero<object>()), conferma }));
const { chiediSeBloccato } = await import('../src/reading/components/MessageCheck');

describe('allegati con un virus', () => {
  beforeEach(() => conferma.mockClear());
  it('quelli puliti, o non ancora controllati, si aprono senza chiedere', async () => {
    expect(await chiediSeBloccato(undefined, ['a.pdf'])).toBe(true);
    expect(await chiediSeBloccato({}, ['a.pdf'])).toBe(true);
    expect(await chiediSeBloccato({ blocked: ['b.doc'] }, ['a.pdf'])).toBe(true);
    expect(conferma).not.toHaveBeenCalled();
  });
  it('per gli altri serve un sì, anche scaricando tutto insieme', async () => {
    expect(await chiediSeBloccato({ blocked: ['b.doc'] }, ['a.pdf', 'b.doc'])).toBe(false);
    expect(JSON.stringify(conferma.mock.calls[0])).toContain('b.doc');
    conferma.mockResolvedValueOnce(true);
    expect(await chiediSeBloccato({ blocked: ['b.doc'] }, ['b.doc'])).toBe(true);
  });
});
