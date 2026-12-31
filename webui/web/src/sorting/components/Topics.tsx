import { useQueryClient } from '@tanstack/react-query';
import {
  BadgeEuro,
  BellRing,
  BriefcaseBusiness,
  CalendarClock,
  Check,
  Eye,
  EyeOff,
  FileText,
  Gamepad2,
  Landmark,
  Megaphone,
  Package,
  Pencil,
  Plane,
  Plus,
  ReceiptText,
  ShieldCheck,
  Store,
  Tag,
  Users,
  X,
  type LucideIcon,
} from 'lucide-react';
import { useState } from 'react';
import type { StarCondition, StarRule, Topic, TopicsResponse } from '../../../../shared/types';
import { api } from '../../core/api';
import { confirm } from '../../core/dialogs';
import { useTopics } from '../../core/hooks';
import { tr } from '../../core/language';
import { Conditions, describeRule, EMPTY } from './StarRules';

const ICONS: Record<string, LucideIcon> = {
  work: BriefcaseBusiness,
  orders: Package,
  market: Store,
  bank: Landmark,
  bills: ReceiptText,
  payslip: BadgeEuro,
  security: ShieldCheck,
  social: Users,
  promo: Megaphone,
  travel: Plane,
  events: CalendarClock,
  paperwork: FileText,
  tech: BellRing,
  games: Gamepad2,
};
export function CategoryIcon({ id, size = 16 }: { id: string; size?: number }) {
  const I = ICONS[id] ?? Tag;
  return <I size={size} />;
}

/** In the menu: those with some mail, and those added by hand even when empty; never those hidden. */
export const visible = (t: TopicsResponse | undefined): Topic[] =>
  t?.on ? t.topics.filter((x) => !x.hidden && (x.total > 0 || !x.builtin)) : [];

