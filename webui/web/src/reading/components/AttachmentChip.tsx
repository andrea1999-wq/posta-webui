import { Check, CircleAlert, Download, FolderDown, Eye, LoaderCircle, Paperclip, ReceiptText } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { AttachmentView, MessageDetail } from '../../../../shared/types';
import { formatSize } from '../../core/util';
import { appAndroid } from '../../core/devices';
import { pdfPage } from '../openAfter';
import { downloadFile, downloadLabel, downloadPercent, type DownloadState } from '../download';
import { pendingParts, type InlineImageState } from '../../writing/inlineImages';
import { tr } from '../../core/language';

/**
 * The attachments to list under a message: everything except inline images that are shown in
 * the body. An inline image of a large message that couldn't be shown stays downloadable here.
 */
export function listedAttachments(
  d: Pick<MessageDetail, 'attachments' | 'partial' | 'html'>,
  images: ReadonlyMap<string, InlineImageState>,
): AttachmentView[] {
  if (!d.partial || !d.html) return d.attachments;
  const inBody = new Set(pendingParts(d.html));
  return d.attachments.filter((a) => !a.part || !inBody.has(a.part) || images.get(a.part)?.status === 'failed');
}

/**
 * An attachment to download. The server first fetches the whole message from the mail server, so
 * the chip shows that it's working, then the progress, then that the file was saved (or why not).
 */
export function AttachmentChip({
  url,
  attachment: a,
  initialState = { status: 'idle' },
  onOpen,
  onInvoice,
  label: chipLabel,
  permission,
}: {
  url: string;
  attachment: AttachmentView;
  /** Asked before touching it: false if there's a virus and the user thinks better of it. */ permission?: () => Promise<boolean>;
  /** Shown instead of the file name. */ label?: string;
  initialState?: DownloadState;
  /** It can be read here: the download becomes a button of its own. */ onOpen?: () => void;
  /** The PDF carries an electronic invoice too: it has its own button. */ onInvoice?: () => void;
}) {
  const [state, setState] = useState<DownloadState>(initialState);
  const resetTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(resetTimer.current), []);
  const active = state.status === 'preparing' || state.status === 'receiving';
  const label = downloadLabel(state);
  const pct = downloadPercent(state);
  const start = async () => {
    if (active || (permission && !(await permission()))) return;
    clearTimeout(resetTimer.current);
    const page = pdfPage(url, a);
    void downloadFile(url, a.filename, (s) => {
      setState(s);
      // If it took so long that the browser no longer ties it to the click, it stays in the downloads.
      if (s.status === 'done' && page) window.open(page, '_blank');
      // "Saved" and errors fade back to the normal chip after a while.
      if (s.status === 'done' || s.status === 'error')
        resetTimer.current = setTimeout(() => setState({ status: 'idle' }), s.status === 'done' ? 4000 : 8000);
    });
  };
  const title =
    state.status === 'error'
      ? tr`${a.filename} non scaricato: ${state.message}`
      : active
        ? tr`Scarico ${a.filename}…`
        : `${a.filename} (${a.mimeType})`;
  const download = (
    <a
      className={`attachment ${onOpen ? 'solo-scarica ' : ''}${active ? 'downloading' : ''} ${state.status === 'done' ? 'saved' : ''} ${state.status === 'error' ? 'failed' : ''}`}
      href={url}
      download={a.filename}
      title={onOpen && title.startsWith(a.filename) && state.status === 'idle' ? tr`Scarica` : title}
      aria-label={onOpen && tr`Scarica`}
      aria-busy={active}
      onClick={(e) => {
        // Modified clicks (new tab, save as…) keep the browser's own behaviour.
        // The Android app downloads from the link: a file created in the page can't be saved there.
        if (appAndroid(navigator.userAgent)) return;
        if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
        e.preventDefault();
        void start();
      }}
    >
      {pct !== null && <span className="attachment-progress" style={{ width: `${pct}%` }} />}
      {!onOpen && (
        <>
          {chipLabel ? <FolderDown size={14} /> : <Paperclip size={14} />}
          <span className="fname">{chipLabel ?? a.filename}</span>
        </>
      )}
      {(!onOpen || label) && (
        <span className="fsize" aria-live="polite">
          {label ?? formatSize(a.size)}
        </span>
      )}
      {active ? (
        <LoaderCircle size={14} className="spin" />
      ) : state.status === 'done' ? (
        <Check size={14} className="ok" />
      ) : state.status === 'error' ? (
        <CircleAlert size={14} className="err" />
      ) : (
        <Download size={14} className="muted" />
      )}
    </a>
  );
  if (!onOpen) return download;
  return (
    <span className="attachment-coppia">
      <button className="attachment" onClick={onOpen} title={tr`Apri ${a.filename}`}>
        <Paperclip size={14} />
        <span className="fname">{a.filename}</span>
        <span className="fsize">{formatSize(a.size)}</span>
        <Eye size={14} className="muted" />
      </button>
      {onInvoice && (
        <button
          className="attachment solo-scarica"
          onClick={onInvoice}
          title={tr`Vedi la fattura`}
          aria-label={tr`Vedi la fattura`}
        >
          <ReceiptText size={14} />
        </button>
      )}
      {download}
    </span>
  );
}
