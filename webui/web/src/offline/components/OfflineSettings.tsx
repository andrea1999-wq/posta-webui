import { useEffect, useState } from 'react';
import { tr } from '../../core/language';
import { formatListDate, formatSize } from '../../core/util';
import { collect, savesData } from '../collect';
import { useAway } from '../connection';
import { trim, usage, type Usage } from '../room';
import { canKeep, ROOM_MB, setRoom, updatedAt, useOfflineRoom } from '../settings';

/** The rooms offered, in MB; one written by hand in an older version stays among them. */
const ROOMS = [250, 500, ROOM_MB.usual, 2048, 5120];

/** The mail of the last days kept on this device: always there, one only decides how much room it takes. */
export function OfflineSettings() {
  const away = useAway();
  const room = useOfflineRoom();
  const [working, setWorking] = useState(false);
  const [used, setUsed] = useState<Usage | null>(null);
  useEffect(() => {
    if (!canKeep()) return;
    const read = () => void usage().then(setUsed, () => {});
    read();
    // While it collects, the number grows under one's eyes.
    const t = working ? window.setInterval(read, 2_000) : 0;
    return () => window.clearInterval(t);
  }, [working, room]);

  const choose = async (mb: number) => {
    setRoom(mb);
    setWorking(true);
    await trim();
    await collect(true);
    setWorking(false);
  };
  const at = updatedAt();
  return (
    <div>
      <label className="label" htmlFor="offline-room">{tr`Leggi la posta anche senza server`}</label>
      {canKeep() ? (
        <>
          <select
            id="offline-room"
            className="select"
            aria-describedby="offline-hint"
            value={room}
            onChange={(e) => void choose(Number(e.target.value))}
          >
            {[...new Set([...ROOMS, room])]
              .sort((a, b) => a - b)
              .map((mb) => (
                <option key={mb} value={mb}>{tr`Al massimo ${formatSize(mb * 1024 * 1024)}`}</option>
              ))}
          </select>
          <div role="status" className="hint">
            {used &&
              tr`Occupa ${formatSize(used.messages + used.files)} su ${formatSize(room * 1024 * 1024)}: ${formatSize(used.messages)} di messaggi e ${formatSize(used.files)} di allegati.`}{' '}
            {working && !away
              ? tr`Scarico i messaggi…`
              : at > 0 && tr`Aggiornata: ${formatListDate(new Date(at).toISOString())}.`}
          </div>
          <div id="offline-hint" className="hint">
            {tr`Tiene in questo browser gli ultimi 90 giorni di posta in arrivo e inviati, e ciò che apri nelle altre cartelle con i suoi allegati. Si aggiorna ogni ora. Non è cifrata: la protegge il blocco del dispositivo. Si cancella quando esci.`}{' '}
            {tr`Quando lo spazio finisce se ne vanno le mail più vecchie e gli allegati aperti da più tempo.`}
            {savesData() && ` ${tr`Il browser sta risparmiando dati: tengo solo i messaggi che apri.`}`}
          </div>
        </>
      ) : (
        <div className="hint">{tr`Serve una connessione HTTPS e un browser che possa salvare dati.`}</div>
      )}
    </div>
  );
}
