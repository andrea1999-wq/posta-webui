import { useState } from 'react';
import { api } from '../../core/api';
import { appInAttesa, dimenticaApp } from '../connectApp';
import { tr } from '../../core/language';

/** Whoever just signed in from the browser opened by the app confirms they want to connect it. Never automatic: someone else may have sent the link. */
export function CollegaApp({ nome, chiudi }: { nome: string; chiudi: () => void }) {
  const [busy, setBusy] = useState(false);
  const [fatto, setFatto] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const vai = async () => {
    setBusy(true);
    setError(null);
    try {
      const { code } = await api.codiceApp(appInAttesa() ?? '');
      window.location.href = `it.posta.app:/accesso?code=${code}`;
      setFatto(true);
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
        <div className="muted">{tr`L'app Posta su questo telefono chiede di entrare come ${nome}. Continua solo se l'hai appena chiesto tu dall'app.`}</div>
        {fatto && <div className="muted">{tr`Se l'app non si è aperta, tocca di nuovo il pulsante.`}</div>}
        {error && (
          <div className="error-text" role="alert">
            {error}
          </div>
        )}
        <button className="btn primary" disabled={busy} onClick={() => void vai()}>
          {tr`Collega l'app`}
        </button>
        <button
          className="btn ghost"
          onClick={() => {
            dimenticaApp();
            chiudi();
          }}
        >
          {fatto ? tr`Chiudi` : tr`Annulla`}
        </button>
      </div>
    </div>
  );
}
