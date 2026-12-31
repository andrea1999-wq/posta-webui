import { useQuery } from '@tanstack/react-query';
import { useState } from 'react';
import { api } from '../../core/api';
import { forgetInvite } from '../invitation';
import { tr } from '../../core/language';
import { disablePush } from '../../core/push';
import { MIN_PASSWORD } from './Login';

/** Whoever opens the manager's link: a new user, or a new password for one who lost theirs. */
export function Invite({
  code,
  inside,
  close,
}: {
  code: string;
  /** Who is already signed in on this device. */ inside?: string;
  close: () => void;
}) {
  const invite = useQuery({
    queryKey: ['invitation', code],
    queryFn: () => api.invitation(code),
    retry: false,
    staleTime: Infinity,
    gcTime: 0,
  });
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [confirm, setConfirm] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const returningUser = invite.data?.username ?? null;
  const leave = () => {
    forgetInvite();
    close();
  };
  const submit = async () => {
    if (password !== confirm) return setError(tr`Le due password non coincidono`);
    setBusy(true);
    setError(null);
    try {
      await api.acceptInvitation(code, username, password);
      forgetInvite();
      // Whoever was signed in here before must leave neither mail in memory nor notifications.
      if (inside) await disablePush().catch(() => {});
      window.location.replace('/');
    } catch (err) {
      setError((err as Error).message);
      setBusy(false);
    }
  };
  const secret = (value: string, change: (v: string) => void, text: string, name: string) => (
    <input
      className="input"
      type="password"
      name={name}
      autoComplete="new-password"
      placeholder={text}
      aria-label={text}
      required
      minLength={MIN_PASSWORD}
      maxLength={256}
      value={value}
      onChange={(e) => change(e.target.value)}
    />
  );

  return (
    <div className="login">
      <div className="login-card">
        <img className="brand-mark" src="/favicon.svg" alt="" />
        <h1>Posta</h1>
        {invite.isLoading && <div className="muted">{tr`Carico…`}</div>}
        {invite.error && (
          <div className="error-text" role="alert">
            {(invite.error as Error).message}
          </div>
        )}
        {invite.data && (
          <>
            <div className="muted">
              {returningUser
                ? tr`Ciao ${returningUser}, scegli una password nuova.`
                : tr`Sei stato invitato: scegli come entrare.`}
            </div>
            {inside && inside !== returningUser && (
              <div className="hint">{tr`Qui sei già dentro come ${inside}: andando avanti, su questo dispositivo entrerà l'altro utente.`}</div>
            )}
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
                readOnly={!!returningUser}
                maxLength={64}
                value={returningUser ?? username}
                onChange={(e) => setUsername(e.target.value)}
              />
              {secret(password, setPassword, tr`Password`, 'password')}
              {secret(confirm, setConfirm, tr`Ripeti la password`, 'confirm')}
              <div className="hint">
                {tr`Almeno ${MIN_PASSWORD} caratteri.`}{' '}
                {returningUser &&
                  tr`Gli altri dispositivi, gli assistenti, le passkey e la verifica in due passaggi saranno scollegati.`}
              </div>
              {error && (
                <div className="error-text" role="alert">
                  {error}
                </div>
              )}
              <button className="btn primary" type="submit" disabled={busy}>
                {returningUser ? tr`Entra` : tr`Crea utente`}
              </button>
            </form>
          </>
        )}
        {!invite.isLoading && (
          <button type="button" className="btn ghost" onClick={leave}>
            {invite.data ? tr`Annulla` : tr`Vai a Posta`}
          </button>
        )}
      </div>
    </div>
  );
}
