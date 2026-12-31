import {
  CalendarCheck,
  CalendarDays,
  CalendarPlus,
  CalendarX,
  Check,
  ChevronDown,
  CircleHelp,
  ExternalLink,
  X,
  type LucideIcon,
} from 'lucide-react';
import { useState } from 'react';
import type { CalendarView, Invite, InviteAnswer, InviteResult } from '../../../../shared/types';
import { toDo, outcome, hasAnswered, whenInvite } from '../invites';
import { tr } from '../../core/language';
import { Hyperlinks } from './EventLinks';

/** Appointments of the same file shown one by one. */
const SHOWN = 3;
const ANSWERS: [InviteAnswer, string, LucideIcon][] = [
  ['accepted', tr`Sì`, Check],
  ['tentative', tr`Forse`, CircleHelp],
  ['declined', tr`No`, X],
];

interface CardProps {
  invite: Invite;
  /** Still asking the calendars. */
  search: boolean;
  calendars: CalendarView[];
  choice: string | null;
  onAccept: (calendarId: string) => Promise<InviteResult>;
  /** Without it there is no other app to give the file to, and nothing to do without a calendar. */
  onApp?: () => Promise<void>;
  /** Without it nobody is answered. */
  onAnswer?: (r: InviteAnswer, calendarId: string | null) => Promise<InviteResult>;
  onRemember: (target: string) => void;
}

