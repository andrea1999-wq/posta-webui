import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Copy } from 'lucide-react';
import { useState } from 'react';
import type { AssistantScope } from '../../../shared/types';
import { api } from '../api';
import { useAccounts } from '../hooks';
import { LINGUA } from '../util';

const PERMESSI: [AssistantScope, string, string][] = [
  ['mail:read', 'Leggere la posta', ''],
  ['mail:organize', 'Riordinarla', 'segna, archivia, sposta, cestina; mai elimina per sempre'],
  ['mail:draft', 'Preparare bozze', 'le rileggi e le spedisci tu'],
  ['mail:send', 'Spedire da solo', 'hai un minuto per fermarlo, da «In uscita»'],
  ['calendar:read', 'Leggere i calendari', ''],
  ['calendar:write', 'Creare e cambiare eventi', ''],
];
const DURATE: [string, string][] = [['30', '30 giorni'], ['90', '3 mesi'], ['365', 'Un anno'], ['', 'Senza scadenza']];
const data = (iso: string) => new Date(iso).toLocaleDateString(LINGUA, { day: 'numeric', month: 'short', year: 'numeric' });

function DaCopiare({ testo }: { testo: string }) {
  const [fatto, setFatto] = useState(false);
  return (
    <span className="da-copiare">
      <code>{testo}</code>
      <button type="button" className="icon-btn" title={fatto ? 'Copiato' : 'Copia'} onClick={() => void navigator.clipboard?.writeText(testo).then(() => setFatto(true), () => {})}>
        <Copy size={14} color={fatto ? 'var(--success)' : undefined} />
      </button>
    </span>
  );
}

