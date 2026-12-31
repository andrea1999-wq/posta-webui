import { describe, expect, it } from 'vitest';
import { withAttachments, fitting, tooMuch } from '../src/writing/attachmentLimit';

const MB = 1024 * 1024;
const f = (name: string, mb: number) => ({ name, size: mb * MB });

describe('peso degli allegati', () => {
  it('un file troppo grande da solo non entra, gli altri sì', () => {
    const r = fitting([f('video.mp4', 30), f('foto.jpg', 4)], 0, 25 * MB);
    expect(r.inside.map((x) => x.name)).toEqual(['foto.jpg']);
    expect(r.error).toBe(
      '“video.mp4” pesa 30.0 MB: con questa casella gli allegati possono pesare al massimo 25.0 MB in tutto.',
    );
  });
  it('conta il totale, anche di quelli già allegati', () => {
    const r = fitting([f('a.zip', 6), f('b.zip', 6), f('c.txt', 1)], 12 * MB, 20 * MB);
    expect(r.inside.map((x) => x.name)).toEqual(['a.zip', 'c.txt']);
    expect(r.outside.map((x) => x.name)).toEqual(['b.zip']);
    expect(r.error).toContain('Non c’è più posto per “b.zip”');
    expect(fitting([f('a.zip', 8)], 12 * MB, 20 * MB)).toEqual({ inside: [f('a.zip', 8)], outside: [], error: null });
  });
  it('dice che il messaggio parte con i file', () => {
    expect([withAttachments(0, 0), withAttachments(1, MB), withAttachments(2, 4.2 * MB)]).toEqual([
      '',
      'con 1 allegato (1.0 MB)',
      'con 2 allegati (4.2 MB)',
    ]);
  });
  it('se il limite non si sa decide il server', () => {
    expect(fitting([f('a.zip', 900)], 0, null).error).toBeNull();
    expect([tooMuch(900 * MB, null), tooMuch(20 * MB, 20 * MB)]).toEqual([null, null]);
    expect(tooMuch(21 * MB, 20 * MB)).toContain('21.0 MB');
  });
});