/** An invitation: when it is, what to answer, and where to keep it. */
export function InviteCard({ invite, search, calendars, choice, onAccept, onApp, onAnswer, onRemember }: CardProps) {
  const [asks, setAsks] = useState(false);
  const [remember, setRemember] = useState(false);
  const [busy, setBusy] = useState(false);
  /** Answered yes or maybe, and still to say in which calendar. */
  const [answer, setAnswer] = useState<InviteAnswer | null>(null);
  const [said, setTold] = useState<{ text: string; bad?: boolean } | null>(null);
  const left = toDo(invite);
  const run = left === 'add' && !onApp && !calendars.length ? null : left;
  const cancelled = invite.events.every((e) => e.cancelled);
  const question = onAnswer && invite.events.find((e) => e.asks);
  const go = async (where: string) => {
    setAsks(false);
    setBusy(true);
    setTold(null);
    try {
      if (where === 'app') {
        await onApp?.();
        setTold({ text: tr`Scaricato: aprilo per aggiungerlo all'altra app.` });
      } else setTold({ text: outcome(await onAccept(where)) });
      if (remember) onRemember(where);
    } catch (e) {
      setTold({ text: (e as Error).message, bad: true });
    } finally {
      setBusy(false);
    }
  };
  const reply = async (r: InviteAnswer, where: string | null) => {
    setAsks(false);
    setAnswer(null);
    setBusy(true);
    setTold(null);
    try {
      await onAnswer?.(r, where === 'app' ? null : where);
      setTold({ text: tr`Risposta inviata` });
      if (remember && where) onRemember(where);
    } catch (e) {
      setTold({ text: (e as Error).message, bad: true });
    } finally {
      setBusy(false);
    }
  };
  /** Yes and maybe go in the calendar too: where it already is, the usual one, the only one, or ask. */
  const pressReply = (r: InviteAnswer) => {
    const where = question?.saved?.calendarId ?? choice ?? (calendars.length > 1 ? null : (calendars[0]?.id ?? 'app'));
    if (r === 'declined' || where) return void reply(r, r === 'declined' ? null : where);
    setAnswer(r);
    setAsks(true);
  };
  // Those already in a calendar stay there: nothing to choose.
  const press = () => {
    if (run !== 'add') return void go('');
    setAnswer(null);
    const where = choice ?? (calendars.length ? null : 'app');
    if (where) void go(where);
    else setAsks((c) => !c);
  };
  const Icon = cancelled ? CalendarX : left === null ? CalendarCheck : CalendarDays;
  const names = [...new Set(invite.events.flatMap((e) => (e.saved && !e.cancelled ? [e.saved.calendar] : [])))];
  const vaApp = run === 'add' && (choice === 'app' || !calendars.length);
  return (
    <div className="appuntamento">
      <Icon size={20} className="appuntamento-icona" />
      <div className="grow">
        {invite.events.slice(0, SHOWN).map((e) => (
          <div className="appuntamento-evento" key={e.uid}>
            <div className={`appuntamento-titolo ${e.cancelled ? 'annullato' : ''}`}>
              {e.title || tr`(senza titolo)`}
            </div>
            <div>
              {whenInvite(e)}
              {e.recurring && ` · ${tr`si ripete`}`}
            </div>
            {e.location && e.location !== e.join && <div className="muted">{e.location}</div>}
            {!e.cancelled && !e.reply && <Hyperlinks join={e.join} location={e.location} />}
            {e.reply && <div className="appuntamento-nota">{hasAnswered(e.reply)}</div>}
            {e.cancelled ? (
              <div className="appuntamento-nota">{tr`Annullato da chi l'ha mandato.`}</div>
            ) : (
              e.saved &&
              !e.saved.same &&
              !e.reply && (
                <div className="appuntamento-nota">{tr`In ${e.saved.calendar} è segnato così: ${whenInvite(e.saved)}`}</div>
              )
            )}
          </div>
        ))}
        {invite.events.length > SHOWN && <div className="muted">{tr`e altri ${invite.events.length - SHOWN}`}</div>}
        {said ? (
          <div className={said.bad ? 'error-text' : 'appuntamento-fatto'} role="status">
            {!said.bad && <Check size={14} />} {said.text}
          </div>
        ) : (
          left === null &&
          names.length > 0 && (
            <div className="appuntamento-fatto">
              <Check size={14} /> {tr`È già in ${names.join(', ')}`}
            </div>
          )
        )}
      </div>
      {question && (
        <div className="appuntamento-azioni risposte" role="group" aria-label={tr`Ci sarai?`}>
          {ANSWERS.map(([r, name, I]) => (
            <button
              key={r}
              className={`btn ${question.answer === r ? 'primary' : ''}`}
              aria-pressed={question.answer === r}
              disabled={busy || search}
              onClick={() => pressReply(r)}
            >
              <I size={16} /> {name}
            </button>
          ))}
        </div>
      )}
      {run && (
        <div className="appuntamento-azioni">
          <button
            className={`btn ${question ? '' : 'primary'}`}
            disabled={busy || (search && cancelled)}
            aria-expanded={run === 'add' && !choice && calendars.length > 0 ? asks : undefined}
            onClick={press}
          >
            {vaApp ? (
              <ExternalLink size={16} />
            ) : run === 'remove' ? (
              <CalendarX size={16} />
            ) : (
              <CalendarPlus size={16} />
            )}
            {vaApp
              ? tr`Apri con un'altra app`
              : run === 'reply'
                ? tr`Segna nel calendario`
                : run === 'add'
                  ? question
                    ? tr`Aggiungi senza rispondere`
                    : tr`Aggiungi al calendario`
                  : run === 'update'
                    ? tr`Aggiorna nel calendario`
                    : tr`Togli dal calendario`}
          </button>
          {run === 'add' && choice && calendars.length > 0 && (
            <button
              className="icon-btn"
              title={tr`Scegli dove`}
              aria-label={tr`Scegli dove`}
              aria-expanded={asks}
              disabled={busy}
              onClick={() => setAsks((c) => !c)}
            >
              <ChevronDown size={17} />
            </button>
          )}
        </div>
      )}
      {asks && (
        <div className="appuntamento-scelte" role="group" aria-label={tr`Dove lo metto?`}>
          {calendars.map((c) => (
            <button className="btn" key={c.id} onClick={() => void (answer ? reply(answer, c.id) : go(c.id))}>
              <span className="appuntamento-colore" style={{ background: c.color }} /> {c.name}
            </button>
          ))}
          {answer ? (
            <button
              className="btn"
              onClick={() => void reply(answer, null)}
            >{tr`In nessuno, rispondi soltanto`}</button>
          ) : (
            onApp && (
              <button className="btn" onClick={() => void go('app')}>
                <ExternalLink size={15} /> {tr`Un'altra app`}
              </button>
            )
          )}
          <label className="check">
            <input type="checkbox" checked={remember} onChange={(e) => setRemember(e.target.checked)} />
            {tr`Fai sempre così`}
          </label>
        </div>
      )}
    </div>
  );
}
