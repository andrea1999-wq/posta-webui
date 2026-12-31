import { useState } from 'react';

/** A number typed by hand, taken when one leaves the field and kept within its limits. */
export function NumberField({
  label,
  current,
  from,
  to,
  onPick,
}: {
  label: string;
  current: number;
  from: number;
  to: number;
  onPick: (n: number) => void;
}) {
  const [typed, setTyped] = useState<string | null>(null);
  const commit = () => {
    const n = Math.round(Number(typed));
    if (typed?.trim() && Number.isFinite(n)) onPick(Math.min(to, Math.max(from, n)));
    setTyped(null);
  };
  return (
    <label className="signature-number">
      <span>{label}</span>
      <input
        className="input"
        inputMode="numeric"
        value={typed ?? current}
        onFocus={(e) => e.target.select()}
        onChange={(e) => setTyped(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => e.key === 'Enter' && commit()}
      />
    </label>
  );
}
