/** PDF.js, loaded only when a PDF is opened. The document is read in a separate worker; the programs a PDF may contain are never run. */
import { getDocument, GlobalWorkerOptions, type PDFDocumentLoadingTask, type PDFDocumentProxy, type PDFPageProxy, TextLayer } from 'pdfjs-dist/legacy/build/pdf.mjs';
import worker from 'pdfjs-dist/legacy/build/pdf.worker.min.mjs?url';
import { quanti } from './pdfZoom';

GlobalWorkerOptions.workerSrc = worker;

export type { PDFDocumentProxy, PDFPageProxy };

/** `password` is called when one is needed (again: the last one was wrong). */
export function apriPdf(data: ArrayBuffer, password: (di: (p: string) => void, sbagliata: boolean) => void): PDFDocumentLoadingTask {
  const da = (d: string) => new URL(`/pdf/${d}/`, window.location.origin).href;
  const t = getDocument({ data, cMapUrl: da('cmaps'), standardFontDataUrl: da('standard_fonts'), wasmUrl: da('wasm'), useWasm: false, enableXfa: false });
  t.onPassword = (di: (p: string) => void, motivo: number) => password(di, motivo === 2);
  return t;
}

export interface Vista { ferma: () => void }

/** Draws a page in `dove`, `scala` CSS pixels per point: the image, the text to select, the links. */
export function disegna(pdf: PDFDocumentProxy, pagina: PDFPageProxy, dove: HTMLElement, scala: number, vai: (n: number) => void, onMailto: (m: string) => void): Vista {
  const vista = pagina.getViewport({ scale: scala });
  const tela = document.createElement('canvas');
  const d = quanti(vista.width, vista.height, window.devicePixelRatio || 1);
  tela.width = Math.max(1, Math.floor(vista.width * d));
  tela.height = Math.max(1, Math.floor(vista.height * d));
  let fermo = false;
  const giro = pagina.render({ canvas: tela, viewport: vista, transform: d === 1 ? undefined : [d, 0, 0, d, 0, 0] });
  let testo: TextLayer | undefined;
  void giro.promise.then(async () => {
    if (fermo) return;
    const righe = document.createElement('div');
    righe.className = 'textLayer';
    const link = document.createElement('div');
    link.className = 'pdf-link';
    // What was there, at another size, stays until the new one is ready.
    dove.replaceChildren(tela, righe, link);
    dove.style.setProperty('--total-scale-factor', String(scala));
    testo = new TextLayer({ textContentSource: pagina.streamTextContent(), container: righe, viewport: vista });
    await testo.render();
    for (const a of await pagina.getAnnotations()) {
      if (fermo || a.subtype !== 'Link' || !(a.url || a.dest)) continue;
      const r = [...vista.convertToViewportPoint(a.rect[0], a.rect[1]), ...vista.convertToViewportPoint(a.rect[2], a.rect[3])] as number[];
      const x = document.createElement('a');
      Object.assign(x.style, { left: `${Math.min(r[0]!, r[2]!)}px`, top: `${Math.min(r[1]!, r[3]!)}px`, width: `${Math.abs(r[2]! - r[0]!)}px`, height: `${Math.abs(r[3]! - r[1]!)}px` });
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
            vai(typeof p === 'number' ? p : await pdf.getPageIndex(p as Parameters<PDFDocumentProxy['getPageIndex']>[0]));
          })().catch(() => undefined);
        };
      }
      link.append(x);
    }
  }).catch(() => undefined);
  return { ferma: () => { fermo = true; giro.cancel(); testo?.cancel(); } };
}
