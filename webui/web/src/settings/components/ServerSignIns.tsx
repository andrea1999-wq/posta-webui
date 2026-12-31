import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Check, Copy, TriangleAlert, X } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import type { CalendarSource, DriveState, OauthProvider, ServerOauth } from '../../../../shared/types';
import { idMicrosoft, readGoogle, NAMES } from '../../mailboxes/accountForm';
import { api } from '../../core/api';
import { confirm } from '../../core/dialogs';
import { useCalendars } from '../../core/hooks';
import { tr, trn } from '../../core/language';
import { SiteAccess, Brand } from '../../mailboxes/components/SiteSignIn';

const outside = (href: string, text: string) => (
  <a href={href} target="_blank" rel="noopener noreferrer">
    {text}
  </a>
);

/** A text to copy exactly as is on Google's or Microsoft's site. */
function ToCopy({ text }: { text: string }) {
  const [done, setDone] = useState(false);
  return (
    <span className="da-copiare">
      <code>{text}</code>
      <button
        type="button"
        className="icon-btn"
        title={tr`Copia`}
        onClick={() =>
          void navigator.clipboard.writeText(text).then(() => {
            setDone(true);
            setTimeout(() => setDone(false), 1500);
          })
        }
      >
        {done ? <Check size={15} /> : <Copy size={15} />}
      </button>
    </span>
  );
}

/** The fields of a form on the other site, each with what to put in it. */
const Fields = ({ rows }: { rows: [string, ReactNode][] }) => (
  <dl className="campi">
    {rows.map(([field, value]) => (
      <div key={field}>
        <dt>{field}</dt>
        <dd>{value}</dd>
      </div>
    ))}
  </dl>
);

/** The steps on Google's or Microsoft's site, with the names one reads there. */
export function steps(a: ServerOauth): ReactNode[] {
  const base = new URL(a.redirect).origin;
  if (a.provider === 'microsoft')
    return [
      trn`Apri ${outside('https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade', tr`Entra, Registrazioni app`)} e premi «Nuova registrazione».`,
      <>
        {tr`Compila il modulo così, poi premi «Registra»:`}
        <Fields
          rows={[
            [tr`Nome`, 'Posta'],
            [tr`Tipi di account supportati`, tr`Qualsiasi tenant Entra ID + account Microsoft personali`],
            [tr`URI di reindirizzamento, la tendina`, tr`Client pubblico/nativo (per dispositivi mobili e desktop)`],
            [tr`URI di reindirizzamento, l'indirizzo`, <ToCopy text={a.redirect} />],
          ]}
        />
      </>,
      tr`Nella pagina che si apre copia «ID applicazione (client)» e incollalo qui sotto. Non servono né un segreto né le «Autorizzazioni API»: Posta le chiede quando colleghi la casella.`,
    ];
  return [
    trn`Apri ${outside('https://console.cloud.google.com/auth/overview', 'Google Auth Platform')}, crea un progetto e premi «Inizia». Nome: Posta. Email: la tua. Pubblico: Esterno.`,
    trn`In «Branding», senza logo, metti la pagina iniziale ${(<ToCopy text={`${base}/informazioni`} />)} la privacy ${(<ToCopy text={`${base}/privacy`} />)} e i termini ${(<ToCopy text={`${base}/condizioni`} />)}Come dominio autorizzato va il tuo, senza la parte prima (example.com).`,
    tr`In «Pubblico» premi «Pubblica app»: finché resta in prova, Google scollega le caselle ogni 7 giorni.`,
    trn`In «Client» crea un client di tipo «Applicazione web» con questo URI di reindirizzamento: ${(<ToCopy text={a.redirect} />)}`,
    tr`Scarica subito il file JSON, perché Google mostra il segreto una volta sola, e caricalo qui sotto. Poi cancellalo dal dispositivo.`,
    trn`Per avere anche i calendari apri ${(<Api which="calendar-json" name="Google Calendar API" />)} e ${(<Api which="caldav" name="CalDAV API" />)} e premi «Abilita» in tutte e due: senza, funziona solo la posta.`,
    trn`Per mandare i file troppo grandi con un link apri ${(<Api which="drive" name="Google Drive API" />)} e premi «Abilita».`,
  ];
}

