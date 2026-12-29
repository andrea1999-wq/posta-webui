import type { AccountView } from '../../../../shared/types';
import { tr } from '../../core/language';
import { ACCOUNT_COLORS, COLORI_SIMILI, distanzaColori } from '../../core/util';

/** A mailbox's colour. Those of the other mailboxes are pointed out, not forbidden. */
export function ColoreCasella({ value, altre, onChange }: { value: string; altre: Pick<AccountView, 'name' | 'color'>[]; onChange: (c: string) => void }) {
  const chi = (c: string) => altre.filter((a) => distanzaColori(a.color, c) < COLORI_SIMILI).map((a) => a.name).join(', ');
  const simili = chi(value);
  return (
    <>
      <div className="swatches caselle">
        {ACCOUNT_COLORS.map((c) => {
          const usato = chi(c);
          const nome = usato ? tr`Già di ${usato}` : c;
          return <button type="button" key={c} className={`swatch ${value.toLowerCase() === c ? 'on' : ''} ${usato ? 'usato' : ''}`} style={{ background: c }} onClick={() => onChange(c)} title={nome} aria-label={nome} aria-pressed={value.toLowerCase() === c} />;
        })}
        <input type="color" className={ACCOUNT_COLORS.includes(value.toLowerCase()) ? '' : 'on'} value={value} onChange={(e) => onChange(e.target.value)} title={tr`Un altro colore`} aria-label={tr`Un altro colore`} />
      </div>
      <div className="hint">{simili ? tr`Somiglia al colore di ${simili}. Puoi tenerlo lo stesso.` : tr`I colori col puntino sono già di un’altra casella.`}</div>
    </>
  );
}
