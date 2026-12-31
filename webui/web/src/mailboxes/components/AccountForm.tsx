import { ArrowLeft, Ellipsis } from 'lucide-react';
import { useRef, useState } from 'react';
import { DEFAULT_PORTS } from '../../../../shared/mailPorts';
import type {
  AccountInput,
  AccountView,
  DiscoveredServers,
  OauthProvider,
  Sound,
  TlsMode,
} from '../../../../shared/types';
import {
  withSignIns,
  withProvider,
  withServer,
  providerOfServer,
  providerOf,
  PROVIDERS,
  fullAddress,
  newAccountInput,
  NAMES,
  type Provider,
} from '../accountForm';
import { api } from '../../core/api';
import { MailboxColor } from './AccountColor';
import { SoundPicker } from './SoundPicker';
import { SiteAccess } from './SiteSignIn';
import { Logo } from './Logo';
import { tr, trn } from '../../core/language';
import { EMPTIES } from './AccountsDialog';

export function fromView(a: AccountView): AccountInput {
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
          <input
            className="input"
            value={value.host}
            placeholder={`${kind}.example.com`}
            onChange={(e) => onChange({ ...value, host: e.target.value })}
          />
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
          <input
            className="input"
            type="number"
            value={value.port}
            onChange={(e) => onChange({ ...value, port: Number(e.target.value) })}
          />
        </div>
      </div>
      <div className="grid2">
        <div>
          <label className="label">{tr`Nome utente`}</label>
          <input
            className="input"
            value={value.user}
            autoComplete="off"
            onChange={(e) => onChange({ ...value, user: e.target.value })}
          />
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
      {value.tls === 'none' && (
        <div
          className="error-text"
          style={{ fontSize: 12 }}
        >{tr`Senza cifratura password e posta viaggiano in chiaro.`}</div>
      )}
    </fieldset>
  );
}

