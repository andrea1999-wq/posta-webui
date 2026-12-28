import { useSyncExternalStore } from 'react';

/** Whether a PDF opens by itself as soon as it's downloaded, chosen in each browser. A page can't start other programs, so only PDFs. */
const CHIAVE = 'posta-apri-pdf';
const ascolta = new Set<() => void>();
const apri = (): boolean => localStorage.getItem(CHIAVE) !== '0';

export function scegliApriPdf(v: boolean): void {
  if (v) localStorage.removeItem(CHIAVE);
  else localStorage.setItem(CHIAVE, '0');
  for (const f of ascolta) f();
}
export const useApriPdf = (): boolean =>
  useSyncExternalStore(
    (f) => {
      ascolta.add(f);
      return () => void ascolta.delete(f);
    },
    apri,
    () => true,
  );

export const ePdf = (a: { filename: string; mimeType: string }): boolean => a.mimeType === 'application/pdf' || /\.pdf$/i.test(a.filename);

/** The page that shows a PDF in the browser's own reader; null where there is none or the user doesn't want it. */
export function paginaDelPdf(url: string, a: { filename: string; mimeType: string }, lettore = globalThis.navigator?.pdfViewerEnabled !== false, vuole = apri()): string | null {
  return ePdf(a) && lettore && vuole && url.startsWith('/api/attachment?') ? `${url}&view=pdf` : null;
}
