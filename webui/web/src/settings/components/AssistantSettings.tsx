import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Copy } from 'lucide-react';
import { useState } from 'react';
import { conferma } from '../../core/dialogs';
import type { AssistantEvent, AssistantScope } from '../../../../shared/types';
import { api } from '../../core/api';
import { useAccounts } from '../../core/hooks';
import { LINGUA } from '../../core/util';
import { ORA, tr, trn } from '../../core/language';

const PERMESSI: [AssistantScope, string, string][] = [
  ['mail:read', tr`Leggere la posta`, ''],
  ['mail:organize', tr`Riordinarla`, tr`segna, archivia, sposta, cestina; mai elimina per sempre`],
  ['mail:draft', tr`Preparare bozze`, tr`le rileggi e le spedisci tu`],
  ['mail:send', tr`Spedire da solo`, tr`ricevi un avviso e hai un minuto per fermarlo`],
  ['calendar:read', tr`Leggere i calendari`, ''],
  ['calendar:write', tr`Creare e cambiare eventi`, ''],
];
const DURATE: [string, string][] = [['30', tr`30 giorni`], ['90', tr`3 mesi`], ['365', tr`Un anno`], ['', tr`Senza scadenza`]];
const data = (iso: string) => new Date(iso).toLocaleDateString(LINGUA, { day: 'numeric', month: 'short', year: 'numeric' });

/** Tool -> what it did, what it tried to do. */
const FATTI: Record<string, [string, string]> = {
  list_mailboxes: [tr`Ha guardato l'elenco delle caselle`, tr`Ha provato a guardare l'elenco delle caselle, senza riuscirci`],
  search_messages: [tr`Ha cercato messaggi`, tr`Ha provato a cercare messaggi, senza riuscirci`],
  read_message: [tr`Ha letto un messaggio`, tr`Ha provato a leggere un messaggio, senza riuscirci`],
  check_message: [tr`Ha controllato un messaggio`, tr`Ha provato a controllare un messaggio, senza riuscirci`],
  update_messages: [tr`Ha riordinato messaggi`, tr`Ha provato a riordinare messaggi, senza riuscirci`],
  create_draft: [tr`Ha preparato una bozza`, tr`Ha provato a preparare una bozza, senza riuscirci`],
  send_message: [tr`Ha messo in uscita un messaggio`, tr`Ha provato a spedire un messaggio, senza riuscirci`],
  list_calendars: [tr`Ha guardato l'elenco dei calendari`, tr`Ha provato a guardare l'elenco dei calendari, senza riuscirci`],
  list_events: [tr`Ha letto gli eventi`, tr`Ha provato a leggere gli eventi, senza riuscirci`],
  create_event: [tr`Ha creato un evento`, tr`Ha provato a creare un evento, senza riuscirci`],
  update_event: [tr`Ha cambiato un evento`, tr`Ha provato a cambiare un evento, senza riuscirci`],
  delete_event: [tr`Ha eliminato un evento`, tr`Ha provato a eliminare un evento, senza riuscirci`],
  get_writing_request: [tr`Ha letto che cosa gli chiedevi di scrivere`, tr`Ha provato a leggere che cosa gli chiedevi di scrivere, senza riuscirci`],
  answer_writing_request: [tr`Ti ha consegnato un testo`, tr`Ha provato a consegnarti un testo, senza riuscirci`],
};
const AZIONI: Record<string, (n: string) => string> = {
  mark_read: (n) => (n === '1' ? tr`Ha segnato letto un messaggio` : tr`Ha segnato letti ${n} messaggi`),
  mark_unread: (n) => (n === '1' ? tr`Ha segnato da leggere un messaggio` : tr`Ha segnato da leggere ${n} messaggi`),
  star: (n) => (n === '1' ? tr`Ha contrassegnato un messaggio` : tr`Ha contrassegnato ${n} messaggi`),
  unstar: (n) => (n === '1' ? tr`Ha tolto il contrassegno a un messaggio` : tr`Ha tolto il contrassegno a ${n} messaggi`),
  archive: (n) => (n === '1' ? tr`Ha archiviato un messaggio` : tr`Ha archiviato ${n} messaggi`),
  trash: (n) => (n === '1' ? tr`Ha messo nel cestino un messaggio` : tr`Ha messo nel cestino ${n} messaggi`),
  move: (n) => (n === '1' ? tr`Ha spostato un messaggio` : tr`Ha spostato ${n} messaggi`),
};
/** A log line in words: "Archived 3 messages". */
export function descrivi(e: Pick<AssistantEvent, 'tool' | 'detail' | 'failed'>): string {
  const [fatto, provato] = FATTI[e.tool] ?? [e.tool, tr`Ha provato a usare ${e.tool}, senza riuscirci`];
  if (e.failed) return provato;
  if (e.tool === 'send_message' && e.detail) return tr`Ha messo in uscita un messaggio per ${e.detail}`;
  const [azione = '', n = ''] = e.detail.split(':');
  return (e.tool === 'update_messages' && AZIONI[azione]?.(n)) || fatto;
}
const POCHI = 8;
function Registro() {
  const { data: eventi = [], error } = useQuery({ queryKey: ['assistants', 'activity'], queryFn: api.assistantActivity });
  const [tutti, setTutti] = useState(false);
  if (!eventi.length && !error) return null;
  return (
    <div>
      <label className="label">{tr`Che cosa hanno fatto`}</label>
      <ul className="device-list">
        {eventi.slice(0, tutti ? undefined : POCHI).map((e) => (
          <li key={e.id}>
            <span className="grow">
              <span className={e.failed ? 'error-text' : undefined}>
                {descrivi(e)}
                {e.times > 1 && ` ${tr`(${e.times} volte)`}`}
              </span>
              <span className="sub">
                {[e.assistant, e.mailbox, new Date(e.at).toLocaleString(LINGUA, { day: 'numeric', month: 'short', ...ORA })].filter(Boolean).join(' · ')}
              </span>
            </span>
          </li>
        ))}
      </ul>
      {!tutti && eventi.length > POCHI && (
        <button type="button" className="btn" onClick={() => setTutti(true)}>
          {tr`Mostra tutto`}
        </button>
      )}
      {error && <div className="error-text">{(error as Error).message}</div>}
    </div>
  );
}

