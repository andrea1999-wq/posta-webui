import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import type { ServerUser, ServerUsers } from '../../../shared/types';
import { api } from '../api';
import { scegli } from '../dialogs';
import { ORA, tr } from '../language';
import { LINGUA } from '../util';
import { DaCopiare } from './AssistantSettings';

const giorno = (iso: string) => new Date(iso).toLocaleString(LINGUA, { day: 'numeric', month: 'short', ...ORA });

/** The people on this server, for its manager: who is there, never their mail. */
export function UserSettings() {
  const qc = useQueryClient();
  const { data, error } = useQuery({ queryKey: ['users'], queryFn: api.users, staleTime: 0 });
  const [invita, setInvita] = useState(false);
  const [nota, setNota] = useState('');
  /** What is about to happen to a user, once the password is written. */
  const [su, setSu] = useState<{ u: ServerUser; cosa: 'reset' | 'delete' } | null>(null);
  const [password, setPassword] = useState('');
  const [link, setLink] = useState<{ url: string; expiresAt: string; per: string | null } | null>(null);
  const [errore, setErrore] = useState('');
  const [busy, setBusy] = useState(false);
  const fai = async (f: () => Promise<void>) => {
    setBusy(true);
    setErrore('');
    try {
      await f();
    } catch (err) {
      setErrore((err as Error).message);
    } finally {
      setBusy(false);
    }
  };
  const nuovi = (d: ServerUsers) => qc.setQueryData(['users'], d);
  const apri = (x: typeof su) => {
    setSu(x);
    setPassword('');
    setErrore('');
  };
  const gestisci = async (u: ServerUser) => {
    const cosa = await scegli<'reset' | 'delete'>(u.name, [
      { valore: 'reset', testo: tr`Ha perso la password`, nota: tr`Crea un collegamento per sceglierne una nuova.` },
      { valore: 'delete', testo: tr`Elimina utente`, nota: tr`Toglie da questo server l'utente e i suoi dati.` },
    ]);
    if (cosa) apri({ u, cosa });
  };

  if (link)
    return (
      <div className="password-form">
        <b>{link.per ? tr`Manda questo collegamento a ${link.per}` : tr`Manda questo collegamento a chi vuoi invitare`}</b>
        <DaCopiare testo={link.url} />
        <div className="hint">{tr`Vale una volta sola, fino al ${giorno(link.expiresAt)}. Chi lo apre entra: mandalo solo alla persona giusta. Non lo rivedrai più.`}</div>
        <div className="form-actions">
          {'share' in navigator && <button type="button" className="btn" onClick={() => void navigator.share({ url: link.url }).catch(() => {})}>{tr`Condividi`}</button>}
          <button type="button" className="btn primary" onClick={() => setLink(null)}>{tr`Fatto`}</button>
        </div>
      </div>
    );
  return (
    <>
      <div className="hint">{tr`Ognuno ha le sue caselle, i suoi calendari e le sue impostazioni. Tu vedi solo chi c'è, mai la loro posta.`}</div>
      {error && <div className="error-text">{(error as Error).message}</div>}
      {data && (
        <ul className="device-list">
          {data.users.map((u) => (
            <li key={u.id}>
              <span className="grow">
                <b>{u.name}</b>
                {u.me && <span className="muted"> · {tr`tu`}</span>}
                <span className="sub">
                  {[u.manager && tr`Gestisce il server`, u.accounts === 1 ? tr`1 casella` : tr`${u.accounts} caselle`, u.twoFactor && tr`due passaggi`, u.lastSeen ? tr`visto ${giorno(u.lastSeen)}` : tr`nessun dispositivo collegato`].filter(Boolean).join(' · ')}
                </span>
              </span>
              {!u.me && !u.manager && <button type="button" className="btn" disabled={busy} aria-label={tr`Gestisci ${u.name}`} onClick={() => void gestisci(u)}>{tr`Gestisci`}</button>}
            </li>
          ))}
        </ul>
      )}
      {su && (
        <form
          className="password-form"
          onSubmit={(e) => {
            e.preventDefault();
            void fai(async () => {
              if (su.cosa === 'reset') setLink({ ...(await api.resetUser(su.u.id, password)), per: su.u.name });
              else nuovi(await api.deleteUser(su.u.id, password));
              apri(null);
            });
          }}
        >
          <b>{su.cosa === 'reset' ? tr`Nuovo accesso per ${su.u.name}` : tr`Eliminare ${su.u.name}?`}</b>
          <div className="hint">
            {su.cosa === 'reset'
              ? tr`Finché non usa il collegamento non cambia nulla. ${su.u.name} riceverà un avviso sui dispositivi ancora collegati.`
              : tr`Spariscono da questo server le sue caselle collegate, i contatti, le regole e i messaggi non ancora spediti. La posta resta nelle sue caselle. Non si può annullare.`}
          </div>
          <input className="input" type="password" autoComplete="current-password" required autoFocus placeholder={tr`La tua password di Posta`} aria-label={tr`La tua password di Posta`} value={password} onChange={(e) => setPassword(e.target.value)} />
          <div className="form-actions">
            <button type="button" className="btn ghost" onClick={() => apri(null)}>{tr`Annulla`}</button>
            <button type="submit" className={su.cosa === 'reset' ? 'btn primary' : 'btn danger'} disabled={busy}>{su.cosa === 'reset' ? tr`Crea il collegamento` : tr`Elimina utente`}</button>
          </div>
        </form>
      )}
      {!!data?.invites.length && (
        <div>
          <label className="label">{tr`Inviti in attesa`}</label>
          <ul className="device-list">
            {data.invites.map((i) => (
              <li key={i.id}>
                <span className="grow">
                  <b>{i.note || tr`Invito`}</b>
                  <span className="sub">{tr`scade il ${giorno(i.expiresAt)}`}</span>
                </span>
                <button type="button" className="btn danger" disabled={busy} onClick={() => void fai(async () => void nuovi(await api.deleteInvite(i.id)))}>{tr`Togli`}</button>
              </li>
            ))}
          </ul>
        </div>
      )}
      {!su &&
        (invita ? (
          <form
            className="password-form"
            onSubmit={(e) => {
              e.preventDefault();
              void fai(async () => {
                setLink({ ...(await api.inviteUser(nota)), per: null });
                setInvita(false);
                setNota('');
                await qc.invalidateQueries({ queryKey: ['users'] });
              });
            }}
          >
            <label className="label" htmlFor="chi-invito">{tr`Per chi è (solo per ricordartelo)`}</label>
            <input id="chi-invito" className="input" maxLength={60} autoFocus value={nota} onChange={(e) => setNota(e.target.value)} />
            <div className="form-actions">
              <button type="button" className="btn ghost" onClick={() => setInvita(false)}>{tr`Annulla`}</button>
              <button type="submit" className="btn primary" disabled={busy}>{tr`Crea l'invito`}</button>
            </div>
          </form>
        ) : (
          <div><button type="button" className="btn primary" onClick={() => setInvita(true)}>{tr`Invita qualcuno`}</button></div>
        ))}
      {errore && <div className="error-text" role="alert">{errore}</div>}
    </>
  );
}
