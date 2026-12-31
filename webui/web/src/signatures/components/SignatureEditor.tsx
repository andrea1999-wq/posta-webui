import { ArrowLeft, LayoutTemplate, Save, Share2 } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { AccountView, Signature, SignatureDesign } from '../../../../shared/types';
import { confirm } from '../../core/dialogs';
import { tr } from '../../core/language';
import { Autosalva, type SaveState } from '../../writing/autosave';
import { Toolbar } from '../../writing/components/Toolbar';
import { askLink } from '../../writing/links';
import { putSocial } from '../social';
import { useSignatureChanges } from '../useSignatures';
import { LayoutPanel } from './LayoutPanel';
import { SocialPanel } from './SocialPanel';

const PHOTOS = { start: 120, widths: [60, 90, 120, 180] };
/** Shorter than for a message: it's a setting, and one leaves it soon. */
const SAVING = { pause: 1000, limit: 10_000, retry: 10_000 };
type Panel = 'layout' | 'social';

/** One signature, or a template: it saves by itself, like the other settings. */
export function SignatureEditor({
  signature,
  all,
  accounts,
  photo,
  onBack,
}: {
  signature: Signature;
  all: Signature[];
  accounts: AccountView[];
  /** Widest picture kept. */ photo: number;
  onBack: () => void;
}) {
  const changes = useSignatureChanges();
  const editor = useRef<HTMLDivElement>(null);
  const [name, setName] = useState(signature.name);
  const [design, setDesign] = useState<SignatureDesign>(signature.design ?? {});
  const [panel, setPanel] = useState<Panel | null>(signature.html.length < 30 ? 'layout' : null);
  const [state, setState] = useState<SaveState>({ kind: 'fermo' });
  const [error, setError] = useState('');
  const [saved, setSaved] = useState(false);
  /** What to save, also while the window closes. */
  const latest = useRef<Signature>(signature);
  const [auto] = useState(
    () =>
      new Autosalva(
        async () => {
          try {
            await changes.change(latest.current);
            setError('');
          } catch (err) {
            setError((err as Error).message);
            throw err;
          }
        },
        setState,
        SAVING,
      ),
  );
  const update = (x: Partial<Signature>) => {
    latest.current = { ...latest.current, ...x };
    setSaved(false);
    auto.changed();
  };
  useEffect(() => {
    editor.current!.innerHTML = signature.html;
    return () => void auto.atOnce();
    // Only at the start: afterwards the text is in the editor.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [auto]);
  const written = () => update({ html: editor.current!.innerHTML });
  const designed = (d: SignatureDesign) => {
    setDesign(d);
    update({ html: editor.current!.innerHTML, design: d });
  };
  const replace = async (html: string, d: SignatureDesign) => {
    const root = editor.current!;
    if (
      (root.textContent!.trim() || root.querySelector('img')) &&
      !(await confirm(tr`Sostituire quello che c’è nella firma?`, tr`Sostituisci`))
    )
      return;
    root.innerHTML = html;
    designed(d);
    setPanel(null);
  };
  const keep = async () => {
    try {
      await changes.add({ ...latest.current, html: editor.current!.innerHTML, accountId: null, template: true });
      setSaved(true);
    } catch (err) {
      setError((err as Error).message);
    }
  };
  const account = accounts.find((a) => a.id === signature.accountId) ?? accounts[0];
  const toggle = (p: Panel) => setPanel((x) => (x === p ? null : p));
  const status =
    state.kind === 'salvato' ? tr`Salvata` : state.kind === 'errore' && !error ? tr`Non salvato, riprovo` : '';
  return (
    <div className="signature-editor">
      <div className="signature-head">
        <button type="button" className="icon-btn" title={tr`Torna alle firme`} onClick={onBack}>
          <ArrowLeft size={18} />
        </button>
        <input
          className="input"
          aria-label={tr`Nome`}
          maxLength={60}
          value={name}
          onChange={(e) => {
            setName(e.target.value);
            if (e.target.value.trim()) update({ name: e.target.value });
          }}
        />
        <span className="muted" role="status">
          {status}
        </span>
      </div>
      <div className="signature-tools">
        <button
          type="button"
          className={`btn ${panel === 'layout' ? 'primary' : ''}`}
          aria-expanded={panel === 'layout'}
          onClick={() => toggle('layout')}
        >
          <LayoutTemplate size={16} /> {tr`Modelli`}
        </button>
        <button
          type="button"
          className={`btn ${panel === 'social' ? 'primary' : ''}`}
          aria-expanded={panel === 'social'}
          onClick={() => toggle('social')}
        >
          <Share2 size={16} /> {tr`Icone dei social`}
        </button>
        {!signature.template && (
          <button type="button" className="btn" disabled={saved} onClick={() => void keep()}>
            <Save size={16} /> {saved ? tr`Modello salvato` : tr`Salva come modello`}
          </button>
        )}
      </div>
      {panel === 'layout' && (
        <LayoutPanel
          design={design}
          account={account}
          photo={() => editor.current?.querySelector<HTMLImageElement>('img:not(.posta-social img)')?.src ?? ''}
          widest={photo}
          templates={all.filter((s) => s.template && s.id !== signature.id)}
          onUse={(html, d) => void replace(html, d)}
          onError={setError}
        />
      )}
      {panel === 'social' && (
        <SocialPanel
          social={design.social}
          onUse={(html, social) => {
            putSocial(editor.current!, html);
            designed({ ...design, social });
            setPanel(null);
          }}
          onError={setError}
        />
      )}
      <div className="signature-paper">
        <Toolbar
          editor={editor}
          onLink={() => void askLink(editor.current, setError)}
          onError={setError}
          photos={{ ...PHOTOS, most: photo }}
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
            onInput={written}
          />
        </div>
      </div>
      {error && (
        <div role="alert" className="error-text">
          {error}
        </div>
      )}
    </div>
  );
}
