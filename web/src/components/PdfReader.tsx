import { Download, Lock, X, ZoomIn, ZoomOut } from 'lucide-react';
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import type { AttachmentView } from '../../../shared/types';
import { downloadFile, saveWithLink } from '../download';
import { tr } from '../language';
import type { PDFDocumentProxy, PDFPageProxy } from '../pdfDocument';
import { paginaA, passo, ZOOM } from '../pdfZoom';

export const isPdf = (a: Pick<AttachmentView, 'filename' | 'mimeType'>) => a.mimeType === 'application/pdf' || a.filename.toLowerCase().endsWith('.pdf');

type Motore = typeof import('../pdfDocument');
interface Pronto { motore: Motore; pdf: PDFDocumentProxy; misure: { w: number; h: number }[] }
const SPAZIO = 12;

/** Reads an attached PDF inside Posta, over everything else. */
export function PdfReader({ url, nome, gia, onMailto, onClose }: { url: string; nome: string; /** Just downloaded: no need to ask for it again. */ gia?: Blob; onMailto: (mailto: string) => void; onClose: () => void }) {
  const box = useRef<HTMLDialogElement>(null);
  const corpo = useRef<HTMLDivElement>(null);
  const [file, setFile] = useState<Blob | null>(null);
  const [doc, setDoc] = useState<Pronto | null>(null);
  const [errore, setErrore] = useState<string | null>(null);
  const [chiave, setChiave] = useState<{ di: (p: string) => void; sbagliata: boolean } | null>(null);
  const [zoom, setZoom] = useState(1);
  const [largo, setLargo] = useState(0);
  const [pagina, setPagina] = useState(0);
  const chiudi = useRef(onClose);
  chiudi.current = onClose;
  const mail = useRef(onMailto);
  mail.current = onMailto;

  // Back closes the PDF, not the message underneath: the entry added here is the one it consumes.
  useEffect(() => {
    const d = box.current!;
    d.showModal();
    window.history.pushState(window.history.state, '', window.location.href);
    const indietro = (e: PopStateEvent) => {
      e.stopImmediatePropagation();
      chiudi.current();
    };
    window.addEventListener('popstate', indietro, true);
    return () => window.removeEventListener('popstate', indietro, true);
  }, []);
  const esci = () => window.history.back();

  // Keys stay here: underneath are shortcuts that delete or archive.
  useEffect(() => {
    const tasti = (e: KeyboardEvent) => {
      if (document.querySelector('.overlay.domanda')) return;
      e.stopImmediatePropagation();
      if (e.key === 'Escape') {
        e.preventDefault();
        esci();
      } else if ((e.ctrlKey || e.metaKey) && ['+', '=', '-', '0'].includes(e.key)) {
        e.preventDefault();
        setZoom((z) => (e.key === '0' ? 1 : passo(z, e.key !== '-')));
      }
    };
    window.addEventListener('keydown', tasti, true);
    return () => window.removeEventListener('keydown', tasti, true);
  }, []);

  useEffect(() => {
    const stop = new AbortController();
    let lavoro: { destroy: () => Promise<void> } | undefined;
    void (async () => {
      const motore = import('../pdfDocument');
      motore.catch(() => undefined);
      let guasto = '';
      let b: Blob | undefined = gia;
      if (!b) await downloadFile(url, nome, (s) => s.status === 'error' && (guasto = s.message), { signal: stop.signal, save: (x) => (b = x) });
      if (stop.signal.aborted) return;
      if (!b) throw new Error(guasto);
      setFile(b);
      const m = await motore;
      const t = m.apriPdf(await b.arrayBuffer(), (di, sbagliata) => setChiave({ di, sbagliata }));
      lavoro = t;
      if (stop.signal.aborted) return void t.destroy();
      const pdf = await t.promise.catch((e: Error) => {
        console.info('PDF', e);
        throw new Error(tr`Questo PDF non si può mostrare: il file è rovinato o non è un PDF. Puoi comunque scaricarlo.`);
      });
      const prima = (await pdf.getPage(1)).getViewport({ scale: 1 });
      if (!stop.signal.aborted) setDoc({ motore: m, pdf, misure: Array.from({ length: pdf.numPages }, () => ({ w: prima.width, h: prima.height })) });
    })().catch((e: Error) => !stop.signal.aborted && setErrore(e.message || tr`Scaricamento non riuscito`));
    return () => {
      stop.abort();
      void lavoro?.destroy();
    };
  }, [url, nome, gia]);

  useLayoutEffect(() => {
    const c = corpo.current!;
    const o = new ResizeObserver(() => setLargo(c.clientWidth));
    o.observe(c);
    return () => o.disconnect();
  }, []);

  /** On its first look, a page says how big it really is. */
  const misura = useCallback((i: number, w: number, h: number) => {
    setDoc((d) => {
      const p = d?.misure[i];
      if (!d || !p || (Math.abs(p.w - w) < 0.5 && Math.abs(p.h - h) < 0.5)) return d;
      const misure = d.misure.slice();
      misure[i] = { w, h };
      return { ...d, misure };
    });
  }, []);

  /** At zoom 1 the first page is as wide as the window, without becoming a poster on a large screen. */
  const base = doc && largo ? Math.min(largo - 2 * SPAZIO, 900) / doc.misure[0]!.w : 0;
  const scala = base * zoom;
  // A page wider than the first gets smaller, instead of sticking out.
  const diPagina = useCallback((w: number) => Math.min(base, (largo - 2 * SPAZIO) / w) * zoom, [base, largo, zoom]);
  const inizi = useMemo(() => {
    let y = SPAZIO;
    return (doc?.misure ?? []).map((p) => {
      const qui = y;
      y += p.h * diPagina(p.w) + SPAZIO;
      return qui;
    });
  }, [doc, diPagina]);

  // Changing size keeps in sight what was in the middle.
  const primaScala = useRef(0);
  useLayoutEffect(() => {
    const c = corpo.current!;
    const k = primaScala.current ? scala / primaScala.current : 1;
    primaScala.current = scala;
    if (k === 1 || !scala) return;
    c.scrollTop = (c.scrollTop + c.clientHeight / 2) * k - c.clientHeight / 2;
    c.scrollLeft = (c.scrollLeft + c.clientWidth / 2) * k - c.clientWidth / 2;
  }, [scala]);

  const vai = useCallback((n: number) => corpo.current?.querySelectorAll('.pdf-pagina')[n]?.scrollIntoView({ block: 'start' }), []);

  return createPortal(
    <dialog ref={box} className="pdf" aria-label={nome} onCancel={(e) => e.preventDefault()}>
      <div className="pdf-testa">
        <div className="grow">
          <b title={nome}>{nome}</b>
          {doc && <span className="muted">{tr`Pagina ${pagina + 1} di ${doc.pdf.numPages}`}</span>}
        </div>
        <button className="icon-btn" title={tr`Rimpicciolisci`} aria-label={tr`Rimpicciolisci`} disabled={!doc || zoom <= ZOOM[0]!} onClick={() => setZoom(passo(zoom, false))}>
          <ZoomOut size={18} />
        </button>
        <button className="pdf-zoom" title={tr`Torna alla larghezza della finestra`} disabled={!doc} onClick={() => setZoom(1)}>
          {Math.round(zoom * 100)}%
        </button>
        <button className="icon-btn" title={tr`Ingrandisci`} aria-label={tr`Ingrandisci`} disabled={!doc || zoom >= ZOOM.at(-1)!} onClick={() => setZoom(passo(zoom, true))}>
          <ZoomIn size={18} />
        </button>
        <button className="icon-btn" title={tr`Scarica`} aria-label={tr`Scarica`} disabled={!file} onClick={() => file && saveWithLink(file, nome)}>
          <Download size={18} />
        </button>
        <button className="icon-btn" title={tr`Chiudi`} aria-label={tr`Chiudi`} onClick={esci}>
          <X size={19} />
        </button>
      </div>
      <div className="pdf-corpo" ref={corpo} tabIndex={0} autoFocus onScroll={(e) => setPagina(paginaA(inizi, e.currentTarget.scrollTop + e.currentTarget.clientHeight / 3))}>
        {errore ? (
          <div className="pdf-avviso" role="alert">{errore}</div>
        ) : chiave ? (
          <form
            className="pdf-avviso"
            onSubmit={(e) => {
              e.preventDefault();
              const p = String(new FormData(e.currentTarget).get('chiave') ?? '');
              setChiave(null);
              chiave.di(p);
            }}
          >
            <Lock size={26} />
            <label htmlFor="pdf-chiave">{chiave.sbagliata ? tr`Password sbagliata. Riprova.` : tr`Questo PDF è protetto da password.`}</label>
            <input id="pdf-chiave" name="chiave" className="input" type="password" autoComplete="off" autoFocus />
            <button className="btn primary">{tr`Apri`}</button>
          </form>
        ) : !doc || !scala ? (
          <div className="pdf-avviso"><div className="spinner" role="status" aria-label={tr`Apro il PDF…`} /></div>
        ) : (
          doc.misure.map((p, i) => <Pagina key={i} doc={doc} i={i} w={p.w * diPagina(p.w)} h={p.h * diPagina(p.w)} scala={diPagina(p.w)} misura={misura} vai={vai} mail={mail} />)
        )}
      </div>
    </dialog>,
    document.body,
  );
}

