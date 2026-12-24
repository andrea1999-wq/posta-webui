import { useQueryClient } from '@tanstack/react-query';
import { ArrowLeft, Pencil, Plus, Trash2, X } from 'lucide-react';
import { useRef, useState } from 'react';
import { DEFAULT_PORTS } from '../../../shared/mailPorts';
import type { AccountDefaults, AccountInput, AccountView, DiscoveredServers, TlsMode } from '../../../shared/types';
import { conFornitore, conServer, fornitoreDelServer, fornitoreDi, FORNITORI, indirizzoIntero, newAccountInput, type Fornitore } from '../accountForm';
import { api } from '../api';
import { ACCOUNT_COLORS } from '../util';
import { AccessoMicrosoft } from './AccessoMicrosoft';

function fromView(a: AccountView): AccountInput {
  return {
    name: a.name,
    displayName: a.displayName,
    email: a.email,
    color: a.color,
    imap: { ...a.imap, password: '' },
    smtp: { ...a.smtp, password: '' },
    appendSent: a.appendSent,
  };
}

function ServerFields({
  kind,
  value,
  onChange,
  editing,
  passwordHint,
}: {
  kind: 'imap' | 'smtp';
  value: AccountInput['imap'];
  onChange: (v: AccountInput['imap']) => void;
  editing: boolean;
  /** Placeholder for a blank password on a new account. */
  passwordHint: string;
}) {
  return (
    <fieldset>
      <legend>{kind === 'imap' ? 'In arrivo (IMAP)' : 'In uscita (SMTP)'}</legend>
      <div className="grid3">
        <div>
          <label className="label">Server</label>
          <input className="input" value={value.host} placeholder={`${kind}.example.com`} onChange={(e) => onChange({ ...value, host: e.target.value })} />
        </div>
        <div>
          <label className="label">Cifratura</label>
          <select
            className="select"
            value={value.tls}
            onChange={(e) => {
              const tls = e.target.value as TlsMode;
              onChange({ ...value, tls, port: DEFAULT_PORTS[kind][tls] });
            }}
          >
            <option value="tls">SSL/TLS</option>
            <option value="starttls">STARTTLS</option>
            <option value="none">Nessuna (non sicura)</option>
          </select>
        </div>
        <div>
          <label className="label">Porta</label>
          <input className="input" type="number" value={value.port} onChange={(e) => onChange({ ...value, port: Number(e.target.value) })} />
        </div>
      </div>
      <div className="grid2">
        <div>
          <label className="label">Nome utente</label>
          <input className="input" value={value.user} autoComplete="off" onChange={(e) => onChange({ ...value, user: e.target.value })} />
        </div>
        <div>
          <label className="label">Password</label>
          <input
            className="input"
            type="password"
            value={value.password ?? ''}
            autoComplete="new-password"
            placeholder={editing ? 'Non cambiata' : passwordHint}
            onChange={(e) => onChange({ ...value, password: e.target.value })}
          />
        </div>
      </div>
      {value.tls === 'none' && <div className="error-text" style={{ fontSize: 12 }}>Senza cifratura password e posta viaggiano in chiaro.</div>}
    </fieldset>
  );
}

