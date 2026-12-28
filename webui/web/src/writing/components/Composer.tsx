import {
  Bold,
  CalendarClock,
  Eye,
  EyeOff,
  Italic,
  Link,
  List,
  ListOrdered,
  Maximize2,
  Minimize2,
  Paperclip,
  Quote,
  RemoveFormatting,
  Send,
  Strikethrough,
  Trash2,
  Underline,
  X,
} from 'lucide-react';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import type { AccountView, AttachmentView, ComposePayload, MessageRef, SendResult } from '../../../../shared/types';
import { api } from '../../core/api';
import { DISCHI, mettiLink, togliLink, type FileInLink } from '../bigFiles';
import { conAllegati, entrano, troppo } from '../attachmentLimit';
import { Autosalva, type StatoSalvataggio } from '../autosave';
import { conferma, scegli, scrivi, type Scelta } from '../../core/dialogs';
import { cambiaFirma } from '../replies';
import { formatAddress, formatSize, LINGUA } from '../../core/util';
import { FileGrandi } from './BigFiles';
import { AddressInput } from './Recipients';
import { SnoozeMenu } from '../../list/components/SnoozeMenu';
import { ORA, tr } from '../../core/language';

export interface ComposerInit {
  accountId: string;
  to: string;
  cc: string;
  bcc: string;
  subject: string;
  html: string;
  inReplyTo: string | null;
  references: string[];
  forwardFrom: MessageRef | null;
  forwardAttachments: AttachmentView[];
  replaceDraft: MessageRef | null;
  answering: MessageRef | null;
  /** Resumed from an autosave: its id. */
  autosave?: string;
}

type Traccia = 'no' | 'nascosto' | 'avviso';
const TRACCIA = (invia: boolean): Scelta<Traccia>[] => [
  { valore: 'no', testo: invia ? tr`No, invia e basta` : tr`No, senza pixel`, nota: tr`Nessun tracciamento.`, icona: invia ? <Send size={18} /> : <EyeOff size={18} /> },
  { valore: 'nascosto', testo: tr`Sì, nascosto`, nota: tr`Chi riceve non viene avvisato, ma può scoprirlo.`, icona: <EyeOff size={18} /> },
  { valore: 'avviso', testo: tr`Sì, con un avviso`, nota: tr`Una riga in fondo al messaggio lo dice a chi riceve.`, icona: <Eye size={18} /> },
];

function Tool({ title, cmd, arg, children, onRun }: { title: string; cmd?: string; arg?: string; children: ReactNode; onRun?: () => void }) {
  return (
    <button
      type="button"
      className="icon-btn"
      title={title}
      onMouseDown={(e) => {
        e.preventDefault(); // keep the editor selection
        if (onRun) onRun();
        // execCommand is deprecated but remains the only dependency-free rich text primitive.
        else if (cmd) document.execCommand(cmd, false, arg);
      }}
    >
      {children}
    </button>
  );
}

interface Props {
  init: ComposerInit;
  accounts: AccountView[];
  /** Each mailbox's signature. */
  firma: (accountId: string) => string;
  onClose: () => void;
  onToast: (msg: string, error?: boolean) => void;
  /** A draft changed: the lists must be read again. */
  onChanged: () => void;
  /** `allegati`: how the message leaves, "with 2 attachments (4.2 MB)". */
  onSent: (result: SendResult, answering: MessageRef | null, allegati: string) => void;
  /** Seconds to cancel the send (from the settings). */
  undoSeconds: number;
  /** Asks about the reading pixel at every send; otherwise there is a button for it. */
  chiediPixel: boolean;
  /** Mirrors the unsaved-changes state, so browser Back can ask before discarding. */
  dirtyRef?: { current: boolean };
  /** For whoever closes from outside (Back button): throws away the autosave too. */
  discardRef?: { current: () => void };
}

