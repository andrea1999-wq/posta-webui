import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Fingerprint, ShieldAlert, ShieldCheck } from 'lucide-react';
import { useState, type FormEvent, type ReactNode } from 'react';
import { api } from '../../core/api';
import { deviceName } from '../../core/devices';
import { createPasskey, passkeysPossible, explainPasskey } from '../../sign-in/passkey';
import { LANGUAGE } from '../../core/util';
import { MIN_PASSWORD } from '../../sign-in/components/Login';
import { NOW, tr } from '../../core/language';

/** A form talking to the server: keeps waiting and error together. */
function useSending() {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await fn();
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setBusy(false);
    }
  };
  return { busy, error, setError, run };
}

const submit = (fn: () => void) => (e: FormEvent) => {
  e.preventDefault();
  fn();
};

function PasswordInput({
  value,
  onChange,
  label,
  latest,
}: {
  value: string;
  onChange: (v: string) => void;
  label: string;
  latest?: boolean;
}) {
  return (
    <input
      className="input"
      type="password"
      autoComplete={latest ? 'new-password' : 'current-password'}
      placeholder={label}
      aria-label={label}
      required
      minLength={latest ? MIN_PASSWORD : undefined}
      maxLength={256}
      value={value}
      onChange={(e) => onChange(e.target.value)}
    />
  );
}

export function SecuritySettings() {
  return (
    <>
      <TwoFactor />
      <Passkeys />
      <Devices />
      <Activity />
      <ChangePassword />
    </>
  );
}

function TwoFactor() {
  const qc = useQueryClient();
  const state = useQuery({ queryKey: ['2fa'], queryFn: api.twoFactor });
  const [step, setStep] = useState<'idle' | 'password' | 'scan' | 'codes' | 'off'>('idle');
  const [password, setPassword] = useState('');
  const [code, setCode] = useState('');
  const [setup, setSetup] = useState<{ secret: string; qr: string } | null>(null);
  const [codes, setCodes] = useState<string[]>([]);
  const { busy, error, setError, run } = useSending();

  const go = (s: typeof step) => {
    setStep(s);
    setPassword('');
    setCode('');
    setError(null);
    if (s !== 'scan') setSetup(null);
    if (s !== 'codes') setCodes([]);
  };
  const refresh = async () => {
    await qc.invalidateQueries({ queryKey: ['2fa'] });
    await qc.invalidateQueries({ queryKey: ['me'] });
    await qc.invalidateQueries({ queryKey: ['sessions'] });
  };
  const codeInput = (label: string) => (
    <input
      className="input code"
      autoComplete="one-time-code"
      autoCapitalize="none"
      spellCheck={false}
      placeholder={label}
      aria-label={label}
      required
      maxLength={40}
      value={code}
      onChange={(e) => setCode(e.target.value)}
    />
  );

  let body: ReactNode = null;
  if (step === 'password') {
    body = (
      <form
        className="password-form"
        onSubmit={submit(
          () =>
            void run(async () => {
              const s = await api.twoFactorSetup(password);
              go('scan');
              setSetup(s);
            }),
        )}
      >
        <PasswordInput value={password} onChange={setPassword} label={tr`La tua password`} />
        <Actions busy={busy} onCancel={() => go('idle')} ok={tr`Continua`} />
      </form>
    );
  } else if (step === 'scan' && setup) {
    body = (
      <form
        className="password-form"
        onSubmit={submit(
          () =>
            void run(async () => {
              const r = await api.twoFactorEnable(code);
              go('codes');
              setCodes(r.recoveryCodes);
              await refresh();
            }),
        )}
      >
        <div className="hint">{tr`Inquadra il codice con la tua app di verifica (per esempio Aegis), poi scrivi le sei cifre.`}</div>
        <img className="qr" src={setup.qr} alt={tr`Codice QR per l'app di verifica`} />
        <div className="hint">
          {tr`Se non puoi inquadrarlo:`} <code className="secret">{setup.secret.match(/.{1,4}/g)?.join(' ')}</code>
        </div>
        {codeInput(tr`Codice a sei cifre`)}
        <Actions busy={busy} onCancel={() => go('idle')} ok={tr`Attiva`} />
      </form>
    );
  } else if (step === 'codes') {
    body = (
      <div className="password-form">
        <div className="hint">
          <b>{tr`Verifica attiva.`}</b>{' '}
          {tr`Salva questi codici di recupero fuori da qui: ognuno vale una volta sola, se perdi il telefono. Non li rivedrai più.`}
        </div>
        <div className="recovery">
          {codes.map((c) => (
            <code key={c}>{c}</code>
          ))}
        </div>
        <div className="form-actions">
          <button
            type="button"
            className="btn"
            onClick={() => void run(() => navigator.clipboard.writeText(codes.join('\n')))}
          >
            {tr`Copia`}
          </button>
          <button type="button" className="btn primary" onClick={() => go('idle')}>
            {tr`Li ho salvati`}
          </button>
        </div>
      </div>
    );
  } else if (step === 'off') {
    body = (
      <form
        className="password-form"
        onSubmit={submit(
          () =>
            void run(async () => {
              await api.twoFactorDisable(password, code);
              go('idle');
              await refresh();
            }),
        )}
      >
        <PasswordInput value={password} onChange={setPassword} label={tr`La tua password`} />
        {codeInput(tr`Codice di verifica o di recupero`)}
        <Actions busy={busy} onCancel={() => go('idle')} ok={tr`Disattiva`} danger />
      </form>
    );
  }

  const on = !!state.data?.enabled;
  const left = state.data?.recoveryCodes ?? 0;
  return (
    <div>
      <label className="label">{tr`Verifica in due passaggi`}</label>
      {state.data && step !== 'codes' && (
        <div className={`security-state ${on ? 'on' : ''}`}>
          {on ? <ShieldCheck size={20} /> : <ShieldAlert size={20} />}
          <span className="grow">
            {on
              ? tr`Attiva. Codici di recupero rimasti: ${left}.`
              : tr`Non attiva: chi scopre la password entra nella tua posta.`}
            {on && left <= 2 && (
              <span className="error-text"> {tr`Per averne di nuovi disattivala e riattivala.`}</span>
            )}
          </span>
          {step === 'idle' && (
            <button className={`btn ${on ? '' : 'primary'}`} onClick={() => go(on ? 'off' : 'password')}>
              {on ? tr`Disattiva` : tr`Attiva`}
            </button>
          )}
        </div>
      )}
      {body}
      {(error || state.error) && <div className="error-text">{error ?? (state.error as Error).message}</div>}
    </div>
  );
}