const Api = ({ which, name, project }: { which: string; name: string; project?: string }) =>
  outside(
    `https://console.cloud.google.com/apis/library/${which}.googleapis.com${project ? `?project=${project}` : ''}`,
    name,
  );

const withoutCalendar = (l: Pick<CalendarSource, 'kind'>[] | undefined) => !!l && !l.some((c) => c.kind === 'google');

/** Google sign-in alone is enough for mail, not for calendars: it stays in sight, with what to do, until one is connected. */
export function CalendarsNotice({
  calendars,
  clientId,
  action,
}: {
  calendars: Pick<CalendarSource, 'kind'>[] | undefined;
  clientId?: string | null;
  /** The button that connects them. */ action?: ReactNode;
}) {
  if (!withoutCalendar(calendars)) return null;
  // Google's client IDs start with the project number: the links open the right project, not the last one used.
  const project = /^(\d+)-/.exec(clientId ?? '')?.[1];
  return (
    <div className="notice avviso-calendari">
      <TriangleAlert size={16} />
      <div className="grow">
        <b>{tr`Manca il calendario di Google.`}</b>{' '}
        {tr`L’accesso per la posta è a posto, ma per vedere e modificare gli appuntamenti servono altri tre passi:`}
        <ol className="passi">
          <li>{trn`Apri ${(<Api which="calendar-json" name="Google Calendar API" project={project} />)} e premi «Abilita».`}</li>
          <li>{trn`Apri ${(<Api which="caldav" name="CalDAV API" project={project} />)} e premi «Abilita».`}</li>
          <li>{tr`Aspetta un paio di minuti, poi premi qui sotto, scegli il tuo account e lascia tutte le spunte.`}</li>
        </ol>
        {action}
        <details>
          <summary>{tr`Non funziona?`}</summary>
          <ul className="passi">
            <li>{tr`Vedi «Gestisci» invece di «Abilita»: quell’API è già attiva, passa al passo dopo.`}</li>
            <li>
              {project
                ? tr`Google dice che non hai accesso al progetto: in alto a destra scegli l’account con cui hai preparato l’accesso.`
                : tr`In alto controlla che sia scelto lo stesso progetto in cui hai preparato l’accesso.`}
            </li>
            <li>{tr`Posta dice che un’API è spenta: controlla i primi due passi, aspetta qualche minuto e riprova.`}</li>
          </ul>
        </details>
      </div>
    </div>
  );
}

/** Google Drive for big files: it stays in sight until its API is on and Drive is connected, then it goes away. */
export function DriveNotice({
  state,
  clientId,
  action,
  onRecheck,
}: {
  state: DriveState | undefined;
  clientId?: string | null;
  /** The button that connects it. */ action?: ReactNode;
  onRecheck?: () => void;
}) {
  if (state !== 'off' && state !== 'missing') return null;
  const project = /^(\d+)-/.exec(clientId ?? '')?.[1];
  return (
    <div className="notice avviso-calendari">
      <TriangleAlert size={16} />
      <div className="grow">
        <b>{state === 'off' ? tr`L’API di Google Drive è spenta.` : tr`Manca Google Drive.`}</b>{' '}
        {tr`Serve per mandare con un link i file troppo grandi per una mail:`}
        <ol className="passi">
          <li>{trn`Apri ${(<Api which="drive" name="Google Drive API" project={project} />)} e premi «Abilita».`}</li>
          <li>
            {state === 'off'
              ? tr`Aspetta un paio di minuti, poi premi «Ricontrolla».`
              : tr`Aspetta un paio di minuti, poi premi qui sotto, scegli il tuo account e lascia tutte le spunte.`}
          </li>
        </ol>
        {state === 'off' ? (
          <button type="button" className="btn" onClick={onRecheck}>{tr`Ricontrolla`}</button>
        ) : (
          action
        )}
      </div>
    </div>
  );
}

