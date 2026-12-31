import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import type { Transfer } from '../../../../shared/types';
import { api } from '../../core/api';
import { useAccounts, useFolders } from '../../core/hooks';
import { tr } from '../../core/language';
import { folderName } from '../../list/components/Sidebar';
import { ExportForm } from './ExportForm';
import { ImportForm } from './ImportForm';
import { SettingsFile } from './SettingsFile';
import { TransferStatus } from './TransferStatus';

/** Takes the mail of a mailbox away in a file, and puts it back. */
export function TransferSettings() {
  const accounts = useAccounts(true).data ?? [];
  const folders = useFolders(true).data ?? [];
  const qc = useQueryClient();
  const [chosen, setChosen] = useState('');
  // An export asked for just now: until the server knows of it, keep looking.
  const [expected, setExpected] = useState<{ id: string; until: number } | null>(null);
  const list = useQuery({
    queryKey: ['transfers'],
    queryFn: api.transfers,
    refetchInterval: ({ state: { data } }) =>
      data?.some((t) => t.state === 'running') ||
      (expected && Date.now() < expected.until && !data?.some((t) => t.id === expected.id))
        ? 1000
        : false,
  });
  const reload = () => void qc.invalidateQueries({ queryKey: ['transfers'] });
  const account = accounts.find((c) => c.id === chosen) ?? accounts[0];
  if (!account)
    return (
      <>
        <div className="hint">{tr`Collega prima una casella.`}</div>
        <SettingsFile />
      </>
    );
  const own = folders.find((x) => x.accountId === account.id)?.folders ?? [];
  const options = own
    .filter((f) => f.selectable)
    .map((f) => (
      <option key={f.path} value={f.path}>
        {f.specialUse ? folderName(f, own) : f.path}
      </option>
    ));
  const last = (kind: Transfer['kind']) => list.data?.find((t) => t.kind === kind);
  const status = (t?: Transfer) =>
    t && (
      <TransferStatus
        t={t}
        account={t.accountId === account.id ? undefined : accounts.find((c) => c.id === t.accountId)?.name}
        onChange={reload}
      />
    );
  return (
    <>
      {accounts.length > 1 && (
        <div>
          <label className="label" htmlFor="transfer-account">{tr`Casella`}</label>
          <select
            id="transfer-account"
            className="select"
            value={account.id}
            onChange={(e) => setChosen(e.target.value)}
          >
            {accounts.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name} – {c.email}
              </option>
            ))}
          </select>
        </div>
      )}
      <ExportForm
        key={`e${account.id}`}
        accountId={account.id}
        folders={options}
        running={last('export')?.state === 'running'}
        status={status(last('export'))}
        onStart={(id) => {
          setExpected({ id, until: Date.now() + 60_000 });
          window.setTimeout(reload, 400);
        }}
      />
      <ImportForm
        key={`i${account.id}`}
        accountId={account.id}
        folders={options}
        running={last('import')?.state === 'running'}
        status={status(last('import'))}
        onStart={reload}
      />
      <SettingsFile />
    </>
  );
}
