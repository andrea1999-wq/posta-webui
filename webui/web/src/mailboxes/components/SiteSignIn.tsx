import { useEffect, useRef, useState } from 'react';
import type { OauthProvider } from '../../../../shared/types';
import { fullAddress, NAMES } from '../accountForm';
import { api } from '../../core/api';
import { tr } from '../../core/language';

export function Brand({ who }: { who: OauthProvider }) {
  return who === 'google' ? (
    <svg width="18" height="18" viewBox="0 0 48 48" aria-hidden="true">
      <path
        fill="#EA4335"
        d="M24 9.5c3.54 0 6.71 1.22 9.21 3.6l6.85-6.85C35.9 2.38 30.47 0 24 0 14.62 0 6.51 5.38 2.56 13.22l7.98 6.19C12.43 13.72 17.74 9.5 24 9.5z"
      />
      <path
        fill="#4285F4"
        d="M46.98 24.55c0-1.57-.15-3.09-.38-4.55H24v9.02h12.94c-.58 2.96-2.26 5.48-4.78 7.18l7.73 6c4.51-4.18 7.09-10.36 7.09-17.65z"
      />
      <path
        fill="#FBBC05"
        d="M10.53 28.59c-.48-1.45-.76-2.99-.76-4.59s.27-3.14.76-4.59l-7.98-6.19C.92 16.46 0 20.12 0 24c0 3.88.92 7.54 2.56 10.78l7.97-6.19z"
      />
      <path
        fill="#34A853"
        d="M24 48c6.48 0 11.93-2.13 15.89-5.81l-7.73-6c-2.15 1.45-4.92 2.3-8.16 2.3-6.26 0-11.57-4.22-13.47-9.91l-7.98 6.19C6.51 42.62 14.62 48 24 48z"
      />
    </svg>
  ) : (
    <svg width="18" height="18" viewBox="0 0 21 21" aria-hidden="true">
      <path fill="#f25022" d="M0 0h10v10H0z" />
      <path fill="#7fba00" d="M11 0h10v10H11z" />
      <path fill="#00a4ef" d="M0 11h10v10H0z" />
      <path fill="#ffb900" d="M11 11h10v10H11z" />
    </svg>
  );
}

/** Google's warning scares: said beforehand, with why it's there and what to press. */
export const GoogleNotice = () => (
  <div className="avviso-google">
    <b>{tr`Google dirà che l’app non è verificata o non è sicura: è normale.`}</b>{' '}
    {tr`L’app l’ha creata chi gestisce questo server e Google non l’ha controllata. Se ti fidi di chi lo gestisce, vai avanti così:`}
    <ol className="passi">
      <li>{tr`Premi «Avanzate», in piccolo sotto l’avviso.`}</li>
      <li>{tr`Premi «Apri Posta (non sicura)». Al posto di Posta può esserci un altro nome, quello dato all’app.`}</li>
      <li>{tr`Lascia tutte le spunte e premi «Continua».`}</li>
    </ol>
  </div>
);

/**
 * "Continue with Google" or "Continue with Microsoft": you sign in on their site, in the real browser.
 * The address is ready before the tap: opened after a wait, the browser would block it as an unwanted window.
 * A page can't open a private window: whoever doesn't want the account to stay in this browser copies the address into one. The server
 * recognises the sign-in from the address alone, and asks whose Posta it is if it has more than one user.
 */
