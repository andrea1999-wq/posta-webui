import { useQueryClient } from '@tanstack/react-query';
import { ArrowLeft, Ellipsis, Pencil, Plus, Trash2, X } from 'lucide-react';
import { useRef, useState } from 'react';
import { DEFAULT_PORTS } from '../../../../shared/mailPorts';
import { conferma } from '../../core/dialogs';
import type { AccountDefaults, AccountInput, AccountView, DiscoveredServers, OauthProvider, TlsMode } from '../../../../shared/types';
import { conAccessi, conFornitore, conServer, fornitoreDelServer, fornitoreDi, FORNITORI, indirizzoIntero, mancanti, newAccountInput, primaVista, segnaVista, NOMI, type Fornitore } from '../accountForm';
import { api } from '../../core/api';
import { ColoreCasella } from './AccountColor';
import { PrimaConfigurazione } from '../../settings/components/ServerSignIns';
import { AccessoSito } from './SiteSignIn';
import { Logo } from './Logo';
import { tr, trn } from '../../core/language';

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
      <legend>{kind === 'imap' ? tr`In arrivo (IMAP)` : tr`In uscita (SMTP)`}</legend>
      <div className="grid3">
        <div>
          <label className="label">{tr`Server`}</label>
          <input className="input" value={value.host} placeholder={`${kind}.example.com`} onChange={(e) => onChange({ ...value, host: e.target.value })} />
        </div>
        <div>
          <label className="label">{tr`Cifratura`}</label>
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
            <option value="none">{tr`Nessuna (non sicura)`}</option>
          </select>
        </div>
        <div>
          <label className="label">{tr`Porta`}</label>
          <input className="input" type="number" value={value.port} onChange={(e) => onChange({ ...value, port: Number(e.target.value) })} />
        </div>
      </div>
      <div className="grid2">
        <div>
          <label className="label">{tr`Nome utente`}</label>
          <input className="input" value={value.user} autoComplete="off" onChange={(e) => onChange({ ...value, user: e.target.value })} />
        </div>
        <div>
          <label className="label">{tr`Password`}</label>
          <input
            className="input"
            type="password"
            value={value.password ?? ''}
            autoComplete="new-password"
            placeholder={editing ? tr`Non cambiata` : passwordHint}
            onChange={(e) => onChange({ ...value, password: e.target.value })}
          />
        </div>
      </div>
      {value.tls === 'none' && <div className="error-text" style={{ fontSize: 12 }}>{tr`Senza cifratura password e posta viaggiano in chiaro.`}</div>}
    </fieldset>
  );
}

