import { useQuery } from '@tanstack/react-query';
import { Building2 } from 'lucide-react';
import { api } from '../../core/api';
import { tr } from '../../core/language';

/** While writing: what whoever manages the server has decided will be under the message. */
export function OfficeNote({ accountId }: { accountId: string }) {
  const { data } = useQuery({
    queryKey: ['office-mine', accountId],
    queryFn: () => api.officeMine(accountId),
    enabled: !!accountId,
    staleTime: 5 * 60_000,
  });
  if (!data || !(data.instead.length || data.below.length)) return null;
  const names = [...data.instead.slice(0, 1), ...data.below].join(', ');
  return (
    <div className="office-note">
      <Building2 size={14} />
      <span>
        {data.instead.length
          ? tr`Alla partenza la tua firma lascia il posto a quella decisa da chi gestisce: ${names}`
          : tr`Alla partenza sotto la tua firma si aggiunge: ${names}`}
      </span>
    </div>
  );
}
