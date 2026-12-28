import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Drives } from '../../shared/types';
import { api, ApiError } from '../src/core/api';
import { carica } from '../src/writing/bigFiles';
import { Dischi, FileGrandi } from '../src/writing/components/BigFiles';

const file = new File([new Uint8Array(25)], 'film.mp4', { type: 'video/mp4' });
const senzaAttesa = () => Promise.resolve();
const prepara = (pezzo: (from: number, p: Blob) => Promise<{ next: number; url?: string }>) => {
  vi.spyOn(api, 'startUpload').mockResolvedValue({ id: 'u1', chunk: 10 });
  const via = vi.spyOn(api, 'cancelUpload').mockResolvedValue({ ok: true });
  const manda = vi.spyOn(api, 'uploadChunk').mockImplementation((_, from, p) => pezzo(from, p));
  return { via, da: () => manda.mock.calls.map((c) => [c[1], c[2].size]) };
};
const bene = async (from: number, p: Blob) => (from + p.size === 25 ? { next: 25, url: 'https://example.com/f' } : { next: from + p.size });
afterEach(() => vi.restoreAllMocks());

describe('caricare un file grande', () => {
  it('a pezzi, uno dopo l’altro, dicendo a che punto è', async () => {
    const s = prepara(bene);
    const visti: number[] = [];
    expect(await carica(file, 'd', new AbortController().signal, (n) => visti.push(n), senzaAttesa)).toEqual({ id: 'u1', url: 'https://example.com/f' });
    expect(s.da()).toEqual([[0, 10], [10, 10], [20, 5]]);
    expect(visti).toEqual([10, 20]);
    expect(s.via).not.toHaveBeenCalled();
  });
  it('se cade la rete riprova, dal punto che dice il server', async () => {
    let n = 0;
    const s = prepara(async (from, p) => {
      if (++n === 2) throw new TypeError('rete');
      if (n === 3) return { next: 14 };
      return bene(from, p);
    });
    await carica(file, 'd', new AbortController().signal, () => {}, senzaAttesa);
    expect(s.da()).toEqual([[0, 10], [10, 10], [10, 10], [14, 10], [24, 1]]);
  });
  it('un rifiuto si dice subito, con il suo motivo, e non resta niente a metà', async () => {
    const s = prepara(() => Promise.reject(new ApiError('Non c’è più spazio', 502)));
    await expect(carica(file, 'd', new AbortController().signal, () => {}, senzaAttesa)).rejects.toThrow('Non c’è più spazio');
    expect(s.da()).toHaveLength(1);
    expect(s.via).toHaveBeenCalledWith('u1');
  });
  it('non insiste per sempre, e si può fermare', async () => {
    let s = prepara(() => Promise.reject(new TypeError('rete')));
    await expect(carica(file, 'd', new AbortController().signal, () => {}, senzaAttesa)).rejects.toThrow('rete');
    expect(s.da()).toHaveLength(6);
    vi.restoreAllMocks();
    const c = new AbortController();
    s = prepara(async (from, p) => (c.abort(), bene(from, p)));
    await expect(carica(file, 'd', c.signal, () => {}, senzaAttesa)).rejects.toThrow('fermato');
    expect(s.da()).toHaveLength(1);
    expect(s.via).toHaveBeenCalledWith('u1');
  });
});

describe('prima di caricare', () => {
  const pagina = (d: Drives, cosa: 'dialogo' | 'impostazioni', gestore = false) => {
    const qc = new QueryClient();
    qc.setQueryData(['drives'], d);
    const el = cosa === 'dialogo' ? createElement(FileGrandi, { files: [file], motivo: 'Pesa troppo', email: 'a@example.com', onFatto: () => {}, onClose: () => {} }) : createElement(Dischi, { gestore });
    return renderToStaticMarkup(createElement(QueryClientProvider, { client: qc }, el));
  };
  const mio = { id: 'd', kind: 'google' as const, email: 'a@example.com' };
  it('dice che arriverà un link, chi può aprirlo e quanto resta', () => {
    const h = pagina({ drives: [mio], available: ['google'] }, 'dialogo');
    for (const t of ['Pesa troppo', 'un link per scaricare da Google Drive, non un allegato', 'Chiunque abbia il link', 'resta lì finché non lo elimini', 'Carica e metti il link', 'Annulla']) expect(h).toContain(t);
  });
  it('senza niente di collegato lo propone, e se il server non può lo spiega', () => {
    const h = pagina({ drives: [], available: ['google', 'microsoft'] }, 'dialogo');
    expect(h).toContain('Collega Google Drive');
    expect(h).toContain('Collega OneDrive');
    expect(h).not.toContain('Carica e metti il link');
    expect(pagina({ drives: [], available: [] }, 'dialogo')).toContain('lo accende chi lo gestisce');
  });
  it('nelle Impostazioni l’API da abilitare la vede solo chi gestisce il server', () => {
    const d: Drives = { drives: [mio], available: ['google'] };
    expect(pagina(d, 'impostazioni', true)).toContain('drive.googleapis.com');
    expect(pagina(d, 'impostazioni')).not.toContain('drive.googleapis.com');
    expect(pagina(d, 'impostazioni')).toContain('Scollega');
    expect(pagina({ drives: [], available: [] }, 'impostazioni')).toBe('');
  });
});
