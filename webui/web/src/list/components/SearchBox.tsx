import { keepPreviousData, useQuery, useQueryClient } from '@tanstack/react-query';
import { ArrowLeft, Clock, Search, User, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { api } from '../../core/api';
import type { AccountView } from '../../../../shared/types';
import {
  mailboxesWith,
  including,
  withMailbox,
  withPerson,
  recentFor,
  without,
  isChoosing,
  isTyping,
  valueAt,
  type Filter,
} from '../filters';
import { CURRENT_LANGUAGE, tr } from '../../core/language';
import { LogoMono } from '../../mailboxes/components/Logo';

const KEY = ['searches'];
type EventEntry =
  | { kind: 'recente'; text: string }
  | { kind: 'contatto'; name: string; address: string }
  | { kind: 'casella'; of: AccountView };

function useAfter<T>(value: T, ms: number): T {
  const [v, setV] = useState(value);
  useEffect(() => {
    const t = window.setTimeout(() => setV(value), ms);
    return () => window.clearTimeout(t);
  }, [value, ms]);
  return v;
}

/**
 * The search field and what opens under it: latest searches, the same on every device, and while typing the contacts
 * too, always below them. On phones it takes the whole screen.
 */
export function SearchBox({
  query,
  onQuery,
  placeholder,
  mailboxes,
  screen,
  onClose,
}: {
  query: string;
  onQuery: (q: string) => void;
  placeholder: string;
  /** Those one can choose from; empty when looking at a single one. */ mailboxes: AccountView[];
  /** Phone: a page of its own. */ screen: boolean;
  onClose?: () => void;
}) {
  const qc = useQueryClient();
  const [q, setQ] = useState(query);
  const [opened, setOpen] = useState(screen && !query);
  const [choice, setChoice] = useState(-1);
  const area = useRef<HTMLDivElement>(null);
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => setQ(query), [query]);

  const recent = useQuery({ queryKey: KEY, queryFn: api.searches, enabled: opened, staleTime: 5000 });
  const busy = isTyping(q);
  const searched = useAfter(busy.text, 140);
  const people = useQuery({
    queryKey: ['recipients', searched],
    queryFn: () => api.recipients(searched),
    enabled: opened && searched.length > 0 && !(searched.includes(':') && !busy.person),
    placeholderData: keepPreviousData,
    staleTime: 60_000,
  });
  const choosing = mailboxes.length ? isChoosing(q) : null;
  const older = choosing !== null || busy.person ? [] : recentFor(recent.data ?? [], q, 5);
  const contacts = choosing === null && busy.text ? (people.data ?? []).slice(0, 6) : [];
  const items: EventEntry[] = [
    ...(choosing === null ? [] : mailboxesWith(mailboxes, choosing)).map((of): EventEntry => ({ kind: 'casella', of })),
    ...older.map((text): EventEntry => ({ kind: 'recente', text })),
    ...contacts.map((c): EventEntry => ({ kind: 'contatto', ...c })),
  ];

  const close = () => {
    setOpen(false);
    setChoice(-1);
    field.current?.blur();
    if (!query) onClose?.();
  };
  const go = (text: string) => {
    const t = text.trim();
    setQ(t);
    setOpen(false);
    setChoice(-1);
    field.current?.blur();
    if (t) {
      qc.setQueryData<string[]>(KEY, (l) =>
        [t, ...(l ?? []).filter((x) => x.toLowerCase() !== t.toLowerCase())].slice(0, 50),
      );
      api.rememberSearch(t).then(
        (l) => qc.setQueryData(KEY, l),
        () => {},
      );
    } else onClose?.();
    onQuery(t);
  };
  const pick = (v: EventEntry) => {
    if (v.kind === 'recente') return go(v.text);
    if (v.kind === 'casella') return write(withMailbox(q, v.of.email));
    go(withPerson(q, v.address));
  };
  const runSearch = (text?: string) => {
    qc.setQueryData<string[]>(KEY, (l) => (text === undefined ? [] : (l ?? []).filter((x) => x !== text)));
    api.forgetSearch(text).then(
      (l) => qc.setQueryData(KEY, l),
      () => void qc.invalidateQueries({ queryKey: KEY }),
    );
  };
  const write = (text: string) => {
    setQ(text);
    setChoice(-1);
    field.current?.focus();
  };

  useEffect(() => {
    if (!opened) return;
    const outside = (e: MouseEvent) => {
      if (!area.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('mousedown', outside);
    return () => document.removeEventListener('mousedown', outside);
  }, [opened]);

  const toggle = (f: Filter, name: string) => {
    const enabled = valueAt(q, f) !== null;
    return (
      <button
        type="button"
        className={`chip ${enabled ? 'on' : ''}`}
        aria-pressed={enabled}
        onClick={() => write(enabled ? without(q, f) : including(q, f, CURRENT_LANGUAGE))}
      >
        {name}
      </button>
    );
  };
  const withValue = (f: Filter, name: string) => {
    let v = valueAt(q, f);
    if (f === 'casella') v = mailboxes.find((c) => c.email.toLowerCase() === v?.toLowerCase())?.name || v;
    return (
      <button
        type="button"
        className={`chip ${v ? 'on' : ''}`}
        aria-pressed={!!v}
        onClick={() => write(v ? without(q, f) : including(q, f, CURRENT_LANGUAGE))}
      >
        {v ? `${name}: ${v}` : name} {v && <X size={13} />}
      </button>
    );
  };
  const dateChip = (f: 'dopo' | 'prima', name: string) => {
    const v = valueAt(q, f);
    if (v) return withValue(f, name);
    return (
      <label className="chip cerca-data">
        {name}
        <input
          type="date"
          aria-label={name}
          onClick={(e) => e.currentTarget.showPicker?.()}
          onChange={(e) => e.target.value && write(including(q, f, CURRENT_LANGUAGE, e.target.value))}
        />
      </label>
    );
  };

  const group = (title: string, kind: EventEntry['kind']) => {
    const l = items.map((v, i) => [v, i] as const).filter(([v]) => v.kind === kind);
    if (!l.length) return null;
    return (
      <div className="cerca-gruppo" key={kind}>
        <div className="cerca-titolo">
          <span className="grow">{title}</span>
          {kind === 'recente' && !q.trim() && (
            <button type="button" className="cerca-svuota" onClick={() => runSearch()}>
              {tr`Cancella tutto`}
            </button>
          )}
        </div>
        {l.map(([v, i]) => (
          <div
            className={`cerca-voce ${i === choice ? 'on' : ''}`}
            key={v.kind === 'recente' ? v.text : v.kind === 'casella' ? v.of.id : v.address}
          >
            <button type="button" className="cerca-scegli" onClick={() => pick(v)}>
              <span
                className={`cerca-icona ${v.kind}`}
                style={v.kind === 'casella' ? { color: v.of.color } : undefined}
              >
                {v.kind === 'recente' ? (
                  <Clock size={17} />
                ) : v.kind === 'casella' ? (
                  <LogoMono account={v.of} />
                ) : (
                  <User size={17} />
                )}
              </span>
              <span className="grow">
                {v.kind === 'recente' ? v.text : v.kind === 'casella' ? v.of.name || v.of.email : v.name || v.address}
                {v.kind === 'casella' && v.of.name && v.of.name !== v.of.email && <small>{v.of.email}</small>}
                {v.kind === 'contatto' && v.name && <small>{v.address}</small>}
              </span>
            </button>
            {v.kind === 'recente' && (
              <button
                type="button"
                className="icon-btn"
                title={tr`Togli dalle ricerche recenti`}
                aria-label={tr`Togli dalle ricerche recenti`}
                onClick={() => runSearch(v.text)}
              >
                <X size={16} />
              </button>
            )}
          </div>
        ))}
      </div>
    );
  };

  return (
    <div className={`cerca-zona ${opened ? 'aperta' : ''} ${screen ? 'schermo' : ''}`} ref={area}>
      <form
        className="search"
        onSubmit={(e) => {
          e.preventDefault();
          if (choice >= 0 && items[choice]) pick(items[choice]!);
          else go(q);
        }}
      >
        {opened && screen ? (
          <button
            type="button"
            className="icon-btn"
            title={tr`Indietro`}
            aria-label={tr`Indietro`}
            onClick={() => (setQ(query), close())}
          >
            <ArrowLeft size={22} />
          </button>
        ) : (
          <Search size={16} />
        )}
        <input
          ref={field}
          className="input"
          type="search"
          autoFocus={screen && !query}
          autoComplete="off"
          enterKeyHint="search"
          placeholder={placeholder}
          aria-label={tr`Cerca`}
          aria-expanded={opened}
          value={q}
          onFocus={() => setOpen(true)}
          onClick={() => setOpen(true)}
          onChange={(e) => {
            setQ(e.target.value);
            setChoice(-1);
            setOpen(true);
            if (!e.target.value && query) onQuery('');
          }}
          onKeyDown={(e) => {
            if (e.key === 'Escape') {
              setQ('');
              onQuery('');
              close();
            } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
              e.preventDefault();
              setChoice((s) => Math.max(-1, Math.min(items.length - 1, s + (e.key === 'ArrowDown' ? 1 : -1))));
            }
          }}
        />
      </form>
      {opened && (
        <div className="cerca-pannello">
          <div className="cerca-filtri" role="group" aria-label={tr`Filtri`}>
            {mailboxes.length > 1 && withValue('casella', tr`Casella`)}
            {withValue('da', tr`Da`)}
            {withValue('a', tr`A`)}
            {withValue('oggetto', tr`Oggetto`)}
            {toggle('allegati', tr`Con allegati`)}
            {toggle('nonletti', tr`Da leggere`)}
            {toggle('stella', tr`Contrassegnate`)}
            {dateChip('dopo', tr`Dal`)}
            {dateChip('prima', tr`Prima del`)}
          </div>
          {group(tr`Caselle`, 'casella')}
          {group(tr`Ricerche recenti`, 'recente')}
          {group(tr`Contatti`, 'contatto')}
          {!items.length && !q.trim() && recent.data && (
            <div className="cerca-vuota">{tr`Le tue ricerche compariranno qui, su tutti i dispositivi. Puoi anche scrivere i filtri, per esempio ${'da:anna@example.com oggetto:ciao'}`}</div>
          )}
        </div>
      )}
    </div>
  );
}
