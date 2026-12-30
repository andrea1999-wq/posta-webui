import { useQuery } from '@tanstack/react-query';
import { Copy, ExternalLink, Sparkles, X } from 'lucide-react';
import { useEffect, useRef, useState, type RefObject } from 'react';
import type { MessageRef, WritingHelpAsked } from '../../../../shared/types';
import { api } from '../../core/api';
import { tr } from '../../core/language';
import { putText, writtenSoFar } from '../assistant';

const EVERY = 2000;
const WISHES = [tr`Più breve`, tr`Più formale`, tr`Più cordiale`, tr`Correggi solo gli errori`];

/**
 * A reply written, or the text said better, by one's own assistant. It goes only through the connector (MCP): Posta leaves the request,
 * the assistant reads it and hands back a text, and nothing changes in the message until one says so.
 */
export function AssistantPanel({ editor, accountId, answering, onUsed, onClose }: { editor: RefObject<HTMLDivElement | null>; accountId: string; answering: MessageRef | null; onUsed: () => void; onClose: () => void }) {
  const [wish, setWish] = useState('');
  const [asked, setAsked] = useState<WritingHelpAsked | null>(null);
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState('');
  const [some] = useState(() => !!editor.current && !!writtenSoFar(editor.current));
  const { data: help, error: lost } = useQuery({
    queryKey: ['writing-help', asked?.id],
    queryFn: () => api.writingHelp(asked!.id),
    enabled: !!asked,
    retry: false,
    refetchInterval: (q) => (q.state.data?.state === 'done' || q.state.error ? false : EVERY),
    // One is on the assistant's page meanwhile.
    refetchIntervalInBackground: true,
    gcTime: 0,
  });
  const last = useRef<string | null>(null);
  last.current = asked?.id ?? null;
  // Closed without waiting: the request doesn't stay there for an assistant to find.
  useEffect(() => () => void (last.current && api.dropWritingHelp(last.current).catch(() => {})), []);

  const ask = async (task: 'reply' | 'improve') => {
    // Opened now, while the browser still sees the click: after waiting for the server it would be blocked.
    const page = window.open('about:blank', '_blank');
    setBusy(true);
    setError('');
    try {
      const r = await api.askWritingHelp({ accountId, task, written: writtenSoFar(editor.current!), wish, about: answering });
      if (page) {
        page.opener = null;
        page.location.replace(r.url);
      }
      setAsked(r);
    } catch (err) {
      page?.close();
      setError((err as Error).message);
    } finally {
      setBusy(false);
    }
  };
  const again = () => {
    if (asked) void api.dropWritingHelp(asked.id).catch(() => {});
    setAsked(null);
    setCopied(false);
  };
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
      ) : asked && !lost ? (
        <>
          <span role="status">{help?.state === 'read' ? tr`L’assistente sta scrivendo…` : tr`Manda la richiesta nella pagina di Claude: il testo torna qui da solo.`}</span>
          <div className="assistant-row">
            <a className="btn" href={asked.url} target="_blank" rel="noopener noreferrer"><ExternalLink size={15} /> {tr`Apri Claude`}</a>
            <button type="button" className="btn" onClick={() => void navigator.clipboard.writeText(asked.prompt).then(() => setCopied(true), () => setError(asked.prompt))}><Copy size={15} /> {copied ? tr`Copiata` : tr`Copia la richiesta per un altro assistente`}</button>
            <button type="button" className="btn ghost" onClick={again}>{tr`Annulla`}</button>
          </div>
        </>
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
      {(error || lost) && <div role="alert" className="error-text">{error || lost?.message}</div>}
    </div>
  );
}
