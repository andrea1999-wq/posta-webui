import { useQueryClient } from '@tanstack/react-query';
import { Download, Upload } from 'lucide-react';
import { useRef, useState } from 'react';
import type { SettingsImported } from '../../../../shared/types';
import { api } from '../../core/api';
import { confirm } from '../../core/dialogs';
import { tr } from '../../core/language';
import { imported } from '../transferText';

/** The settings in a file, and back: what a move to another server needs besides the mail. */
export function SettingsFile() {
  const qc = useQueryClient();
  const input = useRef<HTMLInputElement>(null);
  const [state, setState] = useState<'busy' | SettingsImported | null>(null);
  const [error, setError] = useState('');
  const take = async (f: File) => {
    setError('');
    setState(null);
    if (
      !(await confirm(tr`Riprendere le impostazioni da questo file?`, tr`Riprendi`, {
        text: tr`Aspetto, notifiche e le altre preferenze diventano quelle del file. Firme, regole e risposte pronte si aggiungono a quelle che hai.`,
      }))
    )
      return;
    setState('busy');
    try {
      setState(await api.importSettings(await f.text()));
      await qc.invalidateQueries();
    } catch (err) {
      setState(null);
      setError((err as Error).message);
    }
  };
  return (
    <div className="transfer-form">
      <span className="label">{tr`Le impostazioni`}</span>
      <div className="transfer-row">
        <a className="btn" href="/api/settings/export" download>
          <Download size={16} /> {tr`Scarica le impostazioni`}
        </a>
        <button type="button" className="btn" disabled={state === 'busy'} onClick={() => input.current?.click()}>
          <Upload size={16} /> {tr`Riprendi da un file`}
        </button>
        <input
          ref={input}
          type="file"
          accept=".json,application/json"
          hidden
          onChange={(e) => {
            const f = e.target.files?.[0];
            e.target.value = '';
            if (f) void take(f);
          }}
        />
      </div>
      {state && (
        <div role="status" className="hint">
          {state === 'busy' ? tr`Carico…` : imported(state).join(' ')}
        </div>
      )}
      {error && (
        <div role="alert" className="error-text">
          {error}
        </div>
      )}
      <div className="hint">{tr`Firme, regole, categorie, risposte pronte, risposta automatica e preferenze; per chi gestisce il server anche ciò che ha deciso per tutti. Nessuna password: su un altro server collega prima le stesse caselle.`}</div>
    </div>
  );
}
