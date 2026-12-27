// From the work of vinciraia99 (AGPL-3.0).
import { useQueryClient } from '@tanstack/react-query';
import { BadgeEuro, BellRing, BriefcaseBusiness, CalendarClock, Check, Eye, EyeOff, FileText, Gamepad2, Landmark, Megaphone, Package, Pencil, Plane, Plus, ReceiptText, ShieldCheck, Store, Tag, Users, X, type LucideIcon } from 'lucide-react';
import { useState } from 'react';
import type { StarCondition, StarRule, Topic, TopicsResponse } from '../../../shared/types';
import { api } from '../api';
import { conferma } from '../dialogs';
import { useTopics } from '../hooks';
import { tr } from '../language';
import { Condizioni, descrivi, VUOTA } from './StarRules';

const ICONE: Record<string, LucideIcon> = {
  work: BriefcaseBusiness, orders: Package, market: Store, bank: Landmark, bills: ReceiptText, payslip: BadgeEuro, security: ShieldCheck,
  social: Users, promo: Megaphone, travel: Plane, events: CalendarClock, paperwork: FileText, tech: BellRing, games: Gamepad2,
};
export function IconaCategoria({ id, size = 16 }: { id: string; size?: number }) {
  const I = ICONE[id] ?? Tag;
  return <I size={size} />;
}

/** In the menu: those with some mail, and those added by hand even when empty; never those hidden. */
export const visibili = (t: TopicsResponse | undefined): Topic[] => (t?.on ? t.topics.filter((x) => !x.hidden && (x.total > 0 || !x.builtin)) : []);

