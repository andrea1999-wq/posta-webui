import { ArrowLeft, Save } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { ReadyReply, ReadyReplyInput } from '../../../../shared/types';
import { confirm } from '../../core/dialogs';
import { tr } from '../../core/language';
import { addresses } from '../../signatures/office';
import { useFields } from '../../signatures/useFields';
import { Toolbar } from '../../writing/components/Toolbar';
import { askLink } from '../../writing/links';
import { REPLY_FIELDS, useReplyChanges } from '../replies';

/** Writing a ready-made reply. */
export function ReplyEditor({
  reply,
  shared,
  onBack,
}: {
  reply: ReadyReply | ReadyReplyInput;
  shared: boolean;
  onBack: () => void;
}) {
  const changes = useReplyChanges(shared);
  const editor = useRef<HTMLDivElement>(null);
  const [name, setName] = useState(reply.name);
  const [senders, setSenders] = useState((reply.senders ?? []).join(', '));
  const [dirty, setDirty] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const put = useFields(editor, () => setDirty(true));
  useEffect(() => {
    editor.current!.innerHTML = reply.html;
    // Only at the start: afterwards the text is in the editor.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const save = async () => {
    setBusy(true);
    setError('');
    try {
      await changes.save({
        ...reply,
        name,
        html: editor.current!.innerHTML,
        senders: shared ? addresses(senders) : [],
      });
      onBack();
    } catch (err) {
      setError((err as Error).message);
      setBusy(false);
    }
  };
  const back = async () => {
    if (!dirty || (await confirm(tr`Uscire senza salvare?`, tr`Esci`, { danger: true }))) onBack();
  };
  return (
    <div className="signature-editor">
      <div className="signature-head">
        <button type="button" className="icon-btn" title={tr`Torna alle risposte pronte`} onClick={() => void back()}>
          <ArrowLeft size={18} />
        </button>
        <input
          className="input"
          aria-label={tr`Nome`}
          placeholder={tr`Nome, per esempio “Invio del preventivo”`}
          maxLength={80}
          value={name}
          onChange={(e) => {
            setName(e.target.value);
            setDirty(true);
          }}
        />
        <button type="button" className="btn primary" disabled={busy} onClick={() => void save()}>
          <Save size={16} /> {tr`Salva`}
        </button>
      </div>
      {error && (
        <div role="alert" className="error-text">
          {error}
        </div>
      )}
      {shared && (
        <div>
          <label className="label" htmlFor="reply-senders">{tr`Per chi scrive da`}</label>
          <input
            id="reply-senders"
            className="input"
            placeholder="@example.com, anna@example.com"
            value={senders}
            onChange={(e) => {
              setSenders(e.target.value);
              setDirty(true);
            }}
          />
          <div className="hint">{tr`Un dominio o singoli indirizzi. Vuoto vale per tutti.`}</div>
        </div>
      )}
      <div>
        <span className="label">{tr`Metti un dato`}</span>
        <div className="signature-tools">
          {REPLY_FIELDS.map(([label, mark]) => (
            <button
              key={mark}
              type="button"
              className="btn office-field"
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => put(mark)}
            >
              {label}
            </button>
          ))}
        </div>
        <div className="hint">{tr`Si compilano da soli quando usi la risposta. Ruolo, reparto e gli altri dati della persona li scrive chi gestisce il server.`}</div>
      </div>
      <div className="signature-paper">
        <Toolbar editor={editor} onLink={() => void askLink(editor.current, setError)} onError={setError} />
        <div className="editor">
          {/* From the server, which cleaned it. */}
          <div
            ref={editor}
            className="editor-content"
            role="textbox"
            aria-multiline="true"
            aria-label={tr`Testo della risposta`}
            contentEditable
            suppressContentEditableWarning
            onInput={() => setDirty(true)}
          />
        </div>
      </div>
    </div>
  );
}