function AccountForm({
  initial,
  id,
  oauth,
  accessi,
  onConfigura,
  onDone,
  onCancel,
  altre,
}: {
  /** The other mailboxes, to tell which colours are taken. */
  altre: AccountView[];
  initial: AccountInput;
  id?: string;
  /** Mailbox already connected on Google's or Microsoft's site: no servers or password. */
  oauth?: OauthProvider | null;
  /** Where one can sign in without a password on this server. */
  accessi: OauthProvider[];
  /** The server's manager can turn on the missing sign-ins. */
  onConfigura?: () => void;
  onDone: (avviso?: string | null) => void;
  onCancel: () => void;
}) {
  const qui = (f: Fornitore | null) => f && conAccessi(f, accessi);
  const [v, setV] = useState(initial);
  const [busy, setBusy] = useState<string | null>(null);
  const [status, setStatus] = useState<{ ok: boolean; text: string } | null>(null);
  /** First only the address; then, depending on the service, the password or signing in on its site. */
  const [passo, setPasso] = useState<'indirizzo' | 'accesso'>(id ? 'accesso' : 'indirizzo');
  const [servizio, setServizio] = useState<Fornitore | null>(() => (id ? qui(fornitoreDelServer(initial.imap.host)) : null));
  /** Servers are typed by hand (or one wants to see them). */
  const [server, setServer] = useState(false);
  /** Found by searching the domain; `check` = only DNS points to them and they must be recognised. */
  const [trovati, setTrovati] = useState<DiscoveredServers | null>(null);
  const [confermati, setConfermati] = useState(false);
  /** The less used services too. */
  const [altri, setAltri] = useState(false);
  const ricerca = useRef(0);
  const email = v.email.trim();
  /** Gmail still allows app passwords: whoever already has one keeps it until they change it. */
  const [conPassword, setConPassword] = useState(!!id && !oauth && !!servizio?.imap);
  const sito = oauth ?? (conPassword ? null : servizio?.oauth) ?? null;

  /** The mailbox name follows the address until it's changed. */
  const conEmail = (cur: AccountInput, email: string): AccountInput => {
    const segue = (user: string) => (!user || user === cur.email ? email : user);
    return { ...cur, email, name: cur.name && cur.name !== cur.email ? cur.name : email, imap: { ...cur.imap, user: segue(cur.imap.user) }, smtp: { ...cur.smtp, user: segue(cur.smtp.user) } };
  };
  const setEmail = (nuova: string) => {
    ricerca.current++;
    setBusy(null);
    setStatus(null);
    setV((cur) => {
      // In an already connected mailbox only the shown address changes, not the sign-in name.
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
    setConPassword(false);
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
    // That service's servers and password must not remain for the next one.
    setV((cur) => ({ ...newAccountInput([], VUOTI), name: cur.name, displayName: cur.displayName, email: cur.email, color: cur.color }));
  };

  /** From the address alone to the servers. The password isn't needed and isn't sent. */
  const continua = async () => {
    if (!indirizzoIntero(email)) return setStatus({ ok: false, text: tr`Scrivi un indirizzo intero, come nome@example.com.` });
    const noto = qui(fornitoreDi(email));
    if (noto) return usa(noto);
    const giro = ++ricerca.current;
    setBusy('cerca');
    setStatus(null);
    try {
      const { found } = await api.discoverAccount(email);
      // The address may have changed meanwhile: that result is no longer valid.
      if (giro !== ricerca.current) return;
      if (!found) {
        aMano();
        return setStatus({ ok: false, text: tr`Non ho trovato i server di questo indirizzo: di solito sono nella pagina di aiuto del tuo servizio.` });
      }
      const f = qui(fornitoreDelServer(found.imap.host));
      if (f?.oauth || f?.chiuso) return usa(f);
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
        setStatus({ ok: true, text: tr`Collegamento riuscito, in arrivo e in uscita.` });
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

  const servizi = FORNITORI.map((f) => conAccessi(f, accessi));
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
          {accessi.length > 0 && (
            <div className="siti">
              {accessi.map((chi) => (
                <AccessoSito key={chi} chi={chi} email="" displayName={v.displayName} color={v.color} breve onDone={onDone} />
              ))}
            </div>
          )}
          <div>
            <label className="label" htmlFor="indirizzo">{accessi.length ? tr`Oppure scrivi il tuo indirizzo` : tr`Scrivi il tuo indirizzo`}</label>
            <input id="indirizzo" className="input grande" type="email" autoComplete="email" placeholder={tr`nome@example.com`} value={v.email} onChange={(e) => setEmail(e.target.value)} />
            <div className="hint">{tr`Il servizio lo riconosco io. Se il dominio è tuo cerco i server chiedendo solo del dominio, mai dell'indirizzo intero.`}</div>
          </div>
          <div>
            <div className="label">{tr`O scegli il servizio`}</div>
            <div className="servizi">
              {servizi.filter((f) => f.principale).map((f) => (
                <button type="button" className="servizio" key={f.id} onClick={() => usa(f)}>
                  <Logo id={f.id} /> {f.nome}
                </button>
              ))}
              {altri && servizi.filter((f) => !f.principale).map((f) => (
                <button type="button" className="servizio" key={f.id} onClick={() => usa(f)}>
                  <Logo id={f.id} /> {f.nome}
                </button>
              ))}
              {altri ? (
                <button type="button" className="servizio" onClick={aMano}>
                  <Logo id="mano" /> {tr`Scrivo i server a mano`}
                </button>
              ) : (
                <button type="button" className="servizio" onClick={() => setAltri(true)}>
                  <span className="logo-servizio" aria-hidden="true"><Ellipsis size={20} /></span> {tr`Altri servizi`}
                </button>
              )}
            </div>
          </div>
        </div>
        <div className="dialog-foot">
          {piede}
          <button type="button" className="btn ghost" onClick={onCancel}>{tr`Annulla`}</button>
          <button type="submit" className="btn primary" disabled={busy !== null || !email}>
            {busy === 'cerca' ? tr`Cerco…` : tr`Continua`}
          </button>
        </div>
      </form>
    );

  const manuale = server && !sito;
  const dettagli = (
    <div className="grid2">
      <div>
        <label className="label">{tr`Il tuo nome (lo vede chi riceve)`}</label>
        <input className="input" value={v.displayName} autoComplete="name" onChange={(e) => setV({ ...v, displayName: e.target.value })} />
      </div>
      <div>
        <label className="label">{tr`Nome della casella`}</label>
        <input className="input" value={v.name} placeholder={tr`Lavoro`} onChange={(e) => setV({ ...v, name: e.target.value })} />
      </div>
      <div>
        <label className="label">{tr`Colore`}</label>
        <ColoreCasella value={v.color} altre={altre} onChange={(color) => setV({ ...v, color })} />
      </div>
    </div>
  );
  const pronta = !busy && (!trovati?.check || confermati) && !servizio?.chiuso && indirizzoIntero(email);

  return (
    <form
      className="dialog-form"
      onSubmit={(e) => {
        e.preventDefault();
        if (pronta && (!sito || id)) void run('save');
      }}
    >
      <div className="dialog-body">
        {!id && (
          <div className="scelto">
            <button type="button" className="icon-btn" title={tr`Cambia servizio`} onClick={indietro}>
              <ArrowLeft size={17} />
            </button>
            <Logo id={servizio?.id ?? 'mano'} />
            <b>{servizio?.nome ?? (trovati ? email.split('@')[1] : tr`Server a mano`)}</b>
          </div>
        )}
        {servizio?.chiuso ? (
          <>
            <div className="error-text">{onConfigura ? tr`${servizio.nome} fa entrare solo dal suo sito: prima va configurato su questo server.` : servizio.chiuso}</div>
            {onConfigura && (
              <button type="button" className="btn primary" style={{ justifySelf: 'start', alignSelf: 'flex-start' }} onClick={onConfigura}>
                {tr`Configura`}
              </button>
            )}
          </>
        ) : (
          <>
            <div>
              <label className="label">{tr`Indirizzo email`}</label>
              <input className="input" value={v.email} type="email" autoComplete="off" placeholder={sito && !id ? tr`Facoltativo: lo dice ${NOMI[sito]}` : tr`nome@example.com`} onChange={(e) => setEmail(e.target.value)} />
            </div>
            {trovati?.check && !confermati && (
              <div className="error-text">
                {trn`Il dominio ${email.split('@')[1]} indica il server ${<b>{trovati.imap.host}</b>}, che è di qualcun altro: la password andrà lì. Continua solo se riconosci il tuo servizio di posta.`}{' '}
                <button type="button" className="btn" onClick={() => setConfermati(true)}>{tr`Lo riconosco`}</button>
              </div>
            )}
            {sito ? (
              <>
                <AccessoSito key={sito} chi={sito} email={v.email} displayName={v.displayName} color={v.color} ricollega={!!oauth} onDone={onDone} />
                {!oauth && servizio?.imap && <button type="button" className="link-btn" onClick={() => setConPassword(true)}>{id ? tr`Resta con la password per le app` : tr`Usa una password per le app`}</button>}
              </>
            ) : (
              !manuale && (
                <div>
                  <label className="label">{servizio?.perApp ? tr`Password per le app` : tr`Password`}</label>
                  <input
                    className="input"
                    type="password"
                    value={v.imap.password ?? ''}
                    autoComplete="new-password"
                    placeholder={id ? tr`Non cambiata` : ''}
                    onChange={(e) => {
                      // Google shows it in groups of four letters: the spaces aren't part of it.
                      const password = servizio?.id === 'gmail' ? e.target.value.replace(/\s/g, '') : e.target.value;
                      setV({ ...v, imap: { ...v.imap, password }, smtp: { ...v.smtp, password } });
                    }}
                  />
                  {(servizio?.nota || trovati?.oauthOnly) && (
                    <div className="hint">
                      {servizio?.nota ?? tr`Questo servizio non accetta la password normale: creane una “per le app” sul suo sito.`}{' '}
                      {servizio?.link && <a href={servizio.link} target="_blank" rel="noreferrer">{tr`Creala qui`}</a>}
                    </div>
                  )}
                  {servizio?.oauth && (
                    <button type="button" className="link-btn" onClick={() => setConPassword(false)}>{tr`Continua con ${NOMI[servizio.oauth]}, senza password`}</button>
                  )}
                </div>
              )
            )}
            {manuale && (
              <>
                <ServerFields kind="imap" value={v.imap} editing={!!id} passwordHint="" onChange={(imap) => setV({ ...v, imap })} />
                <ServerFields kind="smtp" value={v.smtp} editing={!!id} passwordHint={tr`Come in arrivo`} onChange={(smtp) => setV({ ...v, smtp })} />
              </>
            )}
            <details className="altro" open={!!id || manuale}>
              <summary>{sito ? tr`Nome, colore` : tr`Nome, colore e server`}</summary>
              {dettagli}
              {!sito && (
                <>
                  <label className="check">
                    <input type="checkbox" checked={v.appendSent} onChange={(e) => setV({ ...v, appendSent: e.target.checked })} />
                    {tr`Salva una copia in Inviati`}
                    <span className="muted">{tr`(spegnila se lo fa già il servizio)`}</span>
                  </label>
                  {!manuale && v.imap.host && (
                    <div className="trovati">
                      <b>{tr`In arrivo`}</b> <span>{v.imap.host}:{v.imap.port}</span>
                      <b>{tr`In uscita`}</b> <span>{v.smtp.host}:{v.smtp.port}</span>
                      <button type="button" className="link-btn" onClick={() => setServer(true)}>{tr`Cambia`}</button>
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
        <button type="button" className="btn ghost" onClick={onCancel}>{tr`Annulla`}</button>
        {!sito && !servizio?.chiuso && (
          <button type="button" className="btn" onClick={() => void run('test')} disabled={!pronta}>
            {busy === 'test' ? tr`Provo…` : tr`Prova`}
          </button>
        )}
        {(!sito || id) && !servizio?.chiuso && (
          <button type="submit" className="btn primary" disabled={!pronta}>
            {busy === 'save' ? tr`Mi collego…` : id ? tr`Salva` : tr`Collega`}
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
  accessi,
  gestore,
  onConfigura,
  onClose,
  startWithNew,
}: {
  accounts: AccountView[];
  defaults: AccountDefaults;
  accessi: OauthProvider[];
  /** Manages the server: at first start sets up Google's and Microsoft's sign-ins. */
  gestore: boolean;
  onConfigura: () => void;
  onClose: () => void;
  startWithNew?: boolean;
}) {
  const qc = useQueryClient();
  const [editing, setEditing] = useState<{ id?: string; oauth?: OauthProvider | null; input: AccountInput } | null>(
    startWithNew ? { input: newAccountInput(accounts.map((a) => a.color), defaults) } : null,
  );
  const [avviso, setAvviso] = useState<string | null>(null);
  const mancano = mancanti(accessi);
  const [prima, setPrima] = useState(() => !!startWithNew && gestore && mancano.length > 0 && !primaVista());
  const refresh = () => {
    void qc.invalidateQueries({ queryKey: ['accounts'] });
    void qc.invalidateQueries({ queryKey: ['folders'] });
    void qc.invalidateQueries({ queryKey: ['messages'] });
  };

  if (prima)
    return (
      <div className="overlay">
        <div className="dialog" role="dialog" aria-modal="true">
          <PrimaConfigurazione
            mancano={mancano}
            onClose={onClose}
            onContinua={() => {
              segnaVista();
              setPrima(false);
            }}
          />
        </div>
      </div>
    );
  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="dialog" role="dialog" aria-modal="true">
        <div className="dialog-head">
          <h2>{editing ? (editing.id ? tr`Modifica casella` : tr`Nuova casella`) : tr`Caselle`}</h2>
          <button className="icon-btn" onClick={onClose} title={tr`Chiudi`}>
            <X size={17} />
          </button>
        </div>
        {editing ? (
          <AccountForm
            initial={editing.input}
            altre={accounts.filter((a) => a.id !== editing.id)}
            id={editing.id}
            oauth={editing.oauth}
            accessi={accessi}
            onConfigura={gestore ? onConfigura : undefined}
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
              {accounts.length === 0 && <div className="muted">{tr`Ancora nessuna casella.`}</div>}
              {accounts.map((a) => (
                <div className="account-card" key={a.id}>
                  <span className="swatch" style={{ background: a.color, cursor: 'default' }} />
                  <div className="grow">
                    <div style={{ fontWeight: 600 }}>{a.name}</div>
                    <div className="sub">
                      {a.email} · {a.imap.host}
                    </div>
                  </div>
                  <button className="icon-btn" title={tr`Modifica`} onClick={() => setEditing({ id: a.id, oauth: a.oauth, input: fromView(a) })}>
                    <Pencil size={16} />
                  </button>
                  <button
                    className="icon-btn"
                    title={tr`Togli`}
                    onClick={async () => {
                      if (!(await conferma(tr`Togliere ${a.name}?`, tr`Togli`, { testo: tr`La posta sul server resta dov'è.`, pericolo: true }))) return;
                      setAvviso(null);
                      // With mail still in the outbox the server refuses and says what to do.
                      await api.deleteAccount(a.id).then(refresh, (err: Error) => setAvviso(err.message));
                    }}
                  >
                    <Trash2 size={16} />
                  </button>
                </div>
              ))}
            </div>
            <div className="dialog-foot">
              <span className="grow muted">{tr`Password e accessi restano cifrati sul server e non tornano mai al browser.`}</span>
              <button className="btn primary" onClick={() => setEditing({ input: newAccountInput(accounts.map((a) => a.color), defaults) })}>
                <Plus size={15} /> {tr`Aggiungi casella`}
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