function SignIn({ a, onChange }: { a: ServerOauth; onChange: (l: ServerOauth[]) => Promise<void> }) {
  const qc = useQueryClient();
  const [isOpen, setIsOpen] = useState(false);
  const [id, setId] = useState('');
  const [secret, setSecret] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const name = NAMES[a.provider];
  const google = a.provider === 'google';
  const calendars = useCalendars(google && !!a.clientId);
  const calendarMissing = google && !!a.clientId && withoutCalendar(calendars.data);
  const drive = useQuery({
    queryKey: ['drives', 'check'],
    queryFn: api.checkDrives,
    enabled: google && !!a.clientId,
    retry: false,
  });
  const lacksDrive = google && !!a.clientId && (drive.data?.google === 'off' || drive.data?.google === 'missing');
  const connected = () => {
    void qc.invalidateQueries({ queryKey: ['calendars'] });
    void qc.invalidateQueries({ queryKey: ['events'] });
  };
  const ready = google ? !!id.trim() && !!secret.trim() : idMicrosoft(id);

  const submit = async (run: () => Promise<ServerOauth[]>) => {
    setBusy(true);
    setError(null);
    try {
      await onChange(await run());
      setId('');
      setSecret('');
      setIsOpen(false);
    } catch (err) {
      setError((err as Error).message);
    } finally {
      setBusy(false);
    }
  };
  const file = async (f: File | undefined) => {
    if (!f) return;
    setError(null);
    const r = readGoogle(f.size < 20_000 ? await f.text() : '', a.redirect);
    if ('error' in r) return setError(r.error);
    setId(r.id);
    setSecret(r.secret);
  };
  const disable = async () => {
    if (
      await confirm(tr`Spegnere l'accesso con ${name}? Per riaccenderlo servono di nuovo i dati dell'app.`, tr`Spegni`)
    )
      await submit(() => api.clearServerOauth(a.provider));
  };

  return (
    <div className="accesso-server">
      <div className="accesso-server-testa">
        <Brand who={a.provider} />
        <b className="grow">{google ? tr`Google (Gmail e calendari)` : tr`Microsoft (Outlook, Hotmail, 365)`}</b>
        {calendarMissing ? (
          <span className="stato manca">
            <TriangleAlert size={15} /> {tr`Acceso, manca il calendario`}
          </span>
        ) : lacksDrive ? (
          <span className="stato manca">
            <TriangleAlert size={15} /> {tr`Acceso, manca Google Drive`}
          </span>
        ) : a.clientId ? (
          <span className="stato ok">
            <Check size={15} /> {tr`Acceso`}
          </span>
        ) : (
          <span className="stato manca">
            <TriangleAlert size={15} /> {tr`Da configurare`}
          </span>
        )}
      </div>
      {calendarMissing && (
        <CalendarsNotice
          calendars={calendars.data}
          clientId={a.clientId}
          action={<SiteAccess who="google" email="" displayName="" color="" calendars onDone={connected} />}
        />
      )}
      {lacksDrive && (
        <DriveNotice
          state={drive.data?.google}
          clientId={a.clientId}
          onRecheck={() => void drive.refetch()}
          action={
            <SiteAccess
              who="google"
              email=""
              displayName=""
              color=""
              file
              onDone={() => void qc.invalidateQueries({ queryKey: ['drives'] })}
            />
          }
        />
      )}
      {a.clientId ? (
        <div className="hint">
          {a.fixed ? (
            tr`Deciso dalla configurazione del server.`
          ) : (
            <button
              type="button"
              className="link-btn"
              disabled={busy}
              onClick={() => void disable()}
            >{tr`Spegni`}</button>
          )}
        </div>
      ) : (
        <>
          <div className="hint">
            {google
              ? tr`Senza, le caselle Gmail si collegano solo con una password per le app, e i calendari di Google solo in lettura.`
              : tr`Senza, le caselle Outlook, Hotmail e Microsoft 365 non si possono collegare: Microsoft non accetta più le password.`}
          </div>
          {!isOpen && (
            <button type="button" className="btn" onClick={() => setIsOpen(true)}>
              {tr`Configura`}
            </button>
          )}
          {isOpen && (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                e.stopPropagation();
                if (ready)
                  void submit(() =>
                    api.setServerOauth(a.provider, { clientId: id.trim(), secret: google ? secret.trim() : '' }),
                  );
              }}
            >
              <ol className="passi">
                {steps(a).map((p, i) => (
                  <li key={i}>{p}</li>
                ))}
              </ol>
              {!google && (
                <details className="hint">
                  <summary>{tr`Qualcosa non torna?`}</summary>
                  <ul className="passi">
                    <li>{tr`Hai già registrato l'app senza indirizzo: aprila, poi «Gestisci», «Autenticazione», «Aggiungi URI di reindirizzamento», «Applicazioni per dispositivi mobili e desktop». Non «Web».`}</li>
                    <li>{tr`Entra non ti lascia registrare app: serve un account di lavoro che possa farlo, o uno personale con Azure attivo.`}</li>
                  </ul>
                </details>
              )}
              {google && (
                <label className="btn carica-file">
                  {tr`Carica il file JSON`}
                  <input
                    type="file"
                    accept=".json,application/json"
                    onChange={(e) => {
                      void file(e.target.files?.[0]);
                      e.target.value = '';
                    }}
                  />
                </label>
              )}
              <input
                className="input"
                aria-label={google ? tr`ID client` : tr`ID applicazione`}
                placeholder={google ? tr`ID client` : '00000000-0000-0000-0000-000000000000'}
                autoComplete="off"
                spellCheck={false}
                value={id}
                onChange={(e) => setId(e.target.value)}
              />
              {google && (
                <input
                  className="input"
                  type="password"
                  aria-label={tr`Segreto del client`}
                  placeholder={tr`Segreto del client`}
                  autoComplete="off"
                  value={secret}
                  onChange={(e) => setSecret(e.target.value)}
                />
              )}
              <div className="accesso-server-azioni">
                <button type="button" className="btn ghost" onClick={() => setIsOpen(false)}>{tr`Annulla`}</button>
                <button type="submit" className="btn primary" disabled={!ready || busy}>{tr`Accendi`}</button>
              </div>
            </form>
          )}
        </>
      )}
      {error && <div className="error-text">{error}</div>}
    </div>
  );
}

