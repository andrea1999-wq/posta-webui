import { useQuery, useQueryClient } from '@tanstack/react-query';
import type { Away, AwayStatus, OfficeAway } from '../../../shared/types';
import { api } from '../core/api';
import { LOCALE, tr } from '../core/language';

export const HOME_AGAIN: Away = { on: false, from: null, until: null, subject: '', text: '', accounts: [] };
const KEY = ['away'];
const OFFICE = ['office-away'];
export const useAway = (enabled = true) =>
  useQuery({ queryKey: KEY, queryFn: api.away, enabled, staleTime: 5 * 60_000 });
export const useOfficeAway = () => useQuery({ queryKey: OFFICE, queryFn: api.officeAway, select: (d) => d.away });
export function useAwayChanges() {
  const qc = useQueryClient();
  return {
    mine: async (a: Away) => qc.setQueryData<AwayStatus>(KEY, await api.saveAway(a)),
    office: async (l: OfficeAway[]) => {
      qc.setQueryData(OFFICE, await api.saveOfficeAway(l));
      await qc.invalidateQueries({ queryKey: KEY });
    },
  };
}
const day = (d: string) => new Date(`${d}T12:00`).toLocaleDateString(LOCALE);
/** When it holds, in a few words. */
export const period = (a: Away): string =>
  a.from && a.until
    ? tr`dal ${day(a.from)} al ${day(a.until)}`
    : a.from
      ? tr`dal ${day(a.from)}`
      : a.until
        ? tr`fino al ${day(a.until)}`
        : tr`finché non la spegni`;
