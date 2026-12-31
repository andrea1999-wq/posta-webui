import { useEffect, useRef, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { CloudUpload } from 'lucide-react';
import type { Drives, OauthProvider } from '../../../../shared/types';
import { api } from '../../core/api';
import { load, DRIVES, type FileInLink } from '../bigFiles';
import { confirm } from '../../core/dialogs';
import { tr } from '../../core/language';
import { formatSize } from '../../core/util';
import { SiteAccess, Brand } from '../../mailboxes/components/SiteSignIn';

const KEY = ['drives'];
const useDrives = () => useQuery({ queryKey: KEY, queryFn: api.drives, staleTime: 60_000 });

/** The services that can still be connected. */
function ConnectButton({ d, email }: { d: Drives; email: string }) {
  const qc = useQueryClient();
  const [chosen, setChosen] = useState<OauthProvider | null>(null);
  if (chosen)
    return (
      <SiteAccess
        who={chosen}
        email={email}
        displayName=""
        color=""
        file
        onDone={() => {
          setChosen(null);
          void qc.invalidateQueries({ queryKey: KEY });
        }}
      />
    );
  return (
    <div className="disco-collega">
      {d.available.map((who) => (
        <button type="button" className="btn" key={who} onClick={() => setChosen(who)}>
          <Brand who={who} /> {tr`Collega ${DRIVES[who]}`}
        </button>
      ))}
    </div>
  );
}

/** What happens to the files, said before uploading anything. */
export function Warning({ disk }: { disk: string }) {
  return (
    <ul className="passi">
      <li>{tr`Chi riceve troverà nella mail un link per scaricare da ${disk}, non un allegato.`}</li>
      <li>{tr`Chiunque abbia il link può aprire il file, ma non cambiarlo.`}</li>
      <li>{tr`Il file occupa il tuo spazio e resta lì finché non lo elimini.`}</li>
    </ul>
  );
}

/** Files that don't fit in the message: they can go to the user's own space, with a link in the message. */
export function BigFiles({
  files,
  reason,
  email,
  onDone,
  onClose,
}: {
  files: File[];
  reason: string;
  email: string;
  onDone: (l: FileInLink[]) => void;
  onClose: () => void;
}) {
  const q = useDrives();
  const [chosen, setChosen] = useState('');
  const [completed, setCompleted] = useState<number | null>(null);
  const [error, setError] = useState('');
  const stop = useRef<AbortController | null>(null);
  const total = files.reduce((n, f) => n + f.size, 0);
  const d = q.data;
  const disk = d?.drives.find((x) => x.id === chosen) ?? d?.drives[0];
  useEffect(() => () => stop.current?.abort(), []);

  const parts = async () => {
    if (!disk) return;
    const c = (stop.current = new AbortController());
    setError('');
    setCompleted(0);
    const prepared: FileInLink[] = [];
    let before = 0;
    try {
      for (const f of files) {
        const r = await load(f, disk.id, c.signal, (n) => setCompleted(before + n));
        prepared.push({ ...r, name: f.name, size: f.size, kind: disk.kind });
        before += f.size;
        setCompleted(before);
      }
      onDone(prepared);
    } catch (e) {
      // What had already gone up without ending in the message must not stay public.
      for (const p of prepared) void api.cancelUpload(p.id).catch(() => {});
      if (c.signal.aborted) return;
      setError((e as Error).message);
      setCompleted(null);
    }
  };
  const close = () => {
    stop.current?.abort();
    onClose();
  };
  const perc = completed === null ? 0 : Math.floor((completed / total) * 100);
  return (
    <div className="overlay">
      <div className="dialog file-grandi" role="dialog" aria-modal="true" aria-labelledby="file-grandi">
        <h2 id="file-grandi">
          {files.length === 1 ? tr`Il file è troppo grande per la mail` : tr`I file sono troppo grandi per la mail`}
        </h2>
        <div className="corpo">
          <p>{reason}</p>
          {q.isError && <div className="error-text">{q.error.message}</div>}
          {d &&
            !disk &&
            (d.available.length > 0 ? (
              <p>{tr`Puoi caricarlo nel tuo spazio e mandare un link. Prima collega il servizio che usi:`}</p>
            ) : (
              <p>{tr`Con Google Drive o OneDrive si potrebbe mandare un link, ma su questo server l’accesso con Google e Microsoft è spento: lo accende chi lo gestisce, da Impostazioni, Accessi.`}</p>
            ))}
          {d && !disk && <ConnectButton d={d} email={email} />}
          {d && disk && (
            <>
              <Warning disk={DRIVES[disk.kind]} />
              {completed === null && d.drives.length > 1 && (
                <select
                  className="select"
                  aria-label={tr`Dove caricarli`}
                  value={disk.id}
                  onChange={(e) => setChosen(e.target.value)}
                >
                  {d.drives.map((x) => (
                    <option key={x.id} value={x.id}>
                      {DRIVES[x.kind]} · {x.email}
                    </option>
                  ))}
                </select>
              )}
              {completed === null && d.drives.length === 1 && (
                <div className="hint">{`${DRIVES[disk.kind]} · ${disk.email}`}</div>
              )}
              {completed !== null && (
                <div role="status">
                  <progress max={total} value={completed} aria-label={tr`Caricamento`} />
                  <div className="hint">{tr`Carico su ${DRIVES[disk.kind]}: ${perc}% di ${formatSize(total)}`}</div>
                </div>
              )}
            </>
          )}
          {error && <div className="error-text">{error}</div>}
        </div>
        <div className="dialog-foot">
          <span className="grow" />
          <button type="button" className="btn" onClick={close}>{tr`Annulla`}</button>
          {disk && (
            <button type="button" className="btn primary" disabled={completed !== null} onClick={() => void parts()}>
              <CloudUpload size={16} /> {tr`Carica e metti il link`}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

/** In the settings: the connected spaces, and connecting others. */
export function DriveSettings({ provider }: { provider: boolean }) {
  const q = useDrives();
  const qc = useQueryClient();
  const [error, setError] = useState('');
  const d = q.data;
  if (!d || (!d.available.length && !d.drives.length)) return null;
  const remove = async (id: string, name: string) => {
    if (
      !(await confirm(tr`Scollegare ${name}?`, tr`Scollega`, { text: tr`I file già caricati e i loro link restano.` }))
    )
      return;
    await api.removeDrive(id).then(
      (r) => qc.setQueryData(KEY, r),
      (e: Error) => setError(e.message),
    );
  };
  return (
    <div>
      <div className="label">{tr`File troppo grandi per una mail`}</div>
      {d.drives.map((x) => (
        <div className="disco" key={x.id}>
          <Brand who={x.kind} />
          <span className="grow">{`${DRIVES[x.kind]} · ${x.email}`}</span>
          <button
            type="button"
            className="link-btn"
            onClick={() => void remove(x.id, DRIVES[x.kind])}
          >{tr`Scollega`}</button>
        </div>
      ))}
      <ConnectButton d={d} email="" />
      {error && <div className="error-text">{error}</div>}
      <div className="hint">
        {tr`Vanno nel tuo spazio e nella mail resta un link di sola lettura. Posta te lo chiede ogni volta, prima di caricare.`}
        {provider && d.available.includes('google') && (
          <>
            {' '}
            {tr`Per Google Drive, nel progetto usato per l’accesso va abilitata una volta la`}{' '}
            <a
              href="https://console.cloud.google.com/apis/library/drive.googleapis.com"
              target="_blank"
              rel="noreferrer"
            >
              Google Drive API
            </a>
            .
          </>
        )}
      </div>
    </div>
  );
}
