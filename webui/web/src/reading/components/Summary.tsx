import { Copy, Sparkles, X } from 'lucide-react';
import { useState } from 'react';
import type { MessageRef } from '../../../../shared/types';
import { tr } from '../../core/language';
import { AssistantWait } from '../../writing/components/AssistantWait';
import { useAssistant } from '../../writing/useAssistant';

/** Shorter ones are read sooner than summed up. */
export const ENOUGH = 3;
/** What a long conversation says, in short, by one's own assistant (MCP). `thread`: from the oldest. */
export function Summary({ thread }: { thread: MessageRef[] }) {
  const assistant = useAssistant();
  const [copied, setCopied] = useState(false);
  const { asked, help, busy, error, again } = assistant;
  const ask = () =>
    assistant.ask({ accountId: thread[0]!.accountId, task: 'summary', written: '', wish: '', about: null, thread });
  if (!asked && !error)
    return (
      <div className="summary-ask">
        <button
          type="button"
          className="btn ghost"
          disabled={busy}
          title={tr`Lo fa il tuo assistente, che legge questi messaggi`}
          onClick={() => void ask()}
        >
          <Sparkles size={15} /> {tr`Riassumi la conversazione`}
        </button>
      </div>
    );
  return (
    <div className="assistant-panel" role="group" aria-label={tr`Riassunto`}>
      <div className="assistant-head">
        <Sparkles size={15} />
        <b className="grow">{help?.state === 'done' ? tr`Riassunto di ${help.by}` : tr`Riassunto`}</b>
        <button
          type="button"
          className="icon-btn"
          title={tr`Chiudi`}
          onClick={() => {
            again();
            assistant.setError('');
          }}
        >
          <X size={15} />
        </button>
      </div>
      {help?.state === 'done' ? (
        <>
          <div className="assistant-text">{help.text}</div>
          <div className="assistant-row">
            <button
              type="button"
              className="btn"
              onClick={() =>
                void navigator.clipboard.writeText(help.text).then(
                  () => setCopied(true),
                  () => {},
                )
              }
            >
              <Copy size={15} /> {copied ? tr`Copiato` : tr`Copia`}
            </button>
          </div>
        </>
      ) : (
        <AssistantWait {...assistant} />
      )}
      {error && (
        <div role="alert" className="error-text">
          {error}
        </div>
      )}
    </div>
  );
}
