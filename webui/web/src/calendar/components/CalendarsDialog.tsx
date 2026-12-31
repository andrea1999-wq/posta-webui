import { useQueryClient } from '@tanstack/react-query';
import { ArrowLeft, Lock, Plus, RefreshCw, Trash2, X } from 'lucide-react';
import { useState } from 'react';
import { confirm } from '../../core/dialogs';
import type { AccountView, CalendarSource, CalendarView, OauthProvider } from '../../../../shared/types';
import { api } from '../../core/api';
import { SERVICES, type CalendarService } from '../services';
import { useCalendars } from '../../core/hooks';
import { tr } from '../../core/language';
import { SiteAccess } from '../../mailboxes/components/SiteSignIn';
import { Logo } from '../../mailboxes/components/Logo';

/** The connected calendars, and how to connect more. */
export function CalendarsDialog({
  accounts,
  signIns,
  onClose,
}: {
  accounts: AccountView[];
  /** Which sites one can sign in from without a password. */ signIns: OauthProvider[];
  onClose: () => void;
}) {
  const qc = useQueryClient();
  const { data, error } = useCalendars(true);
  const [adds, setAdds] = useState(false);
  const [failure, setError] = useState('');
  const [busy, setBusy] = useState<string | null>(null);
  const put = (l: CalendarSource[]) => {
    qc.setQueryData(['calendars'], l);
    void qc.invalidateQueries({ queryKey: ['events'] });
  };
  const perform = async (who: string, f: () => Promise<CalendarSource[]>) => {
    setBusy(who);
    setError('');
    try {
      put(await f());
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setBusy(null);
    }
  };
  const empty = data?.length === 0;

  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="dialog" role="dialog" aria-modal="true">
        <div className="dialog-head">
          <h2>{adds || empty ? tr`Collega un calendario` : tr`Calendari`}</h2>
          <button className="icon-btn" onClick={onClose} title={tr`Chiudi`}>
            <X size={17} />
          </button>
        </div>
        {adds || empty ? (
          <ConnectButton
            accounts={accounts}
            signIns={signIns}
            onCancel={() => (empty ? onClose() : setAdds(false))}
            onDone={(l) => {
              put(l);
              setAdds(false);
            }}
          />
        ) : (
          <>
            <div className="dialog-body">
              {error && <div className="error-text">{(error as Error).message}</div>}
              {data?.map((f) => (
                <fieldset key={f.id}>
                  <legend>{f.name}</legend>
                  <div className="fonte">
                    <span className="grow sub">
                      {f.kind === 'google' ? f.user : `${f.host}${f.user && ` · ${f.user}`}`}
                      {f.kind === 'ics' && ` · ${tr`sola lettura`}`}
                    </span>
                    <button
                      className="icon-btn"
                      title={tr`Cerca calendari nuovi`}
                      disabled={busy !== null}
                      onClick={() => void perform(f.id, () => api.refreshCalendarSource(f.id))}
                    >
                      <RefreshCw size={16} />
                    </button>
                    <button
                      className="icon-btn"
                      title={tr`Scollega`}
                      disabled={busy !== null}
                      onClick={async () =>
                        (await confirm(tr`Scollegare ${f.name}?`, tr`Scollega`, {
                          text: tr`Gli eventi restano dove sono, qui non si vedranno più.`,
                          danger: true,
                        })) && void perform(f.id, () => api.deleteCalendarSource(f.id))
                      }
                    >
                      <Trash2 size={16} />
                    </button>
                  </div>
                  {f.calendars.map((c) => (
                    <Row key={c.id} c={c} onSave={(n) => void perform(c.id, () => api.updateCalendar(n))} />
                  ))}
                  {!f.calendars.length && <div className="muted">{tr`Nessun calendario.`}</div>}
                </fieldset>
              ))}
            </div>
            <div className="dialog-foot">
              <span className={`grow ${failure ? 'error-text' : 'muted'}`}>
                {failure || tr`Gli eventi restano sul loro servizio: Posta li legge al momento.`}
              </span>
              <button className="btn primary" onClick={() => setAdds(true)}>
                <Plus size={15} /> {tr`Collega`}
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}

function Row({ c, onSave }: { c: CalendarView; onSave: (c: CalendarView) => void }) {
  const [calendarName, setName] = useState(c.name);
  const [color, setColor] = useState(c.color);
  const save = () => {
    const name = calendarName.trim();
    if (!name) return setName(c.name);
    if (name !== c.name || color !== c.color) onSave({ ...c, name, color: color });
  };
  return (
    <div className="riga-cal">
      <input
        type="checkbox"
        aria-label={tr`Mostra ${c.name}`}
        checked={c.visible}
        onChange={() => onSave({ ...c, visible: !c.visible })}
      />
      <input
        type="color"
        aria-label={tr`Colore di ${c.name}`}
        value={color}
        onChange={(e) => setColor(e.target.value)}
        onBlur={save}
      />
      <input
        className="input"
        aria-label={tr`Nome`}
        maxLength={100}
        value={calendarName}
        onChange={(e) => setName(e.target.value)}
        onBlur={save}
      />
      {!c.writable && <Lock size={14} aria-label={tr`Sola lettura`} />}
    </div>
  );
}

function ConnectButton({
  accounts,
  signIns,
  onCancel,
  onDone,
}: {
  accounts: AccountView[];
  signIns: OauthProvider[];
  onCancel: () => void;
  onDone: (l: CalendarSource[]) => void;
}) {
  const [s, setS] = useState<CalendarService | null>(null);
  const [v, setV] = useState({ url: '', user: '', password: '', name: '' });
  const [busy, setBusy] = useState(false);
  const [failure, setError] = useState('');
  const [withAddress, setWithAddress] = useState(false);
  const site = s?.oauth && signIns.includes(s.oauth) && !withAddress ? s.oauth : null;
  // An address is offered only if there's no doubt which one.
  const candidates = accounts.filter(
    (a) => a.oauth === site || s?.domains?.includes(a.email.split('@')[1]?.toLowerCase() ?? ''),
  );
  const pick = (x: CalendarService) => {
    // If there's already a mailbox of that service, the user name is usually that.
    const likely = accounts.find((a) => x.domains?.includes(a.email.split('@')[1]?.toLowerCase() ?? ''));
    setS(x);
    setWithAddress(false);
    setError('');
    setV({ url: x.url ?? '', user: x.kind === 'caldav' ? (likely?.email ?? '') : '', password: '', name: '' });
  };
  const connect = async () => {
    if (!s) return;
    setBusy(true);
    setError('');
    try {
      onDone(
        await api.addCalendarSource({
          kind: s.kind,
          name: v.name.trim() || s.name,
          url: v.url.trim(),
          user: s.kind === 'ics' ? '' : v.user.trim(),
          password: s.kind === 'ics' ? '' : v.password,
        }),
      );
    } catch (err) {
      setError((err as Error).message);
      setBusy(false);
    }
  };
  return (
    <form
      className="dialog-form"
      onSubmit={(e) => {
        e.preventDefault();
        void connect();
      }}
    >
      <div className="dialog-body">
        {!s ? (
          <div className="servizi">
            {SERVICES.map((x) => (
              <button type="button" className="servizio" key={x.id} onClick={() => pick(x)}>
                <Logo id={x.id} calendar /> {x.name}
              </button>
            ))}
          </div>
        ) : (
          <>
            <div className="scelto">
              <button type="button" className="icon-btn" title={tr`Cambia servizio`} onClick={() => setS(null)}>
                <ArrowLeft size={17} />
              </button>
              <Logo id={s.id} calendar />
              <b>{s.name}</b>
            </div>
            {site && (
              <>
                <SiteAccess
                  who={site}
                  email={candidates.length === 1 ? candidates[0]!.email : ''}
                  displayName=""
                  color=""
                  calendars
                  onDone={() => void api.calendars().then(onDone, (err: Error) => setError(err.message))}
                />
                <button
                  type="button"
                  className="link-btn"
                  onClick={() => setWithAddress(true)}
                >{tr`Usa l’indirizzo segreto iCal, in sola lettura`}</button>
              </>
            )}
            {!site && s.note && <div className="hint">{s.note}</div>}
            {s.oauth && !signIns.includes(s.oauth) && (
              <div className="hint">{tr`Così vedi soltanto gli appuntamenti. Per modificarli serve l’accesso con Google: lo accende chi gestisce questo server, da Impostazioni, Accessi.`}</div>
            )}
            {!site && !s.url && (
              <div>
                <label className="label">
                  {s.kind === 'ics' ? tr`Indirizzo del calendario` : tr`Indirizzo del server`}
                </label>
                <input
                  className="input"
                  required
                  autoComplete="off"
                  spellCheck={false}
                  placeholder={s.kind === 'ics' ? 'https://…/basic.ics' : 'https://cloud.example.com'}
                  value={v.url}
                  onChange={(e) => setV({ ...v, url: e.target.value })}
                />
                {s.kind === 'ics' && (
                  <div className="hint">{tr`Chi ha questo indirizzo legge il calendario: Posta lo tiene cifrato e non lo mostra più.`}</div>
                )}
              </div>
            )}
            {!site && s.kind === 'caldav' && (
              <div className="grid2">
                <div>
                  <label className="label">{tr`Nome utente`}</label>
                  <input
                    className="input"
                    required
                    autoComplete="off"
                    spellCheck={false}
                    value={v.user}
                    onChange={(e) => setV({ ...v, user: e.target.value })}
                  />
                </div>
                <div>
                  <label className="label">{tr`Password`}</label>
                  <input
                    className="input"
                    type="password"
                    required
                    autoComplete="new-password"
                    value={v.password}
                    onChange={(e) => setV({ ...v, password: e.target.value })}
                  />
                </div>
              </div>
            )}
            {!site && (
              <div>
                <label className="label">{tr`Nome (facoltativo)`}</label>
                <input
                  className="input"
                  maxLength={100}
                  placeholder={s.name}
                  value={v.name}
                  onChange={(e) => setV({ ...v, name: e.target.value })}
                />
              </div>
            )}
          </>
        )}
      </div>
      <div className="dialog-foot">
        <span className="grow error-text" role="alert">
          {failure}
        </span>
        <button type="button" className="btn ghost" onClick={onCancel}>{tr`Annulla`}</button>
        {s && !site && (
          <button type="submit" className="btn primary" disabled={busy}>
            {busy ? tr`Mi collego…` : tr`Collega`}
          </button>
        )}
      </div>
    </form>
  );
}
