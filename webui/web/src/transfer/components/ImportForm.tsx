import { Upload } from 'lucide-react';
import { useRef, useState, type ReactNode } from 'react';
import { tr } from '../../core/language';
import { isIosDevice } from '../../core/push';
import { discardUpload, importFile, stopUpload, unlockUpload, useUpload } from '../upload';

export function ImportForm({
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
  onStart: () => void;
}) {
  const upload = useUpload();
  const input = useRef<HTMLInputElement>(null);
  const [folder, setFolder] = useState('');
  return (
    <div className="transfer-form">
      <label className="label" htmlFor="import-folder">{tr`Importa`}</label>
      <div className="transfer-row">
        <select id="import-folder" className="select" value={folder} onChange={(e) => setFolder(e.target.value)}>
          <option value="">{tr`Nelle cartelle indicate dal file`}</option>
          {folders}
        </select>
        <button
          type="button"
          className="btn primary"
          disabled={running || upload.status === 'sending' || upload.status === 'locked'}
          onClick={() => input.current?.click()}
        >
          <Upload size={16} /> {tr`Scegli il file`}
        </button>
        <input
          ref={input}
          type="file"
          // iOS greys out the kinds it has no app for, MBOX among them.
          accept={isIosDevice(navigator.userAgent, navigator.maxTouchPoints) ? undefined : '.zip,.mbox,.mbx,.eml'}
          hidden
          onChange={(e) => {
            const f = e.target.files?.[0];
            e.target.value = '';
            if (f) void importFile(f, accountId, folder || null).then(onStart);
          }}
        />
      </div>
      {upload.status === 'sending' ? (
        <div role="status" className="transfer">
          <progress max={upload.size} value={upload.sent} aria-label={tr`Caricamento`} />
          <span>{tr`Carico ${upload.name}: ${Math.floor((upload.sent / upload.size) * 100)}%. Tieni aperta Posta finché non è caricato.`}</span>
          <button type="button" className="btn ghost" onClick={stopUpload}>{tr`Ferma`}</button>
        </div>
      ) : upload.status === 'locked' ? (
        <Unlock name={upload.name} wrong={upload.wrong} onStart={onStart} />
      ) : upload.status === 'error' ? (
        <div role="alert" className="error-text">
          {upload.message}
        </div>
      ) : (
        status
      )}
      <div className="hint">
        {tr`Va bene uno ZIP, un MBOX o un EML, anche da Thunderbird o Google Takeout. Le cartelle che mancano vengono create e i messaggi che ci sono già non si ripetono. Una volta caricato il file, puoi chiudere Posta.`}{' '}
        {tr`Finché importa, il file resta sul server: si cancella appena ha finito.`}
      </div>
    </div>
  );
}

/** The file is on the server, and needs its password. */
function Unlock({ name, wrong, onStart }: { name: string; wrong: boolean; onStart: () => void }) {
  const [password, setPassword] = useState('');
  return (
    <form
      className="transfer"
      onSubmit={(e) => {
        e.preventDefault();
        setPassword('');
        void unlockUpload(password).then(onStart);
      }}
    >
      <span role="status" className={wrong ? 'error-text' : ''}>
        {wrong ? tr`Password sbagliata. Riprova.` : tr`${name} è protetto: scrivi la password del file.`}
      </span>
      <div className="transfer-row">
        <input
          className="input"
          type="password"
          autoFocus
          autoComplete="off"
          aria-label={tr`Password del file`}
          placeholder={tr`Password del file`}
          value={password}
          onChange={(e) => setPassword(e.target.value)}
        />
        <button className="btn primary" disabled={!password}>{tr`Importa`}</button>
        <button type="button" className="btn ghost" onClick={discardUpload}>{tr`Annulla`}</button>
      </div>
    </form>
  );
}
