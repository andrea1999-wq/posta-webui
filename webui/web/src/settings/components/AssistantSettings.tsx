import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Copy } from 'lucide-react';
import { useState } from 'react';
import { confirm } from '../../core/dialogs';
import type { AssistantEvent, AssistantScope } from '../../../../shared/types';
import { api } from '../../core/api';
import { useAccounts } from '../../core/hooks';
import { LANGUAGE } from '../../core/util';
import { NOW, tr, trn } from '../../core/language';

export const PERMISSIONS: [AssistantScope, string, string][] = [
  ['mail:read', tr`Leggere la posta`, ''],
  ['mail:organize', tr`Riordinarla`, tr`segna, archivia, sposta, cestina; mai elimina per sempre`],
  ['mail:draft', tr`Preparare bozze`, tr`le rileggi e le spedisci tu`],
  ['mail:send', tr`Spedire da solo`, tr`ricevi un avviso e hai un minuto per fermarlo`],
  ['calendar:read', tr`Leggere i calendari`, ''],
  ['calendar:write', tr`Creare e cambiare eventi`, ''],
];
const DURATIONS: [string, string][] = [
  ['30', tr`30 giorni`],
  ['90', tr`3 mesi`],
  ['365', tr`Un anno`],
  ['', tr`Senza scadenza`],
];
const dateText = (iso: string) =>
  new Date(iso).toLocaleDateString(LANGUAGE, { day: 'numeric', month: 'short', year: 'numeric' });

/** Tool -> what it did, what it tried to do. */
const COMPLETED: Record<string, [string, string]> = {
  list_mailboxes: [
    tr`Ha guardato l'elenco delle caselle`,
    tr`Ha provato a guardare l'elenco delle caselle, senza riuscirci`,
  ],
  search_messages: [tr`Ha cercato messaggi`, tr`Ha provato a cercare messaggi, senza riuscirci`],
  read_message: [tr`Ha letto un messaggio`, tr`Ha provato a leggere un messaggio, senza riuscirci`],
  check_message: [tr`Ha controllato un messaggio`, tr`Ha provato a controllare un messaggio, senza riuscirci`],
  update_messages: [tr`Ha riordinato messaggi`, tr`Ha provato a riordinare messaggi, senza riuscirci`],
  create_draft: [tr`Ha preparato una bozza`, tr`Ha provato a preparare una bozza, senza riuscirci`],
  send_message: [tr`Ha messo in uscita un messaggio`, tr`Ha provato a spedire un messaggio, senza riuscirci`],
  list_calendars: [
    tr`Ha guardato l'elenco dei calendari`,
    tr`Ha provato a guardare l'elenco dei calendari, senza riuscirci`,
  ],
  list_events: [tr`Ha letto gli eventi`, tr`Ha provato a leggere gli eventi, senza riuscirci`],
  create_event: [tr`Ha creato un evento`, tr`Ha provato a creare un evento, senza riuscirci`],
  update_event: [tr`Ha cambiato un evento`, tr`Ha provato a cambiare un evento, senza riuscirci`],
  delete_event: [tr`Ha eliminato un evento`, tr`Ha provato a eliminare un evento, senza riuscirci`],
  get_writing_request: [
    tr`Ha letto che cosa gli chiedevi di scrivere`,
    tr`Ha provato a leggere che cosa gli chiedevi di scrivere, senza riuscirci`,
  ],
  answer_writing_request: [tr`Ti ha consegnato un testo`, tr`Ha provato a consegnarti un testo, senza riuscirci`],
};
const ACTIONS: Record<string, (n: string) => string> = {
  mark_read: (n) => (n === '1' ? tr`Ha segnato letto un messaggio` : tr`Ha segnato letti ${n} messaggi`),
  mark_unread: (n) => (n === '1' ? tr`Ha segnato da leggere un messaggio` : tr`Ha segnato da leggere ${n} messaggi`),
  star: (n) => (n === '1' ? tr`Ha contrassegnato un messaggio` : tr`Ha contrassegnato ${n} messaggi`),
  unstar: (n) =>
    n === '1' ? tr`Ha tolto il contrassegno a un messaggio` : tr`Ha tolto il contrassegno a ${n} messaggi`,
  archive: (n) => (n === '1' ? tr`Ha archiviato un messaggio` : tr`Ha archiviato ${n} messaggi`),
  trash: (n) => (n === '1' ? tr`Ha messo nel cestino un messaggio` : tr`Ha messo nel cestino ${n} messaggi`),
  move: (n) => (n === '1' ? tr`Ha spostato un messaggio` : tr`Ha spostato ${n} messaggi`),
};
/** A log line in words: "Archived 3 messages". */
export function describeRule(e: Pick<AssistantEvent, 'tool' | 'detail' | 'failed'>): string {
  const [done, tried] = COMPLETED[e.tool] ?? [e.tool, tr`Ha provato a usare ${e.tool}, senza riuscirci`];
  if (e.failed) return tried;
  if (e.tool === 'send_message' && e.detail) return tr`Ha messo in uscita un messaggio per ${e.detail}`;
  const [action = '', n = ''] = e.detail.split(':');
  return (e.tool === 'update_messages' && ACTIONS[action]?.(n)) || done;
}
const FEW = 8;
function EventLog() {
  const { data: events = [], error } = useQuery({
    queryKey: ['assistants', 'activity'],
    queryFn: api.assistantActivity,
  });
  const [all, setAll] = useState(false);
  if (!events.length && !error) return null;
  return (
    <div>
      <label className="label">{tr`Che cosa hanno fatto`}</label>
      <ul className="device-list">
        {events.slice(0, all ? undefined : FEW).map((e) => (
          <li key={e.id}>
            <span className="grow">
              <span className={e.failed ? 'error-text' : undefined}>
                {describeRule(e)}
                {e.times > 1 && ` ${tr`(${e.times} volte)`}`}
              </span>
              <span className="sub">
                {[
                  e.assistant,
                  e.mailbox,
                  new Date(e.at).toLocaleString(LANGUAGE, { day: 'numeric', month: 'short', ...NOW }),
                ]
                  .filter(Boolean)
                  .join(' · ')}
              </span>
            </span>
          </li>
        ))}
      </ul>
      {!all && events.length > FEW && (
        <button type="button" className="btn" onClick={() => setAll(true)}>
          {tr`Mostra tutto`}
        </button>
      )}
      {error && <div className="error-text">{(error as Error).message}</div>}
    </div>
  );
}