function AccountForm({
  initial,
  id,
  microsoft,
  onDone,
  onCancel,
}: {
  initial: AccountInput;
  id?: string;
  /** Casella già collegata con Microsoft: niente server né password. */
  microsoft?: boolean;
  onDone: (avviso?: string | null) => void;
  onCancel: () => void;
}) {
  const [v, setV] = useState(initial);
  const [busy, setBusy] = useState<string | null>(null);
  const [status, setStatus] = useState<{ ok: boolean; text: string } | null>(null);
  /** Prima solo l'indirizzo; poi, secondo il servizio, la password o l'accesso dal suo sito. */
  const [passo, setPasso] = useState<'indirizzo' | 'accesso'>(id ? 'accesso' : 'indirizzo');
  const [servizio, setServizio] = useState<Fornitore | null>(() => (id ? fornitoreDelServer(initial.imap.host) : null));
  /** I server si scrivono a mano (o si vogliono vedere). */
  const [server, setServer] = useState(false);
  /** Trovati cercando il dominio; `check` = li indica solo il DNS e vanno riconosciuti. */
  const [trovati, setTrovati] = useState<DiscoveredServers | null>(null);
  const [confermati, setConfermati] = useState(false);
  const ricerca = useRef(0);
  const email = v.email.trim();
  const daMicrosoft = microsoft || !!servizio?.microsoft;

  /** Il nome della casella segue l'indirizzo finché non lo si cambia. */
  const conEmail = (cur: AccountInput, email: string): AccountInput => {
    const segue = (user: string) => (!user || user === cur.email ? email : user);
    return { ...cur, email, name: cur.name && cur.name !== cur.email ? cur.name : email, imap: { ...cur.imap, user: segue(cur.imap.user) }, smtp: { ...cur.smtp, user: segue(cur.smtp.user) } };
  };
  const setEmail = (nuova: string) => {
    ricerca.current++;
    setBusy(null);
    setStatus(null);
    setV((cur) => {
      // In una casella già collegata cambia solo l'indirizzo mostrato, non con che nome si entra.
      if (id) return { ...cur, email: nuova };
      const n = conEmail(cur, nuova);
      return servizio && !server ? conFornitore(n, servizio) : n;
    });
  };
  const usa = (f: Fornitore) => {
    ricerca.current++;
    setBusy(null);
    setStatus(null);
    setServizio(f);
    setTrovati(null);
    setServer(false);
    setV((cur) => conFornitore(cur, f));
    setPasso('accesso');
  };
  const aMano = () => {
    ricerca.current++;
    setBusy(null);
    setStatus(null);
    setServizio(null);
    setTrovati(null);
    setServer(true);
    setPasso('accesso');
  };
  const indietro = () => {
    ricerca.current++;
    setPasso('indirizzo');
    setBusy(null);
    setStatus(null);
    setServizio(null);
    setTrovati(null);
    setServer(false);
    // Server e password di quel servizio non devono restare per il prossimo.
    setV((cur) => ({ ...newAccountInput(0, VUOTI), name: cur.name, displayName: cur.displayName, email: cur.email, color: cur.color }));
  };

  /** Dal solo indirizzo ai server. La password non serve e non viene mandata. */
  const continua = async () => {
    if (!indirizzoIntero(email)) return setStatus({ ok: false, text: 'Scrivi un indirizzo intero, come nome@example.com.' });
    const noto = fornitoreDi(email);
    if (noto) return usa(noto);
    const giro = ++ricerca.current;
    setBusy('cerca');
    setStatus(null);
    try {
      const { found } = await api.discoverAccount(email);
      // Nel frattempo l'indirizzo può essere cambiato: quel risultato non vale più.
      if (giro !== ricerca.current) return;
      if (!found) {
        aMano();
        return setStatus({ ok: false, text: 'Non ho trovato i server di questo indirizzo: di solito sono nella pagina di aiuto del tuo servizio.' });
      }
      const f = fornitoreDelServer(found.imap.host);
      if (f?.microsoft) return usa(f);
      setServizio(f);
      setTrovati(found);
      setConfermati(!found.check);
      setV((cur) => conServer(cur, found.imap, found.smtp, f?.appendSent ?? true));
      setPasso('accesso');
      setBusy(null);
    } catch (err) {
      if (giro !== ricerca.current) return;
      setStatus({ ok: false, text: (err as Error).message });
      setBusy(null);
    }
  };

  const run = async (what: 'test' | 'save') => {
    setBusy(what);
    setStatus(null);
    try {
      const invio: AccountInput = { ...v, smtp: { ...v.smtp, password: v.smtp.password || (id ? '' : v.imap.password) } };
      if (what === 'test') {
        await api.testAccount(invio, id);
        setStatus({ ok: true, text: 'Collegamento riuscito, in arrivo e in uscita.' });
      } else {
        if (id) await api.updateAccount(id, invio);
        else await api.createAccount(invio);
        onDone();
      }
    } catch (err) {
      setStatus({ ok: false, text: (err as Error).message });
    } finally {
      setBusy(null);
    }
  };

  const piede = (
    <span className={`grow ${status?.ok ? 'ok-text' : 'error-text'}`} role="status">
      {status?.text}
    </span>
  );

  if (passo === 'indirizzo')
    return (
      <form
        className="dialog-form"
        onSubmit={(e) => {
          e.preventDefault();
          void continua();
        }}
      >
        <div className="dialog-body">
          <div>
            <label className="label" htmlFor="indirizzo">Aggiungi il tuo indirizzo</label>
            <input id="indirizzo" className="input grande" type="email" autoFocus autoComplete="email" placeholder="nome@example.com" value={v.email} onChange={(e) => setEmail(e.target.value)} />
            <div className="hint">Il servizio lo riconosco io. Se il dominio è tuo cerco i server chiedendo solo del dominio, mai dell'indirizzo intero.</div>
          </div>
          <div>
            <div className="label">Oppure scegli il servizio</div>
            <div className="servizi">
              {FORNITORI.filter((f) => f.principale).map((f) => (
                <button type="button" className="servizio" key={f.id} onClick={() => usa(f)}>
                  {f.nome}
                </button>
              ))}
              <select
                className="servizio"
                aria-label="Altri servizi"
                value=""
                onChange={(e) => {
                  const f = FORNITORI.find((x) => x.id === e.target.value);
                  if (f) usa(f);
                  else aMano();
                }}
              >
                <option value="" disabled>Altri…</option>
                {FORNITORI.filter((f) => !f.principale).map((f) => (
                  <option key={f.id} value={f.id}>{f.nome}</option>
                ))}
                <option value="mano">Scrivo i server a mano</option>
              </select>
            </div>
          </div>
        </div>
        <div className="dialog-foot">
          {piede}
          <button type="button" className="btn ghost" onClick={onCancel}>Annulla</button>
          <button type="submit" className="btn primary" disabled={busy !== null || !email}>
            {busy === 'cerca' ? 'Cerco…' : 'Continua'}
          </button>
        </div>
      </form>
    );

  const manuale = server && !daMicrosoft;
  const dettagli = (
    <div className="grid2">
      <div>
        <label className="label">Il tuo nome (lo vede chi riceve)</label>
        <input className="input" value={v.displayName} autoComplete="name" onChange={(e) => setV({ ...v, displayName: e.target.value })} />
      </div>
      <div>
        <label className="label">Nome della casella</label>
        <input className="input" value={v.name} placeholder="Lavoro" onChange={(e) => setV({ ...v, name: e.target.value })} />
      </div>
      <div>
        <label className="label">Colore</label>
        <div className="swatches">
          {ACCOUNT_COLORS.map((c) => (
            <button type="button" key={c} className={`swatch ${v.color === c ? 'on' : ''}`} style={{ background: c }} onClick={() => setV({ ...v, color: c })} title={c} />
          ))}
        </div>
      </div>
    </div>
  );
  const pronta = !busy && (!trovati?.check || confermati) && !servizio?.chiuso && indirizzoIntero(email);

  return (
    <form
      className="dialog-form"
      onSubmit={(e) => {
        e.preventDefault();
        if (pronta && (!daMicrosoft || id)) void run('save');
      }}
    >
      <div className="dialog-body">
        {!id && (
          <div className="scelto">
            <button type="button" className="icon-btn" title="Cambia servizio" onClick={indietro}>
              <ArrowLeft size={17} />
            </button>
            <b>{servizio?.nome ?? (trovati ? email.split('@')[1] : 'Server a mano')}</b>
          </div>
        )}
        {servizio?.chiuso ? (
          <div className="error-text">{servizio.chiuso}</div>
        ) : (
          <>
            <div>
              <label className="label">Indirizzo email</label>
              <input className="input" value={v.email} type="email" autoComplete="off" placeholder={daMicrosoft && !id ? 'Facoltativo: lo dice Microsoft' : 'nome@example.com'} onChange={(e) => setEmail(e.target.value)} />
            </div>
            {trovati?.check && !confermati && (
              <div className="error-text">
                Il dominio {email.split('@')[1]} indica il server <b>{trovati.imap.host}</b>, che è di qualcun altro: la password andrà lì. Continua solo se riconosci il tuo servizio di posta.{' '}
                <button type="button" className="btn" onClick={() => setConfermati(true)}>Lo riconosco</button>
              </div>
            )}
            {daMicrosoft ? (
              <AccessoMicrosoft email={v.email} displayName={v.displayName} color={v.color} ricollega={!!id} onDone={onDone} />
            ) : (
              !manuale && (
                <div>
                  <label className="label">{servizio?.perApp ? 'Password per le app' : 'Password'}</label>
                  <input
                    className="input"
                    type="password"
                    value={v.imap.password ?? ''}
                    autoComplete="new-password"
                    placeholder={id ? 'Non cambiata' : ''}
                    onChange={(e) => {
                      // Google la mostra a gruppi di quattro lettere: gli spazi non ne fanno parte.
                      const password = servizio?.id === 'gmail' ? e.target.value.replace(/\s/g, '') : e.target.value;
                      setV({ ...v, imap: { ...v.imap, password }, smtp: { ...v.smtp, password } });
                    }}
                  />
                  {(servizio?.nota || trovati?.oauthOnly) && (
                    <div className="hint">
                      {servizio?.nota ?? 'Questo servizio non accetta la password normale: creane una “per le app” sul suo sito.'}{' '}
                      {servizio?.link && <a href={servizio.link} target="_blank" rel="noreferrer">Creala qui</a>}
                    </div>
                  )}
                </div>
              )
            )}
            {manuale && (
              <>
                <ServerFields kind="imap" value={v.imap} editing={!!id} passwordHint="" onChange={(imap) => setV({ ...v, imap })} />
                <ServerFields kind="smtp" value={v.smtp} editing={!!id} passwordHint="Come in arrivo" onChange={(smtp) => setV({ ...v, smtp })} />
              </>
            )}
            <details className="altro" open={!!id || manuale}>
              <summary>Nome, colore{daMicrosoft ? '' : ' e server'}</summary>
              {dettagli}
              {!daMicrosoft && (
                <>
                  <label className="check">
                    <input type="checkbox" checked={v.appendSent} onChange={(e) => setV({ ...v, appendSent: e.target.checked })} />
                    Salva una copia in Inviati
                    <span className="muted">(spegnila se lo fa già il servizio)</span>
                  </label>
                  {!manuale && v.imap.host && (
                    <div className="trovati">
                      <b>In arrivo</b> <span>{v.imap.host}:{v.imap.port}</span>
                      <b>In uscita</b> <span>{v.smtp.host}:{v.smtp.port}</span>
                      <button type="button" className="link-btn" onClick={() => setServer(true)}>Cambia</button>
                    </div>
                  )}
                </>
              )}
            </details>
          </>
        )}
      </div>
      <div className="dialog-foot">
        {piede}
        <button type="button" className="btn ghost" onClick={onCancel}>Annulla</button>
        {!daMicrosoft && !servizio?.chiuso && (
          <button type="button" className="btn" onClick={() => void run('test')} disabled={!pronta}>
            {busy === 'test' ? 'Provo…' : 'Prova'}
          </button>
        )}
        {(!daMicrosoft || id) && !servizio?.chiuso && (
          <button type="submit" className="btn primary" disabled={!pronta}>
            {busy === 'save' ? 'Mi collego…' : id ? 'Salva' : 'Collega'}
          </button>
        )}
      </div>
    </form>
  );
}

