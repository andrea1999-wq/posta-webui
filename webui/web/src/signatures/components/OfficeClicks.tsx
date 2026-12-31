import { useQuery } from '@tanstack/react-query';
import type { OfficeClicks } from '../../../../shared/types';
import { api } from '../../core/api';
import { LOCALE, num, tr } from '../../core/language';
import { lastDays } from '../office';

/** How often the links of the signatures for everybody are followed: banners, campaigns, one's own site. */
export function OfficeClicksPage() {
  const { data, error } = useQuery({
    queryKey: ['office-clicks'],
    queryFn: api.officeClicks,
    refetchOnMount: 'always',
  });
  if (error) return <div className="error-text">{error.message}</div>;
  if (!data) return <div className="hint">{tr`Carico…`}</div>;
  if (!data.signatures.length)
    return (
      <div className="hint">{tr`Nessuna firma conta i clic. Si accende modificando una firma, con “Conta i clic sui link”.`}</div>
    );
  return (
    <>
      <ul className="signature-list">
        {data.signatures.map((s) => (
          <One key={s.id} s={s} since={data.since} days={data.days} />
        ))}
      </ul>
      <div className="hint">{tr`Solo numeri: non si sa chi ha seguito un link. I controlli automatici dei server di posta non si contano, quando si riconoscono.`}</div>
    </>
  );
}
function One({ s, since, days }: { s: OfficeClicks['signatures'][number]; since: string; days: number }) {
  const total = s.links.reduce((n, l) => n + l.total, 0);
  const bars = lastDays(since, days, s.days);
  const most = Math.max(1, ...bars.map((b) => b.clicks));
  const recent = bars.reduce((n, b) => n + b.clicks, 0);
  const name = (d: string) => new Date(`${d}T12:00`).toLocaleDateString(LOCALE, { day: 'numeric', month: 'short' });
  const clicksText = (n: number) => (n === 1 ? tr`1 clic` : tr`${num(n)} clic`);
  return (
    <li>
      <div className="signature-head">
        <span className="grow">
          <b>{s.name}</b>
          <span className="sub">
            {tr`${clicksText(total)} su ${num(s.sent)} messaggi spediti`}
            {!s.counting && ` · ${tr`non conta più`}`}
          </span>
        </span>
      </div>
      {recent > 0 && (
        <figure className="clicks">
          <figcaption>
            {tr`Clic al giorno, ultimi ${days} giorni`} · {tr`al massimo ${num(most)}`}
          </figcaption>
          <div className="clicks-bars" role="img" aria-label={tr`${clicksText(recent)} negli ultimi ${days} giorni`}>
            {bars.map((b) => (
              <span key={b.day} title={`${name(b.day)}: ${clicksText(b.clicks)}`}>
                <i style={{ height: `${(b.clicks / most) * 100}%` }} />
              </span>
            ))}
          </div>
          <div className="clicks-axis">
            <span>{name(bars[0]!.day)}</span>
            <span>{name(bars.at(-1)!.day)}</span>
          </div>
        </figure>
      )}
      {s.links.length > 0 && (
        <table className="clicks-table">
          <thead>
            <tr>
              <th>{tr`Link`}</th>
              <th>{tr`${days} giorni`}</th>
              <th>{tr`In tutto`}</th>
            </tr>
          </thead>
          <tbody>
            {s.links.map((l) => (
              <tr key={l.url}>
                <td title={l.url}>{l.url.replace(/^https?:\/\/(www\.)?/, '')}</td>
                <td>{num(l.recent)}</td>
                <td>{num(l.total)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </li>
  );
}
