import type { AccountView } from '../../../../shared/types';
import { tr } from '../../core/language';
import { ACCOUNT_COLORS, SIMILAR_COLORS, colorDistance } from '../../core/util';

/** A mailbox's colour. Those of the other mailboxes are pointed out, not forbidden. */
export function MailboxColor({
  value,
  otherAccounts,
  onChange,
}: {
  value: string;
  otherAccounts: Pick<AccountView, 'name' | 'color'>[];
  onChange: (c: string) => void;
}) {
  const who = (c: string) =>
    otherAccounts
      .filter((a) => colorDistance(a.color, c) < SIMILAR_COLORS)
      .map((a) => a.name)
      .join(', ');
  const similar = who(value);
  return (
    <>
      <div className="swatches caselle">
        {ACCOUNT_COLORS.map((c) => {
          const used = who(c);
          const name = used ? tr`Già di ${used}` : c;
          return (
            <button
              type="button"
              key={c}
              className={`swatch ${value.toLowerCase() === c ? 'on' : ''} ${used ? 'usato' : ''}`}
              style={{ background: c }}
              onClick={() => onChange(c)}
              title={name}
              aria-label={name}
              aria-pressed={value.toLowerCase() === c}
            />
          );
        })}
        <input
          type="color"
          className={ACCOUNT_COLORS.includes(value.toLowerCase()) ? '' : 'on'}
          value={value}
          onChange={(e) => onChange(e.target.value)}
          title={tr`Un altro colore`}
          aria-label={tr`Un altro colore`}
        />
      </div>
      <div className="hint">
        {similar
          ? tr`Somiglia al colore di ${similar}. Puoi tenerlo lo stesso.`
          : tr`I colori col puntino sono già di un’altra casella.`}
      </div>
    </>
  );
}