/** A text to copy exactly as is. */
export function ToCopy({ text }: { text: string }) {
  const [done, setDone] = useState(false);
  return (
    <span className="da-copiare">
      <code>{text}</code>
      <button
        type="button"
        className="icon-btn"
        title={done ? tr`Copiato` : tr`Copia`}
        onClick={() =>
          void navigator.clipboard?.writeText(text).then(
            () => setDone(true),
            () => {},
          )
        }
      >
        <Copy size={14} color={done ? 'var(--success)' : undefined} />
      </button>
    </span>
  );
}

/** What an assistant may do, on which mailboxes and for how long; and the password that confirms it. */
export function AssistantChoices({
  mailboxes,
  permissions,
  setPermissions,
  choices,
  setChoices,
  days,
  setDays,
  password,
  setPassword,
}: {
  mailboxes: { id: string; name: string }[];
  permissions: Set<AssistantScope>;
  setPermissions: (p: Set<AssistantScope>) => void;
  /** null = all mailboxes, future ones included. */ choices: Set<string> | null;
  setChoices: (c: Set<string> | null) => void;
  days: string;
  setDays: (d: string) => void;
  password: string;
  setPassword: (p: string) => void;
}) {
  const change = <T,>(s: Set<T>, x: T) => {
    const n = new Set(s);
    if (!n.delete(x)) n.add(x);
    return n;
  };
  const sends = permissions.has('mail:send');
  return (
    <>
      <span className="label">{tr`Può`}</span>
      {PERMISSIONS.map(([p, title, note]) => (
        <label className="check" key={p}>
          <input type="checkbox" checked={permissions.has(p)} onChange={() => setPermissions(change(permissions, p))} />
          <span>
            {title}
            {note && <span className="muted"> ({note})</span>}
          </span>
        </label>
      ))}
      {sends && (
        <div className="error-text">{tr`Attenzione: una mail scritta apposta può provare a dare ordini all'assistente. Con questo permesso potrebbe spedire a tuo nome. Le bozze sono più sicure.`}</div>
      )}
      {mailboxes.length > 1 && (
        <>
          <span className="label">{tr`Caselle`}</span>
          <label className="check">
            <input
              type="checkbox"
              checked={!choices}
              onChange={() => setChoices(choices ? null : new Set(mailboxes.map((c) => c.id)))}
            />{' '}
            {tr`Tutte, anche quelle che aggiungerai`}
          </label>
          {choices &&
            mailboxes.map((c) => (
              <label className="check rientro" key={c.id}>
                <input type="checkbox" checked={choices.has(c.id)} onChange={() => setChoices(change(choices, c.id))} />{' '}
                {c.name}
              </label>
            ))}
        </>
      )}
      <label className="label" htmlFor="durata-assistente">{tr`Vale per`}</label>
      <select id="durata-assistente" className="select" value={days} onChange={(e) => setDays(e.target.value)}>
        {DURATIONS.map(([v, n]) => (
          <option key={v} value={v}>
            {n}
          </option>
        ))}
      </select>
      <input
        className="input"
        type="password"
        autoComplete="current-password"
        required
        placeholder={tr`La tua password di Posta`}
        aria-label={tr`La tua password di Posta`}
        value={password}
        onChange={(e) => setPassword(e.target.value)}
      />
    </>
  );
}

