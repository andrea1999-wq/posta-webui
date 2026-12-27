import { useQuery } from '@tanstack/react-query';
import { ArrowLeft, Download, ImageOff, Printer, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { createPortal } from 'react-dom';
import type { AttachmentView, MessageRef } from '../../../shared/types';
import { api } from '../api';
import { useStretto, type ResolvedTheme } from '../hooks';
import { tr } from '../language';
import { stampa } from '../print';
import { displayName, formatFullDate, refKey } from '../util';
import { MessageFrame } from './MessageFrame';
import { AttachmentChip, TextBody } from './Reader';
import { Destinatari } from './Recipients';

export type Lettore = 'eml' | 'pdf';

/** Which attachments open here. PDFs need the browser's own reader, and room: on phones they are downloaded as before. */
export function lettorePer(a: Pick<AttachmentView, 'filename' | 'mimeType'>, stretto: boolean, leggePdf = globalThis.navigator?.pdfViewerEnabled !== false): Lettore | null {
  if (a.mimeType === 'message/rfc822' || /\.eml$/i.test(a.filename)) return 'eml';
  if (a.mimeType === 'application/pdf' || /\.pdf$/i.test(a.filename)) return leggePdf && !stretto ? 'pdf' : null;
  return null;
}

interface Aperto {
  allegato: AttachmentView;
  url: string;
  tipo: Lettore;
}

/** The attachments under a message: a click reads messages and PDFs here, the rest is downloaded. */
export function Attachments({ msgRef, list, theme, onMailto }: { msgRef: MessageRef; list: AttachmentView[]; theme: ResolvedTheme; onMailto: (mailto: string) => void }) {
  const [aperto, setAperto] = useState<{ radice: AttachmentView; tipo: Lettore } | null>(null);
  if (!list.length) return null;
  return (
    <>
      <Elenco list={list} url={(a) => api.attachmentUrl(msgRef, a)} onApri={(radice, tipo) => setAperto({ radice, tipo })} />
      {aperto && <AttachmentViewer key={refKey(msgRef)} msgRef={msgRef} radice={aperto.radice} tipo={aperto.tipo} theme={theme} onMailto={onMailto} onClose={() => setAperto(null)} />}
    </>
  );
}

function Elenco({ list, url, onApri }: { list: AttachmentView[]; url: (a: AttachmentView) => string; onApri: (a: AttachmentView, tipo: Lettore) => void }) {
  const stretto = useStretto();
  return (
    <div className="attachments">
      {list.map((a) => {
        const tipo = lettorePer(a, stretto);
        return <AttachmentChip key={a.index} url={url(a)} attachment={a} onApri={tipo ? () => onApri(a, tipo) : undefined} />;
      })}
    </div>
  );
}

function AttachmentViewer({ msgRef, radice, tipo, theme, onMailto, onClose }: { msgRef: MessageRef; radice: AttachmentView; tipo: Lettore; theme: ResolvedTheme; onMailto: (mailto: string) => void; onClose: () => void }) {
  // One on top of the other: a message can carry other messages.
  const [pila, setPila] = useState<(Aperto & { dentro: number[] })[]>([{ allegato: radice, tipo, dentro: [], url: api.attachmentUrl(msgRef, radice) }]);
  const ora = pila[pila.length - 1]!;
  const indietro = pila.length > 1 ? () => setPila((p) => p.slice(0, -1)) : undefined;
  useEffect(() => {
    const esc = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.stopPropagation();
      if (indietro) indietro();
      else onClose();
    };
    document.addEventListener('keydown', esc, true);
    return () => document.removeEventListener('keydown', esc, true);
  });
  const urlDi = (a: AttachmentView) => api.attachmentUrl(msgRef, radice, [...ora.dentro, a.index]);
  return createPortal(
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className={`dialog lettore ${ora.tipo}`} role="dialog" aria-modal="true" aria-label={ora.allegato.filename}>
        <div className="dialog-head">
          {indietro && (
            <button className="icon-btn" onClick={indietro} title={tr`Indietro`} aria-label={tr`Indietro`}>
              <ArrowLeft size={17} />
            </button>
          )}
          <h2 title={ora.allegato.filename}>{ora.allegato.filename}</h2>
          <a className="icon-btn" href={ora.url} download={ora.allegato.filename} title={tr`Scarica`} aria-label={tr`Scarica`}>
            <Download size={17} />
          </a>
          <button className="icon-btn" onClick={onClose} title={tr`Chiudi`} aria-label={tr`Chiudi`}>
            <X size={17} />
          </button>
        </div>
        {ora.tipo === 'pdf' ? (
          <iframe key={ora.url} className="lettore-pdf" title={ora.allegato.filename} src={`${ora.url}&view=pdf`} />
        ) : (
          <MessaggioAllegato
            key={ora.url}
            url={ora.url}
            theme={theme}
            onMailto={(m) => {
              onClose();
              onMailto(m);
            }}
            elenco={(list) => <Elenco list={list} url={urlDi} onApri={(a, t) => setPila((p) => [...p, { allegato: a, tipo: t, dentro: [...ora.dentro, a.index], url: urlDi(a) }])} />}
          />
        )}
      </div>
    </div>,
    document.body,
  );
}

export function MessaggioAllegato({ url, theme, onMailto, elenco }: { url: string; theme: ResolvedTheme; onMailto: (mailto: string) => void; elenco: (l: AttachmentView[]) => React.ReactNode }) {
  const [immagini, setImmagini] = useState(false);
  const q = useQuery({ queryKey: ['attached', url, immagini], queryFn: () => api.attachedMessage(url, immagini), staleTime: Infinity, retry: false });
  const m = q.data;
  if (q.error)
    return (
      <div className="dialog-body">
        <div className="error-text">{(q.error as Error).message}</div>
      </div>
    );
  if (!m)
    return (
      <div className="dialog-body" role="status">
        <div className="spinner" /> {tr`Carico…`}
      </div>
    );
  const allegati = m.attachments.filter((a) => !a.inline || !m.html);
  return (
    <div className="dialog-body">
      <div className="lettore-testa">
        <div className="grow">
          <h3>{m.subject || tr`(senza oggetto)`}</h3>
          <div>
            {displayName(m.from[0]) || tr`(mittente sconosciuto)`} {m.from[0]?.name && <span className="muted">&lt;{m.from[0].address}&gt;</span>}
          </div>
          <div className="msg-to">
            <Destinatari to={m.to} cc={m.cc} />
          </div>
          {m.date && <div className="muted">{formatFullDate(m.date)}</div>}
        </div>
        <button className="icon-btn" onClick={() => stampa(m)} title={tr`Stampa`} aria-label={tr`Stampa`}>
          <Printer size={17} />
        </button>
      </div>
      {m.html && m.remoteContentBlocked > 0 && !m.remoteContentLoaded && (
        <div className="notice">
          <ImageOff size={16} />
          <span className="grow">{tr`Contenuti esterni bloccati (${m.remoteContentBlocked}) per proteggere la tua privacy.`}</span>
          <button className="btn" onClick={() => setImmagini(true)}>
            {tr`Mostra immagini`}
          </button>
        </div>
      )}
      {allegati.length > 0 && elenco(allegati)}
      {m.html ? (
        <div className="msg-frame-wrap">
          <MessageFrame html={m.html} css={m.css} mode={theme === 'light' ? 'light' : 'dark'} designed={m.htmlStyle === 'designed'} themeKey={theme} />
        </div>
      ) : (
        <TextBody text={m.text ?? ''} onMailto={onMailto} />
      )}
    </div>
  );
}
