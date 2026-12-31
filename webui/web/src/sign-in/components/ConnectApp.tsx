import { useState } from 'react';
import { api } from '../../core/api';
import { waitingApp, forgetApp } from '../connectApp';
import { tr } from '../../core/language';

/** Whoever just signed in from the browser opened by the app confirms they want to connect it. Never automatic: someone else may have sent the link. */
export function ConnectApp({ name, close }: { name: string; close: () => void }) {
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const go = async () => {
    setBusy(true);
    setError(null);
    try {
      const { code } = await api.appCode(waitingApp() ?? '');
      window.location.href = `it.posta.app:/accesso?code=${code}`;
      setDone(true);
    } catch (e) {
      setError((e as Error).message);
    }
    setBusy(false);
  };
  return (
    <div className="login">
      <div className="login-card">
        <img className="brand-mark" src="/favicon.svg" alt="" />
        <h1>{tr`Collegare l'app?`}</h1>
        <div className="muted">{tr`L'app Posta su questo telefono chiede di entrare come ${name}. Continua solo se l'hai appena chiesto tu dall'app.`}</div>
        {done && <div className="muted">{tr`Se l'app non si è aperta, tocca di nuovo il pulsante.`}</div>}
        {error && (
          <div className="error-text" role="alert">
            {error}
          </div>
        )}
        <button className="btn primary" disabled={busy} onClick={() => void go()}>
          {tr`Collega l'app`}
        </button>
        <button
          className="btn ghost"
          onClick={() => {
            forgetApp();
            close();
          }}
        >
          {done ? tr`Chiudi` : tr`Annulla`}
        </button>
      </div>
    </div>
  );
}