/** Name and rules of a category, new or already there. */
function TopicCard({
  t,
  busy,
  onSave,
  onCancel,
}: {
  t?: Topic;
  busy: boolean;
  onSave: (name: string, rules: Omit<StarRule, 'id'>[]) => void;
  onCancel: () => void;
}) {
  const [name, setName] = useState(t?.name ?? '');
  const [rules, setRules] = useState<Omit<StarRule, 'id'>[]>(t?.rules ?? []);
  const [rows, setRows] = useState<StarCondition[]>([EMPTY]);
  const [all, setAll] = useState(true);
  const filled = rows.filter((c) => c.words.trim());
  const tooShort = filled.some((c) => c.words.trim().length < 2);
  return (
    <form
      className="regola"
      onSubmit={(e) => {
        e.preventDefault();
        // What is still being typed counts too.
        if (name.trim() && !tooShort)
          onSave(name.trim(), filled.length ? [...rules, { all, conditions: filled }] : rules);
      }}
    >
      <input
        className="input"
        autoFocus
        value={name}
        maxLength={40}
        placeholder={tr`Nome della categoria`}
        aria-label={tr`Nome della categoria`}
        onChange={(e) => setName(e.target.value)}
      />
      {!!rules.length && (
        <ul className="domain-list">
          {rules.map((r, i) => (
            <li key={i}>
              <span title={describeRule(r)}>{describeRule(r)}</span>
              <button
                type="button"
                className="icon-btn"
                title={tr`Togli questa regola`}
                aria-label={tr`Togli questa regola`}
                onClick={() => setRules(rules.filter((_, j) => j !== i))}
              >
                <X size={15} />
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="hint">{tr`Regola precisa, se vuoi: le mail con queste parole vanno sempre qui.`}</div>
      <Conditions rows={rows} onRows={setRows} all={all} onAll={setAll} />
      <div className="regola-azioni">
        <button
          type="button"
          className="btn ghost"
          disabled={!filled.length || tooShort}
          onClick={() => (setRules([...rules, { all, conditions: filled }]), setRows([EMPTY]))}
        >
          <Plus size={15} /> {tr`Un’altra regola`}
        </button>
        <span className="gruppo">
          <button type="button" className="btn ghost" onClick={onCancel}>
            {tr`Annulla`}
          </button>
          <button className="btn primary" type="submit" disabled={busy || !name.trim() || tooShort}>
            {busy ? tr`Un momento…` : tr`Salva`}
          </button>
        </span>
      </div>
    </form>
  );
}

/** Settings: categories on or off, added, renamed, with their rules, deleted. */
export function Categories() {
  const qc = useQueryClient();
  const t = useTopics(true);
  const [opens, setOpens] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const perform = async (what: () => Promise<TopicsResponse>) => {
    setBusy(true);
    setError('');
    try {
      qc.setQueryData(['folders', 'topics'], await what());
      setOpens(null);
      void qc.invalidateQueries({ queryKey: ['messages'] });
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setBusy(false);
    }
  };
  if (!t?.available) return null;
  return (
    <div id="categorie">
      <label className="check">
        <input
          type="checkbox"
          checked={t.on}
          disabled={busy}
          onChange={(e) => void perform(() => api.topicsOn(e.target.checked))}
        />
        {tr`Dividi le mail in categorie`}
      </label>
      <div className="hint">{tr`Lavoro, acquisti, banca, bollette… Le mail restano dove sono: le categorie sono un altro modo di vederle, nel menu. Il server impara dalle tue mail e dalle tue correzioni, e niente esce da lì.`}</div>
      {t.on && (
        <>
          {t.preparing && (
            <div
              className="hint"
              role="status"
            >{tr`Sto leggendo le mail per dividerle: fra poco compaiono anche i numeri.`}</div>
          )}
          <ul className="domain-list categorie">
            {t.topics.map((x) => (
              <li key={x.id}>
                {opens === x.id ? (
                  <TopicCard
                    t={x}
                    busy={busy}
                    onCancel={() => setOpens(null)}
                    onSave={(name, rules) => void perform(() => api.changeTopic(x.id, name, rules))}
                  />
                ) : (
                  <>
                    <CategoryIcon id={x.id} />
                    <span className={`grow ${x.hidden ? 'muted' : ''}`}>{x.name}</span>
                    <small className="muted">{x.total}</small>
                    <button
                      className="icon-btn"
                      disabled={busy}
                      title={x.hidden ? tr`Mostra nel menu` : tr`Nascondi dal menu`}
                      aria-label={`${x.hidden ? tr`Mostra nel menu` : tr`Nascondi dal menu`}: ${x.name}`}
                      onClick={() => void perform(() => api.topicInMenu(x.id, !!x.hidden))}
                    >
                      {x.hidden ? <EyeOff size={15} /> : <Eye size={15} />}
                    </button>
                    <button
                      className="icon-btn"
                      disabled={busy}
                      title={tr`Modifica`}
                      aria-label={`${tr`Modifica`}: ${x.name}`}
                      onClick={() => setOpens(x.id)}
                    >
                      <Pencil size={15} />
                    </button>
                    <button
                      className="icon-btn"
                      disabled={busy}
                      title={tr`Elimina`}
                      aria-label={`${tr`Elimina`}: ${x.name}`}
                      onClick={async () => {
                        if (
                          await confirm(tr`Eliminare la categoria “${x.name}”?`, tr`Elimina`, {
                            text: tr`Le mail non si toccano: restano nelle loro cartelle.`,
                            danger: true,
                          })
                        )
                          void perform(() => api.deleteTopic(x.id));
                      }}
                    >
                      <X size={15} />
                    </button>
                  </>
                )}
              </li>
            ))}
          </ul>
          {opens === '' && (
            <TopicCard
              busy={busy}
              onCancel={() => setOpens(null)}
              onSave={(name, rules) => void perform(() => api.addTopic(name, rules))}
            />
          )}
          <div className="regola-azioni">
            {opens !== '' && (
              <button className="btn ghost" disabled={busy} onClick={() => setOpens('')}>
                <Plus size={15} /> {tr`Aggiungi una categoria`}
              </button>
            )}
            {t.removed > 0 && (
              <button className="btn ghost" disabled={busy} onClick={() => void perform(api.topicDefaults)}>
                <Check size={15} /> {tr`Rimetti quelle di serie`}
              </button>
            )}
          </div>
          {t.suggestions.length > 0 && (
            <div className="hint proposte">
              {tr`Scrivono spesso e non sono in nessuna categoria:`}
              {t.suggestions.map((s) => (
                <button
                  key={s.words}
                  className="chip"
                  disabled={busy}
                  title={tr`Crea la categoria “${s.name}” con le mail di ${s.words}`}
                  onClick={() =>
                    void perform(() =>
                      api.addTopic(s.name, [{ all: true, conditions: [{ in: 'from', words: s.words }] }]),
                    )
                  }
                >
                  <Plus size={13} /> {s.name}
                </button>
              ))}
            </div>
          )}
        </>
      )}
      {error && (
        <div className="error-text" role="alert">
          {error}
        </div>
      )}
    </div>
  );
}

/** In "More": which category a message belongs to, for whoever wants to correct it. */
export function TopicChoices({
  topics,
  current,
  onPick,
}: {
  topics: Topic[];
  current?: string;
  onPick: (id: string | null, sender: boolean) => void;
}) {
  const [sender, setSender] = useState(true);
  return (
    <>
      <label className="check">
        <input type="checkbox" checked={sender} onChange={(e) => setSender(e.target.checked)} />
        {tr`Anche le altre mail di questo mittente`}
      </label>
      <hr />
      {topics.map((t) => (
        <button key={t.id} role="menuitemradio" aria-checked={t.id === current} onClick={() => onPick(t.id, sender)}>
          <CategoryIcon id={t.id} size={17} />
          <span className="grow">{t.name}</span>
          {t.id === current && <Check size={16} />}
        </button>
      ))}
      <hr />
      <button role="menuitemradio" aria-checked={!current} onClick={() => onPick(null, sender)}>
        <X size={17} />
        <span className="grow">{tr`Nessuna categoria`}</span>
        {!current && <Check size={16} />}
      </button>
    </>
  );
}
