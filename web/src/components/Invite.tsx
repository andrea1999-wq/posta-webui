import { useQueries, useQueryClient } from '@tanstack/react-query';
import { CalendarCheck, CalendarDays, CalendarPlus, CalendarX, Check, ChevronDown, CircleHelp, ExternalLink, X, type LucideIcon } from 'lucide-react';
import { useState } from 'react';
import type { AttachmentView, CalendarView, Guest, Invite, InviteAnswer, InviteResult, MessageRef, Preferences } from '../../../shared/types';
import { api, type AttachmentPlace } from '../api';
import { giorniEvento, nomeGiorno, ora, quando } from '../calendar';
import { downloadFile } from '../download';
import { Collegamenti } from './EventLinks';
import { useCalendars, useMe } from '../hooks';
import { tr } from '../language';
import { refKey } from '../util';

/** As on the server (calendar.rs). */
export const isIcs = (a: Pick<AttachmentView, 'filename' | 'mimeType'>) => ['text/calendar', 'application/ics'].includes(a.mimeType) || a.filename.toLowerCase().endsWith('.ics');
/** Of a message: beyond this many files they are only downloaded. */
const MAX_FILE = 5;
const MOSTRATI = 3;

type Momento = { start: string; end: string; allDay: boolean };
/** "giovedì 2 luglio 2026 · 11:00 – 11:30" */
export function quandoInvito(e: Momento): string {
  const [p, u] = giorniEvento(e);
  if (p !== u) return quando(e);
  return `${nomeGiorno(p, { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' })} · ${!e.allDay && e.start === e.end ? ora(e.start) : quando(e)}`;
}

/** What is left to do with the appointments of a file. */
export function daFare(i: Invite): 'add' | 'update' | 'remove' | 'reply' | null {
  // Someone's answer: it's written next to their name, if it's one of our events.
  if (i.events.some((e) => e.reply)) return i.events.some((e) => e.reply && e.saved && !e.saved.same) ? 'reply' : null;
  if (i.events.some((e) => !e.cancelled && !e.saved)) return 'add';
  if (i.events.some((e) => !e.cancelled && e.saved && !e.saved.same)) return 'update';
  return i.events.some((e) => e.cancelled && e.saved) ? 'remove' : null;
}

/** Where the settings say to put them; `null`: ask, also when the calendar chosen is no longer there. */
export const destinazione = (prefs: Pick<Preferences, 'inviteTarget'> | undefined, calendari: CalendarView[]): string | null => {
  const t = prefs?.inviteTarget;
  return t && (t === 'app' || calendari.some((c) => c.id === t)) ? t : null;
};

export const scrivibili = (fonti: { calendars: CalendarView[] }[] | undefined) => (fonti ?? []).flatMap((f) => f.calendars).filter((c) => c.writable);

function esito(r: InviteResult): string {
  if (r.added) return tr`Aggiunto al calendario`;
  if (r.updated) return tr`Aggiornato nel calendario`;
  return r.removed ? tr`Tolto dal calendario` : tr`Nel calendario non c'era: niente da fare`;
}

