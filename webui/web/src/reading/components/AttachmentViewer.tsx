import { useQuery } from '@tanstack/react-query';
import { ArrowLeft, Download, ImageOff, Printer, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { createPortal } from 'react-dom';
import type { AttachedMessage, AttachmentView, MessageRef } from '../../../../shared/types';
import { api } from '../../core/api';
import type { ResolvedTheme } from '../../core/hooks';
import { tr } from '../../core/language';
import { ePdf, usePdfInside } from '../openAfter';
import { printName, print } from '../print';
import { displayName, formatFullDate, refKey } from '../../core/util';
import { AttachedInvoice } from './InvoiceView';
import { MessageFrame } from './MessageFrame';
import { PdfReader } from './PdfReader';
import { AttachmentChip } from './AttachmentChip';
import { TextBody } from './MessageParts';
import { Recipients } from '../../writing/components/Recipients';

export type PdfViewer = 'eml' | 'pdf' | 'fattura';

/** Which attachments open here. */
export function readerFor(
  a: Pick<AttachmentView, 'filename' | 'mimeType' | 'invoice'>,
  pdfInside = true,
): PdfViewer | null {
  if (a.mimeType === 'message/rfc822' || /\.eml$/i.test(a.filename)) return 'eml';
  if (pdfInside && ePdf(a)) return 'pdf';
  return a.invoice ? 'fattura' : null;
}

interface OpenState {
  attachment: AttachmentView;
  url: string;
  kind: PdfViewer;
}

/** The attachments under a message: a click reads messages and PDFs here, the rest is downloaded. */
export function Attachments({
  msgRef,
  inside,
  list,
  subject,
  theme,
  onMailto,
  permission,
}: {
  /** The attached message these belong to, instead of the message itself. */ inside?: AttachmentView;
  /** Of the attachments of the message, by name: false leaves them closed. */ permission?: (
    names: string[],
  ) => Promise<boolean>;
  msgRef: MessageRef;
  list: AttachmentView[];
  subject: string;
  theme: ResolvedTheme;
  onMailto: (mailto: string) => void;
}) {
  const [openPdf, setOpenPdf] = useState<{ root: AttachmentView; kind: PdfViewer } | null>(null);
  if (!list.length) return null;
  return (
    <>
      <MessageList
        permission={permission}
        list={list}
        url={(a) => (inside ? api.attachmentUrl(msgRef, inside, [a.index]) : api.attachmentUrl(msgRef, a))}
        onOpen={(root, kind) => setOpenPdf({ root, kind })}
        all={inside ? undefined : { url: api.attachmentsZipUrl(msgRef, list, subject), name: printName(subject) }}
      />
      {openPdf && (
        <AttachmentViewer
          key={refKey(msgRef)}
          msgRef={msgRef}
          inside={inside}
          root={openPdf.root}
          kind={openPdf.kind}
          theme={theme}
          onMailto={onMailto}
          onClose={() => setOpenPdf(null)}
        />
      )}
    </>
  );
}

export function MessageList({
  list,
  url,
  onOpen,
  all,
  permission,
}: {
  permission?: (names: string[]) => Promise<boolean>;
  list: AttachmentView[];
  url: (a: AttachmentView) => string;
  onOpen: (a: AttachmentView, kind: PdfViewer) => void;
  /** From two on, all together: a page can't create a folder, so it's a .zip with the folder inside. */ all?: {
    url: string;
    name: string;
  };
}) {
  const pdfInside = usePdfInside();
  const open = (a: AttachmentView, kind: PdfViewer) =>
    void (permission?.([a.filename]) ?? Promise.resolve(true)).then((yes) => yes && onOpen(a, kind));
  return (
    <div className="attachments">
      {list.map((a) => {
        const kind = readerFor(a, pdfInside);
        return (
          <AttachmentChip
            key={a.index}
            url={url(a)}
            attachment={a}
            permission={permission && (() => permission([a.filename]))}
            onOpen={kind ? () => open(a, kind) : undefined}
            onInvoice={a.invoice && kind === 'pdf' ? () => open(a, 'fattura') : undefined}
          />
        );
      })}
      {all && list.length > 1 && (
        <AttachmentChip
          key="tutti"
          permission={permission && (() => permission(list.map((a) => a.filename)))}
          url={all.url}
          label={tr`Scarica tutti`}
          attachment={{
            index: -1,
            filename: `${all.name}.zip`,
            mimeType: 'application/zip',
            size: list.reduce((n, a) => n + a.size, 0),
            inline: false,
            contentId: null,
          }}
        />
      )}
    </div>
  );
}

function AttachmentViewer({
  msgRef,
  inside,
  root,
  kind,
  theme,
  onMailto,
  onClose,
}: {
  msgRef: MessageRef;
  inside?: AttachmentView;
  root: AttachmentView;
  kind: PdfViewer;
  theme: ResolvedTheme;
  onMailto: (mailto: string) => void;
  onClose: () => void;
}) {
  /** The attachment to ask the server for, and the way down from there. */
  const outside = inside ?? root;
  const path = inside ? [root.index] : [];
  // One on top of the other: a message can carry other messages.
  const [stack, setStack] = useState<(OpenState & { inside: number[] })[]>([
    { attachment: root, kind, inside: path, url: api.attachmentUrl(msgRef, outside, path) },
  ]);
  const top = stack[stack.length - 1]!;
  // A PDF takes the whole screen, over what it was opened from.
  const pdf = top.kind === 'pdf' ? top : undefined;
  const below = pdf ? stack.slice(0, -1) : stack;
  const current = below[below.length - 1];
  const goBack = stack.length > 1 ? () => setStack((p) => p.slice(0, -1)) : undefined;
  useEffect(() => {
    const esc = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.stopPropagation();
      if (goBack) goBack();
      else onClose();
    };
    document.addEventListener('keydown', esc, true);
    return () => document.removeEventListener('keydown', esc, true);
  });
  const write = (m: string) => {
    onClose();
    onMailto(m);
  };
  const reader = pdf && (
    <PdfReader
      key={pdf.url}
      url={pdf.url}
      name={pdf.attachment.filename}
      onMailto={write}
      onClose={goBack ?? onClose}
    />
  );
  if (!current) return reader;
  const urlOf = (a: AttachmentView) => api.attachmentUrl(msgRef, outside, [...current.inside, a.index]);
  const dialog = createPortal(
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div
        className={`dialog lettore ${current.kind}`}
        role="dialog"
        aria-modal="true"
        aria-label={current.attachment.filename}
      >
        <div className="dialog-head">
          {goBack && (
            <button className="icon-btn" onClick={goBack} title={tr`Indietro`} aria-label={tr`Indietro`}>
              <ArrowLeft size={17} />
            </button>
          )}
          <h2 title={current.attachment.filename}>{current.attachment.filename}</h2>
          <a
            className="icon-btn"
            href={current.url}
            download={current.attachment.filename}
            title={tr`Scarica`}
            aria-label={tr`Scarica`}
          >
            <Download size={17} />
          </a>
          <button className="icon-btn" onClick={onClose} title={tr`Chiudi`} aria-label={tr`Chiudi`}>
            <X size={17} />
          </button>
        </div>
        {current.kind === 'fattura' ? (
          <AttachedInvoice key={current.url} url={current.url} />
        ) : (
          <AttachedMessageView
            key={current.url}
            url={current.url}
            theme={theme}
            onMailto={write}
            listing={(list) => (
              <MessageList
                list={list}
                url={urlOf}
                onOpen={(a, t) =>
                  setStack((p) => [
                    ...p,
                    { attachment: a, kind: t, inside: [...current.inside, a.index], url: urlOf(a) },
                  ])
                }
              />
            )}
          />
        )}
      </div>
    </div>,
    document.body,
  );
  return (
    <>
      {dialog}
      {reader}
    </>
  );
}

