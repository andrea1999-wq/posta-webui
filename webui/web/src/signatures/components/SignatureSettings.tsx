import { Building2, Copy, CornerUpRight, Pencil, Plus, Trash2 } from 'lucide-react';
import { useState } from 'react';
import type { AccountView, Preferences, Signature } from '../../../../shared/types';
import { confirm, pick } from '../../core/dialogs';
import { useAccounts } from '../../core/hooks';
import { tr } from '../../core/language';
import { signatureFor } from '../choose';
import { useSignatureChanges, useSignatures } from '../useSignatures';
import { OfficeSettings } from './OfficeSettings';
import { SignatureEditor } from './SignatureEditor';
import { WhereUsed } from './WhereUsed';

/** The section of the settings: the signatures, the templates, and which goes where. */
export function SignatureSettings({
  prefs,
  save,
  manager,
}: {
  prefs: Preferences;
  save: (p: Preferences) => Promise<void>;
  /** Manages the server: decides those for everybody too. */ manager: boolean;
}) {
  const accounts = useAccounts(true).data ?? [];
  const list = useSignatures(true);
  const changes = useSignatureChanges();
  const [open, setOpen] = useState<string | null>(null);
  const [error, setError] = useState('');
  const [office, setOffice] = useState(false);
  const all = list.data;
  const use = prefs.signatureUse;
  if (list.error) return <div className="error-text">{list.error.message}</div>;
  if (!all || !use) return <div className="hint">{tr`Carico le firme…`}</div>;
  if (office) return <OfficeSettings onBack={() => setOffice(false)} />;
  const editing = all.find((s) => s.id === open);
  if (editing)
    return (
      <SignatureEditor
        key={editing.id}
        signature={editing}
        all={all}
        accounts={accounts}
        photo={use.photo}
        onBack={() => setOpen(null)}
      />
    );

  const run = async (what: () => Promise<unknown>) => {
    setError('');
    try {
      await what();
    } catch (err) {
      setError((err as Error).message);
    }
  };
  const where = (title: string) =>
    pick(title, [
      { value: '', text: tr`Tutte le caselle` },
      ...accounts.map((a) => ({ value: a.id, text: a.name, note: a.email })),
    ]);
  const add = (template: boolean) =>
    run(async () => {
      const made = await changes.add({
        name: template ? tr`Nuovo modello` : tr`Nuova firma`,
        html: '<div><br></div>',
        accountId: null,
        template,
        design: null,
      });
      // The first one is meant to be used.
      if (!template && !signatureFor(all, use, '', 'fresh'))
        await save({
          ...prefs,
          signatureUse: { ...use, boxes: { ...use.boxes, '': { reply: null, ...use.boxes[''], fresh: made.id } } },
        });
      setOpen(made.id);
    });
  const row = (s: Signature) => (
    <Row
      key={s.id}
      s={s}
      note={
        s.template
          ? ''
          : [
              s.accountId
                ? tr`Solo per ${accounts.find((a) => a.id === s.accountId)?.name ?? ''}`
                : tr`Per tutte le caselle`,
              usedBy(s, all, prefs, accounts),
            ]
              .filter(Boolean)
              .join(' · ')
      }
      onOpen={() => setOpen(s.id)}
      onCopy={() =>
        run(async () => {
          const to = s.template ? '' : await where(tr`In quale casella copiarla?`);
          if (to !== null)
            await changes.add({
              ...s,
              name: s.accountId === (to || null) ? tr`${s.name} (copia)`.slice(0, 60) : s.name,
              accountId: to || null,
            });
        })
      }
      onMove={
        s.template || !accounts.length
          ? undefined
          : () =>
              run(async () => {
                const to = await where(tr`In quale casella spostarla?`);
                if (to !== null) await changes.change({ ...s, accountId: to || null });
              })
      }
      onRemove={() =>
        run(async () => {
          if (await confirm(tr`Eliminare “${s.name}”?`, tr`Elimina`, { danger: true })) await changes.remove(s.id);
        })
      }
    />
  );
  const signatures = all.filter((s) => !s.template);
  const templates = all.filter((s) => s.template);
  return (
    <>
      {manager && (
        <div className="notice">
          <Building2 size={17} />
          <span className="grow">{tr`Firme per tutti: le decidi tu, e il server le mette in ogni messaggio che parte.`}</span>
          <button type="button" className="btn" onClick={() => setOffice(true)}>{tr`Gestisci`}</button>
        </div>
      )}
      <div>
        <span className="label">{tr`Le tue firme`}</span>
        {signatures.length > 0 ? (
          <ul className="signature-list">{signatures.map(row)}</ul>
        ) : (
          <div className="hint">{tr`Nessuna firma`}</div>
        )}
        <button type="button" className="btn primary" onClick={() => void add(false)}>
          <Plus size={16} /> {tr`Nuova firma`}
        </button>
        {error && (
          <div role="alert" className="error-text">
            {error}
          </div>
        )}
      </div>
      <WhereUsed prefs={prefs} use={use} all={all} accounts={accounts} save={save} />
      <div>
        <span className="label">{tr`I tuoi modelli`}</span>
        {templates.length > 0 && <ul className="signature-list">{templates.map(row)}</ul>}
        <button type="button" className="btn" onClick={() => void add(true)}>
          <Plus size={16} /> {tr`Nuovo modello`}
        </button>
        <div className="hint">{tr`Un modello è un punto di partenza: lo trovi, insieme a quelli già pronti, quando modifichi una firma. Anche una firma si può salvare come modello.`}</div>
      </div>
    </>
  );
}

/** "In uso: Lavoro, Casa". */
function usedBy(s: Signature, all: Signature[], { signatureUse }: Preferences, accounts: AccountView[]): string {
  const names = accounts
    .filter((a) => (['fresh', 'reply'] as const).some((k) => signatureFor(all, signatureUse!, a.id, k)?.id === s.id))
    .map((a) => a.name);
  if (!names.length) return tr`non usata`;
  return names.length === accounts.length && names.length > 1 ? tr`in uso ovunque` : tr`in uso in ${names.join(', ')}`;
}

function Row({
  s,
  note,
  onOpen,
  onCopy,
  onMove,
  onRemove,
}: {
  s: Signature;
  note: string;
  onOpen: () => void;
  onCopy: () => void;
  onMove?: () => void;
  onRemove: () => void;
}) {
  return (
    <li>
      <div className="signature-head">
        <span className="grow">
          <b>{s.name}</b>
          {note && <span className="sub">{note}</span>}
        </span>
        <button type="button" className="icon-btn" title={tr`Modifica`} onClick={onOpen}>
          <Pencil size={16} />
        </button>
        <button type="button" className="icon-btn" title={tr`Copia`} onClick={onCopy}>
          <Copy size={16} />
        </button>
        {onMove && (
          <button type="button" className="icon-btn" title={tr`Sposta`} onClick={onMove}>
            <CornerUpRight size={16} />
          </button>
        )}
        <button type="button" className="icon-btn" title={tr`Elimina`} onClick={onRemove}>
          <Trash2 size={16} />
        </button>
      </div>
      <Preview html={s.html} />
    </li>
  );
}
/** `html`: cleaned by the server, or made here from escaped texts. */
export function Preview({ html }: { html: string }) {
  return <div className="signature-preview" inert dangerouslySetInnerHTML={{ __html: html }} />;
}
