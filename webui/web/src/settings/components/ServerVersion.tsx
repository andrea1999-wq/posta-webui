import { useQuery, useQueryClient } from '@tanstack/react-query';
import { ArrowUpCircle, Check, RefreshCw } from 'lucide-react';
import { useState } from 'react';
import type { ServerVersion as Stato } from '../../../../shared/types';
import { api } from '../../core/api';
import { ORA, tr } from '../../core/language';
import { LINGUA } from '../../core/util';
import { DaCopiare } from './AssistantSettings';

export const useServerVersion = (gestore: boolean) => useQuery({ queryKey: ['serverVersion'], queryFn: api.serverVersion, enabled: gestore, staleTime: 3600_000, retry: false });

/** The notes of a release are in English, then "---", then in Italian. Only the text: what comes from outside never becomes HTML. */
export function novita(note: string, lingua: string): string[] {
  const [en = '', it] = note.replace(/\r/g, '').split(/\n-{3,}\n/);
  return (lingua.startsWith('it') && it ? it : en)
    .split('\n')
    .map((r) => r.replace(/^\s*[-*]\s+|\*\*|`|^#+\s*/g, '').trim())
    .filter(Boolean);
}

/** For whoever manages the server: which version it is, whether a newer one is out, and how to install it. */
export function ServerVersion() {
  const qc = useQueryClient();
  const { data, error } = useServerVersion(true);
  const [errore, setErrore] = useState('');
  const [busy, setBusy] = useState(false);
  const fai = async (f: () => Promise<Stato>) => {
    setBusy(true);
    setErrore('');
    try {
      qc.setQueryData(['serverVersion'], await f());
    } catch (e) {
      setErrore((e as Error).message);
    } finally {
      setBusy(false);
    }
  };
  if (!data) return error ? <div className="error-text">{(error as Error).message}</div> : null;
  return (
    <div className={`versione-server ${data.newer ? 'nuova' : ''}`}>
      <div className="versione-testa">
        <span className="versione-icona">{data.newer ? <ArrowUpCircle size={21} /> : <Check size={21} />}</span>
        <span className="grow">
          <b>{data.newer ? tr`È uscita la versione ${data.newer}` : tr`Versione del server: ${data.version}`}</b>
          <span className="sub">
            {data.newer ? tr`Qui c'è la ${data.version}.` : !data.check ? tr`Il controllo è spento.` : data.checkedAt ? tr`È la più recente. Controllato ${new Date(data.checkedAt).toLocaleString(LINGUA, { day: 'numeric', month: 'short', ...ORA })}.` : tr`Non ancora controllato.`}
          </span>
        </span>
        <button type="button" className="icon-btn" disabled={busy} title={tr`Controlla adesso`} onClick={() => void fai(api.checkServerVersion)}>
          <RefreshCw size={16} className={busy ? 'gira' : ''} />
        </button>
      </div>
      {data.newer && (
        <>
          <ul className="versione-novita">{novita(data.notes, LINGUA).map((r, i) => <li key={i}>{r}</li>)}</ul>
          <span className="label">{tr`Per aggiornare, sul server, nella cartella di Posta:`}</span>
          <DaCopiare testo="docker compose pull" />
          <DaCopiare testo="docker compose up -d" />
        </>
      )}
      <label className="check">
        <input type="checkbox" checked={data.check} disabled={busy} onChange={(e) => void fai(() => api.setServerVersionCheck(e.target.checked))} />
        {tr`Avvisami quando esce una versione nuova`}
      </label>
      <div className="hint">{tr`Il server lo chiede a GitHub una volta al giorno, senza dire nulla di te. Non si aggiorna mai da solo.`}</div>
      {errore && <div className="error-text" role="alert">{errore}</div>}
    </div>
  );
}
