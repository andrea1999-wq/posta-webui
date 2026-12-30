import { useEffect, useRef, useState } from 'react';
import type { OauthProvider } from '../../../../shared/types';
import { indirizzoIntero, NOMI } from '../accountForm';
import { api } from '../../core/api';
import { tr } from '../../core/language';

export function Marchio({ chi }: { chi: OauthProvider }) {
  return chi === 'google' ? (
    <svg width="18" height="18" viewBox="0 0 48 48" aria-hidden="true">
      <path fill="#EA4335" d="M24 9.5c3.54 0 6.71 1.22 9.21 3.6l6.85-6.85C35.9 2.38 30.47 0 24 0 14.62 0 6.51 5.38 2.56 13.22l7.98 6.19C12.43 13.72 17.74 9.5 24 9.5z" />
      <path fill="#4285F4" d="M46.98 24.55c0-1.57-.15-3.09-.38-4.55H24v9.02h12.94c-.58 2.96-2.26 5.48-4.78 7.18l7.73 6c4.51-4.18 7.09-10.36 7.09-17.65z" />
      <path fill="#FBBC05" d="M10.53 28.59c-.48-1.45-.76-2.99-.76-4.59s.27-3.14.76-4.59l-7.98-6.19C.92 16.46 0 20.12 0 24c0 3.88.92 7.54 2.56 10.78l7.97-6.19z" />
      <path fill="#34A853" d="M24 48c6.48 0 11.93-2.13 15.89-5.81l-7.73-6c-2.15 1.45-4.92 2.3-8.16 2.3-6.26 0-11.57-4.22-13.47-9.91l-7.98 6.19C6.51 42.62 14.62 48 24 48z" />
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
export const AvvisoGoogle = () => (
  <div className="avviso-google">
    <b>{tr`Google dirà che l’app non è verificata o non è sicura: è normale.`}</b> {tr`L’app l’ha creata chi gestisce questo server e Google non l’ha controllata. Se ti fidi di chi lo gestisce, vai avanti così:`}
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
export function AccessoSito({
  chi,
  email,
  displayName,
  color,
  ricollega,
  breve,
  calendari,
  file,
  onDone,
}: {
  chi: OauthProvider;
  email: string;
  displayName: string;
  color: string;
  ricollega?: boolean;
  /** Only the button, without explanations. */
  breve?: boolean;
  /** The permission for calendars, instead of the one for mail. */
  calendari?: boolean;
  /** The permission to upload files to Drive or OneDrive. */
  file?: boolean;
  onDone: (avviso?: string | null, accountId?: string) => void;
}) {
  const [pronta, setPronta] = useState<{ id: string; url: string } | null>(null);
  const [attesa, setAttesa] = useState<string | null>(null);
  const [copiato, setCopiato] = useState(false);
  const [errore, setErrore] = useState('');
  const [giro, setGiro] = useState(0);
  const fine = useRef(onDone);
  fine.current = onDone;
  const indirizzo = indirizzoIntero(email) ? email.trim() : '';
  const testo = ricollega ? tr`Ricollega con ${NOMI[chi]}` : tr`Continua con ${NOMI[chi]}`;

  useEffect(() => {
    if (attesa) return;
    let via = false;
    setPronta(null);
    const prepara = () =>
      api.startOauth(chi, { email: indirizzo, displayName, color, calendar: calendari, files: file }).then(
        (r) => !via && setPronta(r),
        (err: Error) => !via && setErrore(err.message),
      );
    const t = setTimeout(prepara, 400);
    // The request is valid for 15 minutes: the window may stay open longer.
    const rinnova = setInterval(prepara, 10 * 60_000);
    return () => {
      via = true;
      clearTimeout(t);
      clearInterval(rinnova);
    };
  }, [chi, attesa, indirizzo, displayName, color, calendari, file, giro]);

  useEffect(() => {
    if (!attesa) return;
    let via = false;
    let t: ReturnType<typeof setTimeout>;
    const guarda = async () => {
      const s = await api.oauthState(chi, attesa).catch(() => null); // no network: try again
      if (via) return;
      if (s?.state === 'done') return fine.current(s.warning, s.accountId);
      if (s?.state === 'error') {
        setErrore(s.error ?? tr`Accesso non riuscito.`);
        setAttesa(null);
        return;
      }
      t = setTimeout(() => void guarda(), 2000);
    };
    t = setTimeout(() => void guarda(), 2000);
    return () => {
      via = true;
      clearTimeout(t);
    };
  }, [chi, attesa]);

  return (
    <div className="accesso-sito" aria-live="polite">
      {attesa ? (
        <div className="hint">
          {tr`Ti aspetto: finisci l'accesso nella pagina di ${NOMI[chi]}.`} {' '}
          <button type="button" className="link-btn" onClick={() => (setAttesa(null), setCopiato(false))}>{tr`Ricomincia`}</button>
          {copiato && <p role="status">{tr`Copiato. Apri una finestra privata del browser, incollalo lì e accedi: l’account non resta in questo browser.`}</p>}
          {chi === 'google' && <AvvisoGoogle />}
        </div>
      ) : (
        <a
          className={`btn sito ${pronta ? '' : 'spento'}`}
          href={pronta?.url}
          aria-disabled={!pronta}
          target="_blank"
          rel="noreferrer"
          onClick={(e) => {
            if (!pronta) return e.preventDefault();
            setErrore('');
            setAttesa(pronta.id);
          }}
        >
          <Marchio chi={chi} /> {testo}
        </a>
      )}
      {!attesa && !breve && (
        <button type="button" className="link-btn" disabled={!pronta} onClick={() => pronta && void navigator.clipboard.writeText(pronta.url).then(() => (setErrore(''), setCopiato(true), setAttesa(pronta.id)), () => {})}>
          {tr`Copia il link per una finestra privata`}
        </button>
      )}
      {errore && (
        <div className="error-text">
          {errore} {!attesa && !pronta && <button type="button" className="link-btn" onClick={() => (setErrore(''), setGiro(giro + 1))}>{tr`Riprova`}</button>}
        </div>
      )}
      {!breve && (
        <div className="hint">
          {file
            ? tr`Si apre il sito di ${NOMI[chi]} e ti chiede il permesso per i file, separato da quello per la posta.`
            : calendari
            ? tr`Si apre il sito di Google e ti chiede il permesso per i calendari, separato da quello per la posta.`
            : chi === 'google'
            ? tr`Si apre il sito di Google: Posta non vede la tua password.`
            : tr`Si apre il sito di Microsoft: Posta non vede la tua password. Con una casella di lavoro può servire il via libera di chi gestisce l’azienda.`}
          {!attesa && chi === 'google' && <AvvisoGoogle />}
        </div>
      )}
    </div>
  );
}
