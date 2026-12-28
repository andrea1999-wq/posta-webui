import { MapPin, Video } from 'lucide-react';
import { mappa } from '../calendar';
import { IOS } from '../ios';
import { tr } from '../language';

/** Into the online meeting, or to the place on a map. */
export function Collegamenti({ join, location }: { join: string | null; location: string }) {
  const m = mappa(location, IOS);
  if (!join && !m) return null;
  return (
    <div className="evento-vai">
      {join && <a className="btn primary" href={join} target="_blank" rel="noopener noreferrer"><Video size={16} /> {tr`Partecipa`}</a>}
      {m && <a className="btn" href={m} target="_blank" rel="noopener noreferrer"><MapPin size={16} /> {tr`Apri mappa`}</a>}
    </div>
  );
}
