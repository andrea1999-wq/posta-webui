import { ArrowDown, ArrowUp, X } from 'lucide-react';
import { useState } from 'react';
import type { SocialLink, SocialSet } from '../../../../shared/types';
import { tr } from '../../core/language';
import { Colors, PICTURES } from '../../writing/components/Toolbar';
import { TINTS } from '../../writing/formatting';
import { lighten, readPhoto } from '../../writing/photo';
import { NETWORKS } from '../networks';
import { linkOf, networkName, SOCIAL, socialHtml } from '../social';
import { NumberField } from './NumberField';
import { Preview } from './SignatureSettings';

/** Widest picture kept for an icon of one's own. */
const OWN_ICON = 192;

/** Which icons, where they lead, in what order and with what look. */
export function SocialPanel({
  social,
  onUse,
  onError,
}: {
  social?: SocialSet;
  onUse: (html: string, social: SocialSet) => void;
  onError: (t: string) => void;
}) {
  const [set, setSet] = useState<SocialSet>({ ...SOCIAL, ...social });
  const changeSet = (x: Partial<SocialSet>) => setSet((s) => ({ ...s, ...x }));
  const links = (l: SocialLink[]) => changeSet({ links: l });
  const change = (n: number, x: Partial<SocialLink>) => links(set.links.map((l, i) => (i === n ? { ...l, ...x } : l)));
  const move = (n: number, by: number) => {
    const l = [...set.links];
    l.splice(n + by, 0, ...l.splice(n, 1));
    links(l);
  };
  const html = socialHtml(set);
  const shapes: [SocialSet['shape'], string][] = [
    ['circle', tr`Tonde`],
    ['square', tr`Quadrate`],
    ['plain', tr`Solo il simbolo`],
  ];
  return (
    <div className="signature-panel">
      {set.links.map((l, n) => (
        <div key={n} className="social-link">
          <b>{networkName(l.kind)}</b>
          <input
            className="input"
            aria-label={tr`Indirizzo di ${networkName(l.kind)}`}
            aria-invalid={!!l.to.trim() && !linkOf(l)}
            placeholder={
              l.kind === 'phone' || l.kind === 'whatsapp'
                ? tr`Numero con il prefisso, per esempio +39`
                : NETWORKS[l.kind] && !NETWORKS[l.kind]!.line
                  ? tr`Nome utente o indirizzo`
                  : tr`Indirizzo§web`
            }
            value={l.to}
            onChange={(e) => change(n, { to: e.target.value })}
          />
          <input
            className="input"
            aria-label={tr`Nome che si legge`}
            placeholder={tr`Nome che si legge`}
            maxLength={60}
            value={l.title ?? ''}
            onChange={(e) => change(n, { title: e.target.value })}
          />
          {l.kind === 'own' && (
            <label className="btn">
              {l.icon ? tr`Cambia icona` : tr`Scegli icona`}
              <input
                type="file"
                accept={PICTURES}
                className="sr-only"
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  e.target.value = '';
                  if (f)
                    void readPhoto(f)
                      .then((src) => lighten(src, OWN_ICON))
                      .then(
                        (icon) => change(n, { icon }),
                        () => onError(tr`Immagine non leggibile: ${f.name}`),
                      );
                }}
              />
            </label>
          )}
          <span className="social-order">
            <button
              type="button"
              className="icon-btn"
              title={tr`Sposta prima`}
              disabled={n === 0}
              onClick={() => move(n, -1)}
            >
              <ArrowUp size={15} />
            </button>
            <button
              type="button"
              className="icon-btn"
              title={tr`Sposta dopo`}
              disabled={n === set.links.length - 1}
              onClick={() => move(n, 1)}
            >
              <ArrowDown size={15} />
            </button>
            <button
              type="button"
              className="icon-btn"
              title={tr`Togli`}
              onClick={() => links(set.links.filter((_, i) => i !== n))}
            >
              <X size={15} />
            </button>
          </span>
        </div>
      ))}
      <select
        className="select"
        aria-label={tr`Aggiungi un’icona`}
        value=""
        onChange={(e) => links([...set.links, { kind: e.target.value, to: '' }])}
      >
        <option value="" disabled>{tr`Aggiungi un’icona`}</option>
        {[...Object.keys(NETWORKS), 'own'].map((k) => (
          <option key={k} value={k}>
            {networkName(k)}
          </option>
        ))}
      </select>
      <span className="label">{tr`Aspetto`}</span>
      <div className="signature-tools">
        <select
          className="select"
          aria-label={tr`Forma delle icone`}
          value={set.shape}
          onChange={(e) => changeSet({ shape: e.target.value as SocialSet['shape'] })}
        >
          {shapes.map(([v, t]) => (
            <option key={v} value={v}>
              {t}
            </option>
          ))}
        </select>
        <NumberField
          label={tr`Grandezza`}
          current={set.size}
          from={12}
          to={96}
          onPick={(size) => changeSet({ size })}
        />
        <NumberField label={tr`Distanza`} current={set.gap} from={0} to={60} onPick={(gap) => changeSet({ gap })} />
      </div>
      <div className="signature-tools">
        <Colors list={TINTS} automatic={tr`Di ognuno il suo`} onPick={(c) => changeSet({ color: c ?? '' })} />
      </div>
      {html && <Preview html={html} />}
      <button type="button" className="btn primary" onClick={() => onUse(html, set)}>{tr`Metti nella firma`}</button>
    </div>
  );
}
