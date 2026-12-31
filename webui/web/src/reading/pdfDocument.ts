/** PDF.js, loaded only when a PDF is opened. The document is read in a separate worker; the programs a PDF may contain are never run. */
import {
  getDocument,
  GlobalWorkerOptions,
  type PDFDocumentLoadingTask,
  type PDFDocumentProxy,
  type PDFPageProxy,
  TextLayer,
} from 'pdfjs-dist/legacy/build/pdf.mjs';
import worker from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url';
import { howMany } from './pdfZoom';

GlobalWorkerOptions.workerSrc = worker;

export type { PDFDocumentProxy, PDFPageProxy };

/** `password` is called when one is needed (again: the last one was wrong). */
export function openPdf(
  data: ArrayBuffer,
  password: (answer: (p: string) => void, wrongPassword: boolean) => void,
): PDFDocumentLoadingTask {
  const from = (d: string) => new URL(`/pdf/${d}/`, window.location.origin).href;
  const t = getDocument({
    data,
    cMapUrl: from('cmaps'),
    standardFontDataUrl: from('standard_fonts'),
    wasmUrl: from('wasm'),
    useWasm: false,
    enableXfa: false,
  });
  t.onPassword = (answer: (p: string) => void, reason: number) => password(answer, reason === 2);
  return t;
}

export interface View {
  stop: () => void;
}

/** Draws a page in `where`, `scale` CSS pixels per point: the image, the text to select, the links. */
export function draw(
  pdf: PDFDocumentProxy,
  page: PDFPageProxy,
  where: HTMLElement,
  scale: number,
  go: (n: number) => void,
  onMailto: (m: string) => void,
): View {
  const view = page.getViewport({ scale: scale });
  const canvas = document.createElement('canvas');
  const d = howMany(view.width, view.height, window.devicePixelRatio || 1);
  canvas.width = Math.max(1, Math.floor(view.width * d));
  canvas.height = Math.max(1, Math.floor(view.height * d));
  let stopped = false;
  const rendering = page.render({
    canvas: canvas,
    viewport: view,
    transform: d === 1 ? undefined : [d, 0, 0, d, 0, 0],
  });
  let text: TextLayer | undefined;
  void rendering.promise
    .then(async () => {
      if (stopped) return;
      const rows = document.createElement('div');
      rows.className = 'textLayer';
      const link = document.createElement('div');
      link.className = 'pdf-link';
      // What was there, at another size, stays until the new one is ready.
      where.replaceChildren(canvas, rows, link);
      where.style.setProperty('--total-scale-factor', String(scale));
      text = new TextLayer({ textContentSource: page.streamTextContent(), container: rows, viewport: view });
      await text.render();
      for (const a of await page.getAnnotations()) {
        if (stopped || a.subtype !== 'Link' || !(a.url || a.dest)) continue;
        const r = [
          ...view.convertToViewportPoint(a.rect[0], a.rect[1]),
          ...view.convertToViewportPoint(a.rect[2], a.rect[3]),
        ] as number[];
        const x = document.createElement('a');
        Object.assign(x.style, {
          left: `${Math.min(r[0]!, r[2]!)}px`,
          top: `${Math.min(r[1]!, r[3]!)}px`,
          width: `${Math.abs(r[2]! - r[0]!)}px`,
          height: `${Math.abs(r[3]! - r[1]!)}px`,
        });
        if (a.url) {
          const u = String(a.url);
          if (!/^(https?|mailto|tel):/i.test(u)) continue;
          x.href = u;
          x.title = u;
          x.target = '_blank';
          x.rel = 'noopener noreferrer nofollow';
          if (/^mailto:/i.test(u)) x.onclick = (e) => (e.preventDefault(), onMailto(u));
        } else {
          x.href = '#';
          x.onclick = (e) => {
            e.preventDefault();
            void (async () => {
              const meta = typeof a.dest === 'string' ? await pdf.getDestination(a.dest) : a.dest;
              const p: unknown = Array.isArray(meta) ? meta[0] : null;
              go(
                typeof p === 'number'
                  ? p
                  : await pdf.getPageIndex(p as Parameters<PDFDocumentProxy['getPageIndex']>[0]),
              );
            })().catch(() => undefined);
          };
        }
        link.append(x);
      }
    })
    .catch(() => undefined);
  return {
    stop: () => {
      stopped = true;
      rendering.cancel();
      text?.cancel();
    },
  };
}
