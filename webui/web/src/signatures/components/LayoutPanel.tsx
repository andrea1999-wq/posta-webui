import { ImageUp } from 'lucide-react';
import { useRef, useState } from 'react';
import type {
  AccountView,
  Signature,
  SignatureDesign,
  SignatureDetails,
  SignatureStyle,
} from '../../../../shared/types';
import { tr } from '../../core/language';
import { FONTS, TINTS } from '../../writing/formatting';
import { lighten, readPhoto } from '../../writing/photo';
import { Colors, PICTURES } from '../../writing/components/Toolbar';
import { DETAILS, drawSignature, FIELDS, LAYOUTS, STYLE } from '../layouts';
import { SOCIAL, socialHtml } from '../social';
import { NumberField } from './NumberField';
import { Preview } from './SignatureSettings';

interface Props {
  design: SignatureDesign;
  account?: AccountView;
  /** The picture the signature has now. */
  photo: () => string;
  widest: number;
  templates: Signature[];
  onUse: (html: string, design: SignatureDesign) => void;
  onError: (t: string) => void;
}

/** One's details, a layout and its look: the signature is drawn while one chooses. */
export function LayoutPanel({ design, account, photo, widest, templates, onUse, onError }: Props) {
  const [details, setDetails] = useState<SignatureDetails>(() => ({
    ...DETAILS,
    name: account?.displayName ?? '',
    email: account?.email ?? '',
    ...design.details,
  }));
  const [style, setStyle] = useState<SignatureStyle>({ ...STYLE, ...design.style });
  const [picture, setPicture] = useState(photo);
  const [icons] = useState(() => socialHtml({ ...SOCIAL, ...design.social }));
  const picker = useRef<HTMLInputElement>(null);
  const change = (x: Partial<SignatureStyle>) => setStyle((s) => ({ ...s, ...x }));
  const draw = (layout: string) => drawSignature(details, { ...style, layout }, picture, icons);
  return (
    <div className="signature-panel">
      {templates.length > 0 && (
        <>
          <span className="label">{tr`I tuoi modelli`}</span>
          <div className="signature-layouts">
            {templates.map((t) => (
              <button key={t.id} type="button" onClick={() => onUse(t.html, t.design ?? {})}>
                <Preview html={t.html} />
                <span>{t.name}</span>
              </button>
            ))}
          </div>
        </>
      )}
      <span className="label">{tr`I tuoi dati`}</span>
      <div className="grid2">
        {FIELDS.map(([k, label]) => (
          <input
            key={k}
            className="input"
            aria-label={label}
            placeholder={k === 'greeting' ? tr`Saluto, per esempio “Cordiali saluti”` : label}
            maxLength={200}
            value={details[k]}
            onChange={(e) => setDetails({ ...details, [k]: e.target.value })}
          />
        ))}
      </div>
      <div className="signature-tools">
        <button type="button" className="btn" onClick={() => picker.current?.click()}>
          <ImageUp size={16} /> {picture ? tr`Cambia foto` : tr`Aggiungi foto`}
        </button>
        {picture && (
          <button type="button" className="btn ghost" onClick={() => setPicture('')}>{tr`Togli foto`}</button>
        )}
        {picture && (
          <NumberField
            label={tr`Larghezza della foto`}
            current={style.photo}
            from={16}
            to={600}
            onPick={(n) => change({ photo: n })}
          />
        )}
        <input
          ref={picker}
          type="file"
          accept={PICTURES}
          hidden
          onChange={(e) => {
            const f = e.target.files?.[0];
            e.target.value = '';
            if (f)
              void readPhoto(f)
                .then((src) => lighten(src, widest))
                .then(setPicture, () => onError(tr`Immagine non leggibile: ${f.name}`));
          }}
        />
      </div>
      <span className="label">{tr`Aspetto`}</span>
      <div className="signature-tools">
        <select
          className="select"
          aria-label={tr`Carattere`}
          value={style.font}
          onChange={(e) => change({ font: e.target.value })}
        >
          <option value="">{tr`Carattere normale`}</option>
          {Object.keys(FONTS).map((f) => (
            <option key={f} value={f}>
              {f}
            </option>
          ))}
        </select>
        <NumberField
          label={tr`Grandezza del testo`}
          current={style.size}
          from={8}
          to={40}
          onPick={(n) => change({ size: n })}
        />
      </div>
      <div className="signature-tools">
        <Colors list={TINTS} automatic={tr`Automatico`} onPick={(c) => change({ color: c ?? STYLE.color })} />
      </div>
      <span className="label">{tr`Scegli la disposizione`}</span>
      <div className="signature-layouts">
        {Object.entries(LAYOUTS).map(([k, l]) => (
          <button
            key={k}
            type="button"
            onClick={() => onUse(draw(k), { ...design, details, style: { ...style, layout: k } })}
          >
            <Preview html={draw(k)} />
            <span>{l.name}</span>
          </button>
        ))}
      </div>
      <div className="hint">{tr`Premine una per metterla nella firma: poi cambi tutto quello che vuoi, a mano.`}</div>
    </div>
  );
}
