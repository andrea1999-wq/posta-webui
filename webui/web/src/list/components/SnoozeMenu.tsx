import { AlarmClock } from 'lucide-react';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { defaultCustomTime, formatSnoozeTime, fromLocalInput, snoozePresets, toLocalInput } from '../snooze';
import { tr } from '../../core/language';

interface Props {
  disabled?: boolean;
  iconSize: number;
  /** Opens the menu whenever this number changes (keyboard shortcut). */
  openSignal?: number;
  onSnooze: (until: Date) => void;
  /** Different texts and look when the menu is used to schedule a send. */
  title?: string;
  heading?: string;
  confirmLabel?: string;
  icon?: ReactNode;
  buttonClass?: string;
  /** Opens upwards. */
  up?: boolean;
}

/** Choosing a moment: quick suggestions plus date and time. */
export function SnoozeMenu({
  disabled,
  iconSize,
  openSignal,
  onSnooze,
  title = tr`Posticipa (b)`,
  heading = tr`Posticipa a`,
  confirmLabel = tr`Posticipa`,
  icon,
  buttonClass = 'icon-btn',
  up,
}: Props) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const first = useRef(openSignal);

  const show = () => {
    setOpen(true);
  };
  useEffect(() => {
    if (openSignal !== first.current && !disabled) show();
  }, [openSignal, disabled]);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node)) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.stopPropagation();
      setOpen(false);
    };
    document.addEventListener('mousedown', close);
    document.addEventListener('keydown', esc, true);
    return () => {
      document.removeEventListener('mousedown', close);
      document.removeEventListener('keydown', esc, true);
    };
  }, [open]);

  const pick = (d: Date) => {
    setOpen(false);
    onSnooze(d);
  };

  return (
    <div className="menu-wrap" ref={ref}>
      <button
        type="button"
        className={buttonClass}
        title={title}
        aria-label={title}
        disabled={disabled}
        onClick={() => (open ? setOpen(false) : show())}
      >
        {icon ?? <AlarmClock size={iconSize} />}
      </button>
      {open && (
        <div className={`menu snooze-menu ${up ? 'up' : ''}`}>
          <SnoozeChoices heading={heading} confirmLabel={confirmLabel} onPick={pick} />
        </div>
      )}
    </div>
  );
}

/** The moments to choose from, for any menu. */
export function SnoozeChoices({
  heading,
  confirmLabel,
  onPick,
}: {
  heading: string;
  confirmLabel: string;
  onPick: (d: Date) => void;
}) {
  const [now] = useState(() => new Date());
  const [custom, setCustom] = useState(() => toLocalInput(defaultCustomTime(now)));
  const customDate = fromLocalInput(custom);
  const customOk = !!customDate && customDate.getTime() > Date.now();
  return (
    <>
      <div className="menu-label">{heading}</div>
      {snoozePresets(now).map((p) => (
        <button type="button" key={p.id} onClick={() => onPick(p.until)}>
          <span className="grow">{p.label}</span>
          <span className="muted">{formatSnoozeTime(p.until, now)}</span>
        </button>
      ))}
      <form
        className="snooze-custom"
        onSubmit={(e) => {
          e.preventDefault();
          if (customOk) onPick(customDate);
        }}
      >
        <div className="menu-label">{tr`Scegli data e ora`}</div>
        <input
          className="input"
          type="datetime-local"
          value={custom}
          min={toLocalInput(now)}
          onChange={(e) => setCustom(e.target.value)}
          aria-label={tr`Data e ora`}
        />
        <button type="submit" className="btn primary" disabled={!customOk}>
          {confirmLabel}
        </button>
      </form>
    </>
  );
}
