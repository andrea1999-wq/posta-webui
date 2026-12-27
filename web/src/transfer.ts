import { useSyncExternalStore } from 'react';
import { api, ApiError } from './api';
import { LINGUA_ORA, tr } from './language';

/** The file being sent to the server. Here and not in the settings, which can be closed meanwhile. */
export type Upload = { status: 'idle' } | { status: 'sending'; name: string; sent: number; size: number } | { status: 'error'; message: string };

let ora: Upload = { status: 'idle' };
let stop: AbortController | null = null;
const chi = new Set<() => void>();
const resta = (e: BeforeUnloadEvent) => e.preventDefault();
function metti(u: Upload) {
  // Closing the page would stop it.
  if (u.status === 'sending' && ora.status !== 'sending') window.addEventListener('beforeunload', resta);
  if (u.status !== 'sending') window.removeEventListener('beforeunload', resta);
  ora = u;
  chi.forEach((f) => f());
}
export const useUpload = () => useSyncExternalStore((f) => (chi.add(f), () => chi.delete(f)), () => ora);
export const stopUpload = () => stop?.abort();

/** Sends one piece; the answer says how much the server has. */
export type SendPiece = (id: string, at: number, b: Blob, signal: AbortSignal) => Promise<number>;
const manda: SendPiece = async (id, at, b, signal) => {
  const r = await fetch(`/api/import/${id}?at=${at}`, { method: 'PUT', headers: { 'x-posta': '1', 'x-lingua': LINGUA_ORA, 'content-type': 'application/octet-stream' }, body: b, credentials: 'same-origin', signal });
  const j = (await r.json().catch(() => ({}))) as { received?: number; error?: string };
  if (!r.ok || j.received === undefined) throw new ApiError(j.error ?? `HTTP ${r.status}`, r.status);
  return j.received;
};
const pausa = (ms: number, s: AbortSignal) => new Promise<void>((ok, no) => {
  const t = setTimeout(ok, ms);
  s.addEventListener('abort', () => (clearTimeout(t), no(s.reason as Error)), { once: true });
});

/** Sends the whole file in pieces. A lost connection isn't the end: it goes on from what arrived. */
export async function sendPieces(id: string, file: Blob, taglio: number, signal: AbortSignal, avanti: (n: number) => void, send: SendPiece = manda, attesa = 1000) {
  let at = 0;
  let male = 0;
  while (at < file.size) {
    try {
      const n = await send(id, at, file.slice(at, at + taglio), signal);
      if (n === at) throw new Error('fermo');
      at = n;
      male = 0;
      avanti(at);
    } catch (e) {
      signal.throwIfAborted();
      // Refused for a reason: trying again wouldn't help.
      if ((e instanceof ApiError && e.status < 500) || ++male > 6) throw e;
      await pausa(attesa * 2 ** male, signal);
    }
  }
}

/** Uploads and starts. True when the server is working on it. */
export async function importFile(file: File, accountId: string, folder: string | null): Promise<boolean> {
  if (ora.status === 'sending') return false;
  const s = new AbortController();
  stop = s;
  const di = (sent: number) => metti({ status: 'sending', name: file.name, sent, size: file.size });
  di(0);
  let id = '';
  try {
    const c = await api.importStart(file.name, file.size);
    id = c.id;
    await sendPieces(id, file, c.chunk, s.signal, di);
    await api.importRun(id, accountId, folder);
    metti({ status: 'idle' });
    return true;
  } catch (e) {
    if (id) void api.importDiscard(id).catch(() => undefined);
    metti(s.signal.aborted ? { status: 'idle' } : { status: 'error', message: e instanceof ApiError ? e.message : tr`Caricamento non riuscito: controlla la rete e riprova.` });
    return false;
  }
}

/** The browser downloads it by itself: it can be larger than the memory. */
export function startExport(accountId: string, folder: string | null): string {
  const id = crypto.randomUUID();
  const a = document.createElement('a');
  a.href = `/api/export?id=${id}&accountId=${encodeURIComponent(accountId)}${folder ? `&folder=${encodeURIComponent(folder)}` : ''}`;
  a.download = '';
  document.body.append(a);
  a.click();
  a.remove();
  return id;
}
