import { MapPin, Video } from 'lucide-react';
import { mapLink } from '../places';
import { tr } from '../../core/language';

/** Into the online meeting, or to the place on Google Maps. */
export function Hyperlinks({ join, location }: { join: string | null; location: string }) {
  const m = mapLink(location);
  if (!join && !m) return null;
  return (
    <div className="evento-vai">
      {join && (
        <a className="btn primary" href={join} target="_blank" rel="noopener noreferrer">
          <Video size={16} /> {tr`Partecipa`}
        </a>
      )}
      {m && (
        <a className="btn" href={m} target="_blank" rel="noopener noreferrer">
          <MapPin size={16} /> {tr`Apri in Google Maps`}
        </a>
      )}
    </div>
  );
}