/** Name and rules of a category, new or already there. */
function Scheda({ t, busy, onSalva, onAnnulla }: { t?: Topic; busy: boolean; onSalva: (nome: string, regole: Omit<StarRule, 'id'>[]) => void; onAnnulla: () => void }) {
  const [nome, setNome] = useState(t?.name ?? '');
  const [regole, setRegole] = useState<Omit<StarRule, 'id'>[]>(t?.rules ?? []);
  const [righe, setRighe] = useState<StarCondition[]>([VUOTA]);
  const [all, setAll] = useState(true);
  const piene = righe.filter((c) => c.words.trim());
  const corte = piene.some((c) => c.words.trim().length < 2);
  return (
    <form
      className="regola"
      onSubmit={(e) => {
        e.preventDefault();
        // What is still being typed counts too.
        if (nome.trim() && !corte) onSalva(nome.trim(), piene.length ? [...regole, { all, conditions: piene }] : regole);
      }}
    >
      <input className="input" autoFocus value={nome} maxLength={40} placeholder={tr`Nome della categoria`} aria-label={tr`Nome della categoria`} onChange={(e) => setNome(e.target.value)} />
      {!!regole.length && (
        <ul className="domain-list">
          {regole.map((r, i) => (
            <li key={i}>
              <span title={descrivi(r)}>{descrivi(r)}</span>
              <button type="button" className="icon-btn" title={tr`Togli questa regola`} aria-label={tr`Togli questa regola`} onClick={() => setRegole(regole.filter((_, j) => j !== i))}>
                <X size={15} />
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="hint">{tr`Regola precisa, se vuoi: le mail con queste parole vanno sempre qui.`}</div>
      <Condizioni righe={righe} onRighe={setRighe} all={all} onAll={setAll} />
      <div className="regola-azioni">
        <button type="button" className="btn ghost" disabled={!piene.length || corte} onClick={() => (setRegole([...regole, { all, conditions: piene }]), setRighe([VUOTA]))}>
          <Plus size={15} /> {tr`Un’altra regola`}
        </button>
        <span className="gruppo">
          <button type="button" className="btn ghost" onClick={onAnnulla}>
            {tr`Annulla`}
          </button>
          <button className="btn primary" type="submit" disabled={busy || !nome.trim() || corte}>
            {busy ? tr`Un momento…` : tr`Salva`}
          </button>
        </span>
      </div>
    </form>
  );
}

/** Settings: categories on or off, added, renamed, with their rules, deleted. */
export function Categorie() {
  const qc = useQueryClient();
  const t = useTopics(true);
  const [apre, setApre] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [errore, setErrore] = useState('');
  const fai = async (cosa: () => Promise<TopicsResponse>) => {
    setBusy(true);
    setErrore('');
    try {
      qc.setQueryData(['folders', 'topics'], await cosa());
      setApre(null);
      void qc.invalidateQueries({ queryKey: ['messages'] });
    } catch (err) {
      setErrore((err as Error).message);
    } finally {
      setBusy(false);
    }
  };
  if (!t?.available) return null;
  return (
    <div id="categorie">
      <label className="check">
        <input type="checkbox" checked={t.on} disabled={busy} onChange={(e) => void fai(() => api.topicsOn(e.target.checked))} />
        {tr`Dividi le mail in categorie`}
      </label>
      <div className="hint">{tr`Lavoro, acquisti, banca, bollette… Le mail restano dove sono: le categorie sono un altro modo di vederle, nel menu. Il server impara dalle tue mail e dalle tue correzioni, e niente esce da lì.`}</div>
      {t.on && (
        <>
          {t.preparing && <div className="hint" role="status">{tr`Sto leggendo le mail per dividerle: fra poco compaiono anche i numeri.`}</div>}
          <ul className="domain-list categorie">
            {t.topics.map((x) => (
              <li key={x.id}>
                {apre === x.id ? (
                  <Scheda t={x} busy={busy} onAnnulla={() => setApre(null)} onSalva={(nome, regole) => void fai(() => api.changeTopic(x.id, nome, regole))} />
                ) : (
                  <>
                    <IconaCategoria id={x.id} />
                    <span className={`grow ${x.hidden ? 'muted' : ''}`}>{x.name}</span>
                    <small className="muted">{x.total}</small>
                    <button className="icon-btn" disabled={busy} title={x.hidden ? tr`Mostra nel menu` : tr`Nascondi dal menu`} aria-label={`${x.hidden ? tr`Mostra nel menu` : tr`Nascondi dal menu`}: ${x.name}`} onClick={() => void fai(() => api.topicInMenu(x.id, !!x.hidden))}>
                      {x.hidden ? <EyeOff size={15} /> : <Eye size={15} />}
                    </button>
                    <button className="icon-btn" disabled={busy} title={tr`Modifica`} aria-label={`${tr`Modifica`}: ${x.name}`} onClick={() => setApre(x.id)}>
                      <Pencil size={15} />
                    </button>
                    <button
                      className="icon-btn"
                      disabled={busy}
                      title={tr`Elimina`}
                      aria-label={`${tr`Elimina`}: ${x.name}`}
                      onClick={async () => {
                        if (await conferma(tr`Eliminare la categoria “${x.name}”?`, tr`Elimina`, { testo: tr`Le mail non si toccano: restano nelle loro cartelle.`, pericolo: true })) void fai(() => api.deleteTopic(x.id));
                      }}
                    >
                      <X size={15} />
                    </button>
                  </>
                )}
              </li>
            ))}
          </ul>
          {apre === '' && <Scheda busy={busy} onAnnulla={() => setApre(null)} onSalva={(nome, regole) => void fai(() => api.addTopic(nome, regole))} />}
          <div className="regola-azioni">
            {apre !== '' && (
              <button className="btn ghost" disabled={busy} onClick={() => setApre('')}>
                <Plus size={15} /> {tr`Aggiungi una categoria`}
              </button>
            )}
            {t.removed > 0 && (
              <button className="btn ghost" disabled={busy} onClick={() => void fai(api.topicDefaults)}>
                <Check size={15} /> {tr`Rimetti quelle di serie`}
              </button>
            )}
          </div>
          {t.suggestions.length > 0 && (
            <div className="hint proposte">
              {tr`Scrivono spesso e non sono in nessuna categoria:`}
              {t.suggestions.map((s) => (
                <button key={s.words} className="chip" disabled={busy} title={tr`Crea la categoria “${s.name}” con le mail di ${s.words}`} onClick={() => void fai(() => api.addTopic(s.name, [{ all: true, conditions: [{ in: 'from', words: s.words }] }]))}>
                  <Plus size={13} /> {s.name}
                </button>
              ))}
            </div>
          )}
        </>
      )}
      {errore && <div className="error-text" role="alert">{errore}</div>}
    </div>
  );
}

/** In "More": which category a message belongs to, for whoever wants to correct it. */
export function ScelteCategoria({ topics, attuale, onPick }: { topics: Topic[]; attuale?: string; onPick: (id: string | null, mittente: boolean) => void }) {
  const [mittente, setMittente] = useState(true);
  return (
    <>
      <label className="check">
        <input type="checkbox" checked={mittente} onChange={(e) => setMittente(e.target.checked)} />
        {tr`Anche le altre mail di questo mittente`}
      </label>
      <hr />
      {topics.map((t) => (
        <button key={t.id} role="menuitemradio" aria-checked={t.id === attuale} onClick={() => onPick(t.id, mittente)}>
          <IconaCategoria id={t.id} size={17} />
          <span className="grow">{t.name}</span>
          {t.id === attuale && <Check size={16} />}
        </button>
      ))}
      <hr />
      <button role="menuitemradio" aria-checked={!attuale} onClick={() => onPick(null, mittente)}>
        <X size={17} />
        <span className="grow">{tr`Nessuna categoria`}</span>
        {!attuale && <Check size={16} />}
      </button>
    </>
  );
}
