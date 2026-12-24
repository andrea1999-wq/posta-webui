import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Fingerprint, ShieldAlert, ShieldCheck } from 'lucide-react';
import { useState, type FormEvent, type ReactNode } from 'react';
import { api } from '../api';
import { nomeDispositivo } from '../dispositivi';
import { creaPasskey, passkeyPossibili, spiegaPasskey } from '../passkey';
import { LINGUA } from '../util';
import { MIN_PASSWORD } from './Login';

/** Un modulo che parla col server: tiene insieme attesa ed errore. */
function useInvio() {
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

function PasswordInput({ value, onChange, label, nuova }: { value: string; onChange: (v: string) => void; label: string; nuova?: boolean }) {
  return (
    <input
      className="input"
      type="password"
      autoComplete={nuova ? 'new-password' : 'current-password'}
      placeholder={label}
      aria-label={label}
      required
      minLength={nuova ? MIN_PASSWORD : undefined}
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
      <Attivita />
      <ChangePassword />
    </>
  );
}

function TwoFactor() {
  const qc = useQueryClient();
  const stato = useQuery({ queryKey: ['2fa'], queryFn: api.twoFactor });
  const [step, setStep] = useState<'idle' | 'password' | 'scan' | 'codes' | 'off'>('idle');
  const [password, setPassword] = useState('');
  const [code, setCode] = useState('');
  const [setup, setSetup] = useState<{ secret: string; qr: string } | null>(null);
  const [codes, setCodes] = useState<string[]>([]);
  const { busy, error, setError, run } = useInvio();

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
    <input className="input code" autoComplete="one-time-code" autoCapitalize="none" spellCheck={false} placeholder={label} aria-label={label} required maxLength={40} value={code} onChange={(e) => setCode(e.target.value)} />
  );

  let body: ReactNode = null;
  if (step === 'password') {
    body = (
      <form
        className="password-form"
        onSubmit={submit(() =>
          void run(async () => {
            const s = await api.twoFactorSetup(password);
            go('scan');
            setSetup(s);
          }),
        )}
      >
        <PasswordInput value={password} onChange={setPassword} label="La tua password" />
        <Azioni busy={busy} onCancel={() => go('idle')} ok="Continua" />
      </form>
    );
  } else if (step === 'scan' && setup) {
    body = (
      <form
        className="password-form"
        onSubmit={submit(() =>
          void run(async () => {
            const r = await api.twoFactorEnable(code);
            go('codes');
            setCodes(r.recoveryCodes);
            await refresh();
          }),
        )}
      >
        <div className="hint">Inquadra il codice con la tua app di verifica (per esempio Aegis), poi scrivi le sei cifre.</div>
        <img className="qr" src={setup.qr} alt="Codice QR per l'app di verifica" />
        <div className="hint">
          Se non puoi inquadrarlo: <code className="secret">{setup.secret.match(/.{1,4}/g)?.join(' ')}</code>
        </div>
        {codeInput('Codice a sei cifre')}
        <Azioni busy={busy} onCancel={() => go('idle')} ok="Attiva" />
      </form>
    );
  } else if (step === 'codes') {
    body = (
      <div className="password-form">
        <div className="hint">
          <b>Verifica attiva.</b> Salva questi codici di recupero fuori da qui: ognuno vale una volta sola, se perdi il telefono. Non li rivedrai più.
        </div>
        <div className="recovery">
          {codes.map((c) => (
            <code key={c}>{c}</code>
          ))}
        </div>
        <div className="form-actions">
          <button type="button" className="btn" onClick={() => void run(() => navigator.clipboard.writeText(codes.join('\n')))}>
            Copia
          </button>
          <button type="button" className="btn primary" onClick={() => go('idle')}>
            Li ho salvati
          </button>
        </div>
      </div>
    );
  } else if (step === 'off') {
    body = (
      <form
        className="password-form"
        onSubmit={submit(() =>
          void run(async () => {
            await api.twoFactorDisable(password, code);
            go('idle');
            await refresh();
          }),
        )}
      >
        <PasswordInput value={password} onChange={setPassword} label="La tua password" />
        {codeInput('Codice di verifica o di recupero')}
        <Azioni busy={busy} onCancel={() => go('idle')} ok="Disattiva" danger />
      </form>
    );
  }

  const on = !!stato.data?.enabled;
  const left = stato.data?.recoveryCodes ?? 0;
  return (
    <div>
      <label className="label">Verifica in due passaggi</label>
      {stato.data && step !== 'codes' && (
        <div className={`security-state ${on ? 'on' : ''}`}>
          {on ? <ShieldCheck size={20} /> : <ShieldAlert size={20} />}
          <span className="grow">
            {on ? `Attiva. Codici di recupero rimasti: ${left}.` : 'Non attiva: chi scopre la password entra nella tua posta.'}
            {on && left <= 2 && <span className="error-text"> Per averne di nuovi disattivala e riattivala.</span>}
          </span>
          {step === 'idle' && (
            <button className={`btn ${on ? '' : 'primary'}`} onClick={() => go(on ? 'off' : 'password')}>
              {on ? 'Disattiva' : 'Attiva'}
            </button>
          )}
        </div>
      )}
      {body}
      {(error || stato.error) && <div className="error-text">{error ?? (stato.error as Error).message}</div>}
    </div>
  );
}

