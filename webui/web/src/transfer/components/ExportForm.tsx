import { Download } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { ApiError } from '../../core/api';
import { tr } from '../../core/language';
import { startExport } from '../export';

/** What the server asks for too. */
const MIN_PASSWORD = 8;

export function ExportForm({
  accountId,
  folders,
  running,
  status,
  onStart,
}: {
  accountId: string;
  folders: ReactNode;
  running: boolean;
  status: ReactNode;
  onStart: (id: string) => void;
}) {
  const [folder, setFolder] = useState('');
  /** `null`: the file isn't protected. */
  const [password, setPassword] = useState<{ one: string; two: string } | null>(null);
  const [error, setError] = useState('');
  const start = async () => {
    const wrong = !password
      ? ''
      : [...password.one].length < MIN_PASSWORD
        ? tr`Almeno ${MIN_PASSWORD} caratteri.`
        : password.one !== password.two
          ? tr`Le due password non coincidono`
          : '';
    setError(wrong);
    if (wrong) return;
    try {
      const id = await startExport(accountId, folder || null, password?.one);
      setPassword(null);
      onStart(id);
    } catch (e) {
      setError(e instanceof ApiError ? e.message : tr`Non riuscito`);
    }
  };
  const field = (which: 'one' | 'two', name: string) =>
    password && (
      <input
        className="input"
        type="password"
        autoComplete="new-password"
        aria-label={name}
        placeholder={name}
        value={password[which]}
        onChange={(e) => setPassword({ ...password, [which]: e.target.value })}
      />
    );
  return (
    <div className="transfer-form">
      <label className="label" htmlFor="export-folder">{tr`Esporta`}</label>
      <div className="transfer-row">
        <select id="export-folder" className="select" value={folder} onChange={(e) => setFolder(e.target.value)}>
          <option value="">{tr`Tutte le cartelle`}</option>
          {folders}
        </select>
        <button type="button" className="btn primary" disabled={running} onClick={() => void start()}>
          <Download size={16} /> {tr`Esporta`}
        </button>
      </div>
      <label className="check">
        <input
          type="checkbox"
          checked={password !== null}
          onChange={(e) => {
            setPassword(e.target.checked ? { one: '', two: '' } : null);
            setError('');
          }}
        />
        {tr`Proteggi il file con una password`}
      </label>
      {password && (
        <div className="transfer-row">
          {field('one', tr`Password del file`)}
          {field('two', tr`Ripeti la password`)}
        </div>
      )}
      {error && (
        <div role="alert" className="error-text">
          {error}
        </div>
      )}
      {status}
      <div className="hint">
        {tr`Scarica uno ZIP con un file MBOX per cartella: lo leggono Posta, Thunderbird, Apple Mail e molti altri. Nella casella non cambia niente.`}{' '}
        {password
          ? tr`Senza la password non si apre, e se la perdi nessuno può recuperarla. Fuori da Posta serve un programma come 7-Zip: Windows da solo non ci riesce. I nomi delle cartelle restano leggibili.`
          : tr`Il file non è cifrato: tienilo in un posto sicuro.`}
      </div>
    </div>
  );
}
