import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Drives } from '../../shared/types';
import { api, ApiError } from '../src/core/api';
import { load } from '../src/writing/bigFiles';
import { DriveSettings, BigFiles } from '../src/writing/components/BigFiles';

const file = new File([new Uint8Array(25)], 'film.mp4', { type: 'video/mp4' });
const withoutWait = () => Promise.resolve();
const prepare = (piece: (from: number, p: Blob) => Promise<{ next: number; url?: string }>) => {
  vi.spyOn(api, 'startUpload').mockResolvedValue({ id: 'u1', chunk: 10 });
  const cancel = vi.spyOn(api, 'cancelUpload').mockResolvedValue({ ok: true });
  const upload = vi.spyOn(api, 'uploadChunk').mockImplementation((_, from, p) => piece(from, p));
  return { cancel, from: () => upload.mock.calls.map((c) => [c[1], c[2].size]) };
};
const done = async (from: number, p: Blob) =>
  from + p.size === 25 ? { next: 25, url: 'https://example.com/f' } : { next: from + p.size };
afterEach(() => vi.restoreAllMocks());

describe('caricare un file grande', () => {
  it('a pezzi, uno dopo l’altro, dicendo a che punto è', async () => {
    const s = prepare(done);
    const progress: number[] = [];
    expect(await load(file, 'd', new AbortController().signal, (n) => progress.push(n), withoutWait)).toEqual({
      id: 'u1',
      url: 'https://example.com/f',
    });
    expect(s.from()).toEqual([
      [0, 10],
      [10, 10],
      [20, 5],
    ]);
    expect(progress).toEqual([10, 20]);
    expect(s.cancel).not.toHaveBeenCalled();
  });
  it('se cade la rete riprova, dal punto che dice il server', async () => {
    let n = 0;
    const s = prepare(async (from, p) => {
      if (++n === 2) throw new TypeError('rete');
      if (n === 3) return { next: 14 };
      return done(from, p);
    });
    await load(file, 'd', new AbortController().signal, () => {}, withoutWait);
    expect(s.from()).toEqual([
      [0, 10],
      [10, 10],
      [10, 10],
      [14, 10],
      [24, 1],
    ]);
  });
  it('un rifiuto si dice subito, con il suo motivo, e non resta niente a metà', async () => {
    const s = prepare(() => Promise.reject(new ApiError('Non c’è più spazio', 502)));
    await expect(load(file, 'd', new AbortController().signal, () => {}, withoutWait)).rejects.toThrow(
      'Non c’è più spazio',
    );
    expect(s.from()).toHaveLength(1);
    expect(s.cancel).toHaveBeenCalledWith('u1');
  });
  it('non insiste per sempre, e si può fermare', async () => {
    let s = prepare(() => Promise.reject(new TypeError('rete')));
    await expect(load(file, 'd', new AbortController().signal, () => {}, withoutWait)).rejects.toThrow('rete');
    expect(s.from()).toHaveLength(6);
    vi.restoreAllMocks();
    const c = new AbortController();
    s = prepare(async (from, p) => (c.abort(), done(from, p)));
    await expect(load(file, 'd', c.signal, () => {}, withoutWait)).rejects.toThrow('fermato');
    expect(s.from()).toHaveLength(1);
    expect(s.cancel).toHaveBeenCalledWith('u1');
  });
});

describe('prima di caricare', () => {
  const page = (d: Drives, what: 'dialogo' | 'impostazioni', provider = false) => {
    const qc = new QueryClient();
    qc.setQueryData(['drives'], d);
    const el =
      what === 'dialogo'
        ? createElement(BigFiles, {
            files: [file],
            reason: 'Pesa troppo',
            email: 'a@example.com',
            onDone: () => {},
            onClose: () => {},
          })
        : createElement(DriveSettings, { provider });
    return renderToStaticMarkup(createElement(QueryClientProvider, { client: qc }, el));
  };
  const own = { id: 'd', kind: 'google' as const, email: 'a@example.com' };
  it('dice che arriverà un link, chi può aprirlo e quanto resta', () => {
    const h = page({ drives: [own], available: ['google'] }, 'dialogo');
    for (const t of [
      'Pesa troppo',
      'un link per scaricare da Google Drive, non un allegato',
      'Chiunque abbia il link',
      'resta lì finché non lo elimini',
      'Carica e metti il link',
      'Annulla',
    ])
      expect(h).toContain(t);
  });
  it('senza niente di collegato lo propone, e se il server non può lo spiega', () => {
    const h = page({ drives: [], available: ['google', 'microsoft'] }, 'dialogo');
    expect(h).toContain('Collega Google Drive');
    expect(h).toContain('Collega OneDrive');
    expect(h).not.toContain('Carica e metti il link');
    expect(page({ drives: [], available: [] }, 'dialogo')).toContain('lo accende chi lo gestisce');
  });
  it('nelle Impostazioni l’API da abilitare la vede solo chi gestisce il server', () => {
    const d: Drives = { drives: [own], available: ['google'] };
    expect(page(d, 'impostazioni', true)).toContain('drive.googleapis.com');
    expect(page(d, 'impostazioni')).not.toContain('drive.googleapis.com');
    expect(page(d, 'impostazioni')).toContain('Scollega');
    expect(page({ drives: [], available: [] }, 'impostazioni')).toBe('');
  });
});