function Azioni({ busy, onCancel, ok, danger }: { busy: boolean; onCancel: () => void; ok: string; danger?: boolean }) {
  return (
    <div className="form-actions">
      <button type="button" className="btn ghost" onClick={onCancel}>
        Annulla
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
  const dueFattori = useQuery({ queryKey: ['2fa'], queryFn: api.twoFactor }).data?.enabled;
  const { busy, error, setError, run } = useInvio();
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
      await creaPasskey(password, code, nomeDispositivo(navigator.userAgent));
      close();
    } catch (err) {
      const m = spiegaPasskey(err);
      if (m) throw new Error(m);
    }
  };
  const giorno = (s: string) => new Date(s).toLocaleDateString(LINGUA, { day: 'numeric', month: 'short', year: 'numeric' });
  return (
    <div>
      <label className="label">Impronta, volto o PIN (passkey)</label>
      <div className="hint" style={{ marginBottom: 8 }}>
        Entri dal browser senza scrivere la password: con Face ID su iPhone, l'impronta sul telefono, Windows Hello sul PC. Vale anche al posto del codice di verifica.
      </div>
      {list.data.passkeys.length > 0 && (
        <ul className="device-list">
          {list.data.passkeys.map((p) => (
            <li key={p.id}>
              <Fingerprint size={18} />
              <span className="grow">
                <b>{p.name}</b>
                <span className="sub">
                  creata il {giorno(p.createdAt)}
                  {p.lastUsed ? ` · usata il ${giorno(p.lastUsed)}` : ' · mai usata'}
                </span>
              </span>
              <button className="btn" disabled={busy} onClick={() => change(() => api.deletePasskey(p.id))}>
                Togli
              </button>
            </li>
          ))}
        </ul>
      )}
      {adding ? (
        <form className="password-form" onSubmit={submit(() => change(add))}>
          <PasswordInput value={password} onChange={setPassword} label="La tua password" />
          {dueFattori && (
            <input className="input code" autoComplete="one-time-code" autoCapitalize="none" spellCheck={false} placeholder="Codice di verifica o di recupero" aria-label="Codice di verifica o di recupero" required maxLength={40} value={code} onChange={(e) => setCode(e.target.value)} />
          )}
          <Azioni busy={busy} onCancel={close} ok="Continua" />
        </form>
      ) : passkeyPossibili() ? (
        <button className="btn" onClick={() => setAdding(true)}>
          <Fingerprint size={16} /> Aggiungi questo dispositivo
        </button>
      ) : (
        <div className="hint">Da qui non si può aggiungere: apri Posta nel browser. Per proteggere l'app del telefono c'è il suo blocco, nelle impostazioni dell'app.</div>
      )}
      {(error || list.error) && <div className="error-text">{error ?? (list.error as Error).message}</div>}
    </div>
  );
}

