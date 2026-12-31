import { MessageSquareText, Pencil, Plus, TreePalm, Trash2, Users } from 'lucide-react';
import { useState } from 'react';
import type { ReadyReply } from '../../../../shared/types';
import { confirm } from '../../core/dialogs';
import { tr } from '../../core/language';
import { Preview } from '../../signatures/components/SignatureSettings';
import { NEW_REPLY, useReplies, useReplyChanges, useSharedReplies } from '../replies';
import { AwaySettings } from './AwaySettings';
import { ReplyEditor } from './ReplyEditor';

type Page = 'own' | 'shared' | 'away';
/** The section of the settings: ready-made replies, and the automatic one while away. */
export function ReplySettings({
  manager,
}: {
  /** Manages the server: writes those for everybody too. */ manager: boolean;
}) {
  const [page, setPage] = useState<Page>('own');
  const pages: [Page, string, typeof Users][] = [
    ['own', tr`Risposte pronte`, MessageSquareText],
    ...(manager ? [['shared', tr`Per tutti`, Users] as [Page, string, typeof Users]] : []),
    ['away', tr`Quando sei via`, TreePalm],
  ];
  return (
    <>
      <div className="segmented wide" role="group" aria-label={tr`Risposte§pronte`}>
        {pages.map(([k, name, Icon]) => (
          <button
            key={k}
            type="button"
            className={page === k ? 'on' : ''}
            aria-pressed={page === k}
            onClick={() => setPage(k)}
          >
            <Icon size={15} /> {name}
          </button>
        ))}
      </div>
      {page === 'own' && <Own />}
      {page === 'shared' && <Shared />}
      {page === 'away' && <AwaySettings manager={manager} />}
    </>
  );
}
function Own() {
  const { data, error } = useReplies();
  if (error) return <div className="error-text">{error.message}</div>;
  if (!data) return <div className="hint">{tr`Carico…`}</div>;
  return (
    <>
      <List
        replies={data.own}
        shared={false}
        hint={tr`Testi che scrivi spesso: si mettono nel messaggio con un tocco, con il nome del destinatario e i tuoi dati già al loro posto.`}
      />
      {data.shared.length > 0 && (
        <div>
          <span className="label">{tr`Condivise da chi gestisce il server`}</span>
          <ul className="signature-list">
            {data.shared.map((r) => (
              <li key={r.id}>
                <div className="signature-head">
                  <span className="grow">
                    <b>{r.name}</b>
                  </span>
                </div>
                <Preview html={r.html} />
              </li>
            ))}
          </ul>
        </div>
      )}
    </>
  );
}
function Shared() {
  const { data, error } = useSharedReplies();
  if (error) return <div className="error-text">{error.message}</div>;
  if (!data) return <div className="hint">{tr`Carico…`}</div>;
  return (
    <List
      replies={data.replies}
      shared
      hint={tr`Le trovano tutti fra le loro risposte pronte, sul sito e nelle app. Le cambi solo tu.`}
    />
  );
}
function List({ replies, shared, hint }: { replies: ReadyReply[]; shared: boolean; hint: string }) {
  const changes = useReplyChanges(shared);
  const [open, setOpen] = useState<string | null>(null);
  const [error, setError] = useState('');
  const editing = open === 'new' ? NEW_REPLY : replies.find((r) => r.id === open);
  if (editing) return <ReplyEditor key={open} reply={editing} shared={shared} onBack={() => setOpen(null)} />;
  const remove = async (r: ReadyReply) => {
    if (await confirm(tr`Eliminare “${r.name}”?`, tr`Elimina`, { danger: true }))
      await changes.remove(r.id).catch((err: Error) => setError(err.message));
  };
  return (
    <div>
      <div className="hint">{hint}</div>
      {replies.length > 0 && (
        <ul className="signature-list">
          {replies.map((r) => (
            <li key={r.id}>
              <div className="signature-head">
                <span className="grow">
                  <b>{r.name}</b>
                  {shared && <span className="sub">{r.senders?.length ? r.senders.join(', ') : tr`Per tutti`}</span>}
                </span>
                <button type="button" className="icon-btn" title={tr`Modifica`} onClick={() => setOpen(r.id)}>
                  <Pencil size={16} />
                </button>
                <button type="button" className="icon-btn" title={tr`Elimina`} onClick={() => void remove(r)}>
                  <Trash2 size={16} />
                </button>
              </div>
              <Preview html={r.html} />
            </li>
          ))}
        </ul>
      )}
      <button type="button" className="btn primary" onClick={() => setOpen('new')}>
        <Plus size={16} /> {tr`Nuova risposta pronta`}
      </button>
      {error && (
        <div role="alert" className="error-text">
          {error}
        </div>
      )}
    </div>
  );
}
