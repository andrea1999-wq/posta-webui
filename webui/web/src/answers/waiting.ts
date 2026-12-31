import { useQuery } from '@tanstack/react-query';
import type { Awaited } from '../../../shared/types';
import { api } from '../core/api';
import { formatSnoozeTime } from '../list/snooze';
import { tr } from '../core/language';

export const DAYS = [1, 2, 3, 7, 14];
export const daysName = (n: number) =>
  n === 1 ? tr`Un giorno` : n === 7 ? tr`Una settimana` : n === 14 ? tr`Due settimane` : tr`${n} giorni`;
/** So many days after it leaves. */
export const answerBy = (leaves: number, days: number): string | null =>
  days ? new Date(leaves + days * 86_400_000).toISOString() : null;

export const useAwaited = (enabled = true) =>
  useQuery({ queryKey: ['awaited'], queryFn: api.awaited, enabled, staleTime: 60_000, select: (d) => d.messages });
export const waitingFor = (w: Awaited): string =>
  w.late ? tr`Nessuno ha risposto entro ${formatSnoozeTime(w.until)}` : tr`Ti avviso ${formatSnoozeTime(w.until)}`;