function Devices() {
  const qc = useQueryClient();
  const list = useQuery({ queryKey: ['sessions'], queryFn: api.sessions });
  const { busy, error, run } = useInvio();
  const change = (fn: () => Promise<unknown>) =>
    void run(async () => {
      await fn();
      await qc.invalidateQueries({ queryKey: ['sessions'] });
    });
  const altri = list.data?.filter((s) => !s.current).length ?? 0;
  return (
    <div>
      <label className="label">Dispositivi collegati</label>
      <ul className="device-list">
        {list.data?.map((s) => (
          <li key={s.id}>
            <span className="grow">
              <b>{nomeDispositivo(s.userAgent)}</b>
              {s.current && <span className="badge-here">questo</span>}
              <span className="sub">
                {s.ip} · usato {new Date(s.lastUsed).toLocaleString(LINGUA, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })}
              </span>
            </span>
            {!s.current && (
              <button className="btn" disabled={busy} onClick={() => change(() => api.closeSession(s.id))}>
                Scollega
              </button>
            )}
          </li>
        ))}
      </ul>
      {altri > 1 && (
        <button className="btn danger" disabled={busy} onClick={() => change(api.closeOtherSessions)}>
          Scollega tutti gli altri
        </button>
      )}
      {(error || list.error) && <div className="error-text">{error ?? (list.error as Error).message}</div>}
    </div>
  );
}

const EVENTI: Record<string, string> = {
  login: 'Accesso con la password',
  'passkey-login': 'Accesso con passkey',
  'recovery-login': 'Accesso con un codice di recupero',
  registered: 'Utente creato',
  'wrong-password': 'Password sbagliata',
  'wrong-code-once': 'Password giusta, codice sbagliato',
  'wrong-code': 'Password giusta, codice sbagliato più volte',
  'password-changed': 'Password cambiata',
  'sessions-closed': 'Altri dispositivi scollegati',
  '2fa-on': 'Verifica in due passaggi attivata',
  '2fa-off': 'Verifica in due passaggi disattivata',
  'passkey-added': 'Passkey aggiunta',
  'passkey-removed': 'Passkey tolta',
  'assistant-added': 'Assistente collegato',
  'assistant-removed': 'Assistente scollegato',
  reset: 'Accesso reimpostato dal server',
};
const POCHI = 6;

function Attivita() {
  const list = useQuery({ queryKey: ['securityEvents'], queryFn: api.securityEvents, staleTime: 0 });
  const [tutti, setTutti] = useState(false);
  const eventi = list.data ?? [];
  return (
    <div>
      <label className="label">Attività recente</label>
      <div className="hint" style={{ marginBottom: 8 }}>Accessi e modifiche alla sicurezza. Se una riga non ti torna, cambia la password: scollega tutti gli altri.</div>
      {eventi.length > 0 && (
        <ul className="device-list">
          {eventi.slice(0, tutti ? undefined : POCHI).map((e) => (
            <li key={e.id}>
              <span className="grow">
                <b className={e.failed ? 'error-text' : undefined}>{EVENTI[e.kind] ?? e.kind}</b>
                {e.detail && ` · ${e.detail}`}
                <span className="sub">
                  {new Date(e.at).toLocaleString(LINGUA, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })}
                  {e.userAgent && ` · ${nomeDispositivo(e.userAgent)}`}
                  {e.ip && ` · ${e.ip}`}
                </span>
              </span>
            </li>
          ))}
        </ul>
      )}
      {list.isSuccess && eventi.length === 0 && <div className="hint">Ancora niente.</div>}
      {!tutti && eventi.length > POCHI && (
        <button className="btn" onClick={() => setTutti(true)}>
          Mostra tutto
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
  const { busy, error, setError, run } = useInvio();
  const qc = useQueryClient();

  const change = () => {
    setDone(false);
    if (next !== confirm) return setError('Le due password nuove non coincidono');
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
      <label className="label">Cambia password</label>
      <input type="text" name="username" autoComplete="username" hidden readOnly />
      <PasswordInput value={current} onChange={setCurrent} label="Password attuale" />
      <PasswordInput value={next} onChange={setNext} label={`Password nuova (almeno ${MIN_PASSWORD} caratteri)`} nuova />
      <PasswordInput value={confirm} onChange={setConfirm} label="Ripeti la password nuova" nuova />
      <div>
        <button className="btn" type="submit" disabled={busy}>
          Cambia password
        </button>
      </div>
      {done && <div className="hint">Password cambiata. Gli altri dispositivi, gli assistenti e le passkey sono stati scollegati.</div>}
      {error && <div className="error-text">{error}</div>}
    </form>
  );
}
