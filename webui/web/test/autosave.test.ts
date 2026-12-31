import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Autosalva, type SaveState } from '../src/writing/autosave';

describe('salvataggio automatico', () => {
  let text = '';
  let saved: string[] = [];
  let wait = 0;
  let broken = false;
  let states: SaveState['kind'][] = [];
  const created = () =>
    new Autosalva(
      async () => {
        const t = text;
        if (wait) await new Promise((r) => setTimeout(r, wait));
        if (broken) throw new Error('rete');
        saved.push(t);
      },
      (s) => states.push(s.kind),
    );
  const write = (a: Autosalva, t: string) => ((text = t), a.changed());
  beforeEach(() => void (vi.useFakeTimers(), (saved = []), (states = []), (wait = 0), (broken = false)));
  afterEach(() => void vi.useRealTimers());

  it('aspetta una pausa e salva una volta sola', async () => {
    const a = created();
    write(a, 'c');
    await vi.advanceTimersByTimeAsync(1000);
    write(a, 'ciao');
    await vi.advanceTimersByTimeAsync(1900);
    expect(saved).toEqual([]);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(saved).toEqual(['ciao']);
    expect(states).toEqual(['salvato']);
  });
  it('chi non si ferma mai viene salvato lo stesso', async () => {
    const a = created();
    for (let i = 0; i < 40; i++) {
      write(a, `n${i}`);
      await vi.advanceTimersByTimeAsync(500);
    }
    expect(saved.length).toBeGreaterThanOrEqual(1);
  });
  it("una richiesta alla volta, e l'ultima parola è l'ultima scritta", async () => {
    wait = 5000;
    const a = created();
    write(a, 'prima');
    await vi.advanceTimersByTimeAsync(2500);
    write(a, 'seconda');
    await vi.advanceTimersByTimeAsync(5000);
    expect(saved).toEqual(['prima']);
    await vi.advanceTimersByTimeAsync(10_000);
    expect(saved).toEqual(['prima', 'seconda']);
  });
  it('se non riesce lo dice e riprova', async () => {
    broken = true;
    const a = created();
    write(a, 'x');
    await vi.advanceTimersByTimeAsync(2100);
    expect(states).toEqual(['errore']);
    broken = false;
    await vi.advanceTimersByTimeAsync(10_000);
    expect(saved).toEqual(['x']);
    expect(states).toEqual(['errore', 'salvato']);
  });
  it('fermato: aspetta ciò che è in viaggio e poi non salva più niente', async () => {
    wait = 1000;
    const a = created();
    write(a, 'x');
    await vi.advanceTimersByTimeAsync(2100);
    let stopped = false;
    void a.stop().then(() => (stopped = true));
    await vi.advanceTimersByTimeAsync(500);
    expect(stopped).toBe(false);
    await vi.advanceTimersByTimeAsync(600);
    expect(stopped).toBe(true);
    write(a, 'dopo');
    await vi.advanceTimersByTimeAsync(60_000);
    expect(saved).toEqual(['x']);
    a.resume(true);
    await vi.advanceTimersByTimeAsync(3100);
    expect(saved).toEqual(['x', 'dopo']);
  });
});