export function AccountForm({
  initial,
  id,
  oauth,
  signIns,
  onSetUp,
  onDone,
  onCancel,
  otherAccounts,
  sound: soundNow,
}: {
  /** The other mailboxes, to tell which colours are taken. */
  otherAccounts: AccountView[];
  /** Of its new mail; empty for the one of the device. */
  sound: Sound | '';
  initial: AccountInput;
  id?: string;
  /** Mailbox already connected on Google's or Microsoft's site: no servers or password. */
  oauth?: OauthProvider | null;
  /** Where one can sign in without a password on this server. */
  signIns: OauthProvider[];
  /** The server's manager can turn on the missing sign-ins. */
  onSetUp?: () => void;
  onDone: (notice?: string | null) => void;
  onCancel: () => void;
}) {
  const here = (f: Provider | null) => f && withSignIns(f, signIns);
  const [v, setV] = useState(initial);
  const [busy, setBusy] = useState<string | null>(null);
  const [status, setStatus] = useState<{ ok: boolean; text: string } | null>(null);
  /** First only the address; then, depending on the service, the password or signing in on its site. */
  const [step, setStep] = useState<'indirizzo' | 'accesso'>(id ? 'accesso' : 'indirizzo');
  const [service, setService] = useState<Provider | null>(() =>
    id ? here(providerOfServer(initial.imap.host)) : null,
  );
  /** Servers are typed by hand (or one wants to see them). */
  const [server, setServer] = useState(false);
  /** Found by searching the domain; `check` = only DNS points to them and they must be recognised. */
  const [found, setFound] = useState<DiscoveredServers | null>(null);
  const [confirmed, setConfirmed] = useState(false);
  /** The less used services too. */
  const [others, setOthers] = useState(false);
  const searchQuery = useRef(0);
  const [sound, setSound] = useState(soundNow);
  /** The mailbox is there by now: a sound that isn't saved doesn't undo it. */
  const finish = async (accountId?: string, notice?: string | null) => {
    const failed =
      accountId && sound !== soundNow
        ? await api.accountSound(accountId, sound).then(
            () => null,
            (err: Error) => err.message,
          )
        : null;
    onDone(notice ?? failed);
  };
  const email = v.email.trim();
  /** Gmail still allows app passwords: whoever already has one keeps it until they change it. */
  const [withPassword, setWithPassword] = useState(!!id && !oauth && !!service?.imap);
  const site = oauth ?? (withPassword ? null : service?.oauth) ?? null;

  /** The mailbox name follows the address until it's changed. */
  const withEmail = (cur: AccountInput, email: string): AccountInput => {
    const follows = (user: string) => (!user || user === cur.email ? email : user);
    return {
      ...cur,
      email,
      name: cur.name && cur.name !== cur.email ? cur.name : email,
      imap: { ...cur.imap, user: follows(cur.imap.user) },
      smtp: { ...cur.smtp, user: follows(cur.smtp.user) },
    };
  };
  const setEmail = (latest: string) => {
    searchQuery.current++;
    setBusy(null);
    setStatus(null);
    setV((cur) => {
      // In an already connected mailbox only the shown address changes, not the sign-in name.
      if (id) return { ...cur, email: latest };
      const n = withEmail(cur, latest);
      return service && !server ? withProvider(n, service) : n;
    });
  };
  const selectProvider = (f: Provider) => {
    searchQuery.current++;
    setBusy(null);
    setStatus(null);
    setService(f);
    setWithPassword(false);
    setFound(null);
    setServer(false);
    setV((cur) => withProvider(cur, f));
    setStep('accesso');
  };
  const byHand = () => {
    searchQuery.current++;
    setBusy(null);
    setStatus(null);
    setService(null);
    setFound(null);
    setServer(true);
    setStep('accesso');
  };
  const goBack = () => {
    searchQuery.current++;
    setStep('indirizzo');
    setBusy(null);
    setStatus(null);
    setService(null);
    setFound(null);
    setServer(false);
    // That service's servers and password must not remain for the next one.
    setV((cur) => ({
      ...newAccountInput([], EMPTIES),
      name: cur.name,
      displayName: cur.displayName,
      email: cur.email,
      color: cur.color,
    }));
  };

  /** From the address alone to the servers. The password isn't needed and isn't sent. */
  const proceed = async () => {
    if (!fullAddress(email))
      return setStatus({ ok: false, text: tr`Scrivi un indirizzo intero, come nome@example.com.` });
    const known = here(providerOf(email));
    if (known) return selectProvider(known);
    const attempt = ++searchQuery.current;
    setBusy('cerca');
    setStatus(null);
    try {
      const { found } = await api.discoverAccount(email);
      // The address may have changed meanwhile: that result is no longer valid.
      if (attempt !== searchQuery.current) return;
      if (!found) {
        byHand();
        return setStatus({
          ok: false,
          text: tr`Non ho trovato i server di questo indirizzo: di solito sono nella pagina di aiuto del tuo servizio.`,
        });
      }
      const f = here(providerOfServer(found.imap.host));
      if (f?.oauth || f?.closed) return selectProvider(f);
      setService(f);
      setFound(found);
      setConfirmed(!found.check);
      setV((cur) => withServer(cur, found.imap, found.smtp, f?.appendSent ?? true));
      setStep('accesso');
      setBusy(null);
    } catch (err) {
      if (attempt !== searchQuery.current) return;
      setStatus({ ok: false, text: (err as Error).message });
      setBusy(null);
    }
  };

  const run = async (what: 'test' | 'save') => {
    setBusy(what);
    setStatus(null);
    try {
      const sending: AccountInput = {
        ...v,
        smtp: { ...v.smtp, password: v.smtp.password || (id ? '' : v.imap.password) },
      };
      if (what === 'test') {
        await api.testAccount(sending, id);
        setStatus({ ok: true, text: tr`Collegamento riuscito, in arrivo e in uscita.` });
      } else {
        await finish((id ? await api.updateAccount(id, sending) : await api.createAccount(sending)).id);
      }
    } catch (err) {
      setStatus({ ok: false, text: (err as Error).message });
    } finally {
      setBusy(null);
    }
  };

  const footer = (
    <span className={`grow ${status?.ok ? 'ok-text' : 'error-text'}`} role="status">
      {status?.text}
    </span>
  );

  const soundField = (
    <div>
      <label className="label" htmlFor="sound">{tr`Suono della posta nuova`}</label>
      <SoundPicker id="sound" value={sound} onChange={setSound} />
    </div>
  );
  const services = PROVIDERS.map((f) => withSignIns(f, signIns));
  if (step === 'indirizzo')
    return (
      <form
        className="dialog-form"
        onSubmit={(e) => {
          e.preventDefault();
          void proceed();
        }}
      >
        <div className="dialog-body">
          {signIns.length > 0 && (
            <div className="siti">
              {signIns.map((who) => (
                <SiteAccess
                  key={who}
                  who={who}
                  email=""
                  displayName={v.displayName}
                  color={v.color}
                  brief
                  onDone={(notice, accountId) => void finish(accountId, notice)}
                />
              ))}
            </div>
          )}
          <div>
            <label className="label" htmlFor="indirizzo">
              {signIns.length ? tr`Oppure scrivi il tuo indirizzo` : tr`Scrivi il tuo indirizzo`}
            </label>
            <input
              id="indirizzo"
              className="input grande"
              type="email"
              autoComplete="email"
              placeholder={tr`nome@example.com`}
              value={v.email}
              onChange={(e) => setEmail(e.target.value)}
            />
            <div className="hint">{tr`Il servizio lo riconosco io. Se il dominio è tuo cerco i server chiedendo solo del dominio, mai dell'indirizzo intero.`}</div>
          </div>
          <div>
            <div className="label">{tr`O scegli il servizio`}</div>
            <div className="servizi">
              {services
                .filter((f) => f.primary)
                .map((f) => (
                  <button type="button" className="servizio" key={f.id} onClick={() => selectProvider(f)}>
                    <Logo id={f.id} /> {f.name}
                  </button>
                ))}
              {others &&
                services
                  .filter((f) => !f.primary)
                  .map((f) => (
                    <button type="button" className="servizio" key={f.id} onClick={() => selectProvider(f)}>
                      <Logo id={f.id} /> {f.name}
                    </button>
                  ))}
              {others ? (
                <button type="button" className="servizio" onClick={byHand}>
                  <Logo id="mano" /> {tr`Scrivo i server a mano`}
                </button>
              ) : (
                <button type="button" className="servizio" onClick={() => setOthers(true)}>
                  <span className="logo-servizio" aria-hidden="true">
                    <Ellipsis size={20} />
                  </span>{' '}
                  {tr`Altri servizi`}
                </button>
              )}
            </div>
          </div>
          {soundField}
        </div>
        <div className="dialog-foot">
          {footer}
          <button type="button" className="btn ghost" onClick={onCancel}>{tr`Annulla`}</button>
          <button type="submit" className="btn primary" disabled={busy !== null || !email}>
            {busy === 'cerca' ? tr`Cerco…` : tr`Continua`}
          </button>
        </div>
      </form>
    );

  const manual = server && !site;
  const details = (
    <div className="grid2">
      <div>
        <label className="label">{tr`Il tuo nome (lo vede chi riceve)`}</label>
        <input
          className="input"
          value={v.displayName}
          autoComplete="name"
          onChange={(e) => setV({ ...v, displayName: e.target.value })}
        />
      </div>
      <div>
        <label className="label">{tr`Nome della casella`}</label>
        <input
          className="input"
          value={v.name}
          placeholder={tr`Lavoro`}
          onChange={(e) => setV({ ...v, name: e.target.value })}
        />
      </div>
      <div>
        <label className="label">{tr`Colore`}</label>
        <MailboxColor value={v.color} otherAccounts={otherAccounts} onChange={(color) => setV({ ...v, color })} />
      </div>
    </div>
  );
  const ready = !busy && (!found?.check || confirmed) && !service?.closed && fullAddress(email);

  return (
    <form
      className="dialog-form"
      onSubmit={(e) => {
        e.preventDefault();
        if (ready && (!site || id)) void run('save');
      }}
    >
      <div className="dialog-body">
        {!id && (
          <div className="scelto">
            <button type="button" className="icon-btn" title={tr`Cambia servizio`} onClick={goBack}>
              <ArrowLeft size={17} />
            </button>
            <Logo id={service?.id ?? 'mano'} />
            <b>{service?.name ?? (found ? email.split('@')[1] : tr`Server a mano`)}</b>
          </div>
        )}
        {service?.closed ? (
          <>
            <div className="error-text">
              {onSetUp
                ? tr`${service.name} fa entrare solo dal suo sito: prima va configurato su questo server.`
                : service.closed}
            </div>
            {onSetUp && (
              <button
                type="button"
                className="btn primary"
                style={{ justifySelf: 'start', alignSelf: 'flex-start' }}
                onClick={onSetUp}
              >
                {tr`Configura`}
              </button>
            )}
          </>
        ) : (
          <>
            <div>
              <label className="label">{tr`Indirizzo email`}</label>
              <input
                className="input"
                value={v.email}
                type="email"
                autoComplete="off"
                placeholder={site && !id ? tr`Facoltativo: lo dice ${NAMES[site]}` : tr`nome@example.com`}
                onChange={(e) => setEmail(e.target.value)}
              />
            </div>
            {found?.check && !confirmed && (
              <div className="error-text">
                {trn`Il dominio ${email.split('@')[1]} indica il server ${(<b>{found.imap.host}</b>)}, che è di qualcun altro: la password andrà lì. Continua solo se riconosci il tuo servizio di posta.`}{' '}
                <button type="button" className="btn" onClick={() => setConfirmed(true)}>{tr`Lo riconosco`}</button>
              </div>
            )}
            {site ? (
              <>
                <SiteAccess
                  key={site}
                  who={site}
                  email={v.email}
                  displayName={v.displayName}
                  color={v.color}
                  reconnect={!!oauth}
                  onDone={(notice, accountId) => void finish(accountId, notice)}
                />
                {!oauth && service?.imap && (
                  <button type="button" className="link-btn" onClick={() => setWithPassword(true)}>
                    {id ? tr`Resta con la password per le app` : tr`Usa una password per le app`}
                  </button>
                )}
              </>
            ) : (
              !manual && (
                <div>
                  <label className="label">{service?.forApp ? tr`Password per le app` : tr`Password`}</label>
                  <input
                    className="input"
                    type="password"
                    value={v.imap.password ?? ''}
                    autoComplete="new-password"
                    placeholder={id ? tr`Non cambiata` : ''}
                    onChange={(e) => {
                      // Google shows it in groups of four letters: the spaces aren't part of it.
                      const password = service?.id === 'gmail' ? e.target.value.replace(/\s/g, '') : e.target.value;
                      setV({ ...v, imap: { ...v.imap, password }, smtp: { ...v.smtp, password } });
                    }}
                  />
                  {(service?.note || found?.oauthOnly) && (
                    <div className="hint">
                      {service?.note ??
                        tr`Questo servizio non accetta la password normale: creane una “per le app” sul suo sito.`}{' '}
                      {service?.link && <a href={service.link} target="_blank" rel="noreferrer">{tr`Creala qui`}</a>}
                    </div>
                  )}
                  {service?.oauth && (
                    <button
                      type="button"
                      className="link-btn"
                      onClick={() => setWithPassword(false)}
                    >{tr`Continua con ${NAMES[service.oauth]}, senza password`}</button>
                  )}
                </div>
              )
            )}
            {manual && (
              <>
                <ServerFields
                  kind="imap"
                  value={v.imap}
                  editing={!!id}
                  passwordHint=""
                  onChange={(imap) => setV({ ...v, imap })}
                />
                <ServerFields
                  kind="smtp"
                  value={v.smtp}
                  editing={!!id}
                  passwordHint={tr`Come in arrivo`}
                  onChange={(smtp) => setV({ ...v, smtp })}
                />
              </>
            )}
            {soundField}
            <details className="altro" open={!!id || manual}>
              <summary>{site ? tr`Nome, colore` : tr`Nome, colore e server`}</summary>
              {details}
              {!site && (
                <>
                  <label className="check">
                    <input
                      type="checkbox"
                      checked={v.appendSent}
                      onChange={(e) => setV({ ...v, appendSent: e.target.checked })}
                    />
                    {tr`Salva una copia in Inviati`}
                    <span className="muted">{tr`(spegnila se lo fa già il servizio)`}</span>
                  </label>
                  {!manual && v.imap.host && (
                    <div className="trovati">
                      <b>{tr`In arrivo`}</b>{' '}
                      <span>
                        {v.imap.host}:{v.imap.port}
                      </span>
                      <b>{tr`In uscita`}</b>{' '}
                      <span>
                        {v.smtp.host}:{v.smtp.port}
                      </span>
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
        {footer}
        <button type="button" className="btn ghost" onClick={onCancel}>{tr`Annulla`}</button>
        {!site && !service?.closed && (
          <button type="button" className="btn" onClick={() => void run('test')} disabled={!ready}>
            {busy === 'test' ? tr`Provo…` : tr`Prova`}
          </button>
        )}
        {(!site || id) && !service?.closed && (
          <button type="submit" className="btn primary" disabled={!ready}>
            {busy === 'save' ? tr`Mi collego…` : id ? tr`Salva` : tr`Collega`}
          </button>
        )}
      </div>
    </form>
  );
}