function Actions({
  busy,
  onCancel,
  ok,
  danger,
}: {
  busy: boolean;
  onCancel: () => void;
  ok: string;
  danger?: boolean;
}) {
  return (
    <div className="form-actions">
      <button type="button" className="btn ghost" onClick={onCancel}>
        {tr`Annulla`}
      </button>
      <button type="submit" className={`btn ${danger ? 'danger' : 'primary'}`} disabled={busy}>
        {ok}
      </button>
    </div>
  );
}

function Passkeys() {
  const qc = useQueryClient();
  const list = useQuery({ queryKey: ['passkeys'], queryFn: api.passkeys });
  const [adding, setAdding] = useState(false);
  const [password, setPassword] = useState('');
  const [code, setCode] = useState('');
  const twoFactor = useQuery({ queryKey: ['2fa'], queryFn: api.twoFactor }).data?.enabled;
  const { busy, error, setError, run } = useSending();
  if (!list.data?.available) return null;
  const change = (fn: () => Promise<unknown>) =>
    void run(async () => {
      await fn();
      await qc.invalidateQueries({ queryKey: ['passkeys'] });
      await qc.invalidateQueries({ queryKey: ['authMethods'] });
    });
  const close = () => {
    setAdding(false);
    setPassword('');
    setCode('');
    setError(null);
  };
  const add = async () => {
    try {
      await createPasskey(password, code, deviceName(navigator.userAgent));
      close();
    } catch (err) {
      const m = explainPasskey(err);
      if (m) throw new Error(m);
    }
  };
  const day = (s: string) =>
    new Date(s).toLocaleDateString(LANGUAGE, { day: 'numeric', month: 'short', year: 'numeric' });
  return (
    <div>
      <label className="label">{tr`Impronta, volto o PIN (passkey)`}</label>
      <div className="hint" style={{ marginBottom: 8 }}>
        {tr`Entri dal browser senza scrivere la password: con Face ID su iPhone, l'impronta sul telefono, Windows Hello sul PC. Vale anche al posto del codice di verifica.`}
      </div>
      {list.data.passkeys.length > 0 && (
        <ul className="device-list">
          {list.data.passkeys.map((p) => (
            <li key={p.id}>
              <Fingerprint size={18} />
              <span className="grow">
                <b>{p.name}</b>
                <span className="sub">
                  {tr`creata il ${day(p.createdAt)}`} · {p.lastUsed ? tr`usata il ${day(p.lastUsed)}` : tr`mai usata`}
                </span>
              </span>
              <button className="btn" disabled={busy} onClick={() => change(() => api.deletePasskey(p.id))}>
                {tr`Togli`}
              </button>
            </li>
          ))}
        </ul>
      )}
      {adding ? (
        <form className="password-form" onSubmit={submit(() => change(add))}>
          <PasswordInput value={password} onChange={setPassword} label={tr`La tua password`} />
          {twoFactor && (
            <input
              className="input code"
              autoComplete="one-time-code"
              autoCapitalize="none"
              spellCheck={false}
              placeholder={tr`Codice di verifica o di recupero`}
              aria-label={tr`Codice di verifica o di recupero`}
              required
              maxLength={40}
              value={code}
              onChange={(e) => setCode(e.target.value)}
            />
          )}
          <Actions busy={busy} onCancel={close} ok={tr`Continua`} />
        </form>
      ) : passkeysPossible() ? (
        <button className="btn" onClick={() => setAdding(true)}>
          <Fingerprint size={16} /> {tr`Aggiungi questo dispositivo`}
        </button>
      ) : (
        <div className="hint">{tr`Da qui non si può aggiungere: apri Posta nel browser. Per proteggere l'app del telefono c'è il suo blocco, nelle impostazioni dell'app.`}</div>
      )}
      {(error || list.error) && <div className="error-text">{error ?? (list.error as Error).message}</div>}
    </div>
  );
}

