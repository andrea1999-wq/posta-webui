import { describe, expect, it, vi } from 'vitest';
import { dalBordo, salvaConFoglio, seguiTastiera, sopraTastiera } from '../src/core/ios';

vi.stubGlobal('localStorage', { getItem: () => null });

describe('iPhone e iPad', () => {
  it('capisce quando la tastiera copre la pagina', () => {
    expect(sopraTastiera(800, { height: 800, offsetTop: 0, scale: 1 })).toBeNull();
    // Safari's own bar, or the shortcuts of an external keyboard.
    expect(sopraTastiera(800, { height: 740, offsetTop: 0, scale: 1 })).toBeNull();
    expect(sopraTastiera(800, { height: 464.4, offsetTop: 120.6, scale: 1 })).toEqual({ alta: 464, su: 121 });
    expect(sopraTastiera(800, { height: 400, offsetTop: 0, scale: 2 })).toBeNull();
    // At the top the page bounces: it never starts above the screen.
    expect(sopraTastiera(800, { height: 400, offsetTop: -30, scale: 1 })).toEqual({ alta: 400, su: 0 });
  });
  it('segue la tastiera che si apre e si chiude', () => {
    const v = Object.assign(new EventTarget(), { height: 800, offsetTop: 0, scale: 1 });
    const p: Record<string, string> = {};
    const c: Record<string, boolean> = {};
    const e = { clientHeight: 800, toggleAttribute: (k: string, si: boolean) => (c[k] = si), style: { setProperty: (k: string, x: string) => (p[k] = x) } };
    seguiTastiera({ visualViewport: v, document: { documentElement: e } } as unknown as Window);
    v.height = 450;
    v.dispatchEvent(new Event('resize'));
    expect([c, p]).toEqual([{ 'data-tastiera': true, 'data-stretta': false }, { '--vista-alta': '450px', '--vista-su': '0px' }]);
    // On its side: little is left.
    v.height = 210;
    v.dispatchEvent(new Event('resize'));
    expect(c['data-stretta']).toBe(true);
    v.height = 800;
    v.dispatchEvent(new Event('resize'));
    expect(c).toEqual({ 'data-tastiera': false, 'data-stretta': false });
  });
  it('lascia a iOS i gesti che partono dal bordo', () => {
    expect([10, 200, 380].map((x) => dalBordo(x, 390, true))).toEqual([true, false, true]);
    expect(dalBordo(10, 390, false)).toBe(false);
  });
  it('salva con il foglio di iOS, o nel modo solito', async () => {
    const b = new Blob(['x'], { type: 'application/pdf' });
    const prova = async (nav: Partial<Navigator>) => {
      const altrimenti = vi.fn();
      await salvaConFoglio(b, 'a.pdf', altrimenti, nav as Navigator);
      return altrimenti.mock.calls.length;
    };
    const no = (name: string) => () => Promise.reject(Object.assign(new Error(name), { name }));
    const share = vi.fn(() => Promise.resolve());
    expect(await prova({ canShare: () => true, share })).toBe(0);
    expect((share.mock.calls as unknown as [{ files: File[] }][])[0]![0].files[0]).toMatchObject({ name: 'a.pdf', type: 'application/pdf' });
    expect(await prova({ canShare: () => true, share: no('AbortError') })).toBe(0);
    expect(await prova({ canShare: () => true, share: no('NotAllowedError') })).toBe(1);
    expect(await prova({ canShare: () => false })).toBe(1);
    expect(await prova({})).toBe(1);
  });
});