export function AttachedMessageView({
  url,
  load = (images) => api.attachedMessage(url, images),
  className = 'dialog-body',
  theme,
  onMailto,
  listing,
}: {
  url: string;
  load?: (images: boolean) => Promise<AttachedMessage>;
  className?: string;
  theme: ResolvedTheme;
  onMailto: (mailto: string) => void;
  listing: (l: AttachmentView[]) => React.ReactNode;
}) {
  const [images, setImages] = useState(false);
  const q = useQuery({
    queryKey: ['attached', url, images],
    queryFn: () => load(images),
    staleTime: Infinity,
    retry: false,
  });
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
  const attachments = m.attachments.filter((a) => !a.inline || !m.html);
  return (
    <div className={className}>
      <div className="lettore-testa">
        <div className="grow">
          <h3>{m.subject || tr`(senza oggetto)`}</h3>
          <div>
            {displayName(m.from[0]) || tr`(mittente sconosciuto)`}{' '}
            {m.from[0]?.name && <span className="muted">&lt;{m.from[0].address}&gt;</span>}
          </div>
          <div className="msg-to">
            <Recipients to={m.to} cc={m.cc} />
          </div>
          {m.date && <div className="muted">{formatFullDate(m.date)}</div>}
        </div>
        <button className="icon-btn" onClick={() => print(m)} title={tr`Stampa`} aria-label={tr`Stampa`}>
          <Printer size={17} />
        </button>
      </div>
      {m.html && m.remoteContentBlocked > 0 && !m.remoteContentLoaded && (
        <div className="notice">
          <ImageOff size={16} />
          <span className="grow">{tr`Contenuti esterni bloccati (${m.remoteContentBlocked}) per proteggere la tua privacy.`}</span>
          <button className="btn" onClick={() => setImages(true)}>
            {tr`Mostra immagini`}
          </button>
        </div>
      )}
      {attachments.length > 0 && listing(attachments)}
      {m.html ? (
        <div className="msg-frame-wrap">
          <MessageFrame
            html={m.html}
            css={m.css}
            mode={theme === 'light' ? 'light' : 'dark'}
            designed={m.htmlStyle === 'designed'}
            themeKey={theme}
          />
        </div>
      ) : (
        <TextBody text={m.text ?? ''} onMailto={onMailto} />
      )}
    </div>
  );
}