function Devices() {
  const qc = useQueryClient();
  const list = useQuery({ queryKey: ['sessions'], queryFn: api.sessions });
  const { busy, error, run } = useSending();
  const change = (fn: () => Promise<unknown>) =>
    void run(async () => {
      await fn();
      await qc.invalidateQueries({ queryKey: ['sessions'] });
    });
  const others = list.data?.filter((s) => !s.current).length ?? 0;
  return (
    <div>
      <label className="label">{tr`Dispositivi collegati`}</label>
      <ul className="device-list">
        {list.data?.map((s) => (
          <li key={s.id}>
            <span className="grow">
              <b>{deviceName(s.userAgent)}</b>
              {s.current && <span className="badge-here">{tr`questo`}</span>}
              <span className="sub">
                {s.ip} ·{' '}
                {tr`usato ${new Date(s.lastUsed).toLocaleString(LANGUAGE, { day: 'numeric', month: 'short', ...NOW })}`}
              </span>
            </span>
            {!s.current && (
              <button className="btn" disabled={busy} onClick={() => change(() => api.closeSession(s.id))}>
                {tr`Scollega`}
              </button>
            )}
          </li>
        ))}
      </ul>
      {others > 1 && (
        <button className="btn danger" disabled={busy} onClick={() => change(api.closeOtherSessions)}>
          {tr`Scollega tutti gli altri`}
        </button>
      )}
      {(error || list.error) && <div className="error-text">{error ?? (list.error as Error).message}</div>}
    </div>
  );
}

