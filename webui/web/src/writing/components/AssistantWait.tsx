import { Copy, ExternalLink } from 'lucide-react';
import { useState } from 'react';
import { tr } from '../../core/language';
import type { useAssistant } from '../useAssistant';

/** Asked, and the text isn't back yet. */
export function AssistantWait({ asked, help, setError, again }: ReturnType<typeof useAssistant>) {
  const [copied, setCopied] = useState(false);
  if (!asked) return null;
  return (
    <>
      <span role="status">
        {help?.state === 'read'
          ? tr`L’assistente sta scrivendo…`
          : tr`Manda la richiesta nella pagina di Claude: il testo torna qui da solo.`}
      </span>
      <div className="assistant-row">
        <a className="btn" href={asked.url} target="_blank" rel="noopener noreferrer">
          <ExternalLink size={15} /> {tr`Apri Claude`}
        </a>
        <button
          type="button"
          className="btn"
          onClick={() =>
            void navigator.clipboard.writeText(asked.prompt).then(
              () => setCopied(true),
              () => setError(asked.prompt),
            )
          }
        >
          <Copy size={15} /> {copied ? tr`Copiata` : tr`Copia la richiesta per un altro assistente`}
        </button>
        <button type="button" className="btn ghost" onClick={again}>{tr`Annulla`}</button>
      </div>
    </>
  );
}
