import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Plus, X } from 'lucide-react';
import { useState } from 'react';
import type { StarCondition, StarRule } from '../../../../shared/types';
import { api } from '../../core/api';
import { tr } from '../../core/language';

const WHERE: [StarCondition['in'], string][] = [
  ['any', tr`Oggetto o testo`],
  ['subject', tr`Oggetto`],
  ['text', tr`Testo`],
  ['from', tr`Mittente`],
];
export const EMPTY: StarCondition = { in: 'any', words: '' };
const MAX = 10;

/** A rule in one line: "Subject: invoice and Sender: @example.com". */
export const describeRule = (r: Pick<StarRule, 'all' | 'conditions'>): string =>
  r.conditions.map((c) => `${WHERE.find(([d]) => d === c.in)![1]}: “${c.words}”`).join(r.all ? tr` e ` : tr` oppure `);

/** The words of a rule and where to look for them. */
export function Conditions({
  rows,
  onRows,
  all,
  onAll,
}: {
  rows: StarCondition[];
  onRows: (r: StarCondition[]) => void;
  all: boolean;
  onAll: (all: boolean) => void;
}) {
  const change = (i: number, c: Partial<StarCondition>) => onRows(rows.map((r, j) => (j === i ? { ...r, ...c } : r)));
  return (
    <>
      {rows.map((c, i) => (
        <div className="regola-riga" key={i}>
          <select
            className="select"
            value={c.in}
            aria-label={tr`Dove cercare`}
            onChange={(e) => change(i, { in: e.target.value as StarCondition['in'] })}
          >
            {WHERE.map(([d, name]) => (
              <option key={d} value={d}>
                {name}
              </option>
            ))}
          </select>
          <input
            className="input"
            value={c.words}
            maxLength={100}
            aria-label={tr`Parola o frase`}
            placeholder={c.in === 'from' ? '@example.com' : tr`Parola o frase`}
            onChange={(e) => change(i, { words: e.target.value })}
          />
          {rows.length > 1 && (
            <button
              type="button"
              className="icon-btn"
              title={tr`Togli questa parola`}
              aria-label={tr`Togli questa parola`}
              onClick={() => onRows(rows.filter((_, j) => j !== i))}
            >
              <X size={15} />
            </button>
          )}
        </div>
      ))}
      {rows.length > 1 && (
        <div className="segmented">
          <button type="button" className={all ? 'on' : ''} aria-pressed={all} onClick={() => onAll(true)}>
            {tr`Ci sono tutte`}
          </button>
          <button type="button" className={all ? '' : 'on'} aria-pressed={!all} onClick={() => onAll(false)}>
            {tr`Ne basta una`}
          </button>
        </div>
      )}
    </>
  );
}

/** Words that star a message by themselves when it arrives. */
export function StarRules() {
  const qc = useQueryClient();
  const q = useQuery({ queryKey: ['starRules'], queryFn: api.starRules });
  const [rows, setRows] = useState<StarCondition[]>([EMPTY]);
  const [all, setAll] = useState(true);
  const [existing, setExisting] = useState(false);
  const [busy, setBusy] = useState(false);
  const [outcome, setOutcome] = useState<{ text: string; error?: boolean } | null>(null);
  const filled = rows.filter((c) => c.words.trim());

  const perform = async (what: () => Promise<void>) => {
    setBusy(true);
    setOutcome(null);
    try {
      await what();
    } catch (err) {
      setOutcome({ text: (err as Error).message, error: true });
    } finally {
      setBusy(false);
    }
  };
  const add = () =>
    perform(async () => {
      const r = await api.addStarRule({ all, conditions: filled, existing });
      qc.setQueryData(['starRules'], r.rules);
      setRows([EMPTY]);
      const done = r.starred
        ? tr`Regola salvata. Mail contrassegnate adesso: ${r.starred}.`
        : tr`Regola salvata: vale per le mail che arrivano da ora.`;
      setOutcome({
        text: r.unreachable.length
          ? `${done} ${tr`Queste caselle non hanno risposto: ${r.unreachable.join(', ')}.`}`
          : done,
      });
      for (const queryKey of [['messages'], ['message'], ['folders']]) void qc.invalidateQueries({ queryKey });
    });

  return (
    <div id="regole-stelle">
      <label className="label">{tr`Contrassegna da sola le mail con queste parole`}</label>
      {!!q.data?.length && (
        <ul className="domain-list">
          {q.data.map((r) => (
            <li key={r.id}>
              <span title={describeRule(r)}>{describeRule(r)}</span>
              <button
                className="icon-btn"
                disabled={busy}
                title={tr`Togli questa regola`}
                aria-label={tr`Togli questa regola`}
                onClick={() =>
                  void perform(async () => void qc.setQueryData(['starRules'], await api.removeStarRule(r.id)))
                }
              >
                <X size={15} />
              </button>
            </li>
          ))}
        </ul>
      )}
      <form
        className="regola"
        onSubmit={(e) => {
          e.preventDefault();
          if (filled.length) void add();
        }}
      >
        <Conditions rows={rows} onRows={setRows} all={all} onAll={setAll} />
        <label className="check">
          <input type="checkbox" checked={existing} onChange={(e) => setExisting(e.target.checked)} />
          {tr`Vale anche per le ultime 500 mail di ogni casella`}
        </label>
        <div className="regola-azioni">
          <button
            type="button"
            className="btn ghost"
            disabled={rows.length >= MAX}
            onClick={() => setRows([...rows, EMPTY])}
          >
            <Plus size={15} /> {tr`Un’altra parola`}
          </button>
          <button
            className="btn primary"
            type="submit"
            disabled={busy || filled.some((c) => c.words.trim().length < 2) || !filled.length}
          >
            {busy ? tr`Un momento…` : tr`Salva la regola`}
          </button>
        </div>
      </form>
      <div className="hint">{tr`Basta l’inizio della parola: “fattur” trova fattura e fatture. Maiuscole e accenti non contano. Se togli la stella a mano, la regola non la rimette.`}</div>
      {(outcome || q.error) && (
        <div className={outcome && !outcome.error ? 'hint' : 'error-text'} role="status">
          {outcome?.text ?? (q.error as Error).message}
        </div>
      )}
    </div>
  );
}
