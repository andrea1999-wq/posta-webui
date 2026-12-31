import {
  CalendarClock,
  Eye,
  EyeOff,
  Link,
  Maximize2,
  Minimize2,
  Paperclip,
  Send,
  Sparkles,
  Trash2,
  X,
} from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { AccountView, AttachmentView, ComposePayload, MessageRef, SendResult } from '../../../../shared/types';
import { api } from '../../core/api';
import { DRIVES, putLink, removeLink, type FileInLink } from '../bigFiles';
import { withAttachments, fitting, tooMuch } from '../attachmentLimit';
import { Autosalva, type SaveState } from '../autosave';
import { confirm, pick } from '../../core/dialogs';
import { askLink } from '../links';
import { followMailbox, swapSignature } from '../../signatures/choose';
import { OfficeNote } from '../../signatures/components/OfficeNote';
import { SignatureMenu } from '../../signatures/components/SignatureMenu';
import { formatSize, LANGUAGE } from '../../core/util';
import { AssistantPanel } from './AssistantPanel';
import { BigFiles } from './BigFiles';
import { ReplyMenu } from '../../answers/components/ReplyMenu';
import { WaitMenu } from '../../answers/components/WaitMenu';
import { answerBy } from '../../answers/waiting';
import { AddressInput } from './Recipients';
import { SnoozeMenu } from '../../list/components/SnoozeMenu';
import { NOW, tr } from '../../core/language';
import { TRACKING, type Tracking } from './ComposerParts';
import { Toolbar } from './Toolbar';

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

interface Props {
  init: ComposerInit;
  accounts: AccountView[];
  /** Each mailbox's signature, ready to go under the text. */
  signature: (accountId: string, kind: 'fresh' | 'reply') => string;
  onClose: () => void;
  onToast: (msg: string, error?: boolean) => void;
  /** A draft changed: the lists must be read again. */
  onChanged: () => void;
  /** `attachments`: how the message leaves, "with 2 attachments (4.2 MB)". */
  onSent: (result: SendResult, answering: MessageRef | null, attachments: string) => void;
  /** Seconds to cancel the send (from the settings). */
  undoSeconds: number;
  /** Asks about the reading pixel at every send, unless its button has already been used. */
  askPixel: boolean;
  /** Mirrors the unsaved-changes state, so browser Back can ask before discarding. */
  dirtyRef?: { current: boolean };
  /** For whoever closes from outside (Back button): throws away the autosave too. */
  discardRef?: { current: () => void };
}