const EVENTS: Record<string, string> = {
  login: tr`Accesso con la password`,
  'passkey-login': tr`Accesso con passkey`,
  'app-login': tr`Accesso dell'app dal browser`,
  'recovery-login': tr`Accesso con un codice di recupero`,
  registered: tr`Utente creato`,
  'user-invited': tr`Invito creato`,
  'user-joined': tr`Un invitato si è iscritto`,
  'user-deleted': tr`Utente eliminato`,
  'access-link-made': tr`Collegamento di rientro creato`,
  'access-link': tr`Chi gestisce il server ha creato un collegamento per farti rientrare`,
  'manager-made': tr`Gestore nominato`,
  'manager-removed': tr`Gestione tolta`,
  'manager-on': tr`Ora gestisci anche tu il server`,
  'manager-off': tr`Non gestisci più il server`,
  'owner-given': tr`Server ceduto`,
  'owner-received': tr`Il server ora è tuo`,
  'wrong-password': tr`Password sbagliata`,
  'wrong-code-once': tr`Password giusta, codice sbagliato`,
  'wrong-code': tr`Password giusta, codice sbagliato più volte`,
  'login-blocked': tr`Troppi tentativi: accesso bloccato per un po'`,
  'password-changed': tr`Password cambiata`,
  'sessions-closed': tr`Altri dispositivi scollegati`,
  '2fa-on': tr`Verifica in due passaggi attivata`,
  '2fa-off': tr`Verifica in due passaggi disattivata`,
  'passkey-added': tr`Passkey aggiunta`,
  'passkey-removed': tr`Passkey tolta`,
  'assistant-added': tr`Assistente collegato`,
  'assistant-removed': tr`Assistente scollegato`,
  reset: tr`Accesso reimpostato dal server`,
};
const FEW = 6;

function Activity() {
  const list = useQuery({ queryKey: ['securityEvents'], queryFn: api.securityEvents, staleTime: 0 });
  const [all, setAll] = useState(false);
  const events = list.data ?? [];
  return (
    <div>
      <label className="label">{tr`Attività recente`}</label>
      <div
        className="hint"
        style={{ marginBottom: 8 }}
      >{tr`Accessi e modifiche alla sicurezza. Se una riga non ti torna, cambia la password: scollega tutti gli altri.`}</div>
      {events.length > 0 && (
        <ul className="device-list">
          {events.slice(0, all ? undefined : FEW).map((e) => (
            <li key={e.id}>
              <span className="grow">
                <b className={e.failed ? 'error-text' : undefined}>{EVENTS[e.kind] ?? e.kind}</b>
                {e.detail && ` · ${e.detail}`}
                <span className="sub">
                  {new Date(e.at).toLocaleString(LANGUAGE, { day: 'numeric', month: 'short', ...NOW })}
                  {e.userAgent && ` · ${deviceName(e.userAgent)}`}
                  {e.ip && ` · ${e.ip}`}
                </span>
              </span>
            </li>
          ))}
        </ul>
      )}
      {list.isSuccess && events.length === 0 && <div className="hint">{tr`Ancora niente.`}</div>}
      {!all && events.length > FEW && (
        <button className="btn" onClick={() => setAll(true)}>
          {tr`Mostra tutto`}
        </button>
      )}
      {list.error && <div className="error-text">{(list.error as Error).message}</div>}
    </div>
  );
}

function ChangePassword() {
  const [current, setCurrent] = useState('');
  const [next, setNext] = useState('');
  const [confirm, setConfirm] = useState('');
  const [done, setDone] = useState(false);
  const { busy, error, setError, run } = useSending();
  const qc = useQueryClient();

  const change = () => {
    setDone(false);
    if (next !== confirm) return setError(tr`Le due password nuove non coincidono`);
    void run(async () => {
      await api.changePassword(current, next);
      setCurrent('');
      setNext('');
      setConfirm('');
      setDone(true);
      await qc.invalidateQueries({ queryKey: ['sessions'] });
      await qc.invalidateQueries({ queryKey: ['passkeys'] });
    });
  };

  return (
    <form className="password-form" onSubmit={submit(change)}>
      <label className="label">{tr`Cambia password`}</label>
      <input type="text" name="username" autoComplete="username" hidden readOnly />
      <PasswordInput value={current} onChange={setCurrent} label={tr`Password attuale`} />
      <PasswordInput
        value={next}
        onChange={setNext}
        label={tr`Password nuova (almeno ${MIN_PASSWORD} caratteri)`}
        latest
      />
      <PasswordInput value={confirm} onChange={setConfirm} label={tr`Ripeti la password nuova`} latest />
      <div>
        <button className="btn" type="submit" disabled={busy}>
          {tr`Cambia password`}
        </button>
      </div>
      {done && (
        <div className="hint">{tr`Password cambiata. Gli altri dispositivi, gli assistenti e le passkey sono stati scollegati.`}</div>
      )}
      {error && <div className="error-text">{error}</div>}
    </form>
  );
}
