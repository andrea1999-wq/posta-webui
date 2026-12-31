import { useQuery, useQueryClient } from '@tanstack/react-query';
import { X } from 'lucide-react';
import { useState } from 'react';
import type { DomainName, Preferences } from '../../../../shared/types';
import { api } from '../../core/api';
import { useAccounts } from '../../core/hooks';
import { handlerTemplate } from '../../writing/mailto';
import { tr } from '../../core/language';

/** Sender domains whose mail loads remote images automatically (subdomains included). */
/** Senders allowed to know when their messages are opened. Added from the message. */
export function AllowedPixels() {
  const qc = useQueryClient();
  const q = useQuery({ queryKey: ['pixelAllowed'], queryFn: api.pixelAllowed });
  const [error, setError] = useState<string | null>(null);
  if (!q.data?.length) return null;
  const remove = async (who: string) => {
    setError(null);
    try {
      qc.setQueryData(['pixelAllowed'], await api.blockPixel(who));
      await qc.invalidateQueries({ queryKey: ['message'] });
    } catch (err) {
      setError((err as Error).message);
    }
  };
  return (
    <div>
      <label className="label">{tr`Possono sapere quando apri i loro messaggi`}</label>
      <ul className="domain-list">
        {q.data.map((who) => (
          <li key={who}>
            <span>{who}</span>
            <button className="icon-btn" title={tr`Togli ${who}`} onClick={() => void remove(who)}>
              <X size={15} />
            </button>
          </li>
        ))}
      </ul>
      {error && <div className="error-text">{error}</div>}
    </div>
  );
}

export function ImageDomains() {
  const qc = useQueryClient();
  const domains = useQuery({ queryKey: ['imageDomains'], queryFn: api.imageDomains });
  const [input, setInput] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const change = async (run: () => Promise<DomainName[]>) => {
    setBusy(true);
    setError(null);
    try {
      qc.setQueryData(['imageDomains'], await run());
      await qc.invalidateQueries({ queryKey: ['message'] });
      return true;
    } catch (err) {
      setError((err as Error).message);
      return false;
    } finally {
      setBusy(false);
    }
  };

  const add = async () => {
    if (input.trim() && (await change(() => api.addImageDomain(input.trim())))) setInput('');
  };

  return (
    <div>
      <label className="label">{tr`Mostra sempre le immagini di`}</label>
      {domains.data && domains.data.length > 0 ? (
        <ul className="domain-list">
          {domains.data.map((d) => (
            <li key={d.domain}>
              <span title={d.display !== d.domain ? d.domain : undefined}>{d.display}</span>
              <button
                className="icon-btn"
                disabled={busy}
                title={tr`Togli ${d.display}`}
                onClick={() => void change(() => api.removeImageDomain(d.domain))}
              >
                <X size={15} />
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <div className="hint">
          {domains.isLoading ? tr`Carico…` : tr`Nessuno: le immagini restano bloccate finché non le chiedi tu.`}
        </div>
      )}
      <form
        className="domain-add"
        onSubmit={(e) => {
          e.preventDefault();
          void add();
        }}
      >
        <input
          className="input"
          value={input}
          onChange={(e) => setInput(e.target.value)}
          placeholder="example.com"
          aria-label={tr`Dominio da ammettere`}
          maxLength={300}
        />
        <button className="btn" type="submit" disabled={busy || !input.trim()}>
          {tr`Aggiungi`}
        </button>
      </form>
      <div className="hint">{tr`Vale anche per i sottodomini, mai per i messaggi che falliscono il controllo del mittente (DMARC).`}</div>
      {(error || domains.error) && <div className="error-text">{error ?? (domains.error as Error).message}</div>}
    </div>
  );
}

/** Ask the browser to open mailto: links (on any website) in Posta. */
export function EmailLinks() {
  const [asked, setAsked] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const supported = window.isSecureContext && typeof navigator.registerProtocolHandler === 'function';

  const register = () => {
    setError(null);
    try {
      navigator.registerProtocolHandler('mailto', handlerTemplate(window.location.origin));
      setAsked(true);
    } catch (err) {
      setError((err as Error).message);
    }
  };

  return (
    <div>
      <label className="label">{tr`Link agli indirizzi email`}</label>
      {supported ? (
        <>
          <button className="btn" onClick={register}>
            {tr`Aprili con Posta`}
          </button>
          <div className="hint">
            {asked
              ? tr`Conferma la richiesta del browser (a volte è un’icona nella barra degli indirizzi). Si annulla dalle impostazioni del browser.`
              : tr`Un clic su un indirizzo email in qualsiasi sito apre un nuovo messaggio qui.`}
          </div>
        </>
      ) : (
        <div className="hint">
          {window.isSecureContext
            ? tr`Questo browser non sa aprire con Posta gli indirizzi degli altri siti.`
            : tr`Serve una connessione HTTPS.`}
        </div>
      )}
      {error && <div className="error-text">{error}</div>}
    </div>
  );
}
