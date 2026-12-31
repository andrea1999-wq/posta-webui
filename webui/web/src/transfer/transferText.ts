import type { SettingsImported, Transfer } from '../../../shared/types';
import { num, tr } from '../core/language';

/** How it went, or how it is going, in one sentence. */
export function transferText(t: Transfer): string {
  const count = [
    t.kind === 'export' ? tr`Esportati: ${num(t.done)}` : tr`Importati: ${num(t.done)}`,
    t.kind === 'import' && t.skipped > 0 && tr`già presenti: ${num(t.skipped)}`,
    t.failed > 0 && tr`non riusciti: ${num(t.failed)}`,
  ]
    .filter(Boolean)
    .join(', ');
  if (t.state === 'failed')
    return [t.error ?? tr`Non riuscito`, t.done + t.skipped > 0 && count].filter(Boolean).join(' ');
  if (t.state === 'cancelled')
    return `${t.kind === 'export' ? tr`Esportazione fermata.` : tr`Importazione fermata.`} ${count}`;
  return count;
}
/** What came in from a settings file, and which mailboxes it named that aren't here. */
export function imported(r: SettingsImported): string[] {
  const whole = [r.preferences && tr`preferenze`, r.away && tr`risposta automatica`].filter(Boolean);
  const counted = (
    [
      [r.signatures, tr`firme`],
      [r.replies, tr`risposte pronte`],
      [r.rules, tr`regole`],
      [r.topics, tr`categorie`],
      [r.senders, tr`scelte sui mittenti`],
      [r.office, tr`voci decise per tutti`],
    ] as const
  )
    .filter(([n]) => n > 0)
    .map(([n, name]) => `${name} ${num(n)}`);
  const parts = [...whole, ...counted];
  return [
    parts.length ? tr`Riprese: ${parts.join(', ')}.` : tr`Non c’era niente di nuovo da aggiungere.`,
    r.missing.length
      ? tr`Qui non ci sono le caselle ${r.missing.join(', ')}: collegale e riprendi il file, così firme e scelte tornano al loro posto.`
      : '',
  ].filter(Boolean);
}
