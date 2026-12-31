// The settings, the signatures, the replies and the mailboxes.
import {
  d,
  S,
  I,
  B,
  TIME,
  single,
  list,
  nul,
  ref,
  o,
  more,
  COLOR,
  TLS,
  PROVIDER,
  PASSWORD,
  REMINDERS,
  DAY,
} from './shapes.mjs';

export const preferences = {
  Error: o({
    error: d(
      S,
      'Il messaggio da mostrare, già nella lingua di chi chiede.',
      'The message to show, already in the language of whoever asks.',
    ),
    'stale?': d(
      B,
      'Solo con 409: la cartella è cambiata sul server di posta, va riletto l’elenco.',
      'Only with 409: the folder changed on the mail server, the list must be read again.',
    ),
    'totpRequired?': d(
      B,
      'Solo all’accesso: serve (o era sbagliato) il codice della verifica in due passaggi.',
      'Only when signing in: the two-step verification code is needed (or was wrong).',
    ),
  }),
  Ok: o({ ok: { type: 'boolean', example: true } }),

  Preferences: o({
    theme: single('system', 'light', 'white', 'sepia', 'dark', 'amoled', 'gray', 'darcula', 'dracula', 'nord'),
    accent: single('blue', 'teal', 'green', 'orange', 'red', 'pink', 'purple', 'graphite'),
    language: d(nul(single('it', 'en', 'de')), 'null: la lingua del dispositivo.', 'null: the device’s language.'),
    pageSize: d({ type: 'integer', minimum: 10, maximum: 200 }, 'Messaggi per pagina.', 'Messages per page.'),
    markReadOnOpen: B,
    swipeLeft: ref('SwipeAction'),
    swipeRight: ref('SwipeAction'),
    notificationContent: d(
      single('preview', 'full', 'minimal'),
      'Che cosa dicono gli avvisi: anche l’inizio del messaggio, solo mittente e oggetto, oppure niente.',
      'What alerts say: the start of the message too, only sender and subject, or nothing.',
    ),
    contactPhotos: B,
    alwaysShowImages: d(
      B,
      'Immagini esterne mostrate subito, tranne in spam, cestino e con un mittente falso.',
      'External images shown right away, except in spam, trash and with a forged sender.',
    ),
    'imagesEverywhere?': d(
      B,
      'Con `alwaysShowImages`: anche nello spam, nel cestino e con un mittente che sembra falso. Senza, resta come prima.',
      'With `alwaysShowImages`: also in spam and trash, and with a sender that looks forged. Without it, it stays as it was.',
    ),
    spamFilter: B,
    blockTrackers: d(B, 'I pixel spia non si scaricano mai.', 'Tracking pixels are never downloaded.'),
    undoSendSeconds: d(
      { type: 'integer', minimum: 0, maximum: 600 },
      'Secondi per annullare un invio (0: parte subito).',
      'Seconds to cancel a send (0: it leaves right away).',
    ),
    smartInbox: B,
    trackOpens: d(B, 'Non più usato dal sito, resta per le app.', 'No longer used by the website, kept for the apps.'),
    askTracking: B,
    mailAlerts: d(
      B,
      'Avvisi della posta nuova, su ogni dispositivo. Quelli del calendario sono a parte.',
      'New mail alerts, on every device. Those of the calendar are apart.',
    ),
    notifyPeopleOnly: B,
    'accountSounds?': d(
      { type: 'object', additionalProperties: single('none', 'bell', 'chime', 'drop', 'marimba', 'knock', 'pop') },
      'Il suono della posta nuova: id della casella → suono. Chi manca usa quello del dispositivo. Senza, resta come prima.',
      'The sound of new mail: mailbox id → sound. One that is missing uses the device’s. Without it, it stays as it was.',
    ),
    'assistantDirect?': d(
      B,
      'Il testo scritto dall’assistente va subito nel messaggio, senza essere proposto prima. Senza, resta come prima.',
      'What the assistant writes goes straight into the message, without being proposed first. Without it, it stays as it was.',
    ),
    signature: d(
      { type: 'string', maxLength: 5000 },
      'Solo testo, per le app che non conoscono `signatureUse`: il server la tiene uguale alla firma scelta lì.',
      'Plain text, for the apps that don’t know `signatureUse`: the server keeps it equal to the signature chosen there.',
    ),
    signatures: d(
      { type: 'object', additionalProperties: S },
      'Firme diverse per singole caselle: id della casella → testo.',
      'Different signatures for single mailboxes: mailbox id → text.',
    ),
    'signatureUse?': d(
      nul(ref('SignatureUse')),
      'Senza, resta come prima. null: si chiede /api/signatures, che prepara le firme.',
      'Without it, it stays as it was. null: ask /api/signatures, which prepares the signatures.',
    ),
    inviteTarget: d(
      { type: 'string', maxLength: 64 },
      'Dove vanno gli appuntamenti ricevuti: id di un calendario, `app` per un’altra app, vuoto per chiedere.',
      'Where received appointments go: a calendar id, `app` for another app, empty to ask.',
    ),
    'calendarAlerts?': d(
      ref('CalendarAlerts'),
      'Senza, restano quelli di prima.',
      'Without it, they stay as they were.',
    ),
  }),
  SignatureUse: d(
    o({
      line: d(B, 'La riga «-- » sopra la firma.', 'The “-- ” line above the signature.'),
      photo: d(
        I,
        'Larghezza massima delle foto messe in una firma, in pixel; 0: come sono.',
        'Largest width of the pictures put in a signature, in pixels; 0: as they are.',
      ),
      boxes: d(
        {
          type: 'object',
          additionalProperties: o({
            fresh: d(nul(S), 'Nei messaggi nuovi.', 'In new messages.'),
            reply: d(nul(S), 'In risposte e inoltri.', 'In replies and forwards.'),
          }),
        },
        'Per casella; la chiave vuota vale per tutte.',
        'By mailbox; the empty key is for all of them.',
      ),
    }),
    'Quale firma va dove: id di una firma, vuoto per nessuna, null per fare come tutte le caselle.',
    'Which signature goes where: a signature id, empty for none, null to do as all the mailboxes.',
  ),
  SignatureInput: o({
    name: d({ type: 'string', maxLength: 60 }, 'Il nome lo vedi solo tu.', 'Only you see the name.'),
    html: d(
      S,
      'Con le foto dentro (`data:`), al massimo 3 MB. Il server lo ripulisce.',
      'Pictures included (`data:`), 3 MB at most. The server cleans it.',
    ),
    accountId: d(nul(S), 'null: per tutte le caselle.', 'null: for all the mailboxes.'),
    'template?': d(B, 'Un modello da cui partire, non una firma.', 'A template to start from, not a signature.'),
    'design?': d(
      { type: 'object', nullable: true },
      'Con che cosa è stata fatta: lo usa solo la pagina.',
      'What it was made with: only the page uses it.',
    ),
  }),
  Signature: more('SignatureInput', { id: S }),
  OfficeSignature: d(
    o({
      'id?': d(S, 'Lo sceglie il server.', 'Chosen by the server.'),
      name: { type: 'string', maxLength: 60 },
      on: B,
      html: d(
        S,
        'Con i dati della persona fra doppie graffe: `{{name}}`, `{{role}}`, `{{department}}`, `{{company}}`, `{{phone}}`, `{{mobile}}`, `{{email}}`, `{{website}}`, `{{address}}`, anche in italiano e in tedesco. Al massimo 3 MB.',
        'With the person’s details in double braces: `{{name}}`, `{{role}}`, `{{department}}`, `{{company}}`, `{{phone}}`, `{{mobile}}`, `{{email}}`, `{{website}}`, `{{address}}`, also in Italian and German. 3 MB at most.',
      ),
      'design?': d(nul({ type: 'object' }), 'Con che cosa è stata disegnata.', 'What it was drawn with.'),
      place: d(
        single('instead', 'below'),
        '`instead`: al posto di quella personale. `below`: sotto.',
        '`instead`: in place of the personal one. `below`: under it.',
      ),
      senders: d(
        list({ type: 'string', example: '@example.com' }),
        'Indirizzi e domini di chi scrive.',
        'Addresses and domains of the senders.',
      ),
      'except?': list(S),
      towards: d(
        single('all', 'inside', 'outside'),
        '`inside`: solo verso il proprio dominio.',
        '`inside`: only to one’s own domain.',
      ),
      kind: d(single('all', 'fresh', 'reply'), '`reply`: risposte e inoltri.', '`reply`: replies and forwards.'),
      'from?': DAY,
      'until?': DAY,
      'clicks?': d(
        B,
        'I link passano da questo server, che conta quante volte si seguono.',
        'The links go through this server, which counts how often they are followed.',
      ),
    }),
    'Una firma per tutti. La mette il server quando il messaggio parte.',
    'A signature for everybody. The server puts it in when the message leaves.',
  ),
  OfficePeople: d(
    { type: 'object', additionalProperties: { type: 'object', additionalProperties: S } },
    'I dati di ognuno, per indirizzo: `name`, `role`, `department`, `company`, `phone`, `mobile`, `website`, `address`.',
    'Everyone’s details, by address: `name`, `role`, `department`, `company`, `phone`, `mobile`, `website`, `address`.',
  ),
  ReadyReplyInput: o({
    name: { type: 'string', maxLength: 80 },
    html: d(
      S,
      'Con i dati di chi scrive, come nelle firme per tutti, e in più `{{recipient}}`, `{{subject}}` e `{{today}}`. Al massimo 1 MB.',
      'With the writer’s details, as in the signatures for everybody, plus `{{recipient}}`, `{{subject}}` and `{{today}}`. At most 1 MB.',
    ),
    'senders?': d(
      list({ type: 'string', example: '@example.com' }),
      'Di una condivisa: per quali indirizzi e domini. Vuoto: per tutti.',
      'Of a shared one: for which addresses and domains. Empty: for everybody.',
    ),
  }),
  ReadyReply: more('ReadyReplyInput', { id: S }),
  Away: d(
    o({
      on: B,
      'from?': DAY,
      'until?': DAY,
      'subject?': d(
        { type: 'string', maxLength: 200 },
        'Vuoto: fatto con quello del messaggio ricevuto.',
        'Empty: made from that of the message received.',
      ),
      text: { type: 'string', maxLength: 5000 },
      'accounts?': d(list(S), 'Le caselle per cui vale. Vuoto: tutte.', 'The mailboxes it’s for. Empty: all of them.'),
    }),
    'La risposta automatica di chi è via. Una volta sola a persona, mai a liste e programmi.',
    'The automatic answer of whoever is away. Once to each person, never to lists and programs.',
  ),
  AwayStatus: o({
    own: ref('Away'),
    office: d(
      list(o({ accountId: S, away: ref('Away') })),
      'Decise da chi gestisce il server: valgono se la propria è spenta.',
      'Decided by whoever manages the server: they hold if one’s own is off.',
    ),
    active: d(
      list(o({ accountId: S, office: B })),
      'Le caselle che oggi rispondono da sole.',
      'The mailboxes that answer by themselves today.',
    ),
  }),
  OfficeAway: o({ email: S, away: ref('Away') }),
  Awaited: o({
    messages: list(
      o({
        id: S,
        accountId: S,
        messageId: S,
        until: TIME,
        late: d(B, 'Il tempo è passato e nessuno ha risposto.', 'The time has passed and nobody has answered.'),
        subject: S,
        to: list(ref('Address')),
        sentAt: TIME,
      }),
    ),
  }),
  OfficeClicks: o({
    since: { type: 'string', format: 'date' },
    days: d(I, 'Quanti giorni contano come recenti.', 'How many days count as recent.'),
    signatures: list(
      o({
        id: S,
        name: S,
        counting: B,
        sent: d(I, 'Con quanti messaggi è partita.', 'How many messages it left with.'),
        links: list(o({ url: S, total: I, recent: I })),
        days: d(
          list(o({ day: { type: 'string', format: 'date' }, clicks: I })),
          'Solo i giorni con qualche clic.',
          'Only the days with some clicks.',
        ),
      }),
    ),
  }),
  SettingsFile: d(
    { type: 'object' },
    'Firme, regole, categorie, risposte pronte, risposta automatica e preferenze. Per chi gestisce il server, anche ciò che ha deciso per tutti. Nessuna password.',
    'Signatures, rules, categories, ready-made replies, automatic answer and preferences. For whoever manages the server, also what they decided for everybody. No passwords.',
  ),
  SettingsImported: o({
    signatures: I,
    rules: I,
    topics: I,
    senders: I,
    replies: I,
    away: B,
    office: I,
    preferences: B,
    missing: d(list(S), 'Caselle del file che qui non ci sono.', 'Mailboxes of the file that aren’t here.'),
  }),
  CalendarAlerts: d(
    o({
      enabled: B,
      content: d(
        single('full', 'minimal'),
        'Titolo, ora e luogo, oppure solo che c’è un appuntamento.',
        'Title, time and place, or just that there is an appointment.',
      ),
      timed: d(
        REMINDERS,
        'Promemoria soliti di un evento nuovo con un orario.',
        'Usual reminders of a new event with a time.',
      ),
      allDay: d(
        REMINDERS,
        'Promemoria soliti di un evento che dura tutto il giorno, contati dalla mezzanotte.',
        'Usual reminders of an all-day event, counted from midnight.',
      ),
      forAll: d(
        B,
        'I soliti valgono anche per gli eventi che non ne hanno.',
        'The usual ones also apply to events without any.',
      ),
      muted: d(list(S), 'Id dei calendari che non avvisano.', 'Ids of the calendars that give no notice.'),
      lateMinutes: d(
        { type: 'integer', minimum: 0, maximum: 1440 },
        'Quanto dopo un avviso vale ancora, se il server era spento.',
        'How late a notice is still useful, if the server was off.',
      ),
      refreshMinutes: d(
        { type: 'integer', minimum: 5, maximum: 120 },
        'Ogni quanto si rileggono i calendari.',
        'How often the calendars are read again.',
      ),
    }),
    'Le notifiche del calendario, separate da quelle della posta.',
    'The calendar notifications, separate from those of the mail.',
  ),
  SwipeAction: single('none', 'delete', 'archive', 'toggleRead', 'toggleFlag', 'snooze'),
  ServerRole: d(
    single('owner', 'manager', 'user'),
    'Proprietario (uno solo), gestore o utente.',
    'Owner (only one), manager or user.',
  ),
  Me: o({
    id: S,
    name: S,
    email: S,
    preferences: ref('Preferences'),
    hasPassword: B,
    twoFactor: B,
    version: d(
      { type: 'string', example: '1.21' },
      'Versione del server, solo i primi due numeri.',
      'Server version, first two numbers only.',
    ),
    oauth: d(
      list(PROVIDER),
      'Da quali siti si può collegare una casella senza password.',
      'From which sites a mailbox can be connected without a password.',
    ),
    manager: d(B, 'Vero per il proprietario e i gestori.', 'True for the owner and the managers.'),
    role: ref('ServerRole'),
    accountDefaults: d(
      { type: 'object' },
      'Valori di partenza per una casella nuova.',
      'Starting values for a new mailbox.',
    ),
  }),

  MailServer: o({
    host: { type: 'string', example: 'imap.example.com' },
    port: { type: 'integer', example: 993 },
    tls: TLS,
    user: S,
  }),
  MailServerInput: more('MailServer', {
    'password?': d(
      PASSWORD,
      'Vuota su una casella già salvata: resta quella di prima, ma solo se il server non cambia.',
      'Empty on a saved mailbox: the previous one stays, but only if the server doesn’t change.',
    ),
  }),
  Account: o({
    id: S,
    name: S,
    displayName: d(S, 'Il nome del mittente.', 'The sender’s name.'),
    email: S,
    color: COLOR,
    imap: ref('MailServer'),
    smtp: ref('MailServer'),
    appendSent: d(
      B,
      'Posta mette la copia in Inviati, perché quel servizio non lo fa da solo.',
      'Posta puts the copy in Sent, because that service doesn’t do it by itself.',
    ),
    oauth: d(
      nul(PROVIDER),
      'Collegata dal sito di Google o Microsoft, senza password.',
      'Connected on Google’s or Microsoft’s site, without a password.',
    ),
  }),
  AccountInput: o({
    name: { type: 'string', maxLength: 100 },
    displayName: { type: 'string', maxLength: 200 },
    email: { type: 'string', example: 'anna@example.com' },
    color: COLOR,
    imap: ref('MailServerInput'),
    smtp: ref('MailServerInput'),
    appendSent: B,
  }),
  DiscoveredServers: o({
    imap: ref('MailServer'),
    smtp: ref('MailServer'),
    source: d(
      single('domain', 'thunderbird', 'dns', 'guess'),
      'Da dove vengono i dati; `guess` è un tentativo.',
      'Where the data comes from; `guess` is an attempt.',
    ),
    check: d(
      B,
      'Il server è di un altro dominio e lo dice solo il DNS: chi legge deve controllarlo.',
      'The server belongs to another domain and only DNS says so: the reader must check it.',
    ),
    oauthOnly: d(
      B,
      'Il servizio non accetta più password dai programmi di posta.',
      'The service no longer accepts passwords from mail programs.',
    ),
  }),
  Drives: o({
    drives: list(o({ id: S, kind: PROVIDER, email: S })),
    available: d(list(PROVIDER), 'Servizi che si possono collegare qui.', 'Services that can be connected here.'),
  }),
};
