import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Download, Upload } from 'lucide-react';
import { useRef, useState } from 'react';
import type { Transfer } from '../../../shared/types';
import { api, ApiError } from '../api';
import { useAccounts, useFolders } from '../hooks';
import { IOS, IOS_HOME } from '../ios';
import { num, tr } from '../language';
import { discardUpload, importFile, startExport, stopUpload, unlockUpload, useUpload } from '../transfer';
import { folderName } from './Sidebar';

/** How it went, or how it is going, in one sentence. */
export function transferText(t: Transfer): string {
  const conto = [
    t.kind === 'export' ? tr`Esportati: ${num(t.done)}` : tr`Importati: ${num(t.done)}`,
    t.kind === 'import' && t.skipped > 0 && tr`già presenti: ${num(t.skipped)}`,
    t.failed > 0 && tr`non riusciti: ${num(t.failed)}`,
  ].filter(Boolean).join(', ');
  if (t.state === 'failed') return [t.error ?? tr`Non riuscito`, t.done + t.skipped > 0 && conto].filter(Boolean).join(' ');
  if (t.state === 'cancelled') return `${t.kind === 'export' ? tr`Esportazione fermata.` : tr`Importazione fermata.`} ${conto}`;
  return conto;
}

const MIN_PASSWORD = 8;

