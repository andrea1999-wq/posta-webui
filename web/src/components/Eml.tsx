import { useQuery } from '@tanstack/react-query';
import { Check, ChevronDown, ChevronUp, FileDown, FolderDown, ImageOff, LoaderCircle, Mail, MailWarning, Printer, ReceiptText, ShieldQuestion } from 'lucide-react';
import { useState } from 'react';
import type { AttachmentView, EmlDetail, MessageRef, Pec } from '../../../shared/types';
import { api, type AttachmentPlace } from '../api';
import { appAndroid, appSalva } from '../devices';
import { downloadFile, perApp, saveWithLink } from '../download';
import type { ResolvedTheme } from '../hooks';
import { IOS_HOME } from '../ios';
import { tr } from '../language';
import { exportPdf, print, printDocument, printTitle } from '../print';
import { displayName, formatFullDate, refKey } from '../util';
import { creaZip, nomeSicuro, nomiDiversi } from '../zip';
import { Invites } from './Invite';
import { InvoiceWindow } from './InvoiceWindow';
import { MessageFrame } from './MessageFrame';
import { isPdf, PdfReader } from './PdfReader';
import { AttachmentChip, TextBody } from './Reader';

/** As on the server (message.rs). */
export const isEml = (a: Pick<AttachmentView, 'filename' | 'mimeType'>) => a.mimeType === 'message/rfc822' || a.filename.toLowerCase().endsWith('.eml');
/** The server doesn't go deeper. */
const FONDO = 5;

/** The original message in a certified mail envelope. */
export const pecOriginal = (d: { pec?: Pec; attachments: AttachmentView[] }): AttachmentView | undefined =>
  d.pec && d.pec.kind !== 'receipt' ? (d.attachments.find((a) => a.filename.toLowerCase() === 'postacert.eml') ?? d.attachments.find(isEml)) : undefined;

export function pecLabel(p: Pec): string {
  if (p.kind === 'message') return tr`Posta certificata (PEC): questo è il messaggio originale, dentro la busta del gestore.`;
  if (p.kind === 'anomaly') return tr`Busta di anomalia PEC: il messaggio non arriva da una casella certificata.`;
  switch (p.receipt) {
    case 'accettazione': return tr`Ricevuta PEC: il gestore ha accettato il messaggio.`;
    case 'avvenuta-consegna': return tr`Ricevuta PEC: il messaggio è stato consegnato.`;
    case 'presa-in-carico': return tr`Ricevuta PEC: il gestore del destinatario ha preso in carico il messaggio.`;
    case 'non-accettazione': return tr`Ricevuta PEC: il gestore non ha accettato il messaggio.`;
    case 'preavviso-errore-consegna': return tr`Ricevuta PEC: il messaggio non risulta ancora consegnato.`;
    case 'rilevazione-virus': return tr`Ricevuta PEC: il messaggio è stato fermato per un virus.`;
    default: return tr`Ricevuta PEC: il messaggio non è stato consegnato.`;
  }
}

/** What the envelope declares. Never "certified" by us: the signature isn't verified, and anyone can write those headers. */
export function PecNotice({ pec, busta, onBusta }: { pec: Pec; busta: boolean; onBusta?: () => void }) {
  const male = pec.kind === 'anomaly' || (pec.kind === 'receipt' && !['accettazione', 'avvenuta-consegna', 'presa-in-carico'].includes(pec.receipt));
  return (
    <div className={`notice ${male ? 'warn' : ''}`}>
      {male ? <MailWarning size={16} /> : <ShieldQuestion size={16} />}
      <span className="grow">
        {pecLabel(pec)} <span className="muted">{tr`La firma del gestore non è verificata.`}</span>
      </span>
      {onBusta && (
        <button className="btn" aria-expanded={busta} onClick={onBusta}>
          {busta ? tr`Nascondi la busta` : tr`Mostra la busta`}
        </button>
      )}
    </div>
  );
}

export interface EmlPlace {
  msgRef: MessageRef;
  a: AttachmentPlace;
  inside: number[];
}

/** The message in an attached .eml. Its images only when asked: about who sent it we know nothing. */
export function useEml(msgRef: MessageRef, a: AttachmentPlace | undefined, inside: number[]) {
  const [images, setImages] = useState(false);
  const q = useQuery({
    queryKey: ['eml', refKey(msgRef), a?.part ?? a?.index, inside.join('.'), images],
    queryFn: () => api.eml(msgRef, a!, inside, images),
    enabled: !!a,
    staleTime: Infinity,
    retry: false,
    placeholderData: (prima: EmlDetail | undefined) => prima,
  });
  return { q, loadImages: () => setImages(true) };
}

