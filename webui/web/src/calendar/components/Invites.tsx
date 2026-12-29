import { useQueries, useQueryClient } from '@tanstack/react-query';
import type { AttachmentView, MessageRef } from '../../../../shared/types';
import { scrivibili } from '../calendar';
import { destinazione, isIcs } from '../invites';
import { api } from '../../core/api';
import { useCalendars, useMe } from '../../core/hooks';
import { tr } from '../../core/language';
import { refKey } from '../../core/util';
import { downloadFile } from '../../reading/download';
import { InviteCard } from './InviteCard';

/** Of a message: beyond this many files they are only downloaded. */
const MAX_FILE = 5;

/** The appointments attached to a message, ready to go in the calendar. The same one attached twice shows once. */
export function Invites({ msgRef, list }: { msgRef: MessageRef; list: AttachmentView[] }) {
  const qc = useQueryClient();
  const file = list.filter(isIcs).slice(0, MAX_FILE);
  const me = useMe().data;
  const calendari = scrivibili(useCalendars(file.length > 0).data);
  const chiave = (x: AttachmentView, saved: boolean) => ['invite', refKey(msgRef), x.part ?? x.index, saved];
  const chiedi = (saved: boolean) => file.map((x) => ({ queryKey: chiave(x, saved), queryFn: () => api.invite(msgRef, x, saved), staleTime: saved ? 60_000 : Infinity, retry: false, enabled: !saved || calendari.length > 0 }));
  const letti = useQueries({ queries: chiedi(false) });
  const cercati = useQueries({ queries: chiedi(true) });
  const visti = new Set<string>();
  return (
    <>
      {file.map((x, i) => {
        const invito = cercati[i]?.data ?? letti[i]?.data;
        if (!invito) return null;
        const uguale = invito.events.map((e) => `${e.uid} ${e.start}`).join('\n');
        if (visti.has(uguale)) return null;
        visti.add(uguale);
        return (
          <InviteCard
            key={x.index}
            invito={invito}
            cerca={cercati[i]?.isFetching ?? false}
            calendari={calendari}
            scelta={destinazione(me?.preferences, calendari)}
            onAccetta={async (id) => {
              const r = await api.acceptInvite(msgRef, x, id);
              void qc.invalidateQueries({ queryKey: ['events'] });
              void qc.invalidateQueries({ queryKey: ['invite'], predicate: (q) => q.queryKey.at(-1) === true });
              return r;
            }}
            onRisposta={async (r, id) => {
              const esito = await api.answerInvite(msgRef, x, r, id);
              void qc.invalidateQueries({ queryKey: ['events'] });
              void qc.invalidateQueries({ queryKey: ['invite'] });
              return esito;
            }}
            onApp={() => scaricato(api.attachmentUrl(msgRef, x), x.filename)}
            onRicorda={(inviteTarget) => {
              const ora = qc.getQueryData<typeof me>(['me']);
              if (!ora) return;
              const preferences = { ...ora.preferences, inviteTarget };
              qc.setQueryData(['me'], { ...ora, preferences });
              api.savePreferences(preferences).catch(() => qc.invalidateQueries({ queryKey: ['me'] }));
            }}
          />
        );
      })}
    </>
  );
}

async function scaricato(url: string, nome: string) {
  let errore: string | null = null;
  await downloadFile(url, nome.toLowerCase().endsWith('.ics') ? nome : `${nome}.ics`, (s) => (errore = s.status === 'error' ? s.message : null));
  if (errore) throw new Error(errore);
}
