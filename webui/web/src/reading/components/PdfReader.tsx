import { Download, Lock, X, ZoomIn, ZoomOut } from 'lucide-react';
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { downloadFile, saveWithLink } from '../download';
import { tr } from '../../core/language';
import type { PDFDocumentProxy, PDFPageProxy } from '../pdfDocument';
import { pageAt, step, ZOOM } from '../pdfZoom';

type Engine = typeof import('../pdfDocument');
interface LoadedPdf {
  engine: Engine;
  pdf: PDFDocumentProxy;
  sizes: { w: number; h: number }[];
}
const SPACE = 12;

/** Reads an attached PDF inside Posta, over everything else. */
export function PdfReader({
  url,
  name,
  onMailto,
  onClose,
}: {
  url: string;
  name: string;
  onMailto: (mailto: string) => void;
  onClose: () => void;
}) {
  const box = useRef<HTMLDialogElement>(null);
  const body = useRef<HTMLDivElement>(null);
  const [file, setFile] = useState<Blob | null>(null);
  const [doc, setDoc] = useState<LoadedPdf | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [key, setKey] = useState<{ answer: (p: string) => void; wrongPassword: boolean } | null>(null);
  const [zoom, setZoom] = useState(1);
  const [paneWidth, setPaneWidth] = useState(0);
  const [page, setPage] = useState(0);
  const close = useRef(onClose);
  close.current = onClose;
  const mail = useRef(onMailto);
  mail.current = onMailto;

  // Back closes the PDF, not the message underneath: the entry added here is the one it consumes.
  useEffect(() => {
    const d = box.current!;
    d.showModal();
    window.history.pushState(window.history.state, '', window.location.href);
    const goBack = (e: PopStateEvent) => {
      e.stopImmediatePropagation();
      close.current();
    };
    window.addEventListener('popstate', goBack, true);
    return () => window.removeEventListener('popstate', goBack, true);
  }, []);
  const leave = () => window.history.back();

  // Keys stay here: underneath are shortcuts that delete or archive.
  useEffect(() => {
    const buttons = (e: KeyboardEvent) => {
      if (document.querySelector('.overlay.domanda')) return;
      e.stopImmediatePropagation();
      if (e.key === 'Escape') {
        e.preventDefault();
        leave();
      } else if ((e.ctrlKey || e.metaKey) && ['+', '=', '-', '0'].includes(e.key)) {
        e.preventDefault();
        setZoom((z) => (e.key === '0' ? 1 : step(z, e.key !== '-')));
      }
    };
    window.addEventListener('keydown', buttons, true);
    return () => window.removeEventListener('keydown', buttons, true);
  }, []);

  useEffect(() => {
    const stop = new AbortController();
    let job: { destroy: () => Promise<void> } | undefined;
    void (async () => {
      const engine = import('../pdfDocument');
      engine.catch(() => undefined);
      let broken = '';
      let b: Blob | undefined;
      await downloadFile(url, name, (s) => s.status === 'error' && (broken = s.message), {
        signal: stop.signal,
        save: (x) => (b = x),
      });
      if (stop.signal.aborted) return;
      if (!b) throw new Error(broken);
      setFile(b);
      const m = await engine;
      const t = m.openPdf(await b.arrayBuffer(), (answer, wrongPassword) => setKey({ answer, wrongPassword }));
      job = t;
      if (stop.signal.aborted) return void t.destroy();
      const pdf = await t.promise.catch((e: Error) => {
        console.info('PDF', e);
        throw new Error(
          tr`Questo PDF non si può mostrare: il file è rovinato o non è un PDF. Puoi comunque scaricarlo.`,
        );
      });
      const before = (await pdf.getPage(1)).getViewport({ scale: 1 });
      if (!stop.signal.aborted)
        setDoc({
          engine: m,
          pdf,
          sizes: Array.from({ length: pdf.numPages }, () => ({ w: before.width, h: before.height })),
        });
    })().catch((e: Error) => !stop.signal.aborted && setError(e.message || tr`Scaricamento non riuscito`));
    return () => {
      stop.abort();
      void job?.destroy();
    };
  }, [url, name]);

  useLayoutEffect(() => {
    const c = body.current!;
    const o = new ResizeObserver(() => setPaneWidth(c.clientWidth));
    o.observe(c);
    return () => o.disconnect();
  }, []);

  /** On its first look, a page says how big it really is. */
  const size = useCallback((i: number, w: number, h: number) => {
    setDoc((d) => {
      const p = d?.sizes[i];
      if (!d || !p || (Math.abs(p.w - w) < 0.5 && Math.abs(p.h - h) < 0.5)) return d;
      const sizes = d.sizes.slice();
      sizes[i] = { w, h };
      return { ...d, sizes };
    });
  }, []);

  /** At zoom 1 the first page is as wide as the window, without becoming a poster on a large screen. */
  const base = doc && paneWidth ? Math.min(paneWidth - 2 * SPACE, 900) / doc.sizes[0]!.w : 0;
  const scale = base * zoom;
  // A page wider than the first gets smaller, instead of sticking out.
  const ofPage = useCallback(
    (w: number) => Math.min(base, (paneWidth - 2 * SPACE) / w) * zoom,
    [base, paneWidth, zoom],
  );
  const starts = useMemo(() => {
    let y = SPACE;
    return (doc?.sizes ?? []).map((p) => {
      const here = y;
      y += p.h * ofPage(p.w) + SPACE;
      return here;
    });
  }, [doc, ofPage]);

  // Changing size keeps in sight what was in the middle.
  const firstScale = useRef(0);
  useLayoutEffect(() => {
    const c = body.current!;
    const k = firstScale.current ? scale / firstScale.current : 1;
    firstScale.current = scale;
    if (k === 1 || !scale) return;
    c.scrollTop = (c.scrollTop + c.clientHeight / 2) * k - c.clientHeight / 2;
    c.scrollLeft = (c.scrollLeft + c.clientWidth / 2) * k - c.clientWidth / 2;
  }, [scale]);

  const go = useCallback(
    (n: number) => body.current?.querySelectorAll('.pdf-pagina')[n]?.scrollIntoView({ block: 'start' }),
    [],
  );

  return createPortal(
    <dialog ref={box} className="pdf" aria-label={name} onCancel={(e) => e.preventDefault()}>
      <div className="pdf-testa">
        <div className="grow">
          <b title={name}>{name}</b>
          {doc && <span className="muted">{tr`Pagina ${page + 1} di ${doc.pdf.numPages}`}</span>}
        </div>
        <button
          className="icon-btn"
          title={tr`Rimpicciolisci`}
          aria-label={tr`Rimpicciolisci`}
          disabled={!doc || zoom <= ZOOM[0]!}
          onClick={() => setZoom(step(zoom, false))}
        >
          <ZoomOut size={18} />
        </button>
        <button
          className="pdf-zoom"
          title={tr`Torna alla larghezza della finestra`}
          disabled={!doc}
          onClick={() => setZoom(1)}
        >
          {Math.round(zoom * 100)}%
        </button>
        <button
          className="icon-btn"
          title={tr`Ingrandisci`}
          aria-label={tr`Ingrandisci`}
          disabled={!doc || zoom >= ZOOM.at(-1)!}
          onClick={() => setZoom(step(zoom, true))}
        >
          <ZoomIn size={18} />
        </button>
        <button
          className="icon-btn"
          title={tr`Scarica`}
          aria-label={tr`Scarica`}
          disabled={!file}
          onClick={() => file && saveWithLink(file, name)}
        >
          <Download size={18} />
        </button>
        <button className="icon-btn" title={tr`Chiudi`} aria-label={tr`Chiudi`} onClick={leave}>
          <X size={19} />
        </button>
      </div>
      <div
        className="pdf-corpo"
        ref={body}
        tabIndex={0}
        autoFocus
        onScroll={(e) => setPage(pageAt(starts, e.currentTarget.scrollTop + e.currentTarget.clientHeight / 3))}
      >
        {error ? (
          <div className="pdf-avviso" role="alert">
            {error}
          </div>
        ) : key ? (
          <form
            className="pdf-avviso"
            onSubmit={(e) => {
              e.preventDefault();
              const p = String(new FormData(e.currentTarget).get('chiave') ?? '');
              setKey(null);
              key.answer(p);
            }}
          >
            <Lock size={26} />
            <label htmlFor="pdf-chiave">
              {key.wrongPassword ? tr`Password sbagliata. Riprova.` : tr`Questo PDF è protetto da password.`}
            </label>
            <input id="pdf-chiave" name="chiave" className="input" type="password" autoComplete="off" autoFocus />
            <button className="btn primary">{tr`Apri`}</button>
          </form>
        ) : !doc || !scale ? (
          <div className="pdf-avviso">
            <div className="spinner" role="status" aria-label={tr`Apro il PDF…`} />
          </div>
        ) : (
          doc.sizes.map((p, i) => (
            <Page
              key={i}
              doc={doc}
              i={i}
              w={p.w * ofPage(p.w)}
              h={p.h * ofPage(p.w)}
              scale={ofPage(p.w)}
              size={size}
              go={go}
              mail={mail}
            />
          ))
        )}
      </div>
    </dialog>,
    document.body,
  );
}