/** The apps used to sign in on Google's and Microsoft's site: the server's manager sets them only once. */
export function ServerSignIns() {
  const qc = useQueryClient();
  const q = useQuery({ queryKey: ['serverOauth'], queryFn: api.serverOauth });
  const update = async (l: ServerOauth[]) => {
    qc.setQueryData(['serverOauth'], l);
    await qc.invalidateQueries({ queryKey: ['me'] });
  };
  if (q.error) return <div className="error-text">{(q.error as Error).message}</div>;
  if (!q.data) return <div className="hint">{tr`Carico…`}</div>;
  return (
    <>
      {q.data.map((a) => (
        <SignIn key={a.provider} a={a} onChange={update} />
      ))}
    </>
  );
}

/** At first start, before adding the first mailbox. */
export function FirstSetup({
  missingSignIns,
  onContinue,
  onClose,
}: {
  missingSignIns: OauthProvider[];
  onContinue: () => void;
  onClose: () => void;
}) {
  return (
    <>
      <div className="dialog-head">
        <h2>{tr`Prepara il server`}</h2>
        <button className="icon-btn" onClick={onClose} title={tr`Chiudi`}>
          <X size={17} />
        </button>
      </div>
      <div className="dialog-body prima-configurazione">
        <div className="hint">{tr`Si fa una volta sola, e vale per tutti quelli che usano questo server: poi Gmail e Outlook si collegano dal loro sito, senza password per le app. Puoi farlo anche dopo, da Impostazioni.`}</div>
        <ServerSignIns />
      </div>
      <div className="dialog-foot">
        <span className="grow" />
        <button type="button" className={missingSignIns.length ? 'btn' : 'btn primary'} onClick={onContinue}>
          {missingSignIns.length ? tr`Più tardi` : tr`Continua`}
        </button>
      </div>
    </>
  );
}