/** Takes the mail of a mailbox away in a file, and puts it back. */
export function TransferSettings() {
  const caselle = useAccounts(true).data ?? [];
  const cartelle = useFolders(true).data ?? [];
  const upload = useUpload();
  const qc = useQueryClient();
  const file = useRef<HTMLInputElement>(null);
  const [scelta, setScelta] = useState('');
  const [da, setDa] = useState('');
  const [verso, setVerso] = useState('');
  // The password of the file to export; null: not protected.
  const [chiave, setChiave] = useState<{ una: string; due: string } | null>(null);
  const [apre, setApre] = useState('');
  const [errore, setErrore] = useState('');
  // Asked for just now: until the server knows of it, keep looking.
  const [atteso, setAtteso] = useState<{ id: string; fino: number } | null>(null);
  const lista = useQuery({
    queryKey: ['transfers'],
    queryFn: api.transfers,
    refetchInterval: (q) => ((q.state.data ?? []).some((t) => t.state === 'running') || (atteso && Date.now() < atteso.fino && !q.state.data?.some((t) => t.id === atteso.id)) ? 1000 : false),
  });
  const casella = caselle.find((c) => c.id === scelta) ?? caselle[0];
  if (!casella) return null;
  const sue = cartelle.find((x) => x.accountId === casella.id)?.folders ?? [];
  const voci = sue.filter((f) => f.selectable).map((f) => (
    <option key={f.path} value={f.path}>
      {f.specialUse ? folderName(f, sue) : f.path}
    </option>
  ));
  const rileggi = () => void qc.invalidateQueries({ queryKey: ['transfers'] });
  const esito = (kind: Transfer['kind']) => lista.data?.find((t) => t.kind === kind);
  const [esporta, importa] = [esito('export'), esito('import')];
  const inCorso = (t?: Transfer) => t?.state === 'running';
  const stato = (t?: Transfer) =>
    t && (
      <div role="status" className="trasferimento">
        {inCorso(t) && <progress max={100} value={t.percent || undefined} aria-label={t.kind === 'export' ? tr`Esportazione` : tr`Importazione`} />}
        <span className={t.state === 'failed' ? 'error-text' : ''}>
          {inCorso(t) && `${t.percent}% · `}
          {transferText(t)}
          {caselle.length > 1 && t.accountId !== casella.id && ` (${caselle.find((c) => c.id === t.accountId)?.name ?? ''})`}
        </span>
        <button className="btn ghost" onClick={() => void api.transferRemove(t.id).finally(rileggi)}>
          {inCorso(t) ? tr`Ferma` : tr`Chiudi`}
        </button>
      </div>
    );
  return (
    <div className="trasferimenti">
      <div className="label">{tr`Importa ed esporta la posta`}</div>
      {caselle.length > 1 && (
        <select className="select" aria-label={tr`Casella da esportare o in cui importare`} value={casella.id} onChange={(e) => (setScelta(e.target.value), setDa(''), setVerso(''))}>
          {caselle.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name} – {c.email}
            </option>
          ))}
        </select>
      )}
      <div className="riga">
        <select className="select" aria-label={tr`Cosa esportare`} value={da} onChange={(e) => setDa(e.target.value)}>
          <option value="">{tr`Tutte le cartelle`}</option>
          {voci}
        </select>
        <button
          className="btn"
          disabled={inCorso(esporta)}
          onClick={() => {
            const no = !chiave ? '' : [...chiave.una].length < MIN_PASSWORD ? tr`Almeno ${MIN_PASSWORD} caratteri.` : chiave.una !== chiave.due ? tr`Le due password non coincidono` : '';
            setErrore(no);
            if (no) return;
            startExport(casella.id, da || null, chiave?.una).then(
              (id) => {
                setChiave(null);
                setAtteso({ id, fino: Date.now() + 60_000 });
                setTimeout(rileggi, 400);
              },
              (e: unknown) => setErrore(e instanceof ApiError ? e.message : tr`Non riuscito`),
            );
          }}
        >
          <Download size={16} /> {tr`Esporta`}
        </button>
      </div>
      <label className="check">
        <input type="checkbox" checked={chiave !== null} onChange={(e) => (setChiave(e.target.checked ? { una: '', due: '' } : null), setErrore(''))} />
        {tr`Proteggi il file con una password`}
      </label>
      {chiave && (
        <div className="riga">
          <input className="input" type="password" autoComplete="new-password" aria-label={tr`Password del file`} placeholder={tr`Password del file`} value={chiave.una} onChange={(e) => setChiave({ ...chiave, una: e.target.value })} />
          <input className="input" type="password" autoComplete="new-password" aria-label={tr`Ripeti la password`} placeholder={tr`Ripeti la password`} value={chiave.due} onChange={(e) => setChiave({ ...chiave, due: e.target.value })} />
        </div>
      )}
      {errore && <div role="alert" className="error-text">{errore}</div>}
      {stato(esporta)}
      <div className="hint">
        {tr`Scarica uno ZIP con un file MBOX per cartella: lo leggono Posta, Thunderbird, Apple Mail e molti altri.`}{' '}
        {chiave
          ? tr`Senza la password non si apre, e se la perdi nessuno può recuperarla. Fuori da Posta serve un programma come 7-Zip: Windows da solo non ci riesce. I nomi delle cartelle restano leggibili.`
          : tr`Il file non è cifrato: tienilo in un posto sicuro.`}
        {IOS_HOME && ` ${tr`Se lo scaricamento non parte, apri Posta da Safari.`}`}
      </div>
      <div className="riga">
        <select className="select" aria-label={tr`Dove importare`} value={verso} onChange={(e) => setVerso(e.target.value)}>
          <option value="">{tr`Nelle cartelle indicate dal file`}</option>
          {voci}
        </select>
        <button className="btn" disabled={inCorso(importa) || upload.status === 'sending' || upload.status === 'locked'} onClick={() => file.current?.click()}>
          <Upload size={16} /> {tr`Importa`}
        </button>
        <input
          ref={file}
          type="file"
          // iOS greys out the kinds it has no app for, MBOX among them.
          accept={IOS ? undefined : '.zip,.mbox,.mbx,.eml'}
          hidden
          onChange={(e) => {
            const f = e.target.files?.[0];
            e.target.value = '';
            if (f) void importFile(f, casella.id, verso || null).then(rileggi);
          }}
        />
      </div>
      {upload.status === 'sending' ? (
        <div role="status" className="trasferimento">
          <progress max={upload.size} value={upload.sent} aria-label={tr`Caricamento`} />
          <span>{tr`Carico ${upload.name}: ${Math.floor((upload.sent / upload.size) * 100)}%. Tieni aperta Posta finché non è caricato.`}</span>
          <button className="btn ghost" onClick={stopUpload}>{tr`Ferma`}</button>
        </div>
      ) : upload.status === 'locked' ? (
        <form
          className="trasferimento"
          onSubmit={(e) => {
            e.preventDefault();
            setApre('');
            void unlockUpload(apre).then(rileggi);
          }}
        >
          <span role="status" className={upload.wrong ? 'error-text' : ''}>
            {upload.wrong ? tr`Password sbagliata. Riprova.` : tr`${upload.name} è protetto: scrivi la password del file.`}
          </span>
          <div className="riga">
            <input className="input" type="password" autoFocus autoComplete="off" aria-label={tr`Password del file`} placeholder={tr`Password del file`} value={apre} onChange={(e) => setApre(e.target.value)} />
            <button className="btn" disabled={!apre}>{tr`Importa`}</button>
            <button type="button" className="btn ghost" onClick={() => (setApre(''), discardUpload())}>{tr`Annulla`}</button>
          </div>
        </form>
      ) : upload.status === 'error' ? (
        <div role="alert" className="error-text">{upload.message}</div>
      ) : (
        stato(importa)
      )}
      <div className="hint">{tr`Va bene uno ZIP, un MBOX o un EML, anche da Thunderbird o Google Takeout. Le cartelle che mancano vengono create e i messaggi che ci sono già non si ripetono. Una volta caricato il file, puoi chiudere Posta.`}</div>
    </div>
  );
}