/** Print and PDF, side by side. */
export function PrintButtons({ documento, titolo, className = '' }: { documento: () => string; titolo: string; className?: string }) {
  return (
    <>
      <button className={`icon-btn check-btn ${className}`} title={tr`Stampa`} aria-label={tr`Stampa`} onClick={(e) => { e.stopPropagation(); print(documento(), titolo); }}>
        <Printer size={17} />
      </button>
      <button className={`icon-btn check-btn ${className}`} title={tr`Esporta in PDF`} aria-label={tr`Esporta in PDF`} onClick={(e) => { e.stopPropagation(); void exportPdf(documento(), titolo); }}>
        <FileDown size={17} />
      </button>
    </>
  );
}

interface ViewProps extends EmlPlace {
  eml: ReturnType<typeof useEml>;
  theme: ResolvedTheme;
  paper: boolean;
  forceDark?: boolean;
  onMailto: (mailto: string) => void;
  /** Absent when the message around it already has them. */
  stampa?: boolean;
}

export function EmlView({ msgRef, a, inside, eml: { q, loadImages }, theme, paper, forceDark, onMailto, stampa }: ViewProps) {
  const d = q.data;
  if (q.error && !q.isFetching)
    return (
      <div className="banner error">
        <span className="grow">{(q.error as Error).message}</span>
        <button className="btn" onClick={() => void q.refetch()}>
          {tr`Riprova`}
        </button>
      </div>
    );
  if (!d) return <div className="center loading-message"><div className="spinner" /></div>;
  const allegati = d.attachments.filter((x) => !x.inline);
  return (
    <div className="eml">
      <div className="eml-testa">
        <div className="grow">
          <div className="eml-oggetto">{d.subject || tr`(senza oggetto)`}</div>
          {!d.invoice && <><div>
            {displayName(d.from[0]) || tr`(mittente sconosciuto)`} {d.from[0]?.name && <span className="muted">&lt;{d.from[0].address}&gt;</span>}
          </div>
          <div className="muted">
            {tr`a ${d.to.map(displayName).join(', ') || tr`(nascosti)`}`}
            {d.cc.length > 0 && ` · cc ${d.cc.map(displayName).join(', ')}`}
            {d.date && ` · ${formatFullDate(d.date)}`}
          </div></>}
          {d.invoice && <div className="muted">{tr`Mostrata com'è scritta nel file: conti, mittente e IBAN non sono verificati.`}</div>}
        </div>
        {stampa && <PrintButtons documento={() => printDocument(d)} titolo={printTitle(d)} />}
      </div>
      {d.html && d.remoteContentBlocked > 0 && !d.remoteContentLoaded && (
        <div className="notice">
          <ImageOff size={16} />
          <span className="grow">{tr`Contenuti esterni bloccati (${d.remoteContentBlocked}) per proteggere la tua privacy.`}</span>
          <button className="btn" disabled={q.isFetching} onClick={loadImages}>
            {tr`Solo per questa volta`}
          </button>
        </div>
      )}
      <Attachments msgRef={msgRef} subject={d.subject} list={allegati} at={(x) => ({ a, inside: [...inside, x.index] })} theme={theme} paper={paper} onMailto={onMailto} />
      {d.html ? (
        <div className={`msg-frame-wrap ${paper ? 'paper' : forceDark ? 'notte' : ''}`}>
          <MessageFrame html={d.html} css={d.css} mode={forceDark ? 'dark' : theme === 'light' ? 'light' : paper ? 'paper' : 'dark'} designed={d.htmlStyle === 'designed'} themeKey={theme} />
        </div>
      ) : (
        <TextBody text={d.text ?? ''} onMailto={onMailto} />
      )}
    </div>
  );
}

function Attached(p: Omit<ViewProps, 'eml' | 'stampa'>) {
  return <EmlView {...p} eml={useEml(p.msgRef, p.a, p.inside)} stampa />;
}

/**
 * All of them in a folder named after the message. The PC app makes it where files go; a browser can't make folders,
 * so there it is inside a ZIP. One that doesn't arrive stops everything: nobody would notice a missing file.
 */
