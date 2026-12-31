import { useQuery } from '@tanstack/react-query';
import { MapPin } from 'lucide-react';
import { useEffect, useRef, useState, type KeyboardEvent } from 'react';
import type { Place } from '../../../../shared/types';
import { api } from '../../core/api';
import { tr } from '../../core/language';
import { toSearch, mapLink } from '../places';

/** After this long without typing the search starts. */
const PAUSE_MS = 400;

/** Where it is: written by hand, or chosen among the places found (OpenStreetMap, asked by our server). */
export function PlaceField({ id, value, onChange }: { id: string; value: string; onChange: (v: string) => void }) {
  /** What is searched: empty until something is typed, and after a choice. */
  const [words, setWords] = useState('');
  const [ready, setReady] = useState('');
  const [marked, setMarked] = useState(-1);
  useEffect(() => {
    const t = window.setTimeout(() => setReady(words.trim()), PAUSE_MS);
    return () => window.clearTimeout(t);
  }, [words]);
  const found = useQuery({
    queryKey: ['places', ready],
    queryFn: () => api.places(ready),
    enabled: toSearch(ready),
    staleTime: Infinity,
    retry: false,
  });
  const open = !!words && toSearch(words);
  const places = open && ready ? (found.data?.places ?? []) : [];
  const map = mapLink(value);
  const field = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  // The keyboard leaves little room on a phone: there the field goes to the top, with its list below it.
  const shown = places.length > 0;
  useEffect(() => {
    if (!shown) return;
    if (list.current && getComputedStyle(list.current).position === 'static')
      field.current?.scrollIntoView({ block: 'start' });
    else list.current?.scrollIntoView({ block: 'nearest' });
  }, [shown]);

  const write = (v: string) => {
    onChange(v);
    setWords(v);
    setMarked(-1);
  };
  const choose = (p: Place) => {
    onChange(p.address);
    setWords('');
  };
  const keys = (e: KeyboardEvent) => {
    if (!places.length) return;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      setMarked((m) => (m + (e.key === 'ArrowDown' ? 1 : -1) + places.length) % places.length);
    } else if (e.key === 'Enter' && places[marked]) {
      e.preventDefault();
      choose(places[marked]);
    } else if (e.key === 'Escape') {
      // Only the list closes, not the whole window.
      e.nativeEvent.stopImmediatePropagation();
      setWords('');
    }
  };
  return (
    <div className="luogo" ref={field} onBlur={(e) => !e.currentTarget.contains(e.relatedTarget) && setWords('')}>
      <input
        id={id}
        className="input"
        role="combobox"
        aria-expanded={places.length > 0}
        aria-controls={`${id}-found`}
        aria-activedescendant={places[marked] && `${id}-${marked}`}
        autoComplete="off"
        maxLength={1000}
        placeholder={tr`Cerca un posto o un indirizzo, o incolla il link della riunione`}
        value={value}
        onChange={(e) => write(e.target.value)}
        onKeyDown={keys}
      />
      {places.length > 0 && (
        <div className="menu luoghi" ref={list} role="listbox" id={`${id}-found`}>
          {places.map((p, i) => (
            <button
              type="button"
              key={p.address}
              id={`${id}-${i}`}
              role="option"
              aria-selected={i === marked}
              className={i === marked ? 'on' : undefined}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => choose(p)}
            >
              <MapPin size={16} />
              <span className="grow">
                {p.title}
                <small className="muted">{p.detail}</small>
              </span>
            </button>
          ))}
          <a
            className="fonte-luoghi"
            href="https://www.openstreetmap.org/copyright"
            target="_blank"
            rel="noopener noreferrer"
          >
            © OpenStreetMap
          </a>
        </div>
      )}
      {open && found.isFetching && <div className="hint">{tr`Cerco…`}</div>}
      {open && found.error && <div className="hint">{(found.error as Error).message}</div>}
      {open && ready === words.trim() && found.data?.available && !found.data.places.length && (
        <div className="hint">{tr`Nessun posto con queste parole: va bene anche scritto così.`}</div>
      )}
      {!open && map && (
        <a className="link-btn" href={map} target="_blank" rel="noopener noreferrer">{tr`Apri in Google Maps`}</a>
      )}
    </div>
  );
}
