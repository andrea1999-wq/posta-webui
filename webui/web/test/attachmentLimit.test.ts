import { describe, expect, it } from 'vitest';
import { conAllegati, entrano, troppo } from '../src/writing/attachmentLimit';

const MB = 1024 * 1024;
const f = (name: string, mb: number) => ({ name, size: mb * MB });

describe('peso degli allegati', () => {
  it('un file troppo grande da solo non entra, gli altri sì', () => {
    const r = entrano([f('video.mp4', 30), f('foto.jpg', 4)], 0, 25 * MB);
    expect(r.dentro.map((x) => x.name)).toEqual(['foto.jpg']);
    expect(r.errore).toBe('“video.mp4” pesa 30.0 MB: con questa casella gli allegati possono pesare al massimo 25.0 MB in tutto.');
  });
  it('conta il totale, anche di quelli già allegati', () => {
    const r = entrano([f('a.zip', 6), f('b.zip', 6), f('c.txt', 1)], 12 * MB, 20 * MB);
    expect(r.dentro.map((x) => x.name)).toEqual(['a.zip', 'c.txt']);
    expect(r.fuori.map((x) => x.name)).toEqual(['b.zip']);
    expect(r.errore).toContain('Non c’è più posto per “b.zip”');
    expect(entrano([f('a.zip', 8)], 12 * MB, 20 * MB)).toEqual({ dentro: [f('a.zip', 8)], fuori: [], errore: null });
  });
  it('dice che il messaggio parte con i file', () => {
    expect([conAllegati(0, 0), conAllegati(1, MB), conAllegati(2, 4.2 * MB)]).toEqual(['', 'con 1 allegato (1.0 MB)', 'con 2 allegati (4.2 MB)']);
  });
  it('se il limite non si sa decide il server', () => {
    expect(entrano([f('a.zip', 900)], 0, null).errore).toBeNull();
    expect([troppo(900 * MB, null), troppo(20 * MB, 20 * MB)]).toEqual([null, null]);
    expect(troppo(21 * MB, 20 * MB)).toContain('21.0 MB');
  });
});
