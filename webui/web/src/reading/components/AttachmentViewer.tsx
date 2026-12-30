import { useQuery } from '@tanstack/react-query';
import { ArrowLeft, Download, ImageOff, Printer, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { createPortal } from 'react-dom';
import type { AttachedMessage, AttachmentView, MessageRef } from '../../../../shared/types';
import { api } from '../../core/api';
import type { ResolvedTheme } from '../../core/hooks';
import { tr } from '../../core/language';
import { ePdf, usePdfInside } from '../openAfter';
import { nomeStampa, stampa } from '../print';
import { displayName, formatFullDate, refKey } from '../../core/util';
import { FatturaAllegata } from './InvoiceView';
import { MessageFrame } from './MessageFrame';
import { PdfReader } from './PdfReader';
import { AttachmentChip } from './AttachmentChip';
import { TextBody } from './MessageParts';
import { Destinatari } from '../../writing/components/Recipients';

export type Lettore = 'eml' | 'pdf' | 'fattura';

/** Which attachments open here. */
export function lettorePer(a: Pick<AttachmentView, 'filename' | 'mimeType' | 'invoice'>, pdfInside = true): Lettore | null {
  if (a.mimeType === 'message/rfc822' || /\.eml$/i.test(a.filename)) return 'eml';
  if (pdfInside && ePdf(a)) return 'pdf';
  return a.invoice ? 'fattura' : null;
}

interface Aperto {
  allegato: AttachmentView;
  url: string;
  tipo: Lettore;
}

/** The attachments under a message: a click reads messages and PDFs here, the rest is downloaded. */
export function Attachments({ msgRef, inside, list, subject, theme, onMailto, permesso }: { /** The attached message these belong to, instead of the message itself. */ inside?: AttachmentView; /** Of the attachments of the message, by name: false leaves them closed. */ permesso?: (nomi: string[]) => Promise<boolean>; msgRef: MessageRef; list: AttachmentView[]; subject: string; theme: ResolvedTheme; onMailto: (mailto: string) => void }) {
  const [aperto, setAperto] = useState<{ radice: AttachmentView; tipo: Lettore } | null>(null);
  if (!list.length) return null;
  return (
    <>
      <Elenco permesso={permesso} list={list} url={(a) => (inside ? api.attachmentUrl(msgRef, inside, [a.index]) : api.attachmentUrl(msgRef, a))} onApri={(radice, tipo) => setAperto({ radice, tipo })} tutti={inside ? undefined : { url: api.attachmentsZipUrl(msgRef, list, subject), nome: nomeStampa(subject) }} />
      {aperto && <AttachmentViewer key={refKey(msgRef)} msgRef={msgRef} inside={inside} radice={aperto.radice} tipo={aperto.tipo} theme={theme} onMailto={onMailto} onClose={() => setAperto(null)} />}
    </>
  );
}

export function Elenco({ list, url, onApri, tutti, permesso }: { permesso?: (nomi: string[]) => Promise<boolean>; list: AttachmentView[]; url: (a: AttachmentView) => string; onApri: (a: AttachmentView, tipo: Lettore) => void; /** From two on, all together: a page can't create a folder, so it's a .zip with the folder inside. */ tutti?: { url: string; nome: string } }) {
  const pdfInside = usePdfInside();
  const apri = (a: AttachmentView, tipo: Lettore) => void (permesso?.([a.filename]) ?? Promise.resolve(true)).then((si) => si && onApri(a, tipo));
  return (
    <div className="attachments">
      {list.map((a) => {
        const tipo = lettorePer(a, pdfInside);
        return <AttachmentChip key={a.index} url={url(a)} attachment={a} permesso={permesso && (() => permesso([a.filename]))} onApri={tipo ? () => apri(a, tipo) : undefined} onFattura={a.invoice && tipo === 'pdf' ? () => apri(a, 'fattura') : undefined} />;
      })}
      {tutti && list.length > 1 && <AttachmentChip key="tutti" permesso={permesso && (() => permesso(list.map((a) => a.filename)))} url={tutti.url} etichetta={tr`Scarica tutti`} attachment={{ index: -1, filename: `${tutti.nome}.zip`, mimeType: 'application/zip', size: list.reduce((n, a) => n + a.size, 0), inline: false, contentId: null }} />}
    </div>
  );
}

function AttachmentViewer({ msgRef, inside, radice, tipo, theme, onMailto, onClose }: { msgRef: MessageRef; inside?: AttachmentView; radice: AttachmentView; tipo: Lettore; theme: ResolvedTheme; onMailto: (mailto: string) => void; onClose: () => void }) {
  /** The attachment to ask the server for, and the way down from there. */
  const fuori = inside ?? radice;
  const via = inside ? [radice.index] : [];
  // One on top of the other: a message can carry other messages.
  const [pila, setPila] = useState<(Aperto & { dentro: number[] })[]>([{ allegato: radice, tipo, dentro: via, url: api.attachmentUrl(msgRef, fuori, via) }]);
  const cima = pila[pila.length - 1]!;
  // A PDF takes the whole screen, over what it was opened from.
  const pdf = cima.tipo === 'pdf' ? cima : undefined;
  const sotto = pdf ? pila.slice(0, -1) : pila;
  const ora = sotto[sotto.length - 1];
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
  const scrivi = (m: string) => {
    onClose();
    onMailto(m);
  };
  const lettore = pdf && <PdfReader key={pdf.url} url={pdf.url} nome={pdf.allegato.filename} onMailto={scrivi} onClose={indietro ?? onClose} />;
  if (!ora) return lettore;
  const urlDi = (a: AttachmentView) => api.attachmentUrl(msgRef, fuori, [...ora.dentro, a.index]);
  const finestra = createPortal(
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
        {ora.tipo === 'fattura' ? (
          <FatturaAllegata key={ora.url} url={ora.url} />
        ) : (
          <MessaggioAllegato
            key={ora.url}
            url={ora.url}
            theme={theme}
            onMailto={scrivi}
            elenco={(list) => <Elenco list={list} url={urlDi} onApri={(a, t) => setPila((p) => [...p, { allegato: a, tipo: t, dentro: [...ora.dentro, a.index], url: urlDi(a) }])} />}
          />
        )}
      </div>
    </div>,
    document.body,
  );
  return (
    <>
      {finestra}
      {lettore}
    </>
  );
}

export function MessaggioAllegato({ url, load = (images) => api.attachedMessage(url, images), className = 'dialog-body', theme, onMailto, elenco }: { url: string; load?: (images: boolean) => Promise<AttachedMessage>; className?: string; theme: ResolvedTheme; onMailto: (mailto: string) => void; elenco: (l: AttachmentView[]) => React.ReactNode }) {
  const [immagini, setImmagini] = useState(false);
  const q = useQuery({ queryKey: ['attached', url, immagini], queryFn: () => load(immagini), staleTime: Infinity, retry: false });
  const m = q.data;
  if (q.error)
    return (
      <div className={className}>
        <div className="error-text">{(q.error as Error).message}</div>
      </div>
    );
  if (!m)
    return (
      <div className={className} role="status">
        <div className="spinner" /> {tr`Carico…`}
      </div>
    );
  const allegati = m.attachments.filter((a) => !a.inline || !m.html);
  return (
    <div className={className}>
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