export function Composer({
  init,
  accounts,
  signature,
  onClose,
  onToast,
  onSent,
  onChanged,
  undoSeconds,
  askPixel,
  dirtyRef,
  discardRef,
}: Props) {
  const [accountId, setAccountId] = useState(init.accountId);
  const [to, setTo] = useState(init.to);
  const [cc, setCc] = useState(init.cc);
  const [bcc, setBcc] = useState(init.bcc);
  const [showCc, setShowCc] = useState(!!(init.cc || init.bcc));
  const [subject, setSubject] = useState(init.subject);
  const [files, setFiles] = useState<File[]>([]);
  /** Bytes the attachments can weigh in all; null: not known (yet), and the server has the last word. */
  const [large, setLarge] = useState<{ files: File[]; reason: string } | null>(null);
  /** Files gone to Drive or OneDrive: the message carries their link. */
  const [link, setLink] = useState<FileInLink[]>([]);
  /** Files whose link is in no draft and no message sent. */
  const orphans = useRef<string[]>([]);
  const [limit, setLimit] = useState<number | null>(null);
  const [fwd, setFwd] = useState<AttachmentView[]>(init.forwardAttachments);
  const [fwdSource, setFwdSource] = useState<MessageRef | null>(init.forwardFrom);
  const [draft, setDraft] = useState<MessageRef | null>(init.replaceDraft);
  const [busy, setBusy] = useState<'send' | 'draft' | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** Chosen with the button; null: not yet, and then it's off. Never by default. */
  const [pixel, setPixel] = useState<Tracking | null>(null);
  const traced = pixel ?? 'no';
  /** Days after which to be told, if nobody has answered. */
  const [wait, setWait] = useState(0);
  const [maximized, setMaximized] = useState(false);
  const [assistant, setAssistant] = useState(false);
  // A resumed message isn't safe anywhere else yet.
  const [dirty, setDirty] = useState(!!init.autosave);
  const [saveState, setSaveState] = useState<SaveState>({ kind: 'fermo' });
  const editor = useRef<HTMLDivElement>(null);
  const kind = init.inReplyTo || init.forwardFrom ? 'reply' : 'fresh';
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

  /** The signature put under the text by itself. */
  const under = useRef(signature(init.accountId, kind));
  useEffect(() => {
    const block = signature(accountId, kind);
    // The signatures can arrive after one has begun to write. A draft keeps the one it was saved with.
    if (block === under.current || !editor.current) return;
    if (!init.replaceDraft && !init.autosave) followMailbox(editor.current, under.current, block);
    under.current = block;
  }, [signature, accountId, kind, init]);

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
  const edits = useRef(0);
  const snapshot = useRef<() => Parameters<typeof api.putAutosave>[1]>(null!);
  snapshot.current = () => ({
    accountId,
    to,
    cc,
    bcc,
    subject,
    html: area.current?.innerHTML ?? '',
    inReplyTo: init.inReplyTo,
    references: init.references,
    forwardFrom: fwdSource,
    forwardAttachments: fwd,
    replaceDraft: draft,
    answering: init.answering,
    files: files.map((f) => f.name),
  });
  const [auto] = useState(() => new Autosalva(() => api.putAutosave(autoId, snapshot.current()), setSaveState));
  const changed = () => {
    edits.current++;
    auto.changed();
  };
  const firstTime = useRef(fields);
  useEffect(() => {
    if (firstTime.current === fields) return;
    firstTime.current = fields;
    // After "Save draft" the fields change but there's nothing to save.
    if (!unsaved) return;
    edits.current++;
    auto.changed();
  }, [fields, unsaved, auto]);
  useEffect(() => {
    area.current = editor.current;
    // On a phone an app in the background can vanish without warning.
    const saveWhenHidden = () => document.visibilityState === 'hidden' && void auto.atOnce();
    document.addEventListener('visibilitychange', saveWhenHidden);
    window.addEventListener('pagehide', saveWhenHidden);
    return () => {
      document.removeEventListener('visibilitychange', saveWhenHidden);
      window.removeEventListener('pagehide', saveWhenHidden);
      // Closed without the user deciding it (session expired, another message opened): the last text is saved.
      void auto.atOnce();
    };
  }, [auto]);
  /** The user no longer wants it. */
  const discard = () => {
    void auto
      .stop()
      .then(() => api.deleteAutosave(autoId))
      .catch(() => {});
    // Nobody will get these links: the files must not stay there for nothing.
    for (const f of orphans.current) void api.cancelUpload(f).catch(() => {});
  };
  if (discardRef) discardRef.current = discard;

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
        ? {
            ...fwdSource,
            indices: fwd.filter((a) => !a.part).map((a) => a.index),
            parts: fwd.flatMap((a) => (a.part ? [a.part] : [])),
          }
        : null,
    replaceDraft: draft,
    answering: init.answering,
    autosave: autoId,
  });

  const weight = [...files, ...fwd].reduce((n, f) => n + f.size, 0);
  const attachments = withAttachments(files.length + fwd.length, weight);
  useEffect(() => {
    let live = true;
    setLimit(null);
    if (accountId)
      api.sendLimit(accountId).then(
        (r) => live && setLimit(r.files),
        () => {},
      );
    return () => void (live = false);
  }, [accountId]);
  const pixelQuestion = (sending = false) =>
    pick(
      tr`Vuoi sapere se viene aperto?`,
      TRACKING(sending),
      tr`Chi blocca le immagini non risulta. Nell'Unione Europea di regola serve il consenso di chi riceve.`,
    );
  const send = async (at?: Date) => {
    if (busy) return;
    if (![to, cc, bcc].some((x) => x.trim())) return setError(tr`Aggiungi almeno un destinatario`);
    const tooHeavy = tooMuch(weight, limit);
    if (tooHeavy) return setError(tooHeavy);
    // Asked every time, if so chosen and the button wasn't used: without an answer nothing leaves.
    const trace = askPixel && !pixel ? await pixelQuestion(true) : traced;
    if (!trace) return;
    setBusy('send');
    setError(null);
    // An autosave arriving after the send would offer a message already sent.
    await auto.stop();
    try {
      const res = await api.send(
        {
          ...payload(),
          track: trace !== 'no',
          trackNotice: trace === 'avviso',
          undoSeconds,
          sendAt: at?.toISOString() ?? null,
          awaitUntil: answerBy(at?.getTime() ?? Date.now() + undoSeconds * 1000, wait),
        },
        files,
      );
      onClose();
      onSent(res, init.answering, attachments);
    } catch (err) {
      auto.resume(true);
      setError((err as Error).message);
    } finally {
      setBusy(null);
    }
  };

  const saveDraft = async () => {
    setBusy('draft');
    setError(null);
    await auto.stop();
    const before = edits.current;
    let again = true;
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
      again = edits.current !== before;
      setDirty(again);
      setSaveState({ kind: 'fermo' });
      setBaseline(JSON.stringify([to, cc, bcc, subject, accountId, remainingFiles]));
      orphans.current = [];
      onToast(tr`Bozza salvata`);
      onChanged();
    } catch (err) {
      setError((err as Error).message);
    } finally {
      auto.resume(again);
      setBusy(null);
    }
  };

  const close = async () => {
    if (unsaved && !(await confirm(tr`Buttare questo messaggio?`, tr`Butta via`, { danger: true }))) return;
    discard();
    onClose();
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
        <button
          className="icon-btn desktop-only"
          title={maximized ? tr`Riduci` : tr`Ingrandisci`}
          onClick={() => setMaximized((m) => !m)}
        >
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
            under.current = signature(e.target.value, kind);
            if (editor.current) followMailbox(editor.current, signature(accountId, kind), under.current);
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
      <Toolbar editor={editor} onLink={() => void askLink(editor.current, setError)} onError={setError} />
      <div className="editor">
        {/* Quoted mail is server-sanitized; the container's CSS containment keeps any
            positioned content from escaping the editor area. */}
        <div
          ref={editor}
          className="editor-content"
          contentEditable
          suppressContentEditableWarning
          onInput={() => {
            setDirty(true);
            changed();
          }}
        />
      </div>
      {(files.length > 0 || fwd.length > 0 || link.length > 0) && (
        <div className="composer-attachments">
          {fwd.map((a) => (
            <span className="attachment" key={`f${a.index}`}>
              <Paperclip size={13} />
              <span className="fname">{a.filename}</span>
              <span className="fsize">{formatSize(a.size)}</span>
              <button
                className="remove"
                title={tr`Togli`}
                onClick={() => setFwd((list) => list.filter((x) => x !== a))}
              >
                <X size={13} />
              </button>
            </span>
          ))}
          {files.map((f, i) => (
            <span className="attachment" key={`u${i}`}>
              <Paperclip size={13} />
              <span className="fname">{f.name}</span>
              <span className="fsize">{formatSize(f.size)}</span>
              <button
                className="remove"
                title={tr`Togli`}
                onClick={() => setFiles((list) => list.filter((x) => x !== f))}
              >
                <X size={13} />
              </button>
            </span>
          ))}
          {link.map((f) => (
            <span className="attachment" key={f.id}>
              <Link size={13} />
              <span className="fname">{f.name}</span>
              <span className="fsize">{DRIVES[f.kind]}</span>
              <button
                className="remove"
                title={tr`Togli il link ed elimina il file da ${DRIVES[f.kind]}`}
                onClick={() => {
                  if (editor.current) removeLink(editor.current, f.url);
                  setLink((l) => l.filter((x) => x !== f));
                  changed();
                  orphans.current = orphans.current.filter((x) => x !== f.id);
                  void api.cancelUpload(f.id).catch((err: Error) => setError(err.message));
                }}
              >
                <X size={13} />
              </button>
            </span>
          ))}
          {limit !== null && weight > 0 && (
            <span
              className={`peso ${weight > limit ? 'error-text' : 'muted'}`}
            >{tr`${formatSize(weight)} su ${formatSize(limit)}`}</span>
          )}
        </div>
      )}
      {large && (
        <BigFiles
          files={large.files}
          reason={large.reason}
          email={accounts.find((a) => a.id === accountId)?.email ?? ''}
          onClose={() => setLarge(null)}
          onDone={(l) => {
            if (editor.current) putLink(editor.current, l);
            orphans.current.push(...l.map((x) => x.id));
            setLink((x) => [...x, ...l]);
            setLarge(null);
            setDirty(true);
            changed();
          }}
        />
      )}
      <OfficeNote accountId={accountId} />
      {assistant && (
        <AssistantPanel
          editor={editor}
          accountId={accountId}
          answering={init.answering}
          onClose={() => setAssistant(false)}
          onUsed={() => {
            setDirty(true);
            changed();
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
            const { inside, outside, error } = fitting(picked, weight, limit);
            setFiles((f) => [...f, ...inside]);
            setError(null);
            if (error) setLarge({ files: outside, reason: error });
            e.target.value = '';
          }}
        />
        <button className="icon-btn" title={tr`Allega file`} onClick={() => fileInput.current?.click()}>
          <Paperclip size={17} />
        </button>
        <button
          type="button"
          className={`icon-btn ${assistant ? 'active' : ''}`}
          title={tr`Assistente: scrivi o migliora il testo`}
          aria-expanded={assistant}
          onClick={() => setAssistant((x) => !x)}
        >
          <Sparkles size={17} />
        </button>
        <SignatureMenu
          accountId={accountId}
          onPick={(html) => {
            if (!editor.current) return;
            swapSignature(editor.current, html);
            setDirty(true);
            changed();
          }}
        />
        <ReplyMenu
          editor={editor}
          accountId={accountId}
          to={to}
          subject={subject}
          onError={setError}
          onUsed={() => {
            setDirty(true);
            changed();
          }}
        />
        <WaitMenu days={wait} onPick={setWait} />
        <button
          type="button"
          className={`icon-btn ${traced === 'no' ? '' : 'active'}`}
          title={
            traced === 'no'
              ? tr`Pixel di lettura: spento`
              : traced === 'avviso'
                ? tr`Pixel di lettura: acceso, con avviso`
                : tr`Pixel di lettura: acceso, nascosto`
          }
          aria-pressed={traced !== 'no'}
          onClick={() => void pixelQuestion().then((x) => x && setPixel(x))}
        >
          {traced === 'no' ? <EyeOff size={17} /> : <Eye size={17} />}
        </button>
        {error ? (
          <span className="grow error-text">{error}</span>
        ) : (
          <span className={`grow ${saveState.kind === 'errore' ? 'error-text' : 'muted'}`} role="status">
            {busy === 'send' && attachments
              ? tr`Invio…` + ' ' + attachments
              : saveState.kind === 'salvato'
                ? tr`Salvato alle ${saveState.at.toLocaleTimeString(LANGUAGE, NOW)}`
                : saveState.kind === 'errore'
                  ? tr`Non salvato, riprovo`
                  : ''}
          </span>
        )}
        <button className="icon-btn" title={tr`Butta via`} onClick={close}>
          <Trash2 size={16} />
        </button>
      </div>
    </div>
  );
}