export function SiteAccess({
  who,
  email,
  displayName,
  color,
  reconnect,
  brief,
  calendars,
  file,
  onDone,
}: {
  who: OauthProvider;
  email: string;
  displayName: string;
  color: string;
  reconnect?: boolean;
  /** Only the button, without explanations. */
  brief?: boolean;
  /** The permission for calendars, instead of the one for mail. */
  calendars?: boolean;
  /** The permission to upload files to Drive or OneDrive. */
  file?: boolean;
  onDone: (notice?: string | null, accountId?: string) => void;
}) {
  const [ready, setReady] = useState<{ id: string; url: string } | null>(null);
  const [wait, setWait] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState('');
  const [attempt, setAttempt] = useState(0);
  const doneRef = useRef(onDone);
  doneRef.current = onDone;
  const address = fullAddress(email) ? email.trim() : '';
  const text = reconnect ? tr`Ricollega con ${NAMES[who]}` : tr`Continua con ${NAMES[who]}`;

  useEffect(() => {
    if (wait) return;
    let cancelled = false;
    setReady(null);
    const prepare = () =>
      api.startOauth(who, { email: address, displayName, color, calendar: calendars, files: file }).then(
        (r) => !cancelled && setReady(r),
        (err: Error) => !cancelled && setError(err.message),
      );
    const t = setTimeout(prepare, 400);
    // The request is valid for 15 minutes: the window may stay open longer.
    const renew = setInterval(prepare, 10 * 60_000);
    return () => {
      cancelled = true;
      clearTimeout(t);
      clearInterval(renew);
    };
  }, [who, wait, address, displayName, color, calendars, file, attempt]);

  useEffect(() => {
    if (!wait) return;
    let cancelled = false;
    let t: ReturnType<typeof setTimeout>;
    const poll = async () => {
      const s = await api.oauthState(who, wait).catch(() => null); // no network: try again
      if (cancelled) return;
      if (s?.state === 'done') return doneRef.current(s.warning, s.accountId);
      if (s?.state === 'error') {
        setError(s.error ?? tr`Accesso non riuscito.`);
        setWait(null);
        return;
      }
      t = setTimeout(() => void poll(), 2000);
    };
    t = setTimeout(() => void poll(), 2000);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, [who, wait]);

  return (
    <div className="accesso-sito" aria-live="polite">
      {wait ? (
        <div className="hint">
          {tr`Ti aspetto: finisci l'accesso nella pagina di ${NAMES[who]}.`}{' '}
          <button
            type="button"
            className="link-btn"
            onClick={() => (setWait(null), setCopied(false))}
          >{tr`Ricomincia`}</button>
          {copied && (
            <p role="status">{tr`Copiato. Apri una finestra privata del browser, incollalo lì e accedi: l’account non resta in questo browser.`}</p>
          )}
          {who === 'google' && <GoogleNotice />}
        </div>
      ) : (
        <a
          className={`btn sito ${ready ? '' : 'spento'}`}
          href={ready?.url}
          aria-disabled={!ready}
          target="_blank"
          rel="noreferrer"
          onClick={(e) => {
            if (!ready) return e.preventDefault();
            setError('');
            setWait(ready.id);
          }}
        >
          <Brand who={who} /> {text}
        </a>
      )}
      {!wait && !brief && (
        <button
          type="button"
          className="link-btn"
          disabled={!ready}
          onClick={() =>
            ready &&
            void navigator.clipboard.writeText(ready.url).then(
              () => (setError(''), setCopied(true), setWait(ready.id)),
              () => {},
            )
          }
        >
          {tr`Copia il link per una finestra privata`}
        </button>
      )}
      {error && (
        <div className="error-text">
          {error}{' '}
          {!wait && !ready && (
            <button
              type="button"
              className="link-btn"
              onClick={() => (setError(''), setAttempt(attempt + 1))}
            >{tr`Riprova`}</button>
          )}
        </div>
      )}
      {!brief && (
        <div className="hint">
          {file
            ? tr`Si apre il sito di ${NAMES[who]} e ti chiede il permesso per i file, separato da quello per la posta.`
            : calendars
              ? tr`Si apre il sito di Google e ti chiede il permesso per i calendari, separato da quello per la posta.`
              : who === 'google'
                ? tr`Si apre il sito di Google: Posta non vede la tua password.`
                : tr`Si apre il sito di Microsoft: Posta non vede la tua password. Con una casella di lavoro può servire il via libera di chi gestisce l’azienda.`}
          {!wait && who === 'google' && <GoogleNotice />}
        </div>
      )}
    </div>
  );
}
