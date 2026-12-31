import { useSyncExternalStore } from 'react';
import { api, ApiError } from '../core/api';
import { CURRENT_LANGUAGE, tr } from '../core/language';

/** On the server, waiting for its password. */
type Arrived = { id: string; accountId: string; folder: string | null };

/** The file being sent to the server. Here and not in the settings, which can be closed meanwhile. */
export type Upload =
  | { status: 'idle' }
  | ({ status: 'locked'; name: string; wrong: boolean } & Arrived)
  | { status: 'sending'; name: string; sent: number; size: number }
  | { status: 'error'; message: string };

let current: Upload = { status: 'idle' };
let stop: AbortController | null = null;
const watchers = new Set<() => void>();
const stay = (e: BeforeUnloadEvent) => e.preventDefault();
function set(u: Upload) {
  // Closing the page would stop it.
  if (u.status === 'sending' && current.status !== 'sending') window.addEventListener('beforeunload', stay);
  if (u.status !== 'sending') window.removeEventListener('beforeunload', stay);
  current = u;
  watchers.forEach((f) => f());
}
export const useUpload = () =>
  useSyncExternalStore(
    (f) => (watchers.add(f), () => watchers.delete(f)),
    () => current,
  );
export const stopUpload = () => stop?.abort();

/** Sends one piece; the answer says how much the server has. */
export type SendPiece = (id: string, at: number, b: Blob, signal: AbortSignal) => Promise<number>;
const sendPiece: SendPiece = async (id, at, b, signal) => {
  const r = await fetch(`/api/import/${id}?at=${at}`, {
    method: 'PUT',
    headers: { 'x-posta': '1', 'x-lingua': CURRENT_LANGUAGE, 'content-type': 'application/octet-stream' },
    body: b,
    credentials: 'same-origin',
    signal,
  });
  const j = (await r.json().catch(() => ({}))) as { received?: number; error?: string };
  if (!r.ok || j.received === undefined) throw new ApiError(j.error ?? `HTTP ${r.status}`, r.status);
  return j.received;
};
const pause = (ms: number, s: AbortSignal) =>
  new Promise<void>((ok, no) => {
    const t = setTimeout(ok, ms);
    s.addEventListener('abort', () => (clearTimeout(t), no(s.reason as Error)), { once: true });
  });

/** Sends the whole file in pieces. A lost connection isn't the end: it goes on from what arrived. */
export async function sendPieces(
  id: string,
  file: Blob,
  chunk: number,
  signal: AbortSignal,
  onProgress: (n: number) => void,
  send: SendPiece = sendPiece,
  wait = 1000,
) {
  let at = 0;
  let failures = 0;
  while (at < file.size) {
    try {
      const n = await send(id, at, file.slice(at, at + chunk), signal);
      if (n === at) throw new Error('stuck');
      at = n;
      failures = 0;
      onProgress(at);
    } catch (e) {
      signal.throwIfAborted();
      // Refused for a reason: trying again wouldn't help.
      if ((e instanceof ApiError && e.status < 500) || ++failures > 6) throw e;
      await pause(wait * 2 ** failures, signal);
    }
  }
}

/** Starts the import of an uploaded file. If it needs a password the file stays there, and it is asked for. */
async function start(f: Arrived, name: string, password?: string): Promise<boolean> {
  try {
    await api.importRun(f.id, f.accountId, f.folder, password);
    set({ status: 'idle' });
    return true;
  } catch (e) {
    if (!(e instanceof ApiError && e.status === 423)) throw e;
    set({ status: 'locked', name, wrong: password !== undefined, ...f });
    return false;
  }
}
export async function unlockUpload(password: string): Promise<boolean> {
  if (current.status !== 'locked') return false;
  const { id, name, accountId, folder } = current;
  try {
    return await start({ id, accountId, folder }, name, password);
  } catch (e) {
    void api.importDiscard(id).catch(() => undefined);
    set({
      status: 'error',
      message: e instanceof ApiError ? e.message : tr`Caricamento non riuscito: controlla la rete e riprova.`,
    });
    return false;
  }
}
export function discardUpload() {
  if (current.status !== 'locked') return;
  void api.importDiscard(current.id).catch(() => undefined);
  set({ status: 'idle' });
}

/** Uploads and starts. True when the server is working on it. */
export async function importFile(file: File, accountId: string, folder: string | null): Promise<boolean> {
  if (current.status === 'sending') return false;
  const s = new AbortController();
  stop = s;
  const progress = (sent: number) => set({ status: 'sending', name: file.name, sent, size: file.size });
  progress(0);
  let id = '';
  try {
    const c = await api.importStart(file.name, file.size);
    id = c.id;
    await sendPieces(id, file, c.chunk, s.signal, progress);
    return await start({ id, accountId, folder }, file.name);
  } catch (e) {
    if (id) void api.importDiscard(id).catch(() => undefined);
    set(
      s.signal.aborted
        ? { status: 'idle' }
        : {
            status: 'error',
            message: e instanceof ApiError ? e.message : tr`Caricamento non riuscito: controlla la rete e riprova.`,
          },
    );
    return false;
  }
}
