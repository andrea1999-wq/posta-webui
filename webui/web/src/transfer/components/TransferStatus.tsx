import type { Transfer } from '../../../../shared/types';
import { api } from '../../core/api';
import { tr } from '../../core/language';
import { transferText } from '../transferText';

/** An export or an import: how far it is, or how it ended. `account`: its mailbox, when it isn't the one shown. */
export function TransferStatus({ t, account, onChange }: { t: Transfer; account?: string; onChange: () => void }) {
  const running = t.state === 'running';
  return (
    <div role="status" className="transfer">
      {running && (
        <progress
          max={100}
          value={t.percent || undefined}
          aria-label={t.kind === 'export' ? tr`Esportazione` : tr`Importazione`}
        />
      )}
      <span className={t.state === 'failed' ? 'error-text' : ''}>
        {running && `${t.percent}% · `}
        {transferText(t)}
        {account && ` (${account})`}
      </span>
      <button type="button" className="btn ghost" onClick={() => void api.transferRemove(t.id).finally(onChange)}>
        {running ? tr`Ferma` : tr`Chiudi`}
      </button>
    </div>
  );
}