/** One page: drawn when it comes near, forgotten when it goes away, or a long document would fill the memory. */
function Pagina({ doc, i, w, h, scala, misura, vai, mail }: { doc: Pronto; i: number; w: number; h: number; scala: number; misura: (i: number, w: number, h: number) => void; vai: (n: number) => void; mail: { current: (m: string) => void } }) {
  const dove = useRef<HTMLDivElement>(null);
  const [vicina, setVicina] = useState(false);
  const [foglio, setFoglio] = useState<PDFPageProxy | null>(null);
  const { pdf, motore } = doc;
  useEffect(() => {
    const e = dove.current!;
    const o = new IntersectionObserver(([x]) => setVicina(x!.isIntersecting), { root: e.parentElement, rootMargin: '100% 0px' });
    o.observe(e);
    return () => o.disconnect();
  }, []);
  useEffect(() => {
    if (!vicina) return;
    let via = false;
    pdf.getPage(i + 1).then((p) => {
      if (via) return;
      const v = p.getViewport({ scale: 1 });
      misura(i, v.width, v.height);
      setFoglio(p);
    }, () => undefined);
    return () => {
      via = true;
    };
  }, [vicina, pdf, i, misura]);
  useEffect(() => {
    if (!vicina || !foglio) return;
    // A moment of calm: zooming quickly must not draw every step.
    let v: { ferma: () => void } | undefined;
    const t = setTimeout(() => (v = motore.disegna(pdf, foglio, dove.current!, scala, vai, (m) => mail.current(m))), 60);
    return () => {
      clearTimeout(t);
      v?.ferma();
    };
  }, [vicina, foglio, scala, pdf, motore, vai, mail]);
  useEffect(() => {
    if (vicina) return;
    dove.current!.replaceChildren();
    foglio?.cleanup();
  }, [vicina, foglio]);
  return <div className="pdf-pagina" ref={dove} role="group" aria-label={tr`Pagina ${i + 1} di ${pdf.numPages}`} style={{ width: w, height: h }} />;
}
