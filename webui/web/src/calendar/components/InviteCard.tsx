import { CalendarCheck, CalendarDays, CalendarPlus, CalendarX, Check, ChevronDown, CircleHelp, ExternalLink, X, type LucideIcon } from 'lucide-react';
import { useState } from 'react';
import type { CalendarView, Invite, InviteAnswer, InviteResult } from '../../../../shared/types';
import { daFare, esito, haRisposto, quandoInvito } from '../invites';
import { tr } from '../../core/language';
import { Collegamenti } from './EventLinks';

/** Appointments of the same file shown one by one. */
const MOSTRATI = 3;
const RISPOSTE: [InviteAnswer, string, LucideIcon][] = [['accepted', tr`Sì`, Check], ['tentative', tr`Forse`, CircleHelp], ['declined', tr`No`, X]];

interface CardProps {
  invito: Invite;
  /** Still asking the calendars. */
  cerca: boolean;
  calendari: CalendarView[];
  scelta: string | null;
  onAccetta: (calendarId: string) => Promise<InviteResult>;
  onApp: () => Promise<void>;
  onRisposta: (r: InviteAnswer, calendarId: string | null) => Promise<InviteResult>;
  onRicorda: (target: string) => void;
}

/** An invitation: when it is, what to answer, and where to keep it. */
export function InviteCard({ invito, cerca, calendari, scelta, onAccetta, onApp, onRisposta, onRicorda }: CardProps) {
  const [chiede, setChiede] = useState(false);
  const [ricorda, setRicorda] = useState(false);
  const [occupato, setOccupato] = useState(false);
  /** Answered yes or maybe, and still to say in which calendar. */
  const [risposta, setRisposta] = useState<InviteAnswer | null>(null);
  const [detto, setDetto] = useState<{ testo: string; male?: boolean } | null>(null);
  const fare = daFare(invito);
  const annullati = invito.events.every((e) => e.cancelled);
  const domanda = invito.events.find((e) => e.asks);
  const vai = async (dove: string) => {
    setChiede(false);
    setOccupato(true);
    setDetto(null);
    try {
      if (dove === 'app') {
        await onApp();
        setDetto({ testo: tr`Scaricato: aprilo per aggiungerlo all'altra app.` });
      } else setDetto({ testo: esito(await onAccetta(dove)) });
      if (ricorda) onRicorda(dove);
    } catch (e) {
      setDetto({ testo: (e as Error).message, male: true });
    } finally {
      setOccupato(false);
    }
  };
  const rispondi = async (r: InviteAnswer, dove: string | null) => {
    setChiede(false);
    setRisposta(null);
    setOccupato(true);
    setDetto(null);
    try {
      await onRisposta(r, dove === 'app' ? null : dove);
      setDetto({ testo: tr`Risposta inviata` });
      if (ricorda && dove) onRicorda(dove);
    } catch (e) {
      setDetto({ testo: (e as Error).message, male: true });
    } finally {
      setOccupato(false);
    }
  };
  /** Yes and maybe go in the calendar too: where it already is, the usual one, the only one, or ask. */
  const premiRisposta = (r: InviteAnswer) => {
    const dove = domanda?.saved?.calendarId ?? scelta ?? (calendari.length > 1 ? null : (calendari[0]?.id ?? 'app'));
    if (r === 'declined' || dove) return void rispondi(r, r === 'declined' ? null : dove);
    setRisposta(r);
    setChiede(true);
  };
  // Those already in a calendar stay there: nothing to choose.
  const premi = () => {
    if (fare !== 'add') return void vai('');
    setRisposta(null);
    const dove = scelta ?? (calendari.length ? null : 'app');
    if (dove) void vai(dove);
    else setChiede((c) => !c);
  };
  const Icona = annullati ? CalendarX : fare === null ? CalendarCheck : CalendarDays;
  const nomi = [...new Set(invito.events.flatMap((e) => (e.saved && !e.cancelled ? [e.saved.calendar] : [])))];
  const vaApp = fare === 'add' && (scelta === 'app' || !calendari.length);
  return (
    <div className="appuntamento">
      <Icona size={20} className="appuntamento-icona" />
      <div className="grow">
        {invito.events.slice(0, MOSTRATI).map((e) => (
          <div className="appuntamento-evento" key={e.uid}>
            <div className={`appuntamento-titolo ${e.cancelled ? 'annullato' : ''}`}>{e.title || tr`(senza titolo)`}</div>
            <div>
              {quandoInvito(e)}
              {e.recurring && ` · ${tr`si ripete`}`}
            </div>
            {e.location && e.location !== e.join && <div className="muted">{e.location}</div>}
            {!e.cancelled && !e.reply && <Collegamenti join={e.join} location={e.location} />}
            {e.reply && <div className="appuntamento-nota">{haRisposto(e.reply)}</div>}
            {e.cancelled ? (
              <div className="appuntamento-nota">{tr`Annullato da chi l'ha mandato.`}</div>
            ) : (
              e.saved && !e.saved.same && !e.reply && <div className="appuntamento-nota">{tr`In ${e.saved.calendar} è segnato così: ${quandoInvito(e.saved)}`}</div>
            )}
          </div>
        ))}
        {invito.events.length > MOSTRATI && <div className="muted">{tr`e altri ${invito.events.length - MOSTRATI}`}</div>}
        {detto ? (
          <div className={detto.male ? 'error-text' : 'appuntamento-fatto'} role="status">
            {!detto.male && <Check size={14} />} {detto.testo}
          </div>
        ) : (
          fare === null && nomi.length > 0 && <div className="appuntamento-fatto"><Check size={14} /> {tr`È già in ${nomi.join(', ')}`}</div>
        )}
      </div>
      {domanda && (
        <div className="appuntamento-azioni risposte" role="group" aria-label={tr`Ci sarai?`}>
          {RISPOSTE.map(([r, nome, I]) => (
            <button key={r} className={`btn ${domanda.answer === r ? 'primary' : ''}`} aria-pressed={domanda.answer === r} disabled={occupato || cerca} onClick={() => premiRisposta(r)}>
              <I size={16} /> {nome}
            </button>
          ))}
        </div>
      )}
      {fare && (
        <div className="appuntamento-azioni">
          <button className={`btn ${domanda ? '' : 'primary'}`} disabled={occupato || (cerca && annullati)} aria-expanded={fare === 'add' && !scelta && calendari.length > 0 ? chiede : undefined} onClick={premi}>
            {vaApp ? <ExternalLink size={16} /> : fare === 'remove' ? <CalendarX size={16} /> : <CalendarPlus size={16} />}
            {vaApp ? tr`Apri con un'altra app` : fare === 'reply' ? tr`Segna nel calendario` : fare === 'add' ? (domanda ? tr`Aggiungi senza rispondere` : tr`Aggiungi al calendario`) : fare === 'update' ? tr`Aggiorna nel calendario` : tr`Togli dal calendario`}
          </button>
          {fare === 'add' && scelta && calendari.length > 0 && (
            <button className="icon-btn" title={tr`Scegli dove`} aria-label={tr`Scegli dove`} aria-expanded={chiede} disabled={occupato} onClick={() => setChiede((c) => !c)}>
              <ChevronDown size={17} />
            </button>
          )}
        </div>
      )}
      {chiede && (
        <div className="appuntamento-scelte" role="group" aria-label={tr`Dove lo metto?`}>
          {calendari.map((c) => (
            <button className="btn" key={c.id} onClick={() => void (risposta ? rispondi(risposta, c.id) : vai(c.id))}>
              <span className="appuntamento-colore" style={{ background: c.color }} /> {c.name}
            </button>
          ))}
          {risposta ? (
            <button className="btn" onClick={() => void rispondi(risposta, null)}>{tr`In nessuno, rispondi soltanto`}</button>
          ) : (
            <button className="btn" onClick={() => void vai('app')}>
              <ExternalLink size={15} /> {tr`Un'altra app`}
            </button>
          )}
          <label className="check">
            <input type="checkbox" checked={ricorda} onChange={(e) => setRicorda(e.target.checked)} />
            {tr`Fai sempre così`}
          </label>
        </div>
      )}
    </div>
  );
}