function DownloadAll({ consent, subject, files }: { consent?:()=>Promise<boolean>; subject: string; files: { url: string; nome: string }[] }) {
  const [stato, setStato] = useState<{ fatti: number } | 'fatto' | { errore: string } | null>(null);
  const lavora = !!stato && stato !== 'fatto' && 'fatti' in stato;
  const parti = async () => {
    if (consent && !await consent()) return;
    if (lavora) return;
    const cartella = nomeSicuro(subject) || tr`Allegati`;
    const nomi = nomiDiversi(files.map((f) => f.nome), tr`allegato`);
    const dati: Uint8Array<ArrayBuffer>[] = [];
    for (const [i, f] of files.entries()) {
      setStato({ fatti: i });
      let errore = '';
      let b: Blob | undefined;
      await downloadFile(f.url, f.nome, (s) => s.status === 'error' && (errore = s.message), { save: (x) => (b = x) });
      if (!b) return setStato({ errore: tr`${f.nome} non scaricato: ${errore}` });
      dati.push(new Uint8Array(await b.arrayBuffer()));
    }
    const zip = `${cartella}.zip`;
    saveWithLink(creaZip(dati.map((d, i) => ({ nome: `${cartella}/${nomi[i]!}`, dati: d }))), appSalva(navigator.userAgent) ? perApp('cartella', zip) : zip);
    setStato('fatto');
    setTimeout(() => setStato((s) => (s === 'fatto' ? null : s)), 4000);
  };
  return (
    <>
      <button className="btn scarica-tutti" aria-busy={lavora} onClick={() => void parti()}>
        {lavora ? <LoaderCircle size={14} className="spin" /> : stato === 'fatto' ? <Check size={14} /> : <FolderDown size={14} />}{' '}
        <span aria-live="polite">{lavora ? tr`Scarico ${stato.fatti + 1} di ${files.length}…` : stato === 'fatto' ? tr`Salvati` : tr`Scarica tutti (${files.length})`}</span>
      </button>
      {stato && stato !== 'fatto' && 'errore' in stato && <span className="hint errore-scarico" role="alert">{stato.errore}</span>}
    </>
  );
}

/** The attachments of a message, also of one attached to it. Those that are messages can be read here. */
export function Attachments({ permesso, msgRef, subject, list, at, theme, paper, onMailto }: { permesso?: (names:string[])=>Promise<boolean>; msgRef: MessageRef; subject: string; list: AttachmentView[]; at: (a: AttachmentView) => Omit<EmlPlace, 'msgRef'>; theme: ResolvedTheme; paper: boolean; onMailto: (mailto: string) => void }) {
  const [aperti, setAperti] = useState<ReadonlySet<number>>(new Set());
  const [fattura, setFattura] = useState<AttachmentView | null>(null);
  const [pdf, setPdf] = useState<{ url: string; nome: string; gia?: Blob } | null>(null);
  // The apps open it with the reader of the device; an iPhone asks what to do with it.
  const daSe = !IOS_HOME && !appSalva(navigator.userAgent) && !appAndroid(navigator.userAgent);
  if (!list.length) return null;
  const gira = (i: number) =>
    setAperti((s) => {
      const n = new Set(s);
      if (!n.delete(i)) n.add(i);
      return n;
    });
  return (
    <>
      <div className="attachments">
        {list.map((x) => {
          const { a, inside } = at(x);
          const url = api.attachmentUrl(msgRef, a, inside);
          const dentro = (isEml(x) || x.invoice) && inside.length < FONDO;
          const apri = isPdf(x) ? () => setPdf({ url, nome: x.filename }) : dentro ? () => (x.invoice ? setFattura(x) : gira(x.index)) : undefined;
          return (
            <span className="allegato" key={x.index}>
              <AttachmentChip consent={permesso && (()=>permesso([x.filename]))} url={url} attachment={x} onOpen={apri} onSaved={isPdf(x) && daSe ? (gia) => setPdf({ url, nome: x.filename, gia }) : undefined} />
              {dentro && x.invoice && (
                <button className="icon-btn leggi-fattura" title={tr`Leggi fattura`} aria-label={tr`Leggi fattura`} aria-haspopup="dialog" onClick={async () => { if (!permesso || await permesso([x.filename])) setFattura(x); }}>
                  <ReceiptText size={18} />
                </button>
              )}
              {dentro && !x.invoice && (
                <button className="btn" aria-expanded={aperti.has(x.index)} onClick={async () => { if (aperti.has(x.index) || !permesso || await permesso([x.filename])) gira(x.index); }}>
                  <Mail size={14} /> {aperti.has(x.index) ? tr`Chiudi` : tr`Leggi`} {aperti.has(x.index) ? <ChevronUp size={14} /> : <ChevronDown size={14} />}
                </button>
              )}
            </span>
          );
        })}
        {list.length > 1 && !appAndroid(navigator.userAgent) && (
          <DownloadAll consent={permesso && (()=>permesso(list.map(x=>x.filename)))} subject={subject} files={list.map((x) => { const { a, inside } = at(x); return { url: api.attachmentUrl(msgRef, a, inside), nome: x.filename }; })} />
        )}
      </div>
      {pdf && <PdfReader {...pdf} onMailto={(m) => { setPdf(null); onMailto(m); }} onClose={() => setPdf(null)} />}
      {fattura && (
        <InvoiceWindow nome={fattura.filename} onClose={() => setFattura(null)}>
          <Attached msgRef={msgRef} {...at(fattura)} theme={theme} paper={paper} onMailto={(m) => { setFattura(null); onMailto(m); }} />
        </InvoiceWindow>
      )}
      <Invites msgRef={msgRef} list={list} at={at} />
      {list.filter((x) => aperti.has(x.index)).map((x) => <Attached key={x.index} msgRef={msgRef} {...at(x)} theme={theme} paper={paper} onMailto={onMailto} />)}
    </>
  );
}
