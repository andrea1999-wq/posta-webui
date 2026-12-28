import { keepPreviousData, useQuery, useQueryClient } from '@tanstack/react-query';
import { ArrowLeft, Clock, Search, User, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { api } from '../api';
import type { AccountView } from '../../../shared/types';
import { caselleCon, con, conCasella, conPersona, recentiPer, senza, staScegliendo, staScrivendo, valoreDi, type Filtro } from '../filters';
import { LINGUA_ORA, tr } from '../language';
import { LogoMono } from './Logo';

const CHIAVE = ['searches'];
type Voce = { tipo: 'recente'; testo: string } | { tipo: 'contatto'; name: string; address: string } | { tipo: 'casella'; di: AccountView };

function useDopo<T>(valore: T, ms: number): T {
  const [v, setV] = useState(valore);
  useEffect(() => {
    const t = window.setTimeout(() => setV(valore), ms);
    return () => window.clearTimeout(t);
  }, [valore, ms]);
  return v;
}

/**
 * The search field and what opens under it: latest searches, the same on every device, and while typing the contacts
 * too, always below them. On phones it takes the whole screen.
 */
export function SearchBox({ query, onQuery, placeholder, caselle, schermo, onChiudi }: { query: string; onQuery: (q: string) => void; placeholder: string; /** Those one can choose from; empty when looking at a single one. */ caselle: AccountView[]; /** Phone: a page of its own. */ schermo: boolean; onChiudi?: () => void }) {
  const qc = useQueryClient();
  const [q, setQ] = useState(query);
  const [aperta, setAperta] = useState(schermo && !query);
  const [scelta, setScelta] = useState(-1);
  const zona = useRef<HTMLDivElement>(null);
  const campo = useRef<HTMLInputElement>(null);
  useEffect(() => setQ(query), [query]);

  const recenti = useQuery({ queryKey: CHIAVE, queryFn: api.searches, enabled: aperta, staleTime: 5000 });
  const sta = staScrivendo(q);
  const cercato = useDopo(sta.testo, 140);
  const persone = useQuery({ queryKey: ['recipients', cercato], queryFn: () => api.recipients(cercato), enabled: aperta && cercato.length > 0 && !(cercato.includes(':') && !sta.persona), placeholderData: keepPreviousData, staleTime: 60_000 });
  const scegliendo = caselle.length ? staScegliendo(q) : null;
  const vecchie = scegliendo !== null || sta.persona ? [] : recentiPer(recenti.data ?? [], q, 5);
  const contatti = scegliendo === null && sta.testo ? (persone.data ?? []).slice(0, 6) : [];
  const voci: Voce[] = [...(scegliendo === null ? [] : caselleCon(caselle, scegliendo)).map((di): Voce => ({ tipo: 'casella', di })), ...vecchie.map((testo): Voce => ({ tipo: 'recente', testo })), ...contatti.map((c): Voce => ({ tipo: 'contatto', ...c }))];

  const chiudi = () => {
    setAperta(false);
    setScelta(-1);
    campo.current?.blur();
    if (!query) onChiudi?.();
  };
  const vai = (testo: string) => {
    const t = testo.trim();
    setQ(t);
    setAperta(false);
    setScelta(-1);
    campo.current?.blur();
    if (t) {
      qc.setQueryData<string[]>(CHIAVE, (l) => [t, ...(l ?? []).filter((x) => x.toLowerCase() !== t.toLowerCase())].slice(0, 50));
      api.rememberSearch(t).then((l) => qc.setQueryData(CHIAVE, l), () => {});
    } else onChiudi?.();
    onQuery(t);
  };
  const scegli = (v: Voce) => {
    if (v.tipo === 'recente') return vai(v.testo);
    if (v.tipo === 'casella') return scrivi(conCasella(q, v.di.email));
    vai(conPersona(q, v.address));
  };
  const togli = (testo?: string) => {
    qc.setQueryData<string[]>(CHIAVE, (l) => (testo === undefined ? [] : (l ?? []).filter((x) => x !== testo)));
    api.forgetSearch(testo).then((l) => qc.setQueryData(CHIAVE, l), () => void qc.invalidateQueries({ queryKey: CHIAVE }));
  };
  const scrivi = (testo: string) => {
    setQ(testo);
    setScelta(-1);
    campo.current?.focus();
  };

  useEffect(() => {
    if (!aperta) return;
    const fuori = (e: MouseEvent) => {
      if (!zona.current?.contains(e.target as Node)) setAperta(false);
    };
    document.addEventListener('mousedown', fuori);
    return () => document.removeEventListener('mousedown', fuori);
  }, [aperta]);

  const interruttore = (f: Filtro, nome: string) => {
    const acceso = valoreDi(q, f) !== null;
    return (
      <button type="button" className={`chip ${acceso ? 'on' : ''}`} aria-pressed={acceso} onClick={() => scrivi(acceso ? senza(q, f) : con(q, f, LINGUA_ORA))}>
        {nome}
      </button>
    );
  };
  const conValore = (f: Filtro, nome: string) => {
    let v = valoreDi(q, f);
    if (f === 'casella') v = caselle.find((c) => c.email.toLowerCase() === v?.toLowerCase())?.name || v;
    return (
      <button type="button" className={`chip ${v ? 'on' : ''}`} aria-pressed={!!v} onClick={() => scrivi(v ? senza(q, f) : con(q, f, LINGUA_ORA))}>
        {v ? `${nome}: ${v}` : nome} {v && <X size={13} />}
      </button>
    );
  };
  const data = (f: 'dopo' | 'prima', nome: string) => {
    const v = valoreDi(q, f);
    if (v) return conValore(f, nome);
    return (
      <label className="chip cerca-data">
        {nome}
        <input type="date" aria-label={nome} onClick={(e) => e.currentTarget.showPicker?.()} onChange={(e) => e.target.value && scrivi(con(q, f, LINGUA_ORA, e.target.value))} />
      </label>
    );
  };

  const gruppo = (titolo: string, tipo: Voce['tipo']) => {
    const l = voci.map((v, i) => [v, i] as const).filter(([v]) => v.tipo === tipo);
    if (!l.length) return null;
    return (
      <div className="cerca-gruppo" key={tipo}>
        <div className="cerca-titolo">
          <span className="grow">{titolo}</span>
          {tipo === 'recente' && !q.trim() && (
            <button type="button" className="cerca-svuota" onClick={() => togli()}>
              {tr`Cancella tutto`}
            </button>
          )}
        </div>
        {l.map(([v, i]) => (
          <div className={`cerca-voce ${i === scelta ? 'on' : ''}`} key={v.tipo === 'recente' ? v.testo : v.tipo === 'casella' ? v.di.id : v.address}>
            <button type="button" className="cerca-scegli" onClick={() => scegli(v)}>
              <span className={`cerca-icona ${v.tipo}`} style={v.tipo === 'casella' ? { color: v.di.color } : undefined}>
                {v.tipo === 'recente' ? <Clock size={17} /> : v.tipo === 'casella' ? <LogoMono account={v.di} /> : <User size={17} />}
              </span>
              <span className="grow">
                {v.tipo === 'recente' ? v.testo : v.tipo === 'casella' ? v.di.name || v.di.email : v.name || v.address}
                {v.tipo === 'casella' && v.di.name && v.di.name !== v.di.email && <small>{v.di.email}</small>}
                {v.tipo === 'contatto' && v.name && <small>{v.address}</small>}
              </span>
            </button>
            {v.tipo === 'recente' && (
              <button type="button" className="icon-btn" title={tr`Togli dalle ricerche recenti`} aria-label={tr`Togli dalle ricerche recenti`} onClick={() => togli(v.testo)}>
                <X size={16} />
              </button>
            )}
          </div>
        ))}
      </div>
    );
  };

  return (
    <div className={`cerca-zona ${aperta ? 'aperta' : ''} ${schermo ? 'schermo' : ''}`} ref={zona}>
      <form
        className="search"
        onSubmit={(e) => {
          e.preventDefault();
          if (scelta >= 0 && voci[scelta]) scegli(voci[scelta]!);
          else vai(q);
        }}
      >
        {aperta && schermo ? (
          <button type="button" className="icon-btn" title={tr`Indietro`} aria-label={tr`Indietro`} onClick={() => (setQ(query), chiudi())}>
            <ArrowLeft size={22} />
          </button>
        ) : (
          <Search size={16} />
        )}
        <input
          ref={campo}
          className="input"
          type="search"
          autoFocus={schermo && !query}
          autoComplete="off"
          enterKeyHint="search"
          placeholder={placeholder}
          aria-label={tr`Cerca`}
          aria-expanded={aperta}
          value={q}
          onFocus={() => setAperta(true)}
          onClick={() => setAperta(true)}
          onChange={(e) => {
            setQ(e.target.value);
            setScelta(-1);
            setAperta(true);
            if (!e.target.value && query) onQuery('');
          }}
          onKeyDown={(e) => {
            if (e.key === 'Escape') {
              setQ('');
              onQuery('');
              chiudi();
            } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
              e.preventDefault();
              setScelta((s) => Math.max(-1, Math.min(voci.length - 1, s + (e.key === 'ArrowDown' ? 1 : -1))));
            }
          }}
        />
      </form>
      {aperta && (
        <div className="cerca-pannello">
          <div className="cerca-filtri" role="group" aria-label={tr`Filtri`}>
            {caselle.length > 1 && conValore('casella', tr`Casella`)}
            {conValore('da', tr`Da`)}
            {conValore('a', tr`A`)}
            {conValore('oggetto', tr`Oggetto`)}
            {interruttore('allegati', tr`Con allegati`)}
            {interruttore('nonletti', tr`Da leggere`)}
            {interruttore('stella', tr`Contrassegnate`)}
            {data('dopo', tr`Dal`)}
            {data('prima', tr`Prima del`)}
          </div>
          {gruppo(tr`Caselle`, 'casella')}
          {gruppo(tr`Ricerche recenti`, 'recente')}
          {gruppo(tr`Contatti`, 'contatto')}
          {!voci.length && !q.trim() && recenti.data && <div className="cerca-vuota">{tr`Le tue ricerche compariranno qui, su tutti i dispositivi. Puoi anche scrivere i filtri, per esempio ${con(con('', 'da', LINGUA_ORA, 'anna@example.com'), 'oggetto', LINGUA_ORA, 'Verona')}`}</div>}
        </div>
      )}
    </div>
  );
}
