import { ArrowLeft, Eye, LayoutTemplate, Save } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { OfficePeople, OfficeSignature, OfficeSignatureInput, SignatureDetails } from '../../../../shared/types';
import { api } from '../../core/api';
import { confirm } from '../../core/dialogs';
import { tr } from '../../core/language';
import { Toolbar } from '../../writing/components/Toolbar';
import { askLink } from '../../writing/links';
import { addresses, mark, OFFICE_FIELDS, useOfficeChanges } from '../office';
import { useFields } from '../useFields';
import { LayoutPanel } from './LayoutPanel';
import { Preview } from './SignatureSettings';

/** Widest picture kept. */
const PHOTO = 800;
const called = (k: string) => mark(OFFICE_FIELDS.find(([x]) => x === k)![2]);

/** One for everybody. It's saved with the button: half a change would leave under other people's messages. */
export function OfficeEditor({
  signature,
  people,
  onBack,
}: {
  signature: OfficeSignature | OfficeSignatureInput;
  people: OfficePeople;
  onBack: () => void;
}) {
  const changes = useOfficeChanges();
  const editor = useRef<HTMLDivElement>(null);
  const [s, setS] = useState(signature);
  const [senders, setSenders] = useState(signature.senders.join(', '));
  const [except, setExcept] = useState(signature.except.join(', '));
  const [layouts, setLayouts] = useState(signature.html.length < 30);
  const [who, setWho] = useState(Object.keys(people)[0] ?? '');
  const [shown, setShown] = useState('');
  const [dirty, setDirty] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => {
    editor.current!.innerHTML = signature.html;
    // Only at the start: afterwards the text is in the editor.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const set = (x: Partial<OfficeSignatureInput>) => {
    setS((o) => ({ ...o, ...x }));
    setDirty(true);
  };
  const put = useFields(editor, () => setDirty(true));
  const run = async (what: () => Promise<unknown>) => {
    setBusy(true);
    setError('');
    try {
      await what();
      return true;
    } catch (err) {
      setError((err as Error).message);
      return false;
    } finally {
      setBusy(false);
    }
  };
  const save = async () => {
    const edited = { ...s, html: editor.current!.innerHTML, senders: addresses(senders), except: addresses(except) };
    if (await run(() => ('id' in edited ? changes.change(edited) : changes.add(edited)))) onBack();
  };
  const back = async () => {
    if (!dirty || (await confirm(tr`Uscire senza salvare?`, tr`Esci`, { danger: true }))) onBack();
  };
  const details: SignatureDetails = {
    greeting: '',
    name: called('name'),
    role: called('role'),
    company: called('company'),
    phone: called('phone'),
    email: mark('email'),
    site: called('website'),
    address: called('address'),
  };
  const pick = <K extends 'place' | 'towards' | 'kind'>(
    k: K,
    label: string,
    options: [OfficeSignatureInput[K], string][],
  ) => (
    <div>
      <label className="label" htmlFor={`office-${k}`}>
        {label}
      </label>
      <select
        id={`office-${k}`}
        className="select"
        value={s[k]}
        onChange={(e) => set({ [k]: e.target.value } as unknown as Partial<OfficeSignatureInput>)}
      >
        {options.map(([v, t]) => (
          <option key={v} value={v}>
            {t}
          </option>
        ))}
      </select>
    </div>
  );
  return (
    <div className="signature-editor">
      <div className="signature-head">
        <button type="button" className="icon-btn" title={tr`Torna alle firme`} onClick={() => void back()}>
          <ArrowLeft size={18} />
        </button>
        <input
          className="input"
          aria-label={tr`Nome`}
          placeholder={tr`Nome, per esempio “Azienda” o “Fiera di maggio”`}
          maxLength={60}
          value={s.name}
          onChange={(e) => set({ name: e.target.value })}
        />
        <button type="button" className="btn primary" disabled={busy} onClick={() => void save()}>
          <Save size={16} /> {tr`Salva`}
        </button>
      </div>
      {error && (
        <div role="alert" className="error-text">
          {error}
        </div>
      )}
      <label className="check">
        <input type="checkbox" checked={s.on} onChange={(e) => set({ on: e.target.checked })} /> {tr`Attiva`}
      </label>
      <div>
        <label className="label" htmlFor="office-senders">{tr`Per chi scrive da`}</label>
        <input
          id="office-senders"
          className="input"
          placeholder="@example.com, anna@example.com"
          value={senders}
          onChange={(e) => {
            setSenders(e.target.value);
            setDirty(true);
          }}
        />
        <div className="hint">{tr`Un dominio o singoli indirizzi. Le altre caselle collegate al server, anche private, non vengono toccate.`}</div>
      </div>
      <div>
        <label className="label" htmlFor="office-except">{tr`Tranne`}</label>
        <input
          id="office-except"
          className="input"
          placeholder="info@example.com"
          value={except}
          onChange={(e) => {
            setExcept(e.target.value);
            setDirty(true);
          }}
        />
      </div>
      <div className="grid2">
        {pick('place', tr`Dove`, [
          ['instead', tr`Al posto di quella personale`],
          ['below', tr`Sotto quella personale (avvisi, campagne)`],
        ])}
        {pick('towards', tr`Verso`, [
          ['all', tr`Tutti`],
          ['inside', tr`Solo i colleghi, stesso dominio`],
          ['outside', tr`Solo l’esterno`],
        ])}
        {pick('kind', tr`In quali messaggi`, [
          ['all', tr`In tutti`],
          ['fresh', tr`Solo in quelli nuovi`],
          ['reply', tr`Solo in risposte e inoltri`],
        ])}
        <div>
          <span className="label">{tr`Periodo, se serve`}</span>
          <div className="signature-tools">
            <input
              type="date"
              className="input"
              aria-label={tr`Primo giorno`}
              value={s.from ?? ''}
              onChange={(e) => set({ from: e.target.value || null })}
            />
            <input
              type="date"
              className="input"
              aria-label={tr`Ultimo giorno`}
              value={s.until ?? ''}
              onChange={(e) => set({ until: e.target.value || null })}
            />
          </div>
        </div>
      </div>
      <div>
        <label className="check">
          <input type="checkbox" checked={s.clicks} onChange={(e) => set({ clicks: e.target.checked })} />{' '}
          {tr`Conta i clic sui link`}
        </label>
        <div className="hint">{tr`I link passano dal tuo server, che somma quante volte vengono seguiti. Non tiene chi è stato, né da quale messaggio.`}</div>
      </div>
      <div className="signature-tools">
        <button
          type="button"
          className={`btn ${layouts ? 'primary' : ''}`}
          aria-expanded={layouts}
          onClick={() => setLayouts(!layouts)}
        >
          <LayoutTemplate size={16} /> {tr`Modelli`}
        </button>
      </div>
      {layouts && (
        <LayoutPanel
          design={{ ...s.design, details: { ...details, ...s.design?.details } }}
          photo={() => editor.current?.querySelector<HTMLImageElement>('img:not(.posta-social img)')?.src ?? ''}
          widest={PHOTO}
          templates={[]}
          onUse={(html, design) => {
            editor.current!.innerHTML = html;
            set({ design });
            setLayouts(false);
          }}
          onError={setError}
        />
      )}
      <div>
        <span className="label">{tr`Metti un dato di chi scrive`}</span>
        <div className="signature-tools">
          {[...OFFICE_FIELDS.map(([, label, name]) => [label, name] as const), [tr`Email`, 'email'] as const].map(
            ([label, name]) => (
              <button
                key={name}
                type="button"
                className="btn office-field"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => put(mark(name))}
              >
                {label}
              </button>
            ),
          )}
        </div>
        <div className="hint">{tr`Si scrivono fra doppie graffe e il server ci mette i dati della persona. Una riga con soli dati mancanti sparisce.`}</div>
      </div>
      <div className="signature-paper">
        <Toolbar
          editor={editor}
          onLink={() => void askLink(editor.current, setError)}
          onError={setError}
          photos={{ start: 160, widths: [90, 160, 320, 480], most: PHOTO }}
        />
        <div className="editor">
          {/* From the server, which cleaned it. */}
          <div
            ref={editor}
            className="editor-content"
            role="textbox"
            aria-multiline="true"
            aria-label={tr`Testo della firma`}
            contentEditable
            suppressContentEditableWarning
            onInput={() => setDirty(true)}
          />
        </div>
      </div>
      <div>
        <label className="label" htmlFor="office-who">{tr`Guarda come viene per`}</label>
        <div className="signature-tools">
          <input
            id="office-who"
            className="input"
            list="office-people"
            placeholder="anna@example.com"
            value={who}
            onChange={(e) => setWho(e.target.value)}
          />
          <datalist id="office-people">
            {Object.keys(people).map((p) => (
              <option key={p} value={p} />
            ))}
          </datalist>
          <button
            type="button"
            className="btn"
            disabled={busy || !who.trim()}
            onClick={() =>
              void run(async () => setShown((await api.previewOffice(editor.current!.innerHTML, who)).html))
            }
          >
            <Eye size={16} /> {tr`Anteprima`}
          </button>
        </div>
        {shown && (
          <div className="signature-panel">
            <Preview html={shown} />
          </div>
        )}
      </div>
    </div>
  );
}
