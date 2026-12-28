import { CloudOff } from 'lucide-react';
import { tr } from '../../core/language';
import { formatListDate } from '../../core/util';
import { useAway } from '../connection';
import { offlineOn, updatedAt } from '../settings';

/** Above the list, while what is shown is the copy. */
export function Away() {
  if (!useAway() || !offlineOn()) return null;
  return (
    <div className="banner senza-server" role="status">
      <CloudOff size={16} />
      <span className="grow">{tr`Server non raggiungibile: vedi la copia di questo dispositivo, aggiornata ${formatListDate(new Date(updatedAt()).toISOString())}.`}</span>
    </div>
  );
}
