import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect } from 'react';
import { api } from '../../core/api';
import { useCalendars, useMe } from '../../core/hooks';
import { tr } from '../../core/language';
import { writable } from '../calendar';
import { destination } from '../invites';
import { textOf } from '../openedFile';
import { InviteCard } from './InviteCard';

/** The appointments of an .ics opened from the device, to be put in a calendar. */
export function EventFile({ file, onClose }: { file: File; onClose: () => void }) {
  const qc = useQueryClient();
  const me = useMe().data;
  const sources = useCalendars(true);
  const calendars = writable(sources.data);
  const key = ['event-file', file.name, file.size, file.lastModified];
  const text = useQuery({ queryKey: key, queryFn: () => textOf(file), staleTime: Infinity, retry: false });
  const ask = (saved: boolean) => ({
    queryKey: [...key, saved],
    queryFn: () => api.fileEvents(text.data!, saved),
    staleTime: saved ? 0 : Infinity,
    retry: false,
  });
  const read = useQuery({ ...ask(false), enabled: text.isSuccess });
  const searched = useQuery({ ...ask(true), enabled: read.isSuccess && calendars.length > 0 });
  const invite = searched.data ?? read.data;
  const error = text.error ?? read.error;
  useEffect(() => {
    const press = (e: KeyboardEvent) => e.key === 'Escape' && onClose();
    window.addEventListener('keydown', press);
    return () => window.removeEventListener('keydown', press);
  }, [onClose]);
  const choice = destination(me?.preferences, calendars);
  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="dialog evento" role="dialog" aria-modal="true" aria-label={file.name}>
        <div className="dialog-head">
          <h2>{file.name}</h2>
        </div>
        <div className="dialog-body">
          {error ? (
            <div className="error-text" role="alert">
              {(error as Error).message}
            </div>
          ) : invite && !sources.isLoading ? (
            <>
              <InviteCard
                invite={invite}
                search={searched.isFetching}
                calendars={calendars}
                // Another app is where the file comes from: here it's always one of the calendars.
                choice={choice === 'app' ? null : choice}
                onAccept={async (id) => {
                  const r = await api.keepFileEvents(text.data!, id);
                  void qc.invalidateQueries({ queryKey: ['events'] });
                  void qc.invalidateQueries({ queryKey: [...key, true] });
                  return r;
                }}
                onRemember={(inviteTarget) => {
                  const current = qc.getQueryData<typeof me>(['me']);
                  if (!current) return;
                  const preferences = { ...current.preferences, inviteTarget };
                  qc.setQueryData(['me'], { ...current, preferences });
                  api.savePreferences(preferences).catch(() => qc.invalidateQueries({ queryKey: ['me'] }));
                }}
              />
              {!calendars.length && <p className="muted">{tr`Per aggiungerlo collega prima un calendario.`}</p>}
            </>
          ) : (
            <div className="row">
              <div className="spinner" /> {tr`Un momento…`}
            </div>
          )}
        </div>
        <div className="dialog-foot">
          <span className="grow" />
          <button className="btn ghost" onClick={onClose}>{tr`Chiudi`}</button>
        </div>
      </div>
    </div>
  );
}