/** A text to copy exactly as is. */
export function DaCopiare({ testo }: { testo: string }) {
  const [fatto, setFatto] = useState(false);
  return (
    <span className="da-copiare">
      <code>{testo}</code>
      <button type="button" className="icon-btn" title={fatto ? tr`Copiato` : tr`Copia`} onClick={() => void navigator.clipboard?.writeText(testo).then(() => setFatto(true), () => {})}>
        <Copy size={14} color={fatto ? 'var(--success)' : undefined} />
      </button>
    </span>
  );
}

/** The assistants (Claude and others) that can use Posta, each with its own permissions. */
export function AssistantSettings({ direct, setDirect }: { /** What it writes goes straight into the message. */ direct: boolean; setDirect: (yes: boolean) => void }) {
  const qc = useQueryClient();
  const { data: stato, error } = useQuery({ queryKey: ['assistants'], queryFn: api.assistants });
  const caselle = useAccounts(true).data ?? [];
  const [nuovo, setNuovo] = useState(false);
  const [nome, setNome] = useState('Claude');
  const [permessi, setPermessi] = useState<Set<AssistantScope>>(new Set(['mail:read', 'mail:draft', 'calendar:read']));
  const [scelte, setScelte] = useState<Set<string> | null>(null);
  const [giorni, setGiorni] = useState('90');
  const [password, setPassword] = useState('');
  const [gettone, setGettone] = useState<string | null>(null);
  const [errore, setErrore] = useState('');
  const [busy, setBusy] = useState(false);
  const cambia = <T,>(s: Set<T>, x: T) => {
    const n = new Set(s);
    if (!n.delete(x)) n.add(x);
    return n;
  };
  const fai = async (f: () => Promise<void>) => {
    setBusy(true);
    setErrore('');
    try {
      await f();
      await qc.invalidateQueries({ queryKey: ['assistants'] });
    } catch (err) {
      setErrore((err as Error).message);
    } finally {
      setBusy(false);
    }
  };
  const spedisce = permessi.has('mail:send');

  return (
    <>
      <div className="hint">
        {tr`Un assistente come Claude può leggere la tua posta e i calendari, solo con i permessi che scegli tu. Quello che legge arriva a chi lo gestisce: per Claude, ad Anthropic.`}
      </div>
      {error && <div className="error-text">{(error as Error).message}</div>}
      {gettone && stato ? (
        <div className="password-form">
          <b>{tr`Fatto. Copia la chiave adesso: non la rivedrai più.`}</b>
          <DaCopiare testo={gettone} />
          <label className="label">{tr`Indirizzo`}</label>
          <DaCopiare testo={stato.url} />
          <div className="hint">
            {trn`Su claude.ai: Connettori, «Aggiungi connettore personalizzato», incolla l'indirizzo e scegli «API key» con la chiave. Se non c'è, scegli «No sign-in» e fra le «Request headers» metti ${<code>Authorization</code>} con valore ${<code>Bearer</code>}, uno spazio e la chiave.`}
          </div>
          <div className="form-actions">
            <button type="button" className="btn primary" onClick={() => setGettone(null)}>{tr`L'ho copiata`}</button>
          </div>
        </div>
      ) : (
        <>
          {!!stato?.tokens.length && (
            <ul className="device-list">
              {stato.tokens.map((t) => (
                <li key={t.id}>
                  <span className="grow">
                    <b>{t.name}</b>
                    <span className="sub">{t.scopes.map((s) => PERMESSI.find(([p]) => p === s)?.[1]).join(' · ')}</span>
                    <span className="sub">
                      {t.accounts ? t.accounts.map((id) => caselle.find((c) => c.id === id)?.name ?? tr`casella tolta`).join(', ') : tr`Tutte le caselle`} · {t.expiresAt ? (new Date(t.expiresAt) < new Date() ? tr`scaduta` : tr`scade il ${data(t.expiresAt)}`) : tr`senza scadenza`} ·{' '}
                      {t.lastUsed ? tr`usata ${new Date(t.lastUsed).toLocaleString(LINGUA, { day: 'numeric', month: 'short', ...ORA })} da ${t.lastIp}` : tr`mai usata`}
                    </span>
                  </span>
                  <button className="btn danger" disabled={busy} onClick={async () => (await conferma(tr`Scollegare ${t.name}?`, tr`Scollega`, { pericolo: true })) && void fai(async () => void (await api.deleteAssistant(t.id)))}>{tr`Scollega`}</button>
                </li>
              ))}
            </ul>
          )}
          {nuovo ? (
            <form
              className="password-form"
              onSubmit={(e) => {
                e.preventDefault();
                void fai(async () => {
                  const r = await api.createAssistant({ name: nome, scopes: [...permessi], accounts: scelte && [...scelte], days: giorni ? Number(giorni) : null, password });
                  setGettone(r.token);
                  setPassword('');
                  setNuovo(false);
                });
              }}
            >
              <label className="label" htmlFor="nome-assistente">{tr`Nome`}</label>
              <input id="nome-assistente" className="input" required maxLength={60} value={nome} onChange={(e) => setNome(e.target.value)} />
              <span className="label">{tr`Può`}</span>
              {PERMESSI.map(([p, titolo, nota]) => (
                <label className="check" key={p}>
                  <input type="checkbox" checked={permessi.has(p)} onChange={() => setPermessi(cambia(permessi, p))} />
                  <span>{titolo}{nota && <span className="muted"> ({nota})</span>}</span>
                </label>
              ))}
              {spedisce && <div className="error-text">{tr`Attenzione: una mail scritta apposta può provare a dare ordini all'assistente. Con questo permesso potrebbe spedire a tuo nome. Le bozze sono più sicure.`}</div>}
              {caselle.length > 1 && (
                <>
                  <span className="label">{tr`Caselle`}</span>
                  <label className="check"><input type="checkbox" checked={!scelte} onChange={() => setScelte(scelte ? null : new Set(caselle.map((c) => c.id)))} /> {tr`Tutte, anche quelle che aggiungerai`}</label>
                  {scelte && caselle.map((c) => <label className="check rientro" key={c.id}><input type="checkbox" checked={scelte.has(c.id)} onChange={() => setScelte(cambia(scelte, c.id))} /> {c.name}</label>)}
                </>
              )}
              <label className="label" htmlFor="durata-assistente">{tr`Vale per`}</label>
              <select id="durata-assistente" className="select" value={giorni} onChange={(e) => setGiorni(e.target.value)}>{DURATE.map(([v, n]) => <option key={v} value={v}>{n}</option>)}</select>
              <input className="input" type="password" autoComplete="current-password" required placeholder={tr`La tua password di Posta`} aria-label={tr`La tua password di Posta`} value={password} onChange={(e) => setPassword(e.target.value)} />
              <div className="form-actions">
                <button type="button" className="btn ghost" onClick={() => setNuovo(false)}>{tr`Annulla`}</button>
                <button type="submit" className="btn primary" disabled={busy || !permessi.size || scelte?.size === 0}>{tr`Crea la chiave`}</button>
              </div>
            </form>
          ) : (
            <div><button className="btn primary" onClick={() => setNuovo(true)}>{tr`Collega un assistente`}</button></div>
          )}
          {!nuovo && (
            <div>
              <label className="check">
                <input type="checkbox" checked={direct} onChange={(e) => setDirect(e.target.checked)} />
                {tr`Risposta diretta`}
              </label>
              <div className="hint">{tr`Il testo che chiedi all'assistente finisce subito nel messaggio, senza ripassare dalla sua chat; con “Annulla” torna il tuo. Spenta, Posta te lo propone e decidi tu. Non parte mai niente da solo.`}</div>
            </div>
          )}
          {!nuovo && <Registro />}
          {!nuovo && (
            <div>
              <label className="label">{tr`Per chi programma`}</label>
              <a href="/api-docs/" target="_blank" rel="noreferrer">{tr`Documentazione delle API`}</a>
              <div className="hint">{tr`Tutte le chiamate del server, spiegate. Quelle che leggono si possono anche provare.`}</div>
            </div>
          )}
        </>
      )}
      {errore && <div className="error-text" role="alert">{errore}</div>}
    </>
  );
}
