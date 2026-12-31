import type { OauthProvider } from '../../../shared/types';
import { api, ApiError } from '../core/api';
import { tr } from '../core/language';
import { formatSize } from '../core/util';

export const DRIVES: Record<OauthProvider, string> = { google: 'Google Drive', microsoft: 'OneDrive' };

/** A file already uploaded, with its link in the message. */
export interface FileInLink {
  id: string;
  url: string;
  name: string;
  size: number;
  kind: OauthProvider;
}
/** The connection or the service is momentarily missing: worth another try. */
const temporary = (e: unknown) => !(e instanceof ApiError) || [408, 503, 504].includes(e.status);
type UploadProgress = { next: number; url?: string };

/**
 * Uploads a file in pieces. A dropped connection isn't the end: the piece is sent again, and the server says
 * where to go on from.
 */
export async function load(
  file: File,
  driveId: string,
  signal: AbortSignal,
  progress: (completed: number) => void,
  waitFor: (ms: number) => Promise<void> = (ms) => new Promise((ok) => setTimeout(ok, ms)),
): Promise<{ id: string; url: string }> {
  const { id, chunk } = await api.startUpload({ driveId, name: file.name, type: file.type, size: file.size });
  let from = 0;
  let dropped = 0;
  const enough = (e: unknown) => {
    void api.cancelUpload(id).catch(() => {});
    throw e;
  };
  for (;;) {
    if (signal.aborted) {
      enough(new DOMException('fermato', 'AbortError'));
    }
    let r: UploadProgress;
    try {
      r = await api.uploadChunk(id, from, file.slice(from, from + chunk), signal);
    } catch (e) {
      // Stopping is handled above.
      if (signal.aborted) continue;
      if (!temporary(e) || ++dropped > 5) enough(e);
      await waitFor(1000 * dropped);
      continue;
    }
    if (r.url) return { id, url: r.url };
    if (r.next > from) dropped = 0;
    else if (++dropped > 5) enough(new Error(tr`Il caricamento non va avanti: riprova più tardi.`));
    from = r.next;
    progress(from);
  }
}

/** The line put in the message, above the signature and the original message. */
export function putLink(editor: HTMLElement, l: FileInLink[]) {
  const d = editor.ownerDocument;
  const before =
    [...editor.children].find(
      (x) => x.matches('.posta-firma, [data-firma], blockquote') || x.querySelector('.posta-firma, blockquote'),
    ) ?? null;
  for (const f of l) {
    const p = d.createElement('p');
    p.dataset.file = '';
    const a = d.createElement('a');
    a.href = f.url;
    a.textContent = f.name;
    p.append(a, ` (${formatSize(f.size)}, ${DRIVES[f.kind]})`);
    editor.insertBefore(p, before);
  }
}
export function removeLink(editor: HTMLElement, url: string) {
  for (const a of editor.querySelectorAll('a'))
    if (a.getAttribute('href') === url)
      (a.parentElement !== editor && a.parentElement?.tagName === 'P' ? a.parentElement : a).remove();
}
