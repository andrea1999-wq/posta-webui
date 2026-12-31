import type { NotificationContent, Preferences } from '../../../../shared/types';
import { tr } from '../../core/language';
import { AccountSounds } from './AccountSounds';
import { DevicePush } from './DevicePush';

/** Notifications of the mail. Those of the calendar are in CalendarSettings.tsx. */
export function Notifications({
  prefs,
  save,
  saved,
}: {
  prefs: Preferences;
  save: (p: Preferences) => Promise<void>;
  /** Changed without `save`. */ saved: (p: Preferences) => void;
}) {
  return (
    <>
      <DevicePush />
      <div>
        <label className="check">
          <input
            type="checkbox"
            checked={prefs.mailAlerts}
            onChange={(e) => void save({ ...prefs, mailAlerts: e.target.checked })}
          />
          {tr`Avvisami della posta nuova`}
        </label>
        <div className="hint">{tr`Vale su tutti i dispositivi, app comprese.`}</div>
      </div>
      {prefs.mailAlerts && (
        <>
          <label className="check">
            <input
              type="checkbox"
              checked={prefs.notifyPeopleOnly}
              onChange={(e) => void save({ ...prefs, notifyPeopleOnly: e.target.checked })}
            />
            {tr`Solo per i messaggi di persone`}
          </label>
          <div>
            <label className="label" htmlFor="notify-content">{tr`Cosa mostrano`}</label>
            <select
              id="notify-content"
              className="select"
              value={prefs.notificationContent}
              onChange={(e) => void save({ ...prefs, notificationContent: e.target.value as NotificationContent })}
            >
              <option value="preview">{tr`Mittente, oggetto e inizio del messaggio`}</option>
              <option value="full">{tr`Mittente e oggetto`}</option>
              <option value="minimal">{tr`Con privacy: solo “Nuovo messaggio” e la casella`}</option>
            </select>
            <div className="hint">{tr`Arrivano quando Posta non è aperta davanti a te.`}</div>
          </div>
          <AccountSounds sounds={prefs.accountSounds} saved={saved} />
        </>
      )}
    </>
  );
}
