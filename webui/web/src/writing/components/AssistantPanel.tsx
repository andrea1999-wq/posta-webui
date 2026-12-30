import { Sparkles, X } from 'lucide-react';
import { useState, type RefObject } from 'react';
import type { MessageRef } from '../../../../shared/types';
import { tr } from '../../core/language';
import { putText, writtenSoFar } from '../assistant';
import { useAssistant } from '../useAssistant';
import { AssistantWait } from './AssistantWait';

const WISHES = [tr`Più breve`, tr`Più formale`, tr`Più cordiale`, tr`Correggi solo gli errori`];

/**
 * A reply written, or the text said better, by one's own assistant. It goes only through the connector (MCP): Posta leaves the request,
 * the assistant reads it and hands back a text, and nothing changes in the message until one says so.
 */
export function AssistantPanel({ editor, accountId, answering, onUsed, onClose }: { editor: RefObject<HTMLDivElement | null>; accountId: string; answering: MessageRef | null; onUsed: () => void; onClose: () => void }) {
  const [wish, setWish] = useState('');
  const assistant = useAssistant();
  const { asked, help, busy, error, again } = assistant;
  const [some] = useState(() => !!editor.current && !!writtenSoFar(editor.current));
  const ask = (task: 'reply' | 'improve') => assistant.ask({ accountId, task, written: writtenSoFar(editor.current!), wish, about: answering });
  return (
    <div className="assistant-panel" role="group" aria-label={tr`Assistente`}>
      <div className="assistant-head">
        <Sparkles size={15} />
        <b className="grow">{help?.state === 'done' ? tr`La proposta di ${help.by}` : tr`Fatti aiutare dal tuo assistente`}</b>
        <button type="button" className="icon-btn" title={tr`Chiudi`} onClick={onClose}><X size={15} /></button>
      </div>
      {help?.state === 'done' ? (
        <>
          <div className="assistant-text">{help.text}</div>
          <div className="assistant-row">
            <button type="button" className="btn primary" onClick={() => { putText(editor.current!, help.text); onUsed(); onClose(); }}>{some ? tr`Usa al posto del mio testo` : tr`Usa questo testo`}</button>
            <button type="button" className="btn" onClick={again}>{tr`Chiedi di nuovo`}</button>
          </div>
        </>
      ) : asked ? (
        <AssistantWait {...assistant} />
      ) : (
        <>
          <input className="input" maxLength={1000} aria-label={tr`Che cosa vuoi`} placeholder={answering ? tr`Che cosa rispondere, se vuoi: “sì, ma giovedì”` : tr`Che cosa vuoi dire, in due parole`} value={wish} onChange={(e) => setWish(e.target.value)} />
          {some && <div className="assistant-row">{WISHES.map((w) => <button key={w} type="button" className={`btn ${wish === w ? 'primary' : ''}`} aria-pressed={wish === w} onClick={() => setWish(wish === w ? '' : w)}>{w}</button>)}</div>}
          <div className="assistant-row">
            {some && <button type="button" className="btn primary" disabled={busy} onClick={() => void ask('improve')}>{tr`Scrivi meglio il mio testo`}</button>}
            <button type="button" className={`btn ${some ? '' : 'primary'}`} disabled={busy || (!answering && !wish.trim())} onClick={() => void ask('reply')}>{answering ? tr`Scrivi una risposta` : tr`Scrivi il messaggio`}</button>
          </div>
          <div className="hint">{answering ? tr`L’assistente legge questa richiesta e il messaggio a cui rispondi. Non spedisce niente.` : tr`L’assistente legge questa richiesta. Non spedisce niente.`}</div>
        </>
      )}
      {error && <div role="alert" className="error-text">{error}</div>}
    </div>
  );
}
