import { useQuery, useQueryClient } from '@tanstack/react-query';
import { X } from 'lucide-react';
import { useState } from 'react';
import type { DomainName, Preferences } from '../../../../shared/types';
import { api } from '../../core/api';
import { useAccounts } from '../../core/hooks';
import { handlerTemplate } from '../../writing/mailto';
import { tr } from '../../core/language';

/** The signature for all mailboxes and, for those with more than one, the different ones. */
export function Firme({ prefs, save }: { prefs: Preferences; save: (p: Preferences) => Promise<void> }) {
  const caselle = useAccounts(true).data ?? [];
  const [casella, setCasella] = useState('');
  const sua = casella ? prefs.signatures[casella] : undefined;
  const salvata = casella ? (sua ?? '') : prefs.signature;
  const [testo, setTesto] = useState(salvata);
  const metti = (s: string | undefined) => {
    if (!casella) return save({ ...prefs, signature: s ?? '' });
    const { [casella]: _, ...altre } = prefs.signatures;
    return save({ ...prefs, signatures: s === undefined ? altre : { ...altre, [casella]: s } });
  };
  const scegli = (id: string) => {
    setCasella(id);
    setTesto(id ? (prefs.signatures[id] ?? '') : prefs.signature);
  };
  return (
    <div>
      <label className="label" htmlFor="firma">
        {tr`Firma`}
      </label>
      {caselle.length > 1 && (
        <select className="select" style={{ marginBottom: 8 }} aria-label={tr`Casella della firma`} value={casella} onChange={(e) => scegli(e.target.value)}>
          <option value="">{tr`Tutte le caselle`}</option>
          {caselle.map((c) => (
            <option key={c.id} value={c.id}>
              {c.name}
              {prefs.signatures[c.id] !== undefined && ` ${tr`(diversa)`}`}
            </option>
          ))}
        </select>
      )}
      {casella && (
        <label className="check" style={{ marginBottom: 8 }}>
          <input
            type="checkbox"
            checked={sua !== undefined}
            onChange={(e) => {
              setTesto(e.target.checked ? prefs.signature : '');
              void metti(e.target.checked ? prefs.signature : undefined);
            }}
          />{' '}
          {tr`Firma diversa per questa casella`}
        </label>
      )}
      {(!casella || sua !== undefined) && (
        <textarea id="firma" className="input area" rows={3} maxLength={2000} placeholder={tr`Nessuna firma`} value={testo} onChange={(e) => setTesto(e.target.value)} onBlur={() => testo !== salvata && void metti(testo)} />
      )}
    </div>
  );
}

/** Sender domains whose mail loads remote images automatically (subdomains included). */
/** Senders allowed to know when their messages are opened. Added from the message. */
export function PixelPermessi() {
  const qc = useQueryClient();
  const q = useQuery({ queryKey: ['pixelAllowed'], queryFn: api.pixelAllowed });
  const [error, setError] = useState<string | null>(null);
  if (!q.data?.length) return null;
  const togli = async (chi: string) => {
    setError(null);
    try {
      qc.setQueryData(['pixelAllowed'], await api.blockPixel(chi));
      await qc.invalidateQueries({ queryKey: ['message'] });
    } catch (err) {
      setError((err as Error).message);
    }
  };
  return (
    <div>
      <label className="label">{tr`Possono sapere quando apri i loro messaggi`}</label>
      <ul className="domain-list">
        {q.data.map((chi) => (
          <li key={chi}>
            <span>{chi}</span>
            <button className="icon-btn" title={tr`Togli ${chi}`} onClick={() => void togli(chi)}>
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
              <button className="icon-btn" disabled={busy} title={tr`Togli ${d.display}`} onClick={() => void change(() => api.removeImageDomain(d.domain))}>
                <X size={15} />
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <div className="hint">{domains.isLoading ? tr`Carico…` : tr`Nessuno: le immagini restano bloccate finché non le chiedi tu.`}</div>
      )}
      <form
        className="domain-add"
        onSubmit={(e) => {
          e.preventDefault();
          void add();
        }}
      >
        <input className="input" value={input} onChange={(e) => setInput(e.target.value)} placeholder="example.com" aria-label={tr`Dominio da ammettere`} maxLength={300} />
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
