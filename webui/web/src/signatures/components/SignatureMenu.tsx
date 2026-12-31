import { Signature as Icon } from 'lucide-react';
import { pick } from '../../core/dialogs';
import { useMe } from '../../core/hooks';
import { tr } from '../../core/language';
import { blockOf, usable, USE } from '../choose';
import { useSignatures } from '../useSignatures';

/** While writing: another signature, or none. `onPick` gets the block to put under the text. */
export function SignatureMenu({ accountId, onPick }: { accountId: string; onPick: (block: string) => void }) {
  const mine = usable(useSignatures(true).data ?? [], accountId);
  const line = (useMe().data?.preferences.signatureUse ?? USE).line;
  if (!mine.length) return null;
  const choose = async () => {
    const id = await pick(tr`Quale firma?`, [
      ...mine.map((s) => ({ value: s.id, text: s.name })),
      { value: '', text: tr`Nessuna firma` },
    ]);
    if (id !== null) onPick(blockOf(mine.find((s) => s.id === id) ?? null, line));
  };
  return (
    <button type="button" className="icon-btn" title={tr`Firma`} onClick={() => void choose()}>
      <Icon size={17} />
    </button>
  );
}
