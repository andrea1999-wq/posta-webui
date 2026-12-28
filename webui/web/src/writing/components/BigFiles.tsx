import { useEffect, useRef, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { CloudUpload } from 'lucide-react';
import type { Drives, OauthProvider } from '../../../../shared/types';
import { api } from '../../core/api';
import { carica, DISCHI, type FileInLink } from '../bigFiles';
import { conferma } from '../../core/dialogs';
import { tr } from '../../core/language';
import { formatSize } from '../../core/util';
import { AccessoSito, Marchio } from '../../mailboxes/components/SiteSignIn';

const CHIAVE = ['drives'];
const useDischi = () => useQuery({ queryKey: CHIAVE, queryFn: api.drives, staleTime: 60_000 });

/** The services that can still be connected. */
function Collega({ d, email }: { d: Drives; email: string }) {
  const qc = useQueryClient();
  const [scelto, setScelto] = useState<OauthProvider | null>(null);
  if (scelto)
    return (
      <AccessoSito
        chi={scelto}
        email={email}
        displayName=""
        color=""
        file
        onDone={() => {
          setScelto(null);
          void qc.invalidateQueries({ queryKey: CHIAVE });
        }}
      />
    );
  return (
    <div className="disco-collega">
      {d.available.map((chi) => (
        <button type="button" className="btn" key={chi} onClick={() => setScelto(chi)}>
          <Marchio chi={chi} /> {tr`Collega ${DISCHI[chi]}`}
        </button>
      ))}
    </div>
  );
}

/** What happens to the files, said before uploading anything. */
export function Avvertenza({ disco }: { disco: string }) {
  return (
    <ul className="passi">
      <li>{tr`Chi riceve troverà nella mail un link per scaricare da ${disco}, non un allegato.`}</li>
      <li>{tr`Chiunque abbia il link può aprire il file, ma non cambiarlo.`}</li>
      <li>{tr`Il file occupa il tuo spazio e resta lì finché non lo elimini.`}</li>
    </ul>
  );
}

/** Files that don't fit in the message: they can go to the user's own space, with a link in the message. */
export function FileGrandi({ files, motivo, email, onFatto, onClose }: { files: File[]; motivo: string; email: string; onFatto: (l: FileInLink[]) => void; onClose: () => void }) {
  const q = useDischi();
  const [scelto, setScelto] = useState('');
  const [fatti, setFatti] = useState<number | null>(null);
  const [errore, setErrore] = useState('');
  const ferma = useRef<AbortController | null>(null);
  const totale = files.reduce((n, f) => n + f.size, 0);
  const d = q.data;
  const disco = d?.drives.find((x) => x.id === scelto) ?? d?.drives[0];
  useEffect(() => () => ferma.current?.abort(), []);

  const parti = async () => {
    if (!disco) return;
    const c = (ferma.current = new AbortController());
    setErrore('');
    setFatti(0);
    const pronti: FileInLink[] = [];
    let prima = 0;
    try {
      for (const f of files) {
        const r = await carica(f, disco.id, c.signal, (n) => setFatti(prima + n));
        pronti.push({ ...r, name: f.name, size: f.size, kind: disco.kind });
        prima += f.size;
        setFatti(prima);
      }
      onFatto(pronti);
    } catch (e) {
      // What had already gone up without ending in the message must not stay public.
      for (const p of pronti) void api.cancelUpload(p.id).catch(() => {});
      if (c.signal.aborted) return;
      setErrore((e as Error).message);
      setFatti(null);
    }
  };
  const chiudi = () => {
    ferma.current?.abort();
    onClose();
  };
  const perc = fatti === null ? 0 : Math.floor((fatti / totale) * 100);
  return (
    <div className="overlay">
      <div className="dialog file-grandi" role="dialog" aria-modal="true" aria-labelledby="file-grandi">
        <h2 id="file-grandi">{files.length === 1 ? tr`Il file è troppo grande per la mail` : tr`I file sono troppo grandi per la mail`}</h2>
        <div className="corpo">
          <p>{motivo}</p>
          {q.isError && <div className="error-text">{q.error.message}</div>}
          {d && !disco && (d.available.length > 0 ? <p>{tr`Puoi caricarlo nel tuo spazio e mandare un link. Prima collega il servizio che usi:`}</p> : <p>{tr`Con Google Drive o OneDrive si potrebbe mandare un link, ma su questo server l’accesso con Google e Microsoft è spento: lo accende chi lo gestisce, da Impostazioni, Accessi.`}</p>)}
          {d && !disco && <Collega d={d} email={email} />}
          {d && disco && (
            <>
              <Avvertenza disco={DISCHI[disco.kind]} />
              {fatti === null && d.drives.length > 1 && (
                <select className="select" aria-label={tr`Dove caricarli`} value={disco.id} onChange={(e) => setScelto(e.target.value)}>
                  {d.drives.map((x) => (
                    <option key={x.id} value={x.id}>
                      {DISCHI[x.kind]} · {x.email}
                    </option>
                  ))}
                </select>
              )}
              {fatti === null && d.drives.length === 1 && <div className="hint">{`${DISCHI[disco.kind]} · ${disco.email}`}</div>}
              {fatti !== null && (
                <div role="status">
                  <progress max={totale} value={fatti} aria-label={tr`Caricamento`} />
                  <div className="hint">{tr`Carico su ${DISCHI[disco.kind]}: ${perc}% di ${formatSize(totale)}`}</div>
                </div>
              )}
            </>
          )}
          {errore && <div className="error-text">{errore}</div>}
        </div>
        <div className="dialog-foot">
          <span className="grow" />
          <button type="button" className="btn" onClick={chiudi}>{tr`Annulla`}</button>
          {disco && (
            <button type="button" className="btn primary" disabled={fatti !== null} onClick={() => void parti()}>
              <CloudUpload size={16} /> {tr`Carica e metti il link`}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

/** In the settings: the connected spaces, and connecting others. */
export function Dischi({ gestore }: { gestore: boolean }) {
  const q = useDischi();
  const qc = useQueryClient();
  const [errore, setErrore] = useState('');
  const d = q.data;
  if (!d || (!d.available.length && !d.drives.length)) return null;
  const via = async (id: string, nome: string) => {
    if (!(await conferma(tr`Scollegare ${nome}?`, tr`Scollega`, { testo: tr`I file già caricati e i loro link restano.` }))) return;
    await api.removeDrive(id).then(
      (r) => qc.setQueryData(CHIAVE, r),
      (e: Error) => setErrore(e.message),
    );
  };
  return (
    <div>
      <div className="label">{tr`File troppo grandi per una mail`}</div>
      {d.drives.map((x) => (
        <div className="disco" key={x.id}>
          <Marchio chi={x.kind} />
          <span className="grow">{`${DISCHI[x.kind]} · ${x.email}`}</span>
          <button type="button" className="link-btn" onClick={() => void via(x.id, DISCHI[x.kind])}>{tr`Scollega`}</button>
        </div>
      ))}
      <Collega d={d} email="" />
      {errore && <div className="error-text">{errore}</div>}
      <div className="hint">
        {tr`Vanno nel tuo spazio e nella mail resta un link di sola lettura. Posta te lo chiede ogni volta, prima di caricare.`}
        {gestore && d.available.includes('google') && (
          <>
            {' '}
            {tr`Per Google Drive, nel progetto usato per l’accesso va abilitata una volta la`}{' '}
            <a href="https://console.cloud.google.com/apis/library/drive.googleapis.com" target="_blank" rel="noreferrer">
              Google Drive API
            </a>
            .
          </>
        )}
      </div>
    </div>
  );
}
