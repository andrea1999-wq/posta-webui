import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Plus, X } from 'lucide-react';
import { useState } from 'react';
import type { StarCondition, StarRule } from '../../../../shared/types';
import { api } from '../../core/api';
import { tr } from '../../core/language';

const DOVE: [StarCondition['in'], string][] = [
  ['any', tr`Oggetto o testo`],
  ['subject', tr`Oggetto`],
  ['text', tr`Testo`],
  ['from', tr`Mittente`],
];
export const VUOTA: StarCondition = { in: 'any', words: '' };
const MAX = 10;

/** A rule in one line: "Subject: invoice and Sender: @example.com". */
export const descrivi = (r: Pick<StarRule, 'all' | 'conditions'>): string =>
  r.conditions.map((c) => `${DOVE.find(([d]) => d === c.in)![1]}: “${c.words}”`).join(r.all ? tr` e ` : tr` oppure `);

/** The words of a rule and where to look for them. */
export function Condizioni({ righe, onRighe, all, onAll }: { righe: StarCondition[]; onRighe: (r: StarCondition[]) => void; all: boolean; onAll: (all: boolean) => void }) {
  const cambia = (i: number, c: Partial<StarCondition>) => onRighe(righe.map((r, j) => (j === i ? { ...r, ...c } : r)));
  return (
    <>
      {righe.map((c, i) => (
        <div className="regola-riga" key={i}>
          <select className="select" value={c.in} aria-label={tr`Dove cercare`} onChange={(e) => cambia(i, { in: e.target.value as StarCondition['in'] })}>
            {DOVE.map(([d, nome]) => (
              <option key={d} value={d}>
                {nome}
              </option>
            ))}
          </select>
          <input className="input" value={c.words} maxLength={100} aria-label={tr`Parola o frase`} placeholder={c.in === 'from' ? '@example.com' : tr`Parola o frase`} onChange={(e) => cambia(i, { words: e.target.value })} />
          {righe.length > 1 && (
            <button type="button" className="icon-btn" title={tr`Togli questa parola`} aria-label={tr`Togli questa parola`} onClick={() => onRighe(righe.filter((_, j) => j !== i))}>
              <X size={15} />
            </button>
          )}
        </div>
      ))}
      {righe.length > 1 && (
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
  const [righe, setRighe] = useState<StarCondition[]>([VUOTA]);
  const [all, setAll] = useState(true);
  const [existing, setExisting] = useState(false);
  const [busy, setBusy] = useState(false);
  const [esito, setEsito] = useState<{ testo: string; errore?: boolean } | null>(null);
  const piene = righe.filter((c) => c.words.trim());

  const fai = async (cosa: () => Promise<void>) => {
    setBusy(true);
    setEsito(null);
    try {
      await cosa();
    } catch (err) {
      setEsito({ testo: (err as Error).message, errore: true });
    } finally {
      setBusy(false);
    }
  };
  const aggiungi = () =>
    fai(async () => {
      const r = await api.addStarRule({ all, conditions: piene, existing });
      qc.setQueryData(['starRules'], r.rules);
      setRighe([VUOTA]);
      const fatto = r.starred ? tr`Regola salvata. Mail contrassegnate adesso: ${r.starred}.` : tr`Regola salvata: vale per le mail che arrivano da ora.`;
      setEsito({ testo: r.unreachable.length ? `${fatto} ${tr`Queste caselle non hanno risposto: ${r.unreachable.join(', ')}.`}` : fatto });
      for (const queryKey of [['messages'], ['message'], ['folders']]) void qc.invalidateQueries({ queryKey });
    });

  return (
    <div id="regole-stelle">
      <label className="label">{tr`Contrassegna da sola le mail con queste parole`}</label>
      {!!q.data?.length && (
        <ul className="domain-list">
          {q.data.map((r) => (
            <li key={r.id}>
              <span title={descrivi(r)}>{descrivi(r)}</span>
              <button className="icon-btn" disabled={busy} title={tr`Togli questa regola`} aria-label={tr`Togli questa regola`} onClick={() => void fai(async () => void qc.setQueryData(['starRules'], await api.removeStarRule(r.id)))}>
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
          if (piene.length) void aggiungi();
        }}
      >
        <Condizioni righe={righe} onRighe={setRighe} all={all} onAll={setAll} />
        <label className="check">
          <input type="checkbox" checked={existing} onChange={(e) => setExisting(e.target.checked)} />
          {tr`Vale anche per le ultime 500 mail di ogni casella`}
        </label>
        <div className="regola-azioni">
          <button type="button" className="btn ghost" disabled={righe.length >= MAX} onClick={() => setRighe([...righe, VUOTA])}>
            <Plus size={15} /> {tr`Un’altra parola`}
          </button>
          <button className="btn primary" type="submit" disabled={busy || piene.some((c) => c.words.trim().length < 2) || !piene.length}>
            {busy ? tr`Un momento…` : tr`Salva la regola`}
          </button>
        </div>
      </form>
      <div className="hint">{tr`Basta l’inizio della parola: “fattur” trova fattura e fatture. Maiuscole e accenti non contano. Se togli la stella a mano, la regola non la rimette.`}</div>
      {(esito || q.error) && <div className={esito && !esito.errore ? 'hint' : 'error-text'} role="status">{esito?.testo ?? (q.error as Error).message}</div>}
    </div>
  );
}
