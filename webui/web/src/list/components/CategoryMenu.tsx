import { Check } from 'lucide-react';
import type { Address, Category } from '../../../../shared/types';
import { CATEGORIES, CATEGORY_LABEL } from '../smart';
import { displayName } from '../../core/util';
import { tr } from '../../core/language';

/** The groups a sender's mail can end up in. */
export function CategoryChoices({
  sender,
  current,
  onPick,
}: {
  sender: Address;
  current: Category | undefined;
  onPick: (c: Category | null) => void;
}) {
  return (
    <>
      <div className="menu-label">{tr`Metti ${displayName(sender)} in`}</div>
      {CATEGORIES.map((c) => (
        <button key={c} onClick={() => onPick(c)}>
          <span className={`cat-dot ${c}`} />
          <span className="grow">{CATEGORY_LABEL[c]}</span>
          {current === c && <Check size={15} />}
        </button>
      ))}
      <button onClick={() => onPick(null)}>
        <span className="cat-dot" />
        <span className="grow">{tr`Decidi da solo`}</span>
      </button>
    </>
  );
}