/** One page: drawn when it comes near, forgotten when it goes away, or a long document would fill the memory. */
function Page({
  doc,
  i,
  w,
  h,
  scale,
  size,
  go,
  mail,
}: {
  doc: LoadedPdf;
  i: number;
  w: number;
  h: number;
  scale: number;
  size: (i: number, w: number, h: number) => void;
  go: (n: number) => void;
  mail: { current: (m: string) => void };
}) {
  const where = useRef<HTMLDivElement>(null);
  const [nearby, setNearby] = useState(false);
  const [sheet, setSheet] = useState<PDFPageProxy | null>(null);
  const { pdf, engine } = doc;
  useEffect(() => {
    const e = where.current!;
    const o = new IntersectionObserver(([x]) => setNearby(x!.isIntersecting), {
      root: e.parentElement,
      rootMargin: '100% 0px',
    });
    o.observe(e);
    return () => o.disconnect();
  }, []);
  useEffect(() => {
    if (!nearby) return;
    let cancelled = false;
    pdf.getPage(i + 1).then(
      (p) => {
        if (cancelled) return;
        const v = p.getViewport({ scale: 1 });
        size(i, v.width, v.height);
        setSheet(p);
      },
      () => undefined,
    );
    return () => {
      cancelled = true;
    };
  }, [nearby, pdf, i, size]);
  useEffect(() => {
    if (!nearby || !sheet) return;
    // A moment of calm: zooming quickly must not draw every step.
    let v: { stop: () => void } | undefined;
    const t = setTimeout(() => (v = engine.draw(pdf, sheet, where.current!, scale, go, (m) => mail.current(m))), 60);
    return () => {
      clearTimeout(t);
      v?.stop();
    };
  }, [nearby, sheet, scale, pdf, engine, go, mail]);
  useEffect(() => {
    if (nearby) return;
    where.current!.replaceChildren();
    sheet?.cleanup();
  }, [nearby, sheet]);
  return (
    <div
      className="pdf-pagina"
      ref={where}
      role="group"
      aria-label={tr`Pagina ${i + 1} di ${pdf.numPages}`}
      style={{ width: w, height: h }}
    />
  );
}
