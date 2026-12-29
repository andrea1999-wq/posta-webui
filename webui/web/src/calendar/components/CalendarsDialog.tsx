import { useQueryClient } from '@tanstack/react-query';
import { ArrowLeft, Lock, Plus, RefreshCw, Trash2, X } from 'lucide-react';
import { useState } from 'react';
import { conferma } from '../../core/dialogs';
import type { AccountView, CalendarSource, CalendarView, OauthProvider } from '../../../../shared/types';
import { api } from '../../core/api';
import { SERVIZI, type ServizioCalendario } from '../services';
import { useCalendars } from '../../core/hooks';
import { tr } from '../../core/language';
import { AccessoSito } from '../../mailboxes/components/SiteSignIn';
import { Logo } from '../../mailboxes/components/Logo';

/** The connected calendars, and how to connect more. */
export function CalendarsDialog({ accounts, accessi, onClose }: { accounts: AccountView[]; /** Which sites one can sign in from without a password. */ accessi: OauthProvider[]; onClose: () => void }) {
  const qc = useQueryClient();
  const { data, error } = useCalendars(true);
  const [aggiunge, setAggiunge] = useState(false);
  const [errore, setErrore] = useState('');
  const [busy, setBusy] = useState<string | null>(null);
  const metti = (l: CalendarSource[]) => {
    qc.setQueryData(['calendars'], l);
    void qc.invalidateQueries({ queryKey: ['events'] });
  };
  const fai = async (chi: string, f: () => Promise<CalendarSource[]>) => {
    setBusy(chi);
    setErrore('');
    try {
      metti(await f());
    } catch (err) {
      setErrore((err as Error).message);
    } finally {
      setBusy(null);
    }
  };
  const vuoto = data?.length === 0;

  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="dialog" role="dialog" aria-modal="true">
        <div className="dialog-head">
          <h2>{aggiunge || vuoto ? tr`Collega un calendario` : tr`Calendari`}</h2>
          <button className="icon-btn" onClick={onClose} title={tr`Chiudi`}><X size={17} /></button>
        </div>
        {aggiunge || vuoto ? (
          <Collega
            accounts={accounts}
            accessi={accessi}
            onAnnulla={() => (vuoto ? onClose() : setAggiunge(false))}
            onFatto={(l) => {
              metti(l);
              setAggiunge(false);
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
                    <span className="grow sub">{f.kind === 'google' ? f.user : `${f.host}${f.user && ` · ${f.user}`}`}{f.kind === 'ics' && ` · ${tr`sola lettura`}`}</span>
                    <button className="icon-btn" title={tr`Cerca calendari nuovi`} disabled={busy !== null} onClick={() => void fai(f.id, () => api.refreshCalendarSource(f.id))}><RefreshCw size={16} /></button>
                    <button
                      className="icon-btn"
                      title={tr`Scollega`}
                      disabled={busy !== null}
                      onClick={async () => (await conferma(tr`Scollegare ${f.name}?`, tr`Scollega`, { testo: tr`Gli eventi restano dove sono, qui non si vedranno più.`, pericolo: true })) && void fai(f.id, () => api.deleteCalendarSource(f.id))}
                    >
                      <Trash2 size={16} />
                    </button>
                  </div>
                  {f.calendars.map((c) => <Riga key={c.id} c={c} onSalva={(n) => void fai(c.id, () => api.updateCalendar(n))} />)}
                  {!f.calendars.length && <div className="muted">{tr`Nessun calendario.`}</div>}
                </fieldset>
              ))}
            </div>
            <div className="dialog-foot">
              <span className={`grow ${errore ? 'error-text' : 'muted'}`}>{errore || tr`Gli eventi restano sul loro servizio: Posta li legge al momento.`}</span>
              <button className="btn primary" onClick={() => setAggiunge(true)}><Plus size={15} /> {tr`Collega`}</button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}

function Riga({ c, onSalva }: { c: CalendarView; onSalva: (c: CalendarView) => void }) {
  const [nome, setNome] = useState(c.name);
  const [colore, setColore] = useState(c.color);
  const salva = () => {
    const name = nome.trim();
    if (!name) return setNome(c.name);
    if (name !== c.name || colore !== c.color) onSalva({ ...c, name, color: colore });
  };
  return (
    <div className="riga-cal">
      <input type="checkbox" aria-label={tr`Mostra ${c.name}`} checked={c.visible} onChange={() => onSalva({ ...c, visible: !c.visible })} />
      <input type="color" aria-label={tr`Colore di ${c.name}`} value={colore} onChange={(e) => setColore(e.target.value)} onBlur={salva} />
      <input className="input" aria-label={tr`Nome`} maxLength={100} value={nome} onChange={(e) => setNome(e.target.value)} onBlur={salva} />
      {!c.writable && <Lock size={14} aria-label={tr`Sola lettura`} />}
    </div>
  );
}

function Collega({ accounts, accessi, onAnnulla, onFatto }: { accounts: AccountView[]; accessi: OauthProvider[]; onAnnulla: () => void; onFatto: (l: CalendarSource[]) => void }) {
  const [s, setS] = useState<ServizioCalendario | null>(null);
  const [v, setV] = useState({ url: '', user: '', password: '', name: '' });
  const [busy, setBusy] = useState(false);
  const [errore, setErrore] = useState('');
  const [conIndirizzo, setConIndirizzo] = useState(false);
  const sito = s?.oauth && accessi.includes(s.oauth) && !conIndirizzo ? s.oauth : null;
  // An address is offered only if there's no doubt which one.
  const suoi = accounts.filter((a) => a.oauth === sito || s?.domini?.includes(a.email.split('@')[1]?.toLowerCase() ?? ''));
  const scegli = (x: ServizioCalendario) => {
    // If there's already a mailbox of that service, the user name is usually that.
    const suo = accounts.find((a) => x.domini?.includes(a.email.split('@')[1]?.toLowerCase() ?? ''));
    setS(x);
    setConIndirizzo(false);
    setErrore('');
    setV({ url: x.url ?? '', user: x.kind === 'caldav' ? (suo?.email ?? '') : '', password: '', name: '' });
  };
  const collega = async () => {
    if (!s) return;
    setBusy(true);
    setErrore('');
    try {
      onFatto(await api.addCalendarSource({ kind: s.kind, name: v.name.trim() || s.nome, url: v.url.trim(), user: s.kind === 'ics' ? '' : v.user.trim(), password: s.kind === 'ics' ? '' : v.password }));
    } catch (err) {
      setErrore((err as Error).message);
      setBusy(false);
    }
  };
  return (
    <form
      className="dialog-form"
      onSubmit={(e) => {
        e.preventDefault();
        void collega();
      }}
    >
      <div className="dialog-body">
        {!s ? (
          <div className="servizi">
            {SERVIZI.map((x) => <button type="button" className="servizio" key={x.id} onClick={() => scegli(x)}><Logo id={x.id} calendario /> {x.nome}</button>)}
          </div>
        ) : (
          <>
            <div className="scelto">
              <button type="button" className="icon-btn" title={tr`Cambia servizio`} onClick={() => setS(null)}><ArrowLeft size={17} /></button>
              <Logo id={s.id} calendario />
              <b>{s.nome}</b>
            </div>
            {sito && (
              <>
                <AccessoSito chi={sito} email={suoi.length === 1 ? suoi[0]!.email : ''} displayName="" color="" calendari onDone={() => void api.calendars().then(onFatto, (err: Error) => setErrore(err.message))} />
                <button type="button" className="link-btn" onClick={() => setConIndirizzo(true)}>{tr`Usa l’indirizzo segreto iCal, in sola lettura`}</button>
              </>
            )}
            {!sito && s.nota && <div className="hint">{s.nota}</div>}
            {s.oauth && !accessi.includes(s.oauth) && <div className="hint">{tr`Così vedi soltanto gli appuntamenti. Per modificarli serve l’accesso con Google: lo accende chi gestisce questo server, da Impostazioni, Accessi.`}</div>}
            {!sito && !s.url && (
              <div>
                <label className="label">{s.kind === 'ics' ? tr`Indirizzo del calendario` : tr`Indirizzo del server`}</label>
                <input className="input" required autoComplete="off" spellCheck={false} placeholder={s.kind === 'ics' ? 'https://…/basic.ics' : 'https://cloud.example.com'} value={v.url} onChange={(e) => setV({ ...v, url: e.target.value })} />
                {s.kind === 'ics' && <div className="hint">{tr`Chi ha questo indirizzo legge il calendario: Posta lo tiene cifrato e non lo mostra più.`}</div>}
              </div>
            )}
            {!sito && s.kind === 'caldav' && (
              <div className="grid2">
                <div>
                  <label className="label">{tr`Nome utente`}</label>
                  <input className="input" required autoComplete="off" spellCheck={false} value={v.user} onChange={(e) => setV({ ...v, user: e.target.value })} />
                </div>
                <div>
                  <label className="label">{tr`Password`}</label>
                  <input className="input" type="password" required autoComplete="new-password" value={v.password} onChange={(e) => setV({ ...v, password: e.target.value })} />
                </div>
              </div>
            )}
            {!sito && (
              <div>
                <label className="label">{tr`Nome (facoltativo)`}</label>
                <input className="input" maxLength={100} placeholder={s.nome} value={v.name} onChange={(e) => setV({ ...v, name: e.target.value })} />
              </div>
            )}
          </>
        )}
      </div>
      <div className="dialog-foot">
        <span className="grow error-text" role="alert">{errore}</span>
        <button type="button" className="btn ghost" onClick={onAnnulla}>{tr`Annulla`}</button>
        {s && !sito && <button type="submit" className="btn primary" disabled={busy}>{busy ? tr`Mi collego…` : tr`Collega`}</button>}
      </div>
    </form>
  );
}