/** "Bruno ci sarà" */
function haRisposto(r: Guest): string {
  const chi = r.name || r.address;
  return r.state === 'accepted' ? tr`${chi} ci sarà` : r.state === 'declined' ? tr`${chi} non ci sarà` : tr`${chi} forse ci sarà`;
}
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
    <div className="invito">
      <Icona size={20} className="invito-icona" />
      <div className="grow">
        {invito.events.slice(0, MOSTRATI).map((e) => (
          <div className="invito-evento" key={e.uid}>
            <div className={`invito-titolo ${e.cancelled ? 'annullato' : ''}`}>{e.title || tr`(senza titolo)`}</div>
            <div>
              {quandoInvito(e)}
              {e.recurring && ` · ${tr`si ripete`}`}
            </div>
            {e.location && e.location !== e.join && <div className="muted">{e.location}</div>}
            {!e.cancelled && !e.reply && <Collegamenti join={e.join} location={e.location} />}
            {e.reply && <div className="invito-nota">{haRisposto(e.reply)}</div>}
            {e.cancelled ? (
              <div className="invito-nota">{tr`Annullato da chi l'ha mandato.`}</div>
            ) : (
              e.saved && !e.saved.same && !e.reply && <div className="invito-nota">{tr`In ${e.saved.calendar} è segnato così: ${quandoInvito(e.saved)}`}</div>
            )}
          </div>
        ))}
        {invito.events.length > MOSTRATI && <div className="muted">{tr`e altri ${invito.events.length - MOSTRATI}`}</div>}
        {detto ? (
          <div className={detto.male ? 'error-text' : 'invito-fatto'} role="status">
            {!detto.male && <Check size={14} />} {detto.testo}
          </div>
        ) : (
          fare === null && nomi.length > 0 && <div className="invito-fatto"><Check size={14} /> {tr`È già in ${nomi.join(', ')}`}</div>
        )}
      </div>
      {domanda && (
        <div className="invito-azioni risposte" role="group" aria-label={tr`Ci sarai?`}>
          {RISPOSTE.map(([r, nome, I]) => (
            <button key={r} className={`btn ${domanda.answer === r ? 'primary' : ''}`} aria-pressed={domanda.answer === r} disabled={occupato || cerca} onClick={() => premiRisposta(r)}>
              <I size={16} /> {nome}
            </button>
          ))}
        </div>
      )}
      {fare && (
        <div className="invito-azioni">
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
        <div className="invito-scelte" role="group" aria-label={tr`Dove lo metto?`}>
          {calendari.map((c) => (
            <button className="btn" key={c.id} onClick={() => void (risposta ? rispondi(risposta, c.id) : vai(c.id))}>
              <span className="invito-colore" style={{ background: c.color }} /> {c.name}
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

interface Pezzo extends AttachmentPlace {
  inside: number[];
}

/** The appointments attached to a message, ready to go in the calendar. The same one attached twice shows once. */
export function Invites({ msgRef, list, at }: { msgRef: MessageRef; list: AttachmentView[]; at: (a: AttachmentView) => { a: AttachmentPlace; inside: number[] } }) {
  const qc = useQueryClient();
  const file = list.filter(isIcs).slice(0, MAX_FILE);
  const me = useMe().data;
  const calendari = scrivibili(useCalendars(file.length > 0).data);
  const chiave = (x: AttachmentView, saved: boolean) => {
    const { a, inside } = at(x);
    return ['invite', refKey(msgRef), a.part ?? a.index, inside.join('.'), saved];
  };
  const chiedi = (saved: boolean) => file.map((x) => ({ queryKey: chiave(x, saved), queryFn: () => api.invite(msgRef, at(x).a, at(x).inside, saved), staleTime: saved ? 60_000 : Infinity, retry: false, enabled: !saved || calendari.length > 0 }));
  const letti = useQueries({ queries: chiedi(false) });
  const cercati = useQueries({ queries: chiedi(true) });
  const visti = new Set<string>();
  return (
    <>
      {file.map((x, i) => {
        const invito = cercati[i]?.data ?? letti[i]?.data;
        if (!invito) return null;
        const uguale = invito.events.map((e) => `${e.uid} ${e.start}`).join('\n');
        if (visti.has(uguale)) return null;
        visti.add(uguale);
        const { a, inside } = at(x);
        return (
          <InviteCard
            key={x.index}
            invito={invito}
            cerca={cercati[i]?.isFetching ?? false}
            calendari={calendari}
            scelta={destinazione(me?.preferences, calendari)}
            onAccetta={async (id) => {
              const r = await api.acceptInvite(msgRef, a, inside, id);
              void qc.invalidateQueries({ queryKey: ['events'] });
              void qc.invalidateQueries({ queryKey: ['invite'], predicate: (q) => q.queryKey.at(-1) === true });
              return r;
            }}
            onRisposta={async (r, id) => {
              const esito = await api.answerInvite(msgRef, a, inside, r, id);
              void qc.invalidateQueries({ queryKey: ['events'] });
              void qc.invalidateQueries({ queryKey: ['invite'] });
              return esito;
            }}
            onApp={() => scaricato(api.attachmentUrl(msgRef, a, inside), x.filename)}
            onRicorda={(inviteTarget) => {
              const ora = qc.getQueryData<typeof me>(['me']);
              if (!ora) return;
              const preferences = { ...ora.preferences, inviteTarget };
              qc.setQueryData(['me'], { ...ora, preferences });
              api.savePreferences(preferences).catch(() => qc.invalidateQueries({ queryKey: ['me'] }));
            }}
          />
        );
      })}
    </>
  );
}

async function scaricato(url: string, nome: string) {
  let errore: string | null = null;
  await downloadFile(url, nome.toLowerCase().endsWith('.ics') ? nome : `${nome}.ics`, (s) => (errore = s.status === 'error' ? s.message : null));
  if (errore) throw new Error(errore);
}
