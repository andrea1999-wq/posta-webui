import { useSyncExternalStore } from 'react';

/** Two choices about PDFs, made in each browser and on until turned off. */
function choice(key: string) {
  const listening = new Set<() => void>();
  const on = (): boolean => localStorage.getItem(key) !== '0';
  const choose = (v: boolean): void => {
    if (v) localStorage.removeItem(key);
    else localStorage.setItem(key, '0');
    for (const f of listening) f();
  };
  const useSetting = (): boolean =>
    useSyncExternalStore(
      (f) => {
        listening.add(f);
        return () => void listening.delete(f);
      },
      on,
      () => true,
    );
  return { on, choose, useSetting };
}
/** Whether a PDF opens by itself as soon as it's downloaded. A page can't start other programs, so only PDFs. */
const after = choice('posta-apri-pdf');
export const chooseOpenPdf = after.choose;
export const useOpenPdf = after.useSetting;
/** Whether a click reads it inside Posta. Off, PDF.js is never even downloaded. */
const inside = choice('posta-pdf-dentro');
export const choosePdfInside = inside.choose;
export const usePdfInside = inside.useSetting;

export const ePdf = (a: { filename: string; mimeType: string }): boolean =>
  a.mimeType === 'application/pdf' || /\.pdf$/i.test(a.filename);

/** The page that shows a PDF in the browser's own reader; null where there is none or the user doesn't want it. */
export function pdfPage(
  url: string,
  a: { filename: string; mimeType: string },
  reader = globalThis.navigator?.pdfViewerEnabled !== false,
  wants = after.on(),
): string | null {
  return ePdf(a) && reader && wants && url.startsWith('/api/attachment?') ? `${url}&view=pdf` : null;
}
