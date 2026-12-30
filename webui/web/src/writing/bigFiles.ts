import type { OauthProvider } from '../../../shared/types';
import { api, ApiError } from '../core/api';
import { tr } from '../core/language';
import { formatSize } from '../core/util';

export const DISCHI: Record<OauthProvider, string> = { google: 'Google Drive', microsoft: 'OneDrive' };

/** A file already uploaded, with its link in the message. */
export interface FileInLink {
  id: string;
  url: string;
  name: string;
  size: number;
  kind: OauthProvider;
}
/** The connection or the service is momentarily missing: worth another try. */
const passeggero = (e: unknown) => !(e instanceof ApiError) || [408, 503, 504].includes(e.status);
type Mandato = { next: number; url?: string };

/**
 * Uploads a file in pieces. A dropped connection isn't the end: the piece is sent again, and the server says
 * where to go on from.
 */
export async function carica(
  file: File,
  driveId: string,
  segnale: AbortSignal,
  progresso: (fatti: number) => void,
  aspetta: (ms: number) => Promise<void> = (ms) => new Promise((ok) => setTimeout(ok, ms)),
): Promise<{ id: string; url: string }> {
  const { id, chunk } = await api.startUpload({ driveId, name: file.name, type: file.type, size: file.size });
  let da = 0;
  let cadute = 0;
  const basta = (e: unknown) => {
    void api.cancelUpload(id).catch(() => {});
    throw e;
  };
  for (;;) {
    if (segnale.aborted) {
      basta(new DOMException('fermato', 'AbortError'));
    }
    let r: Mandato;
    try {
      r = await api.uploadChunk(id, da, file.slice(da, da + chunk), segnale);
    } catch (e) {
      // Stopping is handled above.
      if (segnale.aborted) continue;
      if (!passeggero(e) || ++cadute > 5) basta(e);
      await aspetta(1000 * cadute);
      continue;
    }
    if (r.url) return { id, url: r.url };
    if (r.next > da) cadute = 0;
    else if (++cadute > 5) basta(new Error(tr`Il caricamento non va avanti: riprova più tardi.`));
    da = r.next;
    progresso(da);
  }
}

/** The line put in the message, above the signature and the original message. */
export function mettiLink(editor: HTMLElement, l: FileInLink[]) {
  const d = editor.ownerDocument;
  const prima = [...editor.children].find((x) => x.matches('.posta-firma, [data-firma], blockquote') || x.querySelector('.posta-firma, blockquote')) ?? null;
  for (const f of l) {
    const p = d.createElement('p');
    p.dataset.file = '';
    const a = d.createElement('a');
    a.href = f.url;
    a.textContent = f.name;
    p.append(a, ` (${formatSize(f.size)}, ${DISCHI[f.kind]})`);
    editor.insertBefore(p, prima);
  }
}
export function togliLink(editor: HTMLElement, url: string) {
  for (const a of editor.querySelectorAll('a')) if (a.getAttribute('href') === url) (a.parentElement !== editor && a.parentElement?.tagName === 'P' ? a.parentElement : a).remove();
}