/** Gli assistenti (Claude e altri) che possono usare Posta, ognuno con i suoi permessi. */
export function AssistantSettings() {
  const qc = useQueryClient();
  const { data: stato, error } = useQuery({ queryKey: ['assistants'], queryFn: api.assistants });
  const caselle = useAccounts(true).data ?? [];
  const [nuovo, setNuovo] = useState(false);
  const [nome, setNome] = useState('Claude');
  const [permessi, setPermessi] = useState<Set<AssistantScope>>(new Set(['mail:read', 'mail:draft', 'calendar:read']));
  const [scelte, setScelte] = useState<Set<string> | null>(null);
  const [giorni, setGiorni] = useState('90');
  const [password, setPassword] = useState('');
  const [gettone, setGettone] = useState<string | null>(null);
  const [errore, setErrore] = useState('');
  const [busy, setBusy] = useState(false);
  const cambia = <T,>(s: Set<T>, x: T) => {
    const n = new Set(s);
    if (!n.delete(x)) n.add(x);
    return n;
  };
  const fai = async (f: () => Promise<void>) => {
    setBusy(true);
    setErrore('');
    try {
      await f();
      await qc.invalidateQueries({ queryKey: ['assistants'] });
    } catch (err) {
      setErrore((err as Error).message);
    } finally {
      setBusy(false);
    }
  };
  const spedisce = permessi.has('mail:send');

  return (
    <>
      <div className="hint">
        Un assistente come Claude può leggere la tua posta e i calendari, solo con i permessi che scegli tu. Quello che legge arriva a chi lo gestisce: per Claude, ad Anthropic.
      </div>
      {error && <div className="error-text">{(error as Error).message}</div>}
      {gettone && stato ? (
        <div className="password-form">
          <b>Fatto. Copia la chiave adesso: non la rivedrai più.</b>
          <DaCopiare testo={gettone} />
          <label className="label">Indirizzo</label>
          <DaCopiare testo={stato.url} />
          <div className="hint">
            Su claude.ai: Connettori, «Aggiungi connettore personalizzato», incolla l'indirizzo e scegli «API key» con la chiave. Se non c'è, scegli «No sign-in» e fra le «Request headers» metti <code>Authorization</code> con valore <code>Bearer</code>, uno spazio e la chiave.
          </div>
          <div className="form-actions">
            <button type="button" className="btn primary" onClick={() => setGettone(null)}>L'ho copiata</button>
          </div>
        </div>
      ) : (
        <>
          {!!stato?.tokens.length && (
            <ul className="device-list">
              {stato.tokens.map((t) => (
                <li key={t.id}>
                  <span className="grow">
                    <b>{t.name}</b>
                    <span className="sub">{t.scopes.map((s) => PERMESSI.find(([p]) => p === s)?.[1]).join(' · ')}</span>
                    <span className="sub">
                      {t.accounts ? t.accounts.map((id) => caselle.find((c) => c.id === id)?.name ?? 'casella tolta').join(', ') : 'Tutte le caselle'} · {t.expiresAt ? (new Date(t.expiresAt) < new Date() ? 'scaduta' : `scade il ${data(t.expiresAt)}`) : 'senza scadenza'} ·{' '}
                      {t.lastUsed ? `usata ${new Date(t.lastUsed).toLocaleString(LINGUA, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })} da ${t.lastIp}` : 'mai usata'}
                    </span>
                  </span>
                  <button className="btn danger" disabled={busy} onClick={() => window.confirm(`Scollegare ${t.name}?`) && void fai(async () => void (await api.deleteAssistant(t.id)))}>Scollega</button>
                </li>
              ))}
            </ul>
          )}
          {nuovo ? (
            <form
              className="password-form"
              onSubmit={(e) => {
                e.preventDefault();
                void fai(async () => {
                  const r = await api.createAssistant({ name: nome, scopes: [...permessi], accounts: scelte && [...scelte], days: giorni ? Number(giorni) : null, password });
                  setGettone(r.token);
                  setPassword('');
                  setNuovo(false);
                });
              }}
            >
              <label className="label" htmlFor="nome-assistente">Nome</label>
              <input id="nome-assistente" className="input" required maxLength={60} value={nome} onChange={(e) => setNome(e.target.value)} />
              <span className="label">Può</span>
              {PERMESSI.map(([p, titolo, nota]) => (
                <label className="check" key={p}>
                  <input type="checkbox" checked={permessi.has(p)} onChange={() => setPermessi(cambia(permessi, p))} />
                  <span>{titolo}{nota && <span className="muted"> ({nota})</span>}</span>
                </label>
              ))}
              {spedisce && <div className="error-text">Attenzione: una mail scritta apposta può provare a dare ordini all'assistente. Con questo permesso potrebbe spedire a tuo nome. Le bozze sono più sicure.</div>}
              {caselle.length > 1 && (
                <>
                  <span className="label">Caselle</span>
                  <label className="check"><input type="checkbox" checked={!scelte} onChange={() => setScelte(scelte ? null : new Set(caselle.map((c) => c.id)))} /> Tutte, anche quelle che aggiungerai</label>
                  {scelte && caselle.map((c) => <label className="check rientro" key={c.id}><input type="checkbox" checked={scelte.has(c.id)} onChange={() => setScelte(cambia(scelte, c.id))} /> {c.name}</label>)}
                </>
              )}
              <label className="label" htmlFor="durata-assistente">Vale per</label>
              <select id="durata-assistente" className="select" value={giorni} onChange={(e) => setGiorni(e.target.value)}>{DURATE.map(([v, n]) => <option key={v} value={v}>{n}</option>)}</select>
              <input className="input" type="password" autoComplete="current-password" required placeholder="La tua password di Posta" aria-label="La tua password di Posta" value={password} onChange={(e) => setPassword(e.target.value)} />
              <div className="form-actions">
                <button type="button" className="btn ghost" onClick={() => setNuovo(false)}>Annulla</button>
                <button type="submit" className="btn primary" disabled={busy || !permessi.size || scelte?.size === 0}>Crea la chiave</button>
              </div>
            </form>
          ) : (
            <div><button className="btn primary" onClick={() => setNuovo(true)}>Collega un assistente</button></div>
          )}
        </>
      )}
      {errore && <div className="error-text" role="alert">{errore}</div>}
    </>
  );
}
