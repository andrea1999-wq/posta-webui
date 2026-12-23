import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Copy, LogIn } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { MicrosoftConfig } from '../../../shared/types';
import { indirizzoIntero } from '../accountForm';
import { api } from '../api';

const PORTALE = 'https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade';

/** Una volta sola: l'app registrata su Microsoft con cui Posta chiede l'accesso. */
function Impostazione({ config, onFatto, onAnnulla }: { config: MicrosoftConfig; onFatto: () => void; onAnnulla?: () => void }) {
  const [clientId, setClientId] = useState(config.clientId ?? '');
  const [errore, setErrore] = useState('');
  const [busy, setBusy] = useState(false);
  const salva = async () => {
    setBusy(true);
    setErrore('');
    try {
      await api.saveMicrosoft(clientId.trim());
      onFatto();
    } catch (err) {
      setErrore((err as Error).message);
    } finally {
      setBusy(false);
    }
  };
  return (
    <fieldset>
      <legend>Da fare una volta sola</legend>
      <div className="hint">Microsoft lascia entrare solo le app registrate. Registri la tua, gratis: poi per ogni casella basta «Accedi con Microsoft».</div>
      <ol className="passi">
        <li>
          Apri <a href={PORTALE} target="_blank" rel="noreferrer">Microsoft Entra, «Registrazioni app»</a> e premi «Nuova registrazione». Serve un account di lavoro, o personale con Azure attivo.
        </li>
        <li>Nome a piacere; tipi di account: «qualsiasi directory dell'organizzazione e account Microsoft personali». Registra.</li>
        <li>
          In «Autenticazione» aggiungi la piattaforma «Applicazioni per dispositivi mobili e desktop» (non «Web») con questo URI personalizzato:
          <span className="da-copiare">
            <code>{config.redirectUri}</code>
            <button type="button" className="icon-btn" title="Copia" onClick={() => void navigator.clipboard?.writeText(config.redirectUri)}>
              <Copy size={14} />
            </button>
          </span>
        </li>
        <li>
          In «Autorizzazioni API» aggiungi, da Microsoft Graph e «delegate»: <code>IMAP.AccessAsUser.All</code>, <code>SMTP.Send</code>, <code>offline_access</code>.
        </li>
        <li>Copia qui l'«ID applicazione (client)» dalla panoramica. Non serve nessun segreto.</li>
      </ol>
      <div>
        <label className="label">ID applicazione</label>
        <input className="input" value={clientId} autoComplete="off" spellCheck={false} placeholder="00000000-0000-0000-0000-000000000000" onChange={(e) => setClientId(e.target.value)} />
      </div>
      <div className="form-actions">
        {onAnnulla && (
          <button type="button" className="btn ghost" onClick={onAnnulla}>
            Annulla
          </button>
        )}
        <button type="button" className="btn primary" disabled={busy || !clientId.trim()} onClick={() => void salva()}>
          {busy ? 'Salvo…' : 'Salva'}
        </button>
      </div>
      {errore && <div className="error-text">{errore}</div>}
    </fieldset>
  );
}

/**
 * "Accedi con Microsoft": si entra dal sito di Microsoft, nel browser vero.
 * L'indirizzo è pronto prima del tocco: aperto dopo un'attesa, il browser lo bloccherebbe come finestra indesiderata.
 */
export function AccessoMicrosoft({ email, displayName, color, ricollega, onDone }: { email: string; displayName: string; color: string; ricollega?: boolean; onDone: (avviso?: string | null) => void }) {
  const qc = useQueryClient();
  const { data: config, error } = useQuery({ queryKey: ['microsoft'], queryFn: api.microsoft });
  const [cambia, setCambia] = useState(false);
  const [pronta, setPronta] = useState<{ id: string; url: string } | null>(null);
  const [attesa, setAttesa] = useState<string | null>(null);
  const [errore, setErrore] = useState('');
  const [giro, setGiro] = useState(0);
  const fine = useRef(onDone);
  fine.current = onDone;
  const configured = !!config?.configured;
  const indirizzo = indirizzoIntero(email) ? email.trim() : '';

  useEffect(() => {
    if (!configured || cambia || attesa) return;
    let via = false;
    setPronta(null);
    const prepara = () =>
      api.startMicrosoft({ email: indirizzo, displayName, color }).then(
        (r) => !via && setPronta(r),
        (err: Error) => !via && setErrore(err.message),
      );
    const t = setTimeout(prepara, 400);
    // La richiesta vale 15 minuti: la finestra può restare aperta di più.
    const rinnova = setInterval(prepara, 10 * 60_000);
    return () => {
      via = true;
      clearTimeout(t);
      clearInterval(rinnova);
    };
  }, [configured, cambia, attesa, indirizzo, displayName, color, giro]);

  useEffect(() => {
    if (!attesa) return;
    let via = false;
    let t: ReturnType<typeof setTimeout>;
    const guarda = async () => {
      const s = await api.microsoftState(attesa).catch(() => null); // rete assente: si riprova
      if (via) return;
      if (s?.state === 'done') return fine.current(s.warning);
      if (s?.state === 'error') {
        setErrore(s.error ?? 'Accesso non riuscito.');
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
  }, [attesa]);

  if (error) return <div className="error-text">{(error as Error).message}</div>;
  if (!config) return null;
  if (!configured || cambia)
    return (
      <Impostazione
        config={config}
        onAnnulla={cambia ? () => setCambia(false) : undefined}
        onFatto={() => {
          setCambia(false);
          setErrore('');
          void qc.invalidateQueries({ queryKey: ['microsoft'] });
        }}
      />
    );
  return (
    <div className="accesso-ms" aria-live="polite">
      {attesa ? (
        <div className="hint">
          Ti aspetto: finisci l'accesso nella pagina di Microsoft.{' '}
          <button type="button" className="link-btn" onClick={() => setAttesa(null)}>Ricomincia</button>
        </div>
      ) : (
        <a
          className={`btn primary ${pronta ? '' : 'spento'}`}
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
          <LogIn size={15} /> {ricollega ? 'Ricollega con Microsoft' : 'Accedi con Microsoft'}
        </a>
      )}
      {errore && (
        <div className="error-text">
          {errore} {!attesa && !pronta && <button type="button" className="link-btn" onClick={() => (setErrore(''), setGiro(giro + 1))}>Riprova</button>}
        </div>
      )}
      <div className="hint">
        Si apre il sito di Microsoft: Posta non vede la tua password. Con una casella di lavoro può servire il via libera di chi gestisce l'azienda.{' '}
        <button type="button" className="link-btn" onClick={() => setCambia(true)}>Cambia app</button>
      </div>
    </div>
  );
}