/** The assistants (Claude and others) that can use Posta, each with its own permissions. */
export function AssistantSettings({
  direct,
  setDirect,
}: {
  /** What it writes goes straight into the message. */ direct: boolean;
  setDirect: (yes: boolean) => void;
}) {
  const qc = useQueryClient();
  const { data: state, error } = useQuery({ queryKey: ['assistants'], queryFn: api.assistants });
  const mailboxes = useAccounts(true).data ?? [];
  const [created, setCreated] = useState(false);
  const [name, setName] = useState('Claude');
  const [permissions, setPermissions] = useState<Set<AssistantScope>>(
    new Set(['mail:read', 'mail:draft', 'calendar:read']),
  );
  const [choices, setChoices] = useState<Set<string> | null>(null);
  const [days, setDays] = useState('90');
  const [password, setPassword] = useState('');
  const [token, setToken] = useState<string | null>(null);
  const [failure, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const perform = async (f: () => Promise<void>) => {
    setBusy(true);
    setError('');
    try {
      await f();
      await qc.invalidateQueries({ queryKey: ['assistants'] });
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <div className="hint">
        {tr`Un assistente come Claude può leggere la tua posta e i calendari, solo con i permessi che scegli tu. Quello che legge arriva a chi lo gestisce: per Claude, ad Anthropic.`}
      </div>
      {error && <div className="error-text">{(error as Error).message}</div>}
      {token && state ? (
        <div className="password-form">
          <b>{tr`Fatto. Copia la chiave adesso: non la rivedrai più.`}</b>
          <ToCopy text={token} />
          <label className="label">{tr`Indirizzo`}</label>
          <ToCopy text={state.url} />
          <div className="hint">
            {trn`Su claude.ai: Connettori, «Aggiungi connettore personalizzato», incolla l'indirizzo e scegli «API key» con la chiave. Se non c'è, scegli «No sign-in» e fra le «Request headers» metti ${(<code>Authorization</code>)} con valore ${(<code>Bearer</code>)}, uno spazio e la chiave.`}
          </div>
          <div className="form-actions">
            <button type="button" className="btn primary" onClick={() => setToken(null)}>{tr`L'ho copiata`}</button>
          </div>
        </div>
      ) : (
        <>
          {!!state?.tokens.length && (
            <ul className="device-list">
              {state.tokens.map((t) => (
                <li key={t.id}>
                  <span className="grow">
                    <b>{t.name}</b>
                    <span className="sub">
                      {t.scopes.map((s) => PERMISSIONS.find(([p]) => p === s)?.[1]).join(' · ')}
                    </span>
                    {t.site && <span className="sub">{tr`collegato da ${t.site}`}</span>}
                    <span className="sub">
                      {t.accounts
                        ? t.accounts
                            .map((id) => mailboxes.find((c) => c.id === id)?.name ?? tr`casella tolta`)
                            .join(', ')
                        : tr`Tutte le caselle`}{' '}
                      ·{' '}
                      {t.expiresAt
                        ? new Date(t.expiresAt) < new Date()
                          ? tr`scaduta`
                          : tr`scade il ${dateText(t.expiresAt)}`
                        : tr`senza scadenza`}{' '}
                      ·{' '}
                      {t.lastUsed
                        ? tr`usata ${new Date(t.lastUsed).toLocaleString(LANGUAGE, { day: 'numeric', month: 'short', ...NOW })} da ${t.lastIp}`
                        : tr`mai usata`}
                    </span>
                  </span>
                  <button
                    className="btn danger"
                    disabled={busy}
                    onClick={async () =>
                      (await confirm(tr`Scollegare ${t.name}?`, tr`Scollega`, { danger: true })) &&
                      void perform(async () => void (await api.deleteAssistant(t.id)))
                    }
                  >{tr`Scollega`}</button>
                </li>
              ))}
            </ul>
          )}
          {created ? (
            <form
              className="password-form"
              onSubmit={(e) => {
                e.preventDefault();
                void perform(async () => {
                  const r = await api.createAssistant({
                    name: name,
                    scopes: [...permissions],
                    accounts: choices && [...choices],
                    days: days ? Number(days) : null,
                    password,
                  });
                  setToken(r.token);
                  setPassword('');
                  setCreated(false);
                });
              }}
            >
              <label className="label" htmlFor="nome-assistente">{tr`Nome`}</label>
              <input
                id="nome-assistente"
                className="input"
                required
                maxLength={60}
                value={name}
                onChange={(e) => setName(e.target.value)}
              />
              <AssistantChoices
                mailboxes={mailboxes}
                permissions={permissions}
                setPermissions={setPermissions}
                choices={choices}
                setChoices={setChoices}
                days={days}
                setDays={setDays}
                password={password}
                setPassword={setPassword}
              />
              <div className="form-actions">
                <button type="button" className="btn ghost" onClick={() => setCreated(false)}>{tr`Annulla`}</button>
                <button
                  type="submit"
                  className="btn primary"
                  disabled={busy || !permissions.size || choices?.size === 0}
                >{tr`Crea la chiave`}</button>
              </div>
            </form>
          ) : (
            <div>
              <button className="btn primary" onClick={() => setCreated(true)}>{tr`Collega un assistente`}</button>
            </div>
          )}
          {!created && (
            <div>
              <label className="check">
                <input type="checkbox" checked={direct} onChange={(e) => setDirect(e.target.checked)} />
                {tr`Risposta diretta`}
              </label>
              <div className="hint">{tr`Il testo che chiedi all'assistente finisce subito nel messaggio, senza ripassare dalla sua chat; con “Annulla” torna il tuo. Spenta, Posta te lo propone e decidi tu. Non parte mai niente da solo.`}</div>
            </div>
          )}
          {!created && state && (
            <div>
              <label className="label">{tr`Senza chiave`}</label>
              <ToCopy text={state.url} />
              <div className="hint">{tr`Per ChatGPT, Claude e gli altri assistenti che chiedono il permesso da soli: aggiungi questo indirizzo come connettore (MCP) e scegli OAuth. Ti portano qui a dire che cosa possono fare, senza copiare chiavi.`}</div>
            </div>
          )}
          {!created && <EventLog />}
          {!created && (
            <div>
              <label className="label">{tr`Per chi programma`}</label>
              <a href="/api-docs/" target="_blank" rel="noreferrer">{tr`Documentazione delle API`}</a>
              <div className="hint">{tr`Tutte le chiamate del server, spiegate. Quelle che leggono si possono anche provare.`}</div>
            </div>
          )}
        </>
      )}
      {failure && (
        <div className="error-text" role="alert">
          {failure}
        </div>
      )}
    </>
  );
}
