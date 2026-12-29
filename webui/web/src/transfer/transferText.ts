import type { Transfer } from '../../../shared/types';
import { num, tr } from '../core/language';

/** How it went, or how it is going, in one sentence. */
export function transferText(t: Transfer): string {
  const count = [
    t.kind === 'export' ? tr`Esportati: ${num(t.done)}` : tr`Importati: ${num(t.done)}`,
    t.kind === 'import' && t.skipped > 0 && tr`già presenti: ${num(t.skipped)}`,
    t.failed > 0 && tr`non riusciti: ${num(t.failed)}`,
  ].filter(Boolean).join(', ');
  if (t.state === 'failed') return [t.error ?? tr`Non riuscito`, t.done + t.skipped > 0 && count].filter(Boolean).join(' ');
  if (t.state === 'cancelled') return `${t.kind === 'export' ? tr`Esportazione fermata.` : tr`Importazione fermata.`} ${count}`;
  return count;
}
