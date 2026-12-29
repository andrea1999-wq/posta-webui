import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { api } from '../../core/api';
import { dimenticaInvito } from '../invitation';
import { tr } from '../../core/language';
import { disablePush } from '../../core/push';
import { MIN_PASSWORD } from './Login';

/** Whoever opens the manager's link: a new user, or a new password for one who lost theirs. */
export function Invito({ codice, dentro, chiudi }: { codice: string; /** Who is already signed in on this device. */ dentro?: string; chiudi: () => void }) {
  const invito = useQuery({ queryKey: ['invitation', codice], queryFn: () => api.invitation(codice), retry: false, staleTime: Infinity, gcTime: 0 });
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [confirm, setConfirm] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const rientra = invito.data?.username ?? null;
  const lascia = () => {
    dimenticaInvito();
    chiudi();
  };
  const submit = async () => {
    if (password !== confirm) return setError(tr`Le due password non coincidono`);
    setBusy(true);
    setError(null);
    try {
      await api.acceptInvitation(codice, username, password);
      dimenticaInvito();
      // Whoever was signed in here before must leave neither mail in memory nor notifications.
      if (dentro) await disablePush().catch(() => {});
      window.location.replace('/');
    } catch (err) {
      setError((err as Error).message);
      setBusy(false);
    }
  };
  const segreto = (value: string, cambia: (v: string) => void, testo: string, name: string) => (
    <input className="input" type="password" name={name} autoComplete="new-password" placeholder={testo} aria-label={testo} required minLength={MIN_PASSWORD} maxLength={256} value={value} onChange={(e) => cambia(e.target.value)} />
  );

  return (
    <div className="login">
      <div className="login-card">
        <img className="brand-mark" src="/favicon.svg" alt="" />
        <h1>Posta</h1>
        {invito.isLoading && <div className="muted">{tr`Carico…`}</div>}
        {invito.error && <div className="error-text" role="alert">{(invito.error as Error).message}</div>}
        {invito.data && (
          <>
            <div className="muted">{rientra ? tr`Ciao ${rientra}, scegli una password nuova.` : tr`Sei stato invitato: scegli come entrare.`}</div>
            {dentro && dentro !== rientra && <div className="hint">{tr`Qui sei già dentro come ${dentro}: andando avanti, su questo dispositivo entrerà l'altro utente.`}</div>}
            <form
              className="login-form"
              onSubmit={(e) => {
                e.preventDefault();
                void submit();
              }}
            >
              <input
                className="input"
                name="username"
                autoComplete="username"
                autoCapitalize="none"
                spellCheck={false}
                placeholder={tr`Nome utente`}
                aria-label={tr`Nome utente`}
                required
                readOnly={!!rientra}
                maxLength={64}
                value={rientra ?? username}
                onChange={(e) => setUsername(e.target.value)}
              />
              {segreto(password, setPassword, tr`Password`, 'password')}
              {segreto(confirm, setConfirm, tr`Ripeti la password`, 'confirm')}
              <div className="hint">
                {tr`Almeno ${MIN_PASSWORD} caratteri.`} {rientra && tr`Gli altri dispositivi, gli assistenti, le passkey e la verifica in due passaggi saranno scollegati.`}
              </div>
              {error && <div className="error-text" role="alert">{error}</div>}
              <button className="btn primary" type="submit" disabled={busy}>{rientra ? tr`Entra` : tr`Crea utente`}</button>
            </form>
          </>
        )}
        {!invito.isLoading && <button type="button" className="btn ghost" onClick={lascia}>{invito.data ? tr`Annulla` : tr`Vai a Posta`}</button>}
      </div>
    </div>
  );
}
