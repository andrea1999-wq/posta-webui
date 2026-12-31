import { useEffect, useState } from 'react';
import { api } from '../../core/api';
import { appAndroid } from '../../core/devices';
import { tr, trn } from '../../core/language';
import {
  currentEnvironment,
  currentSubscription,
  disablePush,
  enablePush,
  pushAvailability,
  type PushAvailability,
} from '../../core/push';

/** Web Push on this device: one switch for mail and calendar, each with its own choices below. */
export function DevicePush({
  calendar,
}: {
  /** Said in the calendar's section: what the apps don't do yet. */ calendar?: boolean;
}) {
  const [availability, setAvailability] = useState<PushAvailability>(() => pushAvailability(currentEnvironment()));
  const [enabled, setEnabled] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [info, setInfo] = useState<string | null>(null);

  useEffect(() => {
    if (availability !== 'available') return setEnabled(false);
    void currentSubscription()
      .then((sub) => setEnabled(!!sub && Notification.permission === 'granted'))
      .catch(() => setEnabled(false));
  }, [availability]);

  const run = async (fn: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    setInfo(null);
    try {
      await fn();
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setBusy(false);
      setAvailability(pushAvailability(currentEnvironment()));
    }
  };
  const toggle = (on: boolean) =>
    run(async () => {
      if (on) await enablePush();
      else await disablePush();
      setEnabled(on);
    });
  const test = () =>
    run(async () => {
      const { delivered } = await api.testPush();
      setInfo(
        delivered > 1
          ? tr`Inviata a ${delivered} dispositivi.`
          : delivered
            ? tr`Inviata a un dispositivo.`
            : tr`Nessun dispositivo ha accettato la notifica.`,
      );
    });
  const testButton = <button className="btn" disabled={busy} onClick={() => void test()}>{tr`Prova`}</button>;

  return (
    <div>
      <label className="label">{tr`Su questo dispositivo`}</label>
      {availability === 'app' &&
        (calendar ? (
          <div className="hint">{tr`L'app non mostra ancora i promemoria del calendario: per ora arrivano a Posta aperta nel browser.`}</div>
        ) : (
          <div className="notify-row">
            <span className="hint grow">
              {tr`Gli avvisi li mostra l'app, collegata direttamente al tuo server.`}{' '}
              {appAndroid(navigator.userAgent)
                ? trn`Si accendono e spengono dalle ${(<a href="posta-app:impostazioni">{tr`impostazioni dell'app`}</a>)}.`
                : tr`Si accendono e spengono dalla sua icona vicino all'orologio.`}
            </span>
            {testButton}
          </div>
        ))}
      {availability === 'needs-install' && (
        <div className="hint">{tr`Su iPhone e iPad le notifiche funzionano solo con Posta nella schermata Home: tocca Condividi, “Aggiungi alla schermata Home”, poi aprila da lì.`}</div>
      )}
      {availability === 'denied' && (
        <div className="hint">{tr`Le notifiche sono bloccate per questo sito: permettile nelle impostazioni del browser e riapri questa finestra.`}</div>
      )}
      {availability === 'unsupported' && (
        <div className="hint">
          {window.isSecureContext
            ? tr`Questo browser non supporta le notifiche.`
            : tr`Per le notifiche serve una connessione HTTPS.`}
        </div>
      )}
      {availability === 'available' && (
        <>
          <div className="notify-row">
            <label className="check">
              <input
                type="checkbox"
                checked={!!enabled}
                disabled={busy || enabled === null}
                onChange={(e) => void toggle(e.target.checked)}
              />
              {tr`Ricevi le notifiche di Posta`}
            </label>
            {enabled && testButton}
          </div>
          <div className="hint">
            {tr`Vale per posta e calendario: di che cosa avvisarti lo scegli per ognuno.`}{' '}
            {tr`Passano dal servizio di Google, Mozilla o Apple, cifrate: le legge solo il tuo dispositivo.`}
          </div>
        </>
      )}
      {info && <div className="hint">{info}</div>}
      {error && <div className="error-text">{error}</div>}
    </div>
  );
}
