import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Autosalva, type StatoSalvataggio } from '../src/writing/autosave';

describe('salvataggio automatico', () => {
  let testo = '';
  let salvati: string[] = [];
  let attesa = 0;
  let guasto = false;
  let stati: StatoSalvataggio['tipo'][] = [];
  const nuovo = () =>
    new Autosalva(
      async () => {
        const t = testo;
        if (attesa) await new Promise((r) => setTimeout(r, attesa));
        if (guasto) throw new Error('rete');
        salvati.push(t);
      },
      (s) => stati.push(s.tipo),
    );
  const scrivi = (a: Autosalva, t: string) => ((testo = t), a.cambiato());
  beforeEach(() => void (vi.useFakeTimers(), (salvati = []), (stati = []), (attesa = 0), (guasto = false)));
  afterEach(() => void vi.useRealTimers());

  it('aspetta una pausa e salva una volta sola', async () => {
    const a = nuovo();
    scrivi(a, 'c');
    await vi.advanceTimersByTimeAsync(1000);
    scrivi(a, 'ciao');
    await vi.advanceTimersByTimeAsync(1900);
    expect(salvati).toEqual([]);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(salvati).toEqual(['ciao']);
    expect(stati).toEqual(['salvato']);
  });
  it('chi non si ferma mai viene salvato lo stesso', async () => {
    const a = nuovo();
    for (let i = 0; i < 40; i++) {
      scrivi(a, `n${i}`);
      await vi.advanceTimersByTimeAsync(500);
    }
    expect(salvati.length).toBeGreaterThanOrEqual(1);
  });
  it('una richiesta alla volta, e l\'ultima parola è l\'ultima scritta', async () => {
    attesa = 5000;
    const a = nuovo();
    scrivi(a, 'prima');
    await vi.advanceTimersByTimeAsync(2500);
    scrivi(a, 'seconda');
    await vi.advanceTimersByTimeAsync(5000);
    expect(salvati).toEqual(['prima']);
    await vi.advanceTimersByTimeAsync(10_000);
    expect(salvati).toEqual(['prima', 'seconda']);
  });
  it('se non riesce lo dice e riprova', async () => {
    guasto = true;
    const a = nuovo();
    scrivi(a, 'x');
    await vi.advanceTimersByTimeAsync(2100);
    expect(stati).toEqual(['errore']);
    guasto = false;
    await vi.advanceTimersByTimeAsync(10_000);
    expect(salvati).toEqual(['x']);
    expect(stati).toEqual(['errore', 'salvato']);
  });
  it('fermato: aspetta ciò che è in viaggio e poi non salva più niente', async () => {
    attesa = 1000;
    const a = nuovo();
    scrivi(a, 'x');
    await vi.advanceTimersByTimeAsync(2100);
    let fermo = false;
    void a.ferma().then(() => (fermo = true));
    await vi.advanceTimersByTimeAsync(500);
    expect(fermo).toBe(false);
    await vi.advanceTimersByTimeAsync(600);
    expect(fermo).toBe(true);
    scrivi(a, 'dopo');
    await vi.advanceTimersByTimeAsync(60_000);
    expect(salvati).toEqual(['x']);
    a.riprendi(true);
    await vi.advanceTimersByTimeAsync(3100);
    expect(salvati).toEqual(['x', 'dopo']);
  });
});
