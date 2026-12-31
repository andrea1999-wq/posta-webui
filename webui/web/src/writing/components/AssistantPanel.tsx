import { Sparkles, X } from 'lucide-react';
import { useEffect, useRef, useState, type RefObject } from 'react';
import type { MessageRef } from '../../../../shared/types';
import { confirm } from '../../core/dialogs';
import { useMe } from '../../core/hooks';
import { tr } from '../../core/language';
import { putText, writtenSoFar } from '../assistant';
import { useAssistant } from '../useAssistant';
import { AssistantWait } from './AssistantWait';

const WISHES = [tr`Più breve`, tr`Più formale`, tr`Più cordiale`, tr`Correggi solo gli errori`];

/**
 * A reply written, or the text said better, by one's own assistant. It goes only through the connector (MCP): Posta leaves the request,
 * the assistant reads it and hands back a text. With the direct answer on (settings, assistants) the text goes straight into the message, and
 * can be taken back; off, or if one went on writing meanwhile, nothing changes until one says so.
 */
export function AssistantPanel({
  editor,
  accountId,
  answering,
  onUsed,
  onClose,
}: {
  editor: RefObject<HTMLDivElement | null>;
  accountId: string;
  answering: MessageRef | null;
  onUsed: () => void;
  onClose: () => void;
}) {
  const [wish, setWish] = useState('');
  const assistant = useAssistant();
  const { asked, help, busy, error, again } = assistant;
  const [some] = useState(() => !!editor.current && !!writtenSoFar(editor.current));
  const direct = useMe().data?.preferences.assistantDirect !== false;
  /** One's own text when it was asked: if it's still that, the answer can take its place. */
  const written = useRef('');
  /** Already in the message: who wrote it, the message before and after. */
  const [put, setPut] = useState<{ by: string; before: string; after: string } | null>(null);
  const use = (text: string) => {
    putText(editor.current!, text);
    onUsed();
  };
  const ask = (task: 'reply' | 'improve') => {
    written.current = writtenSoFar(editor.current!);
    return assistant.ask({ accountId, task, written: written.current, wish, about: answering });
  };
  useEffect(() => {
    const e = editor.current;
    if (!direct || put || help?.state !== 'done' || !e || writtenSoFar(e) !== written.current) return;
    const before = e.innerHTML;
    use(help.text);
    setPut({ by: help.by, before, after: e.innerHTML });
  });
  const back = async () => {
    // Changed since then: one's own changes aren't thrown away without a word.
    if (
      editor.current?.innerHTML !== put!.after &&
      !(await confirm(tr`Rimettere il testo di prima?`, tr`Rimetti`, {
        text: tr`Quello che hai cambiato dopo si perde.`,
        danger: true,
      }))
    )
      return;
    if (editor.current) editor.current.innerHTML = put!.before;
    onUsed();
    onClose();
  };
  if (put)
    return (
      <div className="assistant-panel" role="status">
        <div className="assistant-head">
          <Sparkles size={15} />
          <b className="grow">{tr`Il testo di ${put.by} è nel messaggio`}</b>
          <button type="button" className="btn" onClick={() => void back()}>{tr`Annulla`}</button>
          <button type="button" className="icon-btn" title={tr`Chiudi`} onClick={onClose}>
            <X size={15} />
          </button>
        </div>
      </div>
    );
  return (
    <div className="assistant-panel" role="group" aria-label={tr`Assistente`}>
      <div className="assistant-head">
        <Sparkles size={15} />
        <b className="grow">
          {help?.state === 'done' ? tr`La proposta di ${help.by}` : tr`Fatti aiutare dal tuo assistente`}
        </b>
        <button type="button" className="icon-btn" title={tr`Chiudi`} onClick={onClose}>
          <X size={15} />
        </button>
      </div>
      {help?.state === 'done' ? (
        <>
          <div className="assistant-text">{help.text}</div>
          <div className="assistant-row">
            <button
              type="button"
              className="btn primary"
              onClick={() => {
                use(help.text);
                onClose();
              }}
            >
              {some ? tr`Usa al posto del mio testo` : tr`Usa questo testo`}
            </button>
            <button type="button" className="btn" onClick={again}>{tr`Chiedi di nuovo`}</button>
          </div>
        </>
      ) : asked ? (
        <AssistantWait {...assistant} />
      ) : (
        <>
          <input
            className="input"
            maxLength={1000}
            aria-label={tr`Che cosa vuoi`}
            placeholder={
              answering ? tr`Che cosa rispondere, se vuoi: “sì, ma giovedì”` : tr`Che cosa vuoi dire, in due parole`
            }
            value={wish}
            onChange={(e) => setWish(e.target.value)}
          />
          {some && (
            <div className="assistant-row">
              {WISHES.map((w) => (
                <button
                  key={w}
                  type="button"
                  className={`btn ${wish === w ? 'primary' : ''}`}
                  aria-pressed={wish === w}
                  onClick={() => setWish(wish === w ? '' : w)}
                >
                  {w}
                </button>
              ))}
            </div>
          )}
          <div className="assistant-row">
            {some && (
              <button
                type="button"
                className="btn primary"
                disabled={busy}
                onClick={() => void ask('improve')}
              >{tr`Scrivi meglio il mio testo`}</button>
            )}
            <button
              type="button"
              className={`btn ${some ? '' : 'primary'}`}
              disabled={busy || (!answering && !wish.trim())}
              onClick={() => void ask('reply')}
            >
              {answering ? tr`Scrivi una risposta` : tr`Scrivi il messaggio`}
            </button>
          </div>
          <div className="hint">
            {answering
              ? tr`L’assistente legge questa richiesta e il messaggio a cui rispondi. Non spedisce niente.`
              : tr`L’assistente legge questa richiesta. Non spedisce niente.`}
          </div>
        </>
      )}
      {error && (
        <div role="alert" className="error-text">
          {error}
        </div>
      )}
    </div>
  );
}