export function Composer({ init, accounts, firma, onClose, onToast, onSent, onChanged, undoSeconds, chiediPixel, dirtyRef, discardRef }: Props) {
  const [accountId, setAccountId] = useState(init.accountId);
  const [to, setTo] = useState(init.to);
  const [cc, setCc] = useState(init.cc);
  const [bcc, setBcc] = useState(init.bcc);
  const [showCc, setShowCc] = useState(!!(init.cc || init.bcc));
  const [subject, setSubject] = useState(init.subject);
  const [files, setFiles] = useState<File[]>([]);
  /** Bytes the attachments can weigh in all; null: not known (yet), and the server has the last word. */
  const [grandi, setGrandi] = useState<{ files: File[]; motivo: string } | null>(null);
  /** Files gone to Drive or OneDrive: the message carries their link. */
  const [link, setLink] = useState<FileInLink[]>([]);
  /** Files whose link is in no draft and no message sent. */
  const orfani = useRef<string[]>([]);
  const [limite, setLimite] = useState<number | null>(null);
  const [fwd, setFwd] = useState<AttachmentView[]>(init.forwardAttachments);
  const [fwdSource, setFwdSource] = useState<MessageRef | null>(init.forwardFrom);
  const [draft, setDraft] = useState<MessageRef | null>(init.replaceDraft);
  const [busy, setBusy] = useState<'send' | 'draft' | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** Chosen with the button. Always off at the start: never by default. */
  const [pixel, setPixel] = useState<Traccia>('no');
  const [maximized, setMaximized] = useState(false);
  // A resumed message isn't safe anywhere else yet.
  const [dirty, setDirty] = useState(!!init.autosave);
  const [salvataggio, setSalvataggio] = useState<StatoSalvataggio>({ tipo: 'fermo' });
  const editor = useRef<HTMLDivElement>(null);
  const fileInput = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (editor.current) editor.current.innerHTML = init.html;
    if (init.to) {
      editor.current?.focus();
      // Place the caret at the start (above any quoted text).
      const sel = window.getSelection();
      if (sel && editor.current) {
        sel.collapse(editor.current, 0);
      }
    }
  }, [init.html, init.to]);

  // Unsaved changes: editor input since the last save, or header fields that differ from the last
  // saved (or initial) values.
  const fields = JSON.stringify([to, cc, bcc, subject, accountId, files.length]);
  const [baseline, setBaseline] = useState(fields);
  const unsaved = dirty || fields !== baseline;
  useEffect(() => {
    if (dirtyRef) dirtyRef.current = unsaved;
  }, [unsaved, dirtyRef]);

  const [autoId] = useState(() => init.autosave ?? crypto.randomUUID());
  /** Like `editor`, but stays even while the window closes, when React has already let the other go. */
  const area = useRef<HTMLDivElement | null>(null);
  /** How many changes: tells whether more was written while a request was travelling. */
  const modifiche = useRef(0);
  const adesso = useRef<() => Parameters<typeof api.putAutosave>[1]>(null!);
  adesso.current = () => ({
    accountId, to, cc, bcc, subject, html: area.current?.innerHTML ?? '', inReplyTo: init.inReplyTo, references: init.references,
    forwardFrom: fwdSource, forwardAttachments: fwd, replaceDraft: draft, answering: init.answering, files: files.map((f) => f.name),
  });
  const [auto] = useState(() => new Autosalva(() => api.putAutosave(autoId, adesso.current()), setSalvataggio));
  const cambiato = () => {
    modifiche.current++;
    auto.cambiato();
  };
  const primaVolta = useRef(fields);
  useEffect(() => {
    if (primaVolta.current === fields) return;
    primaVolta.current = fields;
    // After "Save draft" the fields change but there's nothing to save.
    if (!unsaved) return;
    modifiche.current++;
    auto.cambiato();
  }, [fields, unsaved, auto]);
  useEffect(() => {
    area.current = editor.current;
    // On a phone an app in the background can vanish without warning.
    const nascosta = () => document.visibilityState === 'hidden' && void auto.subito();
    document.addEventListener('visibilitychange', nascosta);
    window.addEventListener('pagehide', nascosta);
    return () => {
      document.removeEventListener('visibilitychange', nascosta);
      window.removeEventListener('pagehide', nascosta);
      // Closed without the user deciding it (session expired, another message opened): the last text is saved.
      void auto.subito();
    };
  }, [auto]);
  /** The user no longer wants it. */
  const scarta = () => {
    void auto.ferma().then(() => api.deleteAutosave(autoId)).catch(() => {});
    // Nobody will get these links: the files must not stay there for nothing.
    for (const f of orfani.current) void api.cancelUpload(f).catch(() => {});
  };
  if (discardRef) discardRef.current = scarta;

  const payload = (): ComposePayload => ({
    accountId,
    to,
    cc,
    bcc,
    subject,
    html: editor.current?.innerHTML ?? '',
    inReplyTo: init.inReplyTo,
    references: init.references,
    forwardFrom:
      fwdSource && fwd.length
        ? { ...fwdSource, indices: fwd.filter((a) => !a.part).map((a) => a.index), parts: fwd.flatMap((a) => (a.part ? [a.part] : [])) }
        : null,
    replaceDraft: draft,
    answering: init.answering,
    autosave: autoId,
  });

  const peso = [...files, ...fwd].reduce((n, f) => n + f.size, 0);
  const allegati = conAllegati(files.length + fwd.length, peso);
  useEffect(() => {
    let vivo = true;
    setLimite(null);
    if (accountId) api.sendLimit(accountId).then((r) => vivo && setLimite(r.files), () => {});
    return () => void (vivo = false);
  }, [accountId]);
  const domandaPixel = () => scegli(tr`Vuoi sapere se viene aperto?`, TRACCIA(chiediPixel), tr`Chi blocca le immagini non risulta. Nell'Unione Europea di regola serve il consenso di chi riceve.`);
  const send = async (at?: Date) => {
    if (busy) return;
    if (![to, cc, bcc].some((x) => x.trim())) return setError(tr`Aggiungi almeno un destinatario`);
    const pesano = troppo(peso, limite);
    if (pesano) return setError(pesano);
    // Asked every time, if so chosen: without an answer nothing leaves.
    const traccia = chiediPixel ? await domandaPixel() : pixel;
    if (!traccia) return;
    setBusy('send');
    setError(null);
    // An autosave arriving after the send would offer a message already sent.
    await auto.ferma();
    try {
      const res = await api.send({ ...payload(), track: traccia !== 'no', trackNotice: traccia === 'avviso', undoSeconds, sendAt: at?.toISOString() ?? null }, files);
      onClose();
      onSent(res, init.answering, allegati);
    } catch (err) {
      auto.riprendi(true);
      setError((err as Error).message);
    } finally {
      setBusy(null);
    }
  };

  const saveDraft = async () => {
    setBusy('draft');
    setError(null);
    await auto.ferma();
    const prima = modifiche.current;
    let ancora = true;
    try {
      const res = await api.saveDraft(payload(), files);
      let remainingFiles = files.length;
      if (res.draft) {
        setDraft(res.draft);
        // Attachments now live in the saved draft (the previous one was replaced), so future
        // saves and the final send carry them over from there.
        if (files.length || fwd.length) {
          const saved = await api.message(res.draft, 'block');
          setFwdSource(res.draft);
          setFwd(saved.attachments.filter((a) => !a.inline));
          setFiles([]);
          remainingFiles = 0;
        }
      }
      // What was written meanwhile isn't in the draft.
      ancora = modifiche.current !== prima;
      setDirty(ancora);
      setSalvataggio({ tipo: 'fermo' });
      setBaseline(JSON.stringify([to, cc, bcc, subject, accountId, remainingFiles]));
      orfani.current = [];
      onToast(tr`Bozza salvata`);
      onChanged();
    } catch (err) {
      setError((err as Error).message);
    } finally {
      auto.riprendi(ancora);
      setBusy(null);
    }
  };

  const close = async () => {
    if (unsaved && !(await conferma(tr`Buttare questo messaggio?`, tr`Butta via`, { pericolo: true }))) return;
    scarta();
    onClose();
  };

  const addLink = async () => {
    // While typing the address the text selection is lost: it's restored afterwards.
    const sel = window.getSelection();
    const dove = sel?.rangeCount && editor.current?.contains(sel.anchorNode) ? sel.getRangeAt(0).cloneRange() : null;
    const url = await scrivi(tr`Indirizzo del link`, 'https://…', tr`Aggiungi`);
    if (!url) return;
    editor.current?.focus();
    if (dove) {
      sel!.removeAllRanges();
      sel!.addRange(dove);
    }
    if (!/^(https?:\/\/|mailto:)/i.test(url.trim())) {
      setError(tr`I link devono iniziare con https://, http:// o mailto:`);
      return;
    }
    document.execCommand('createLink', false, url.trim());
  };

  return (
    <div
      className={`composer ${maximized ? 'maximized' : ''}`}
      onKeyDown={(e) => {
        if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
          e.preventDefault();
          void send();
        }
        if (e.key === 'Escape') void close();
      }}
    >
      <div className="composer-head">
        <span className="title">{subject || tr`Nuovo messaggio`}</span>
        <button className="icon-btn desktop-only" title={maximized ? tr`Riduci` : tr`Ingrandisci`} onClick={() => setMaximized((m) => !m)}>
          {maximized ? <Minimize2 size={16} /> : <Maximize2 size={16} />}
        </button>
        <button className="icon-btn" title={tr`Chiudi`} onClick={close}>
          <X size={17} />
        </button>
      </div>
      <div className="field">
        <label>{tr`Da`}</label>
        <select
          value={accountId}
          onChange={(e) => {
            if (editor.current) cambiaFirma(editor.current, firma(accountId), firma(e.target.value), !init.inReplyTo && !init.forwardFrom);
            setAccountId(e.target.value);
          }}
        >
          {accounts.map((a) => (
            <option key={a.id} value={a.id}>
              {a.displayName ? `${a.displayName} <${a.email}>` : a.email}
              {a.name !== a.email && ` · ${a.name}`}
            </option>
          ))}
        </select>
      </div>
      <AddressInput
        label={tr`A`}
        value={to}
        onChange={setTo}
        extra={
          !showCc && (
            <button className="toggle" onClick={() => setShowCc(true)}>
              {tr`Cc/Ccn`}
            </button>
          )
        }
      />
      {showCc && <AddressInput label="Cc" value={cc} onChange={setCc} />}
      {showCc && <AddressInput label={tr`Ccn`} value={bcc} onChange={setBcc} />}
      <div className="field">
        <label>{tr`Oggetto`}</label>
        <input value={subject} onChange={(e) => setSubject(e.target.value)} />
      </div>
      <div className="toolbar">
        <Tool title={tr`Grassetto`} cmd="bold">
          <Bold size={15} />
        </Tool>
        <Tool title={tr`Corsivo`} cmd="italic">
          <Italic size={15} />
        </Tool>
        <Tool title={tr`Sottolineato`} cmd="underline">
          <Underline size={15} />
        </Tool>
        <Tool title={tr`Barrato`} cmd="strikeThrough">
          <Strikethrough size={15} />
        </Tool>
        <span className="sep" />
        <Tool title={tr`Elenco puntato`} cmd="insertUnorderedList">
          <List size={15} />
        </Tool>
        <Tool title={tr`Elenco numerato`} cmd="insertOrderedList">
          <ListOrdered size={15} />
        </Tool>
        <Tool title={tr`Citazione`} cmd="formatBlock" arg="blockquote">
          <Quote size={15} />
        </Tool>
        <Tool title={tr`Link`} onRun={addLink}>
          <Link size={15} />
        </Tool>
        <span className="sep" />
        <Tool title={tr`Togli formattazione`} cmd="removeFormat">
          <RemoveFormatting size={15} />
        </Tool>
      </div>
      <div className="editor">
        {/* Quoted mail is server-sanitized; the container's CSS containment keeps any
            positioned content from escaping the editor area. */}
        <div ref={editor} className="editor-content" contentEditable suppressContentEditableWarning onInput={() => {
            setDirty(true);
            cambiato();
          }} />
      </div>
      {(files.length > 0 || fwd.length > 0 || link.length > 0) && (
        <div className="composer-attachments">
          {fwd.map((a) => (
            <span className="attachment" key={`f${a.index}`}>
              <Paperclip size={13} />
              <span className="fname">{a.filename}</span>
              <span className="fsize">{formatSize(a.size)}</span>
              <button className="remove" title={tr`Togli`} onClick={() => setFwd((list) => list.filter((x) => x !== a))}>
                <X size={13} />
              </button>
            </span>
          ))}
          {files.map((f, i) => (
            <span className="attachment" key={`u${i}`}>
              <Paperclip size={13} />
              <span className="fname">{f.name}</span>
              <span className="fsize">{formatSize(f.size)}</span>
              <button className="remove" title={tr`Togli`} onClick={() => setFiles((list) => list.filter((x) => x !== f))}>
                <X size={13} />
              </button>
            </span>
          ))}
          {link.map((f) => (
            <span className="attachment" key={f.id}>
              <Link size={13} />
              <span className="fname">{f.name}</span>
              <span className="fsize">{DISCHI[f.kind]}</span>
              <button
                className="remove"
                title={tr`Togli il link ed elimina il file da ${DISCHI[f.kind]}`}
                onClick={() => {
                  if (editor.current) togliLink(editor.current, f.url);
                  setLink((l) => l.filter((x) => x !== f));
                  cambiato();
                  orfani.current = orfani.current.filter((x) => x !== f.id);
                  void api.cancelUpload(f.id).catch((err: Error) => setError(err.message));
                }}
              >
                <X size={13} />
              </button>
            </span>
          ))}
          {limite !== null && peso > 0 && <span className={`peso ${peso > limite ? 'error-text' : 'muted'}`}>{tr`${formatSize(peso)} su ${formatSize(limite)}`}</span>}
        </div>
      )}
      {grandi && (
        <FileGrandi
          files={grandi.files}
          motivo={grandi.motivo}
          email={accounts.find((a) => a.id === accountId)?.email ?? ''}
          onClose={() => setGrandi(null)}
          onFatto={(l) => {
            if (editor.current) mettiLink(editor.current, l);
            orfani.current.push(...l.map((x) => x.id));
            setLink((x) => [...x, ...l]);
            setGrandi(null);
            setDirty(true);
            cambiato();
          }}
        />
      )}
      <div className="composer-foot">
        <div className="send-group">
          <button className="btn primary" onClick={() => void send()} disabled={busy !== null}>
            <Send size={15} /> {busy === 'send' ? tr`Invio…` : tr`Invia`}
          </button>
          <SnoozeMenu
            up
            iconSize={16}
            icon={<CalendarClock size={16} />}
            buttonClass="btn primary"
            title={tr`Programma l'invio`}
            heading={tr`Invia`}
            confirmLabel={tr`Programma`}
            disabled={busy !== null}
            onSnooze={(at) => void send(at)}
          />
        </div>
        <button className="btn" onClick={() => void saveDraft()} disabled={busy !== null}>
          {busy === 'draft' ? tr`Salvo…` : tr`Salva bozza`}
        </button>
        <input
          ref={fileInput}
          type="file"
          multiple
          hidden
          onChange={(e) => {
            const picked = Array.from(e.target.files ?? []);
            const { dentro, fuori, errore } = entrano(picked, peso, limite);
            setFiles((f) => [...f, ...dentro]);
            setError(null);
            if (errore) setGrandi({ files: fuori, motivo: errore });
            e.target.value = '';
          }}
        />
        <button className="icon-btn" title={tr`Allega file`} onClick={() => fileInput.current?.click()}>
          <Paperclip size={17} />
        </button>
        {!chiediPixel && (
          <button
            className={`icon-btn ${pixel === 'no' ? '' : 'active'}`}
            title={pixel === 'no' ? tr`Pixel di lettura: spento` : pixel === 'avviso' ? tr`Pixel di lettura: acceso, con avviso` : tr`Pixel di lettura: acceso, nascosto`}
            aria-pressed={pixel !== 'no'}
            onClick={() => void domandaPixel().then((x) => x && setPixel(x))}
          >
            {pixel === 'no' ? <EyeOff size={17} /> : <Eye size={17} />}
          </button>
        )}
        {error ? <span className="grow error-text">{error}</span> : (
          <span className={`grow ${salvataggio.tipo === 'errore' ? 'error-text' : 'muted'}`} role="status">
            {busy === 'send' && allegati ? tr`Invio…` + ' ' + allegati : salvataggio.tipo === 'salvato' ? tr`Salvato alle ${salvataggio.ora.toLocaleTimeString(LINGUA, ORA)}` : salvataggio.tipo === 'errore' ? tr`Non salvato, riprovo` : ''}
          </span>
        )}
        <button className="icon-btn" title={tr`Butta via`} onClick={close}>
          <Trash2 size={16} />
        </button>
      </div>
    </div>
  );
}
