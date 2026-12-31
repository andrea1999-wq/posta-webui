import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Fingerprint, ShieldCheck } from 'lucide-react';
import { useEffect, useState } from 'react';
import { api, ApiError } from '../../core/api';
import { enterWithPasskey, passkeysPossible, explainPasskey } from '../passkey';
import { tr } from '../../core/language';

export const MIN_PASSWORD = 8;

export function Login() {
  const qc = useQueryClient();
  const methods = useQuery({ queryKey: ['authMethods'], queryFn: api.authMethods, retry: false, staleTime: Infinity });
  const [choice, setMode] = useState<'login' | 'register' | null>(null);
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [confirm, setConfirm] = useState('');
  const [code, setCode] = useState('');
  /** Password right: the two-step verification code is missing. */
  const [second, setSecond] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Whoever sees the sign-in must not find the previous session's mail in memory.
  useEffect(() => {
    qc.removeQueries({ predicate: (q) => q.queryKey[0] !== 'me' && q.queryKey[0] !== 'authMethods' });
  }, [qc]);

  const m = methods.data;
  // At the very first start there's nobody yet: sign-up opens right away.
  const mode = choice ?? (m?.registrationCode ? 'register' : 'login');
  const registering = mode === 'register' && !!m?.registration;

  const submit = async () => {
    if (registering && password !== confirm) return setError(tr`Le due password non coincidono`);
    setBusy(true);
    setError(null);
    try {
      await (registering
        ? api.register(username, password, code)
        : api.passwordLogin(username, password, second ? code : ''));
      setPassword('');
      setConfirm('');
      setCode('');
      await qc.resetQueries({ queryKey: ['me'] });
    } catch (err) {
      if (err instanceof ApiError && err.totpRequired) {
        if (second) setError(err.message);
        setSecond(true);
        setCode('');
      } else setError((err as Error).message);
      setBusy(false);
    }
  };

  const withPasskey = async () => {
    setBusy(true);
    setError(null);
    try {
      await enterWithPasskey();
      await qc.resetQueries({ queryKey: ['me'] });
    } catch (err) {
      setError(explainPasskey(err));
      setBusy(false);
    }
  };

  const switchMode = (next: 'login' | 'register') => {
    setMode(next);
    setError(null);
    setConfirm('');
    setCode('');
    setSecond(false);
  };

  return (
    <div className="login">
      <div className="login-card">
        <img className="brand-mark" src="/favicon.svg" alt="" />
        <h1>Posta</h1>
        <div className="muted">{registering ? tr`Crea il tuo accesso.` : tr`La tua posta, sul tuo server.`}</div>
        {methods.isLoading && <div className="muted">{tr`Carico…`}</div>}
        {methods.error && (
          <div className="error-text">{tr`Server non raggiungibile: ${(methods.error as Error).message}`}</div>
        )}
        {m?.password && (
          <form
            className="login-form"
            onSubmit={(e) => {
              e.preventDefault();
              void submit();
            }}
          >
            {second ? (
              <>
                <div className="login-second">
                  <ShieldCheck size={18} /> {tr`Scrivi il codice dell'app di verifica, oppure un codice di recupero.`}
                </div>
                <input
                  className="input code"
                  name="code"
                  autoComplete="one-time-code"
                  autoCapitalize="none"
                  spellCheck={false}
                  placeholder="123456"
                  aria-label={tr`Codice di verifica`}
                  required
                  autoFocus
                  maxLength={40}
                  value={code}
                  onChange={(e) => setCode(e.target.value)}
                />
              </>
            ) : (
              <>
                <input
                  className="input"
                  name="username"
                  autoComplete="username"
                  autoCapitalize="none"
                  spellCheck={false}
                  placeholder={tr`Nome utente`}
                  aria-label={tr`Nome utente`}
                  required
                  maxLength={100}
                  value={username}
                  onChange={(e) => setUsername(e.target.value)}
                />
                <input
                  className="input"
                  type="password"
                  name="password"
                  autoComplete={registering ? 'new-password' : 'current-password'}
                  placeholder={tr`Password`}
                  aria-label={tr`Password`}
                  required
                  minLength={registering ? MIN_PASSWORD : undefined}
                  maxLength={256}
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                />
              </>
            )}
            {registering && (
              <>
                <input
                  className="input"
                  type="password"
                  name="confirm"
                  autoComplete="new-password"
                  placeholder={tr`Ripeti la password`}
                  aria-label={tr`Ripeti la password`}
                  required
                  maxLength={256}
                  value={confirm}
                  onChange={(e) => setConfirm(e.target.value)}
                />
                <div className="hint">{tr`Almeno ${MIN_PASSWORD} caratteri.`}</div>
                {m.registrationCode && (
                  <>
                    <input
                      className="input code"
                      name="startcode"
                      autoComplete="off"
                      autoCapitalize="none"
                      spellCheck={false}
                      placeholder={tr`Codice di avvio`}
                      aria-label={tr`Codice di avvio`}
                      required
                      maxLength={100}
                      value={code}
                      onChange={(e) => setCode(e.target.value)}
                    />
                    <div className="hint">{tr`È scritto nel registro del server: così solo chi lo gestisce può creare il primo utente.`}</div>
                  </>
                )}
              </>
            )}
            {error && (
              <div className="error-text" role="alert">
                {error}
              </div>
            )}
            <button className="btn primary" type="submit" disabled={busy}>
              {registering ? tr`Crea utente` : second ? tr`Verifica` : tr`Entra`}
            </button>
            {m.passkey && !second && !registering && passkeysPossible() && (
              <button type="button" className="btn" disabled={busy} onClick={() => void withPasskey()}>
                <Fingerprint size={17} /> {tr`Entra con impronta, volto o PIN`}
              </button>
            )}
            {second && (
              <button type="button" className="btn ghost" onClick={() => switchMode('login')}>
                {tr`Indietro`}
              </button>
            )}
            {m.registration && !m.registrationCode && !second && (
              <button
                type="button"
                className="btn ghost"
                onClick={() => switchMode(registering ? 'login' : 'register')}
              >
                {registering ? tr`Ho già un utente` : tr`Crea un utente`}
              </button>
            )}
          </form>
        )}
        {m?.dev && (
          <a className="btn" href="/auth/dev-login">
            {tr`Accesso di prova`}
          </a>
        )}
      </div>
    </div>
  );
}
