import { Check, Tags } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { Address, Category } from '../../../shared/types';
import { CATEGORIES, CATEGORY_LABEL } from '../smart';
import { displayName } from '../util';
import { tr } from '../lingua';

/** Corregge il gruppo in cui finisce la posta di un mittente. */
export function CategoryMenu({ sender, current, onPick }: { sender: Address; current: Category | undefined; onPick: (c: Category | null) => void }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('mousedown', close);
    return () => document.removeEventListener('mousedown', close);
  }, [open]);
  const pick = (c: Category | null) => {
    setOpen(false);
    onPick(c);
  };
  return (
    <div className="menu-wrap" ref={ref}>
      <button className="icon-btn" title={tr`Gruppo del mittente`} onClick={() => setOpen((o) => !o)}>
        <Tags size={17} />
      </button>
      {open && (
        <div className="menu">
          <div className="menu-label">{tr`Metti ${displayName(sender)} in`}</div>
          {CATEGORIES.map((c) => (
            <button key={c} onClick={() => pick(c)}>
              <span className={`cat-dot ${c}`} />
              <span className="grow">{CATEGORY_LABEL[c]}</span>
              {current === c && <Check size={15} />}
            </button>
          ))}
          <button onClick={() => pick(null)}>
            <span className="cat-dot" />
            <span className="grow">{tr`Decidi da solo`}</span>
          </button>
        </div>
      )}
    </div>
  );
}