const VUOTI: AccountDefaults = { name: '', displayName: '', email: '', imap: { host: '', port: 993, tls: 'tls', user: '' }, smtp: { host: '', port: 465, tls: 'tls', user: '' }, password: false };
export function AccountsDialog({
  accounts,
  defaults,
  onClose,
  startWithNew,
}: {
  accounts: AccountView[];
  defaults: AccountDefaults;
  onClose: () => void;
  startWithNew?: boolean;
}) {
  const qc = useQueryClient();
  const [editing, setEditing] = useState<{ id?: string; microsoft?: boolean; input: AccountInput } | null>(
    startWithNew ? { input: newAccountInput(accounts.length, defaults) } : null,
  );
  const [avviso, setAvviso] = useState<string | null>(null);
  const refresh = () => {
    void qc.invalidateQueries({ queryKey: ['accounts'] });
    void qc.invalidateQueries({ queryKey: ['folders'] });
    void qc.invalidateQueries({ queryKey: ['messages'] });
  };

  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="dialog" role="dialog" aria-modal="true">
        <div className="dialog-head">
          <h2>{editing ? (editing.id ? 'Modifica casella' : 'Nuova casella') : 'Caselle'}</h2>
          <button className="icon-btn" onClick={onClose} title="Chiudi">
            <X size={17} />
          </button>
        </div>
        {editing ? (
          <AccountForm
            initial={editing.input}
            id={editing.id}
            microsoft={editing.microsoft}
            onCancel={() => (accounts.length ? setEditing(null) : onClose())}
            onDone={(a) => {
              setAvviso(a ?? null);
              refresh();
              setEditing(null);
            }}
          />
        ) : (
          <>
            <div className="dialog-body">
              {avviso && <div className="banner" role="status">{avviso}</div>}
              {accounts.length === 0 && <div className="muted">Ancora nessuna casella.</div>}
              {accounts.map((a) => (
                <div className="account-card" key={a.id}>
                  <span className="swatch" style={{ background: a.color, cursor: 'default' }} />
                  <div className="grow">
                    <div style={{ fontWeight: 600 }}>{a.name}</div>
                    <div className="sub">
                      {a.email} · {a.imap.host}
                    </div>
                  </div>
                  <button className="icon-btn" title="Modifica" onClick={() => setEditing({ id: a.id, microsoft: a.microsoft, input: fromView(a) })}>
                    <Pencil size={16} />
                  </button>
                  <button
                    className="icon-btn"
                    title="Togli"
                    onClick={async () => {
                      if (!window.confirm(`Togliere ${a.name}? La posta sul server resta dov'è.`)) return;
                      setAvviso(null);
                      // Con posta ancora in uscita il server rifiuta e dice che cosa fare.
                      await api.deleteAccount(a.id).then(refresh, (err: Error) => setAvviso(err.message));
                    }}
                  >
                    <Trash2 size={16} />
                  </button>
                </div>
              ))}
            </div>
            <div className="dialog-foot">
              <span className="grow muted">Password e accessi restano cifrati sul server e non tornano mai al browser.</span>
              <button className="btn primary" onClick={() => setEditing({ input: newAccountInput(accounts.length, defaults) })}>
                <Plus size={15} /> Aggiungi casella
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
