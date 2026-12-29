import { useQueryClient } from '@tanstack/react-query';
import { useEffect, useState } from 'react';
import { tr } from '../../core/language';
import { formatListDate, formatSize } from '../../core/util';
import { collect, savesData } from '../collect';
import { turnOffline, useAway } from '../connection';
import { trim, usage, type Usage } from '../room';
import { canKeep, DAYS, MINUTES, ROOM_MB, SECONDS, setDays, setMinutes, setRoom, setWait, updatedAt, useOffline, useOfflineDays, useOfflineMinutes, useOfflineRoom, useOfflineWait } from '../settings';

/** A number written by hand: it counts when one leaves the field, within its limits. */
function NumberField({ id, name, value, min, max, onChange }: { id: string; name: string; value: number; min: number; max: number; onChange: (n: number) => void }) {
  const [text, setText] = useState(String(value));
  const done = () => {
    const n = Math.min(max, Math.max(min, Math.round(Number(text)) || value));
    setText(String(n));
    if (n !== value) onChange(n);
  };
  return (
    <div>
      <label className="label" htmlFor={id}>{name}</label>
      <input id={id} className="input" type="number" inputMode="numeric" min={min} max={max} value={text} onChange={(e) => setText(e.target.value)} onBlur={done} onKeyDown={(e) => e.key === 'Enter' && done()} />
    </div>
  );
}
function Choice({ id, name, value, options, onChange }: { id: string; name: string; value: number; options: [number, string][]; onChange: (n: number) => void }) {
  return (
    <div>
      <label className="label" htmlFor={id}>{name}</label>
      <select id={id} className="select" value={value} onChange={(e) => onChange(Number(e.target.value))}>
        {options.map(([n, label]) => <option key={n} value={n}>{label}</option>)}
      </select>
    </div>
  );
}

/** The mail of the last days kept on this device. */
export function OfflineSettings() {
  const qc = useQueryClient();
  const on = useOffline();
  const away = useAway();
  const days = useOfflineDays();
  const room = useOfflineRoom();
  const minutes = useOfflineMinutes();
  const wait = useOfflineWait();
  const [working, setWorking] = useState(false);
  const [used, setUsed] = useState<Usage | null>(null);
  useEffect(() => {
    if (!on) return;
    const read = () => void usage().then(setUsed, () => {});
    read();
    // While it collects, the number grows under one's eyes.
    const t = working ? window.setInterval(read, 2_000) : 0;
    return () => window.clearInterval(t);
  }, [on, working, room, days]);

  const gather = async () => {
    setWorking(true);
    await trim();
    await collect(true);
    setWorking(false);
  };
  const turn = async (yes: boolean) => {
    await turnOffline(yes);
    qc.setDefaultOptions({ queries: { ...qc.getDefaultOptions().queries, networkMode: yes ? 'always' : 'online' } });
    if (!yes) return;
    // Asks the browser not to empty it on its own when space runs out.
    void navigator.storage?.persist?.().catch(() => {});
    await gather();
  };
  const at = updatedAt();
  const what = used && tr`Occupa ${formatSize(used.messages + used.files)} su ${formatSize(room * 1024 * 1024)}: ${formatSize(used.messages)} di messaggi e ${formatSize(used.files)} di allegati.`;
  return (
    <>
      <div>
        <label className="check">
          <input type="checkbox" checked={on} disabled={!canKeep()} onChange={(e) => void turn(e.target.checked)} />
          {tr`Leggi la posta anche senza server`}
        </label>
        <div className="hint">
          {canKeep()
            ? tr`Tiene in questo browser posta in arrivo, inviati e ciò che apri nelle altre cartelle, con gli allegati già aperti. Non è cifrata: la protegge il blocco del dispositivo. Si cancella quando esci o la spegni.`
            : tr`Serve una connessione HTTPS e un browser che possa salvare dati.`}
        </div>
      </div>
      {on && (
        <>
          <div className="grid2">
            <NumberField id="offline-days" name={tr`Giorni da tenere`} value={days} min={DAYS.min} max={DAYS.max} onChange={(n) => { setDays(n); void gather(); }} />
            <NumberField id="offline-room" name={tr`Spazio massimo, in MB`} value={room} min={ROOM_MB.min} max={ROOM_MB.max} onChange={(n) => { setRoom(n); void gather(); }} />
          </div>
          <div>
            <div role="status">{what}</div>
            <div className="hint">
              {working && !away ? tr`Scarico i messaggi…` : at > 0 && tr`Aggiornata: ${formatListDate(new Date(at).toISOString())}.`} {tr`Quando lo spazio finisce se ne vanno le mail più vecchie e gli allegati aperti da più tempo.`}
              {savesData() && ` ${tr`Il browser sta risparmiando dati: tengo solo i messaggi che apri.`}`}
            </div>
          </div>
          <div className="grid2">
            <Choice id="offline-every" name={tr`Aggiorna la copia ogni`} value={minutes} options={MINUTES.map((n) => [n, tr`${n} minuti`])} onChange={setMinutes} />
            <Choice id="offline-wait" name={tr`Se il server è lento, usa la copia dopo`} value={wait} options={SECONDS.map((n) => [n, tr`${n} secondi`])} onChange={setWait} />
          </div>
        </>
      )}
    </>
  );
}
