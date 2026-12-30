// The shapes the API exchanges. Same names as webui/shared/types.ts, where there is one.
// `t(italian, english)` is a text in both languages: build.mjs keeps one of them in each file.

export const t = (it, en) => ({ it, en });
/** A schema with its explanation. A reference can't carry one by itself in OpenAPI 3.0. */
export const d = (schema, it, en) => (schema.$ref ? { allOf: [schema], description: t(it, en) } : { ...schema, description: t(it, en) });
export const S = { type: 'string' };
export const I = { type: 'integer' };
export const B = { type: 'boolean' };
export const TIME = { type: 'string', format: 'date-time', example: '2026-12-28T09:30:00.000Z' };
export const uno = (...valori) => ({ type: 'string', enum: valori });
export const list = (items) => ({ type: 'array', items });
export const nul = (schema) => (schema.$ref ? { allOf: [schema], nullable: true } : { ...schema, nullable: true, ...(schema.enum ? { enum: [...schema.enum, null] } : {}) });
export const ref = (name) => ({ $ref: `#/components/schemas/${name}` });
/** An object: keys ending with "?" may be missing. */
export const o = (props) => {
  const required = Object.keys(props).filter((k) => !k.endsWith('?'));
  return { type: 'object', ...(required.length ? { required } : {}), properties: Object.fromEntries(Object.entries(props).map(([k, v]) => [k.replace(/\?$/, ''), v])) };
};
const more = (base, props) => ({ allOf: [ref(base), o(props)] });

const COLOR = { type: 'string', pattern: '^#[0-9a-fA-F]{6}$', example: '#0a64f0' };
const TLS = uno('tls', 'starttls', 'none');
const CATEGORY = uno('person', 'notification', 'newsletter');
const PROVIDER = uno('google', 'microsoft');
const PASSWORD = { type: 'string', format: 'password' };
/** Minutes before the start; negative: during an all-day event. */
const REMINDERS = { type: 'array', maxItems: 5, items: { type: 'integer', minimum: -1440, maximum: 40320 } };
const DAY = nul({ type: 'string', format: 'date' });
const accountError = list(o({ accountId: S, error: S }));

export const schemas = {
  Error: o({
    error: d(S, 'Il messaggio da mostrare, già nella lingua di chi chiede.', 'The message to show, already in the language of whoever asks.'),
    'stale?': d(B, 'Solo con 409: la cartella è cambiata sul server di posta, va riletto l’elenco.', 'Only with 409: the folder changed on the mail server, the list must be read again.'),
    'totpRequired?': d(B, 'Solo all’accesso: serve (o era sbagliato) il codice della verifica in due passaggi.', 'Only when signing in: the two-step verification code is needed (or was wrong).'),
  }),
  Ok: o({ ok: { type: 'boolean', example: true } }),

  Preferences: o({
    theme: uno('system', 'light', 'white', 'sepia', 'dark', 'amoled', 'gray', 'darcula', 'dracula', 'nord'),
    accent: uno('blue', 'teal', 'green', 'orange', 'red', 'pink', 'purple', 'graphite'),
    language: d(nul(uno('it', 'en', 'de')), 'null: la lingua del dispositivo.', 'null: the device’s language.'),
    pageSize: d({ type: 'integer', minimum: 10, maximum: 200 }, 'Messaggi per pagina.', 'Messages per page.'),
    markReadOnOpen: B,
    swipeLeft: ref('SwipeAction'),
    swipeRight: ref('SwipeAction'),
    notificationContent: d(uno('preview', 'full', 'minimal'), 'Che cosa dicono gli avvisi: anche l’inizio del messaggio, solo mittente e oggetto, oppure niente.', 'What alerts say: the start of the message too, only sender and subject, or nothing.'),
    contactPhotos: B,
    alwaysShowImages: d(B, 'Immagini esterne mostrate subito, tranne in spam, cestino e con un mittente falso.', 'External images shown right away, except in spam, trash and with a forged sender.'),
    'imagesEverywhere?': d(B, 'Con `alwaysShowImages`: anche nello spam, nel cestino e con un mittente che sembra falso. Senza, resta come prima.', 'With `alwaysShowImages`: also in spam and trash, and with a sender that looks forged. Without it, it stays as it was.'),
    spamFilter: B,
    blockTrackers: d(B, 'I pixel spia non si scaricano mai.', 'Tracking pixels are never downloaded.'),
    undoSendSeconds: d({ type: 'integer', minimum: 0, maximum: 600 }, 'Secondi per annullare un invio (0: parte subito).', 'Seconds to cancel a send (0: it leaves right away).'),
    smartInbox: B,
    trackOpens: d(B, 'Non più usato dal sito, resta per le app.', 'No longer used by the website, kept for the apps.'),
    askTracking: B,
    mailAlerts: d(B, 'Avvisi della posta nuova, su ogni dispositivo. Quelli del calendario sono a parte.', 'New mail alerts, on every device. Those of the calendar are apart.'),
    notifyPeopleOnly: B,
    'accountSounds?': d({ type: 'object', additionalProperties: uno('none', 'bell', 'chime', 'drop', 'marimba', 'knock', 'pop') }, 'Il suono della posta nuova: id della casella → suono. Chi manca usa quello del dispositivo. Senza, resta come prima.', 'The sound of new mail: mailbox id → sound. One that is missing uses the device’s. Without it, it stays as it was.'),
    'assistantDirect?': d(B, 'Il testo scritto dall’assistente va subito nel messaggio, senza essere proposto prima. Senza, resta come prima.', 'What the assistant writes goes straight into the message, without being proposed first. Without it, it stays as it was.'),
    signature: d({ type: 'string', maxLength: 5000 }, 'Solo testo, per le app che non conoscono `signatureUse`: il server la tiene uguale alla firma scelta lì.', 'Plain text, for the apps that don’t know `signatureUse`: the server keeps it equal to the signature chosen there.'),
    signatures: d({ type: 'object', additionalProperties: S }, 'Firme diverse per singole caselle: id della casella → testo.', 'Different signatures for single mailboxes: mailbox id → text.'),
    'signatureUse?': d(nul(ref('SignatureUse')), 'Senza, resta come prima. null: si chiede /api/signatures, che prepara le firme.', 'Without it, it stays as it was. null: ask /api/signatures, which prepares the signatures.'),
    inviteTarget: d({ type: 'string', maxLength: 64 }, 'Dove vanno gli appuntamenti ricevuti: id di un calendario, `app` per un’altra app, vuoto per chiedere.', 'Where received appointments go: a calendar id, `app` for another app, empty to ask.'),
    'calendarAlerts?': d(ref('CalendarAlerts'), 'Senza, restano quelli di prima.', 'Without it, they stay as they were.'),
  }),
  SignatureUse: d(o({
    line: d(B, 'La riga «-- » sopra la firma.', 'The “-- ” line above the signature.'),
    photo: d(I, 'Larghezza massima delle foto messe in una firma, in pixel; 0: come sono.', 'Largest width of the pictures put in a signature, in pixels; 0: as they are.'),
    boxes: d({ type: 'object', additionalProperties: o({ fresh: d(nul(S), 'Nei messaggi nuovi.', 'In new messages.'), reply: d(nul(S), 'In risposte e inoltri.', 'In replies and forwards.') }) }, 'Per casella; la chiave vuota vale per tutte.', 'By mailbox; the empty key is for all of them.'),
  }), 'Quale firma va dove: id di una firma, vuoto per nessuna, null per fare come tutte le caselle.', 'Which signature goes where: a signature id, empty for none, null to do as all the mailboxes.'),
  SignatureInput: o({ name: d({ type: 'string', maxLength: 60 }, 'Il nome lo vedi solo tu.', 'Only you see the name.'), html: d(S, 'Con le foto dentro (`data:`), al massimo 3 MB. Il server lo ripulisce.', 'Pictures included (`data:`), 3 MB at most. The server cleans it.'), accountId: d(nul(S), 'null: per tutte le caselle.', 'null: for all the mailboxes.'), 'template?': d(B, 'Un modello da cui partire, non una firma.', 'A template to start from, not a signature.'), 'design?': d({ type: 'object', nullable: true }, 'Con che cosa è stata fatta: lo usa solo la pagina.', 'What it was made with: only the page uses it.') }),
  Signature: more('SignatureInput', { id: S }),
  OfficeSignature: d(o({
    'id?': d(S, 'Lo sceglie il server.', 'Chosen by the server.'), name: { type: 'string', maxLength: 60 }, on: B,
    html: d(S, 'Con i dati della persona fra doppie graffe: `{{name}}`, `{{role}}`, `{{department}}`, `{{company}}`, `{{phone}}`, `{{mobile}}`, `{{email}}`, `{{website}}`, `{{address}}`, anche in italiano e in tedesco. Al massimo 3 MB.', 'With the person’s details in double braces: `{{name}}`, `{{role}}`, `{{department}}`, `{{company}}`, `{{phone}}`, `{{mobile}}`, `{{email}}`, `{{website}}`, `{{address}}`, also in Italian and German. 3 MB at most.'),
    'design?': d(nul({ type: 'object' }), 'Con che cosa è stata disegnata.', 'What it was drawn with.'),
    place: d(uno('instead', 'below'), '`instead`: al posto di quella personale. `below`: sotto.', '`instead`: in place of the personal one. `below`: under it.'),
    senders: d(list({ type: 'string', example: '@example.com' }), 'Indirizzi e domini di chi scrive.', 'Addresses and domains of the senders.'), 'except?': list(S),
    towards: d(uno('all', 'inside', 'outside'), '`inside`: solo verso il proprio dominio.', '`inside`: only to one’s own domain.'), kind: d(uno('all', 'fresh', 'reply'), '`reply`: risposte e inoltri.', '`reply`: replies and forwards.'),
    'from?': DAY, 'until?': DAY, 'clicks?': d(B, 'I link passano da questo server, che conta quante volte si seguono.', 'The links go through this server, which counts how often they are followed.'),
  }), 'Una firma per tutti. La mette il server quando il messaggio parte.', 'A signature for everybody. The server puts it in when the message leaves.'),
  OfficePeople: d({ type: 'object', additionalProperties: { type: 'object', additionalProperties: S } }, 'I dati di ognuno, per indirizzo: `name`, `role`, `department`, `company`, `phone`, `mobile`, `website`, `address`.', 'Everyone’s details, by address: `name`, `role`, `department`, `company`, `phone`, `mobile`, `website`, `address`.'),
  ReadyReplyInput: o({ name: { type: 'string', maxLength: 80 }, html: d(S, 'Con i dati di chi scrive, come nelle firme per tutti, e in più `{{recipient}}`, `{{subject}}` e `{{today}}`. Al massimo 1 MB.', 'With the writer’s details, as in the signatures for everybody, plus `{{recipient}}`, `{{subject}}` and `{{today}}`. At most 1 MB.'),
    'senders?': d(list({ type: 'string', example: '@example.com' }), 'Di una condivisa: per quali indirizzi e domini. Vuoto: per tutti.', 'Of a shared one: for which addresses and domains. Empty: for everybody.') }),
  ReadyReply: more('ReadyReplyInput', { id: S }),
  Away: d(o({ on: B, 'from?': DAY, 'until?': DAY, 'subject?': d({ type: 'string', maxLength: 200 }, 'Vuoto: fatto con quello del messaggio ricevuto.', 'Empty: made from that of the message received.'), text: { type: 'string', maxLength: 5000 },
    'accounts?': d(list(S), 'Le caselle per cui vale. Vuoto: tutte.', 'The mailboxes it’s for. Empty: all of them.') }), 'La risposta automatica di chi è via. Una volta sola a persona, mai a liste e programmi.', 'The automatic answer of whoever is away. Once to each person, never to lists and programs.'),
  AwayStatus: o({ own: ref('Away'), office: d(list(o({ accountId: S, away: ref('Away') })), 'Decise da chi gestisce il server: valgono se la propria è spenta.', 'Decided by whoever manages the server: they hold if one’s own is off.'), active: d(list(o({ accountId: S, office: B })), 'Le caselle che oggi rispondono da sole.', 'The mailboxes that answer by themselves today.') }),
  OfficeAway: o({ email: S, away: ref('Away') }),
  Awaited: o({ messages: list(o({ id: S, accountId: S, messageId: S, until: TIME, late: d(B, 'Il tempo è passato e nessuno ha risposto.', 'The time has passed and nobody has answered.'), subject: S, to: list(ref('Address')), sentAt: TIME })) }),
  OfficeClicks: o({ since: { type: 'string', format: 'date' }, days: d(I, 'Quanti giorni contano come recenti.', 'How many days count as recent.'), signatures: list(o({ id: S, name: S, counting: B, sent: d(I, 'Con quanti messaggi è partita.', 'How many messages it left with.'),
    links: list(o({ url: S, total: I, recent: I })), days: d(list(o({ day: { type: 'string', format: 'date' }, clicks: I })), 'Solo i giorni con qualche clic.', 'Only the days with some clicks.') })) }),
  SettingsFile: d({ type: 'object' }, 'Firme, regole, categorie, risposte pronte, risposta automatica e preferenze. Per chi gestisce il server, anche ciò che ha deciso per tutti. Nessuna password.', 'Signatures, rules, categories, ready-made replies, automatic answer and preferences. For whoever manages the server, also what they decided for everybody. No passwords.'),
  SettingsImported: o({ signatures: I, rules: I, topics: I, senders: I, replies: I, away: B, office: I, preferences: B, missing: d(list(S), 'Caselle del file che qui non ci sono.', 'Mailboxes of the file that aren’t here.') }),
  CalendarAlerts: d(o({
    enabled: B,
    content: d(uno('full', 'minimal'), 'Titolo, ora e luogo, oppure solo che c’è un appuntamento.', 'Title, time and place, or just that there is an appointment.'),
    timed: d(REMINDERS, 'Promemoria soliti di un evento nuovo con un orario.', 'Usual reminders of a new event with a time.'),
    allDay: d(REMINDERS, 'Promemoria soliti di un evento che dura tutto il giorno, contati dalla mezzanotte.', 'Usual reminders of an all-day event, counted from midnight.'),
    forAll: d(B, 'I soliti valgono anche per gli eventi che non ne hanno.', 'The usual ones also apply to events without any.'),
    muted: d(list(S), 'Id dei calendari che non avvisano.', 'Ids of the calendars that give no notice.'),
    lateMinutes: d({ type: 'integer', minimum: 0, maximum: 1440 }, 'Quanto dopo un avviso vale ancora, se il server era spento.', 'How late a notice is still useful, if the server was off.'),
    refreshMinutes: d({ type: 'integer', minimum: 5, maximum: 120 }, 'Ogni quanto si rileggono i calendari.', 'How often the calendars are read again.'),
  }), 'Le notifiche del calendario, separate da quelle della posta.', 'The calendar notifications, separate from those of the mail.'),
  SwipeAction: uno('none', 'delete', 'archive', 'toggleRead', 'toggleFlag', 'snooze'),
  ServerRole: d(uno('owner', 'manager', 'user'), 'Proprietario (uno solo), gestore o utente.', 'Owner (only one), manager or user.'),
  Me: o({
    id: S, name: S, email: S, preferences: ref('Preferences'), hasPassword: B, twoFactor: B,
    version: d({ type: 'string', example: '1.21' }, 'Versione del server, solo i primi due numeri.', 'Server version, first two numbers only.'),
    oauth: d(list(PROVIDER), 'Da quali siti si può collegare una casella senza password.', 'From which sites a mailbox can be connected without a password.'),
    manager: d(B, 'Vero per il proprietario e i gestori.', 'True for the owner and the managers.'),
    role: ref('ServerRole'),
    accountDefaults: d({ type: 'object' }, 'Valori di partenza per una casella nuova.', 'Starting values for a new mailbox.'),
  }),

  MailServer: o({ host: { type: 'string', example: 'imap.example.com' }, port: { type: 'integer', example: 993 }, tls: TLS, user: S }),
  MailServerInput: more('MailServer', { 'password?': d(PASSWORD, 'Vuota su una casella già salvata: resta quella di prima, ma solo se il server non cambia.', 'Empty on a saved mailbox: the previous one stays, but only if the server doesn’t change.') }),
  Account: o({
    id: S, name: S, displayName: d(S, 'Il nome del mittente.', 'The sender’s name.'), email: S, color: COLOR, imap: ref('MailServer'), smtp: ref('MailServer'),
    appendSent: d(B, 'Posta mette la copia in Inviati, perché quel servizio non lo fa da solo.', 'Posta puts the copy in Sent, because that service doesn’t do it by itself.'),
    oauth: d(nul(PROVIDER), 'Collegata dal sito di Google o Microsoft, senza password.', 'Connected on Google’s or Microsoft’s site, without a password.'),
  }),
  AccountInput: o({ name: { type: 'string', maxLength: 100 }, displayName: { type: 'string', maxLength: 200 }, email: { type: 'string', example: 'anna@example.com' }, color: COLOR, imap: ref('MailServerInput'), smtp: ref('MailServerInput'), appendSent: B }),
  DiscoveredServers: o({
    imap: ref('MailServer'), smtp: ref('MailServer'),
    source: d(uno('domain', 'thunderbird', 'dns', 'guess'), 'Da dove vengono i dati; `guess` è un tentativo.', 'Where the data comes from; `guess` is an attempt.'),
    check: d(B, 'Il server è di un altro dominio e lo dice solo il DNS: chi legge deve controllarlo.', 'The server belongs to another domain and only DNS says so: the reader must check it.'),
    oauthOnly: d(B, 'Il servizio non accetta più password dai programmi di posta.', 'The service no longer accepts passwords from mail programs.'),
  }),
  Drives: o({ drives: list(o({ id: S, kind: PROVIDER, email: S })), available: d(list(PROVIDER), 'Servizi che si possono collegare qui.', 'Services that can be connected here.') }),

  Folder: o({
    path: d({ type: 'string', example: 'INBOX' }, 'Il nome da usare in `folder` nelle altre chiamate.', 'The name to use as `folder` in the other calls.'),
    name: S, delimiter: S, parentPath: S,
    specialUse: nul(uno('inbox', 'sent', 'drafts', 'trash', 'archive', 'junk', 'all', 'flagged', 'snoozed')),
    selectable: B, unread: nul(I), total: nul(I),
  }),
  AccountFolders: o({ accountId: S, folders: list(ref('Folder')), 'error?': d(S, 'La casella non ha risposto.', 'The mailbox didn’t answer.') }),
  Address: o({ name: S, address: { type: 'string', example: 'anna@example.com' }, 'photo?': d(S, 'Versione della foto, da passare come `v` a /api/avatar; vuota se non c’è, assente se non è ancora stata cercata.', 'Version of the picture, to pass as `v` to /api/avatar; empty if there is none, missing if not looked for yet.') }),
  Reads: o({ opens: I, first: nul(TIME), last: nul(TIME), auto: d(B, 'L’immagine l’ha chiesta anche un programma da solo, senza che nessuno leggesse.', 'A program also fetched the image by itself, without anyone reading.') }),
  MessageRef: d(o({ accountId: S, folder: { type: 'string', example: 'INBOX' }, uid: { type: 'integer', minimum: 1 }, uidValidity: { type: 'string', pattern: '^[0-9]+$' } }),
    'Dove sta un messaggio: servono sempre tutti e quattro i campi, presi da un elenco. Se la cartella cambia numerazione la risposta è 409.', 'Where a message is: all four fields are always needed, taken from a list. If the folder is renumbered the answer is 409.'),
  MessageSummary: more('MessageRef', {
    messageId: nul(S), inReplyTo: nul(S), references: list(S), subject: S, from: list(ref('Address')), to: list(ref('Address')), date: TIME,
    snippet: d(S, 'Anteprima, solo testo.', 'Preview, text only.'), seen: B, flagged: B, answered: B, draft: B, hasAttachments: B, size: I,
    arrived: d(I, 'Arrivo nella casella, in millisecondi: ordina gli elenchi unificati.', 'Arrival in the mailbox, in milliseconds: orders the unified lists.'),
    category: CATEGORY, 'topic?': d(S, 'Id della categoria in cui è finito.', 'Id of the category it was put in.'), 'reads?': ref('Reads'),
    'spam?': d(list(S), 'Perché sembra spam.', 'Why it looks like spam.'), 'snoozedUntil?': TIME,
  }),
  MessageList: o({
    messages: list(ref('MessageSummary')),
    related: d(list(ref('MessageSummary')), 'Altri messaggi delle stesse conversazioni, come le tue risposte in Inviati.', 'More messages of the same conversations, such as your replies in Sent.'),
    cursor: d(nul(S), 'Da ripassare per la pagina dopo; null: è finita.', 'To pass back for the next page; null: that was the last.'),
    errors: d(accountError, 'Caselle che non hanno risposto.', 'Mailboxes that didn’t answer.'),
    reset: d(B, 'La cartella è cambiata: ricomincia dalla prima pagina.', 'The folder changed: start again from the first page.'),
    'stale?': d(B, 'Risposta tenuta da prima (`quick=1`): richiedi quella vera.', 'Answer kept from before (`quick=1`): ask again for the real one.'),
    'pending?': d(list(S), 'Caselle in ritardo (`fast=1`): i loro messaggi arrivano con la pagina dopo.', 'Late mailboxes (`fast=1`): their messages come with the next page.'),
  }),
  Attachment: o({
    index: I, 'part?': d(S, 'Se c’è, l’allegato si chiede con `part` invece che con `index`.', 'If present, the attachment is asked for with `part` instead of `index`.'),
    filename: S, mimeType: S, size: I, inline: B, contentId: nul(S), 'invoice?': d(B, 'Si può leggere come fattura elettronica.', 'It can be read as an electronic invoice.'),
  }),
  DomainName: o({ domain: { type: 'string', example: 'example.com' }, display: S }),
  Unsubscribe: d(o({ kind: uno('clic', 'mail', 'pagina'), 'host?': S, 'mailto?': S, 'url?': S }), '`clic`: la fa il server con /api/message/unsubscribe; `mail`: un messaggio da spedire; `pagina`: un sito da aprire.', '`clic`: the server does it through /api/message/unsubscribe; `mail`: a message to send; `pagina`: a site to open.'),
  MessageDetail: more('MessageRef', {
    messageId: nul(S), inReplyTo: nul(S), references: list(S), subject: S,
    from: list(ref('Address')), to: list(ref('Address')), cc: list(ref('Address')), bcc: list(ref('Address')), replyTo: list(ref('Address')), date: TIME, seen: B, flagged: B,
    text: nul(S), html: d(nul(S), 'Già ripulito, ma va comunque mostrato in un riquadro isolato, senza script.', 'Already sanitized, but still to be shown in an isolated frame, without scripts.'), css: S, htmlStyle: nul(uno('simple', 'designed')),
    remoteContentBlocked: d(I, 'Quante immagini esterne sono state fermate.', 'How many external images were held back.'), remoteContentLoaded: B,
    senderDomain: nul(ref('DomainName')), imagesAllowedBy: nul(ref('DomainName')), allowlistSkipped: nul(uno('dmarc-fail')),
    'trackers?': d(o({ count: I, names: list(S), blocked: B, passed: list(S), allowedBy: nul(S) }), 'Pixel spia trovati.', 'Tracking pixels found.'),
    attachments: list(ref('Attachment')), 'partial?': d(B, 'Messaggio grande: scaricati solo intestazioni e testo.', 'Large message: only headers and text were downloaded.'),
    'pec?': d(o({ kind: uno('message', 'anomaly', 'receipt'), 'receipt?': uno('accettazione', 'non-accettazione', 'presa-in-carico', 'avvenuta-consegna', 'errore-consegna', 'preavviso-errore-consegna', 'rilevazione-virus') }), 'Posta certificata: che cosa dice di essere la busta. Il messaggio vero è l’allegato `postacert.eml`. La firma del gestore non è verificata.', 'Italian certified mail: what the envelope says it is. The real message is the `postacert.eml` attachment. The provider’s signature isn’t verified.'),
    'unsubscribe?': ref('Unsubscribe'), 'unsubscribeForged?': d(B, 'Il controllo del mittente è fallito: avvisa prima di disiscrivere.', 'The sender check failed: warn before unsubscribing.'), 'unsubscribedAt?': d(TIME, 'Quando ti sei già disiscritto.', 'When you already unsubscribed.'), 'category?': CATEGORY, 'code?': d(S, 'Codice monouso trovato nel messaggio.', 'One-time code found in the message.'), 'reads?': ref('Reads'), 'spam?': list(S), 'snoozedUntil?': TIME,
  }),
  AttachedMessage: o({
    subject: S, from: list(ref('Address')), to: list(ref('Address')), cc: list(ref('Address')), date: nul(TIME), text: nul(S), html: nul(S), css: S, htmlStyle: nul(uno('simple', 'designed')),
    remoteContentBlocked: I, remoteContentLoaded: B, attachments: list(ref('Attachment')),
  }),
  Invoices: o({
    invoices: list(o({
      title: S, date: S, total: S, format: S, signed: d(B, 'C’è una firma, che però Posta non controlla.', 'There is a signature, which Posta doesn’t check.'),
      sections: list(o({ title: S, rows: list(o({ label: S, value: S, 'note?': S })), 'lines?': d(B, 'Righe con un importo ciascuna.', 'Rows with an amount each.') })),
    })),
    warning: S,
  }),
  MessageCheck: o({
    verdict: uno('ok', 'warning', 'danger'),
    notes: d(list(o({ level: uno('ok', 'info', 'warning', 'danger'), text: S })), 'I motivi, prima i più gravi.', 'The reasons, most serious first.'),
    'blocked?': d(list(S), 'Allegati con un virus: da aprire solo dopo una conferma.', 'Attachments with a virus: to open only after a confirmation.'),
  }),
  MessageAction: {
    description: t('Che cosa fare: `type` e, per alcune azioni, un altro campo.', 'What to do: `type` and, for some actions, one more field.'),
    oneOf: [
      o({ type: uno('seen'), value: B }), o({ type: uno('flagged'), value: B }),
      o({ type: uno('move'), destination: d(S, '`path` della cartella.', '`path` of the folder.') }),
      o({ type: d(uno('archive', 'delete', 'unsnooze'), '`delete` sposta nel cestino; dal cestino elimina per sempre.', '`delete` moves to the trash; from the trash it deletes for good.') }),
      o({ type: uno('snooze'), until: TIME }),
    ],
  },
  UndoInfo: d(o({ accountId: S, folder: S, uidValidity: S, uids: list(I), restoreTo: S }), 'Dove sono finiti i messaggi: per annullare si spostano da `folder` a `restoreTo`.', 'Where the messages ended up: to undo, move them from `folder` to `restoreTo`.'),
  ActionResult: o({ undo: list(ref('UndoInfo')), permanent: d(B, 'Eliminati per sempre: non si può annullare.', 'Deleted for good: it can’t be undone.'), createdFolders: list(S) }),
  ReadAllResult: o({
    marked: list(o({ accountId: S, folder: S, uidValidity: S, uids: list(I) })), errors: accountError,
    'pending?': d(B, 'Ci vuole tempo: va avanti da solo, poi arriva l’evento `readAll`.', 'It takes long: it goes on by itself, then the `readAll` event arrives.'),
  }),

  ComposePayload: o({
    accountId: S, to: d({ type: 'string', example: 'Anna <anna@example.com>, bob@example.com' }, 'Indirizzi separati da virgole.', 'Addresses separated by commas.'), cc: S, bcc: S,
    subject: { type: 'string', maxLength: 1000 }, html: S, 'inReplyTo?': nul(S), 'references?': list(S),
    'forwardFrom?': d(nul({ allOf: [ref('MessageRef'), o({ 'indices?': list(I), 'parts?': list(S) })] }), 'Allegati da riprendere da un messaggio che c’è già.', 'Attachments to carry over from an existing message.'),
    'replaceDraft?': d(nul(ref('MessageRef')), 'La bozza da sostituire.', 'The draft to replace.'), 'answering?': d(nul(ref('MessageRef')), 'Il messaggio a cui si risponde.', 'The message being answered.'),
    'sendAt?': d(nul(TIME), 'Invio programmato, al massimo fra cinque anni.', 'Scheduled send, at most five years ahead.'),
    'undoSeconds?': d({ type: 'integer', maximum: 600 }, 'Secondi in cui si può ancora annullare.', 'Seconds during which it can still be cancelled.'),
    'autosave?': d(S, 'Id del salvataggio automatico, che a questo punto si cancella.', 'Id of the autosave, deleted at this point.'),
    'awaitUntil?': d(nul(TIME), 'Se per allora nessuno ha risposto, avvisa. Dopo la partenza.', 'If nobody has answered by then, gives notice. After it leaves.'),
    'track?': d(B, 'Mette il pixel di lettura.', 'Adds the reading pixel.'), 'trackNotice?': d(B, 'Con `track`: una riga in fondo avvisa chi riceve.', 'With `track`: a line at the bottom tells the recipient.'),
  }),
  SendResult: o({
    messageId: S, savedToSent: B, warning: nul(S),
    'queued?': d(o({ id: S, sendAt: TIME, scheduled: B }), 'Sta in uscita: per poterlo annullare o perché è programmato.', 'It waits in the outbox: to be cancellable or because it is scheduled.'),
  }),
  DraftResult: o({ draft: nul(ref('MessageRef')) }),
  Autosave: o({
    accountId: S, to: S, cc: S, bcc: S, subject: S, html: S, inReplyTo: nul(S), references: list(S), forwardFrom: nul(ref('MessageRef')), forwardAttachments: list(ref('Attachment')),
    replaceDraft: nul(ref('MessageRef')), answering: nul(ref('MessageRef')), files: d(list(S), 'Solo i nomi dei file allegati.', 'Only the names of the attached files.'), 'track?': B,
  }),
  OutboxItem: o({
    id: S, accountId: S, sendAt: TIME, scheduled: B,
    state: d(uno('waiting', 'sending', 'failed', 'saving', 'sent'), '`saving` e `sent`: è già partito, manca la copia in Inviati.', '`saving` and `sent`: it already left, the copy in Sent is missing.'),
    attempts: I, error: nul(S), subject: S, to: list(ref('Address')), assistant: d(nul(S), 'L’assistente che l’ha scritto.', 'The assistant that wrote it.'),
  }),
  TrackedMessage: o({ accountId: S, messageId: S, subject: nul(S), to: list(ref('Address')), sentAt: TIME, reads: ref('Reads') }),

  RuleInput: o({
    all: d(B, 'Vero: servono tutte le condizioni. Falso: ne basta una.', 'True: every condition must hold. False: one is enough.'),
    conditions: list(o({ in: uno('any', 'subject', 'text', 'from'), words: { type: 'string', example: 'fattura' } })),
  }),
  Rule: more('RuleInput', { id: S }),
  TopicInput: o({ name: S, 'rules?': list(ref('RuleInput')) }),
  Topics: o({
    on: B, available: B,
    topics: list(o({ id: S, name: S, builtin: B, 'hidden?': d(B, 'Tenuta, ma fuori dal menu.', 'Kept, but out of the menu.'), rules: list(ref('Rule')), total: I, unread: I })),
    suggestions: d(list(o({ name: S, words: S, count: I })), 'Mittenti frequenti senza categoria.', 'Frequent senders in no category.'),
    removed: d(I, 'Quante di serie sono state eliminate.', 'How many built-in ones were deleted.'), 'preparing?': B,
  }),
  SpamLearned: o({ spam: I, ham: d(I, 'Esempi di posta buona.', 'Examples of good mail.') }),
  Subscriptions: o({
    senders: list(o({ accountId: S, address: S, name: S, count: I, last: TIME, message: nul(ref('MessageRef')), unsubscribe: nul(ref('Unsubscribe')), unsubscribedAt: nul(TIME) })),
    mailboxes: list(o({ accountId: S, scanned: I, total: I, scanning: d(B, 'La lettura continua: richiedi fra poco.', 'Still reading: ask again shortly.'), complete: B, limited: B, error: nul(S) })),
  }),

  CalendarSource: o({ id: S, kind: uno('caldav', 'ics', 'google'), name: S, host: nul(S), user: S, calendars: list(o({ id: S, name: S, color: COLOR, visible: B, writable: B })) }),
  EventInput: o({
    title: S, start: d(S, 'Data e ora ISO, o solo la data se dura tutto il giorno.', 'ISO date and time, or just the date if it lasts all day.'), end: S, 'allDay?': B,
    tz: { type: 'string', example: 'Europe/Rome' }, 'location?': S, 'description?': S, 'repeat?': nul(uno('daily', 'weekly', 'monthly', 'yearly')), 'repeatUntil?': nul({ type: 'string', format: 'date' }),
    'changeRepeat?': d(B, 'Su un evento che c’è già: vale la ripetizione scritta qui.', 'On an existing event: the repetition written here applies.'),
    'reminders?': d(REMINDERS, 'Minuti prima dell’inizio. Senza, restano quelli che ha.', 'Minutes before the start. Without it, the ones it has stay.'),
    'guests?': d(list(S), 'Indirizzi da invitare: ricevono una mail. Senza, restano quelli che ha.', 'Addresses to invite: they get a mail. Without it, the ones it has stay.'),
    'from?': d(S, 'Casella da cui partono gli inviti.', 'Mailbox the invitations leave from.'),
  }),
  Guest: o({ address: S, name: S, state: uno('accepted', 'declined', 'tentative', 'waiting') }),
  Place: o({ title: S, detail: S, address: d(S, 'Tutto su una riga, da scrivere nell’evento.', 'All on one line, to write in the event.') }),
  EventProposal: o({ title: S, start: d(S, 'Vuoto se nel testo non c’è un giorno.', 'Empty if the text has no day.'), end: S, allDay: B, location: S, description: S }),
  Invite: o({
    checked: d(B, 'Tutti i calendari hanno detto se ce l’hanno già.', 'Every calendar said whether it already has it.'),
    events: list(o({
      uid: S, title: S, start: S, end: S, allDay: B, location: S, description: S, recurring: B, organizer: nul(S), guests: list(ref('Guest')), join: nul(S), cancelled: B,
      asks: d(B, 'Chi l’ha mandato aspetta una risposta.', 'Whoever sent it expects an answer.'),
      reply: d(nul(ref('Guest')), 'È la risposta di un invitato a un invito nostro.', 'It’s a guest’s answer to an invitation of ours.'),
      answer: d(uno('accepted', 'declined', 'tentative', ''), 'Che cosa si è già risposto.', 'What was already answered.'),
      saved: d(nul(o({ calendarId: S, calendar: S, start: S, end: S, allDay: B, same: B })), 'Dov’è già; `same`: da allora non è cambiato niente.', 'Where it already is; `same`: nothing has changed since then.'),
    })),
  }),
  InviteResult: o({ added: I, updated: I, removed: I }),
  EventTarget: d(o({ calendarId: S, href: S, 'etag?': nul(S), 'recurrenceId?': nul(S), 'occurrence?': d(S, 'Inizio della singola volta toccata.', 'Start of the occurrence touched.') }), 'Quale evento: i valori vengono da GET /api/events.', 'Which event: the values come from GET /api/events.'),
  Events: o({
    events: list(o({
      calendarId: S, href: S, etag: nul(S), editable: B, uid: S, title: S, start: S, end: d(S, 'Se dura tutto il giorno è il giorno dopo l’ultimo.', 'If it lasts all day, it’s the day after the last.'), allDay: B, location: S, description: S, tentative: B,
      recurring: B, repeat: nul(uno('daily', 'weekly', 'monthly', 'yearly', 'custom')), repeatUntil: nul(S), recurrenceId: nul(S), organizer: nul(S), attendees: list(S), guests: list(ref('Guest')), reminders: list(I),
      join: d(nul(S), 'Indirizzo della riunione online, se c’è.', 'Address of the online meeting, if there is one.'),
    })),
    errors: list(o({ calendarId: S, name: S, error: S })), 'stale?': B,
  }),

  Session: o({ id: S, current: d(B, 'È quella che sta chiedendo.', 'It’s the one asking.'), createdAt: TIME, lastUsed: TIME, userAgent: S, ip: S }),
  SecurityEvent: o({ id: I, at: TIME, kind: { type: 'string', example: 'login' }, failed: B, ip: S, userAgent: S, detail: S }),
  Passkeys: o({ available: d(B, 'Servono un nome di dominio: con un indirizzo IP è falso.', 'They need a domain name: with an IP address it’s false.'), passkeys: list(o({ id: S, name: S, createdAt: TIME, lastUsed: nul(TIME) })) }),
  AssistantScope: uno('mail:read', 'mail:organize', 'mail:draft', 'mail:send', 'calendar:read', 'calendar:write'),
  Assistant: o({ id: S, name: S, scopes: list(ref('AssistantScope')), accounts: d(nul(list(S)), 'null: tutte le caselle.', 'null: every mailbox.'), createdAt: TIME, expiresAt: nul(TIME), lastUsed: nul(TIME), lastIp: nul(S) }),
  AssistantEvent: o({ id: I, at: TIME, assistant: S, tool: S, mailbox: S, detail: S, failed: B, times: I }),

  UserLimits: d(o({ 'accounts?': nul({ type: 'integer', maximum: 50 }), 'sends?': d(nul(I), 'Messaggi al giorno.', 'Messages a day.'), 'cache?': d(nul(I), 'MB di posta tenuta pronta.', 'MB of mail kept ready.') }), '0: senza limite. null: come tutti gli altri.', '0: no limit. null: like everyone else.'),
  ServerUsers: o({
    users: list(o({
      id: S, name: S, createdAt: TIME, lastSeen: nul(TIME), twoFactor: B, role: ref('ServerRole'), me: B, accounts: I, sends: d(I, 'Oggi.', 'Today.'), cache: d(I, 'In byte.', 'In bytes.'),
      limits: d(ref('UserLimits'), 'Quelli che valgono.', 'Those that apply.'), ownLimits: d(ref('UserLimits'), 'Quelli scelti solo per questo utente.', 'Those chosen for this user alone.'),
    })),
    invites: list(o({ id: S, note: S, createdAt: TIME, expiresAt: TIME })), limits: ref('UserLimits'),
  }),
  Link: o({ url: d(S, 'Si vede solo adesso: vale una volta.', 'Only seen now: it works once.'), expiresAt: TIME }),
  ServerOauth: o({ provider: PROVIDER, clientId: nul(S), fixed: d(B, 'Viene dalla configurazione del server: da qui non si cambia.', 'Comes from the server’s configuration: it can’t be changed from here.'), redirect: d(S, 'L’indirizzo di ritorno da scrivere da Google o Microsoft.', 'The return address to register with Google or Microsoft.') }),
  ServerVersion: o({ version: S, check: d(B, 'Lo chiede a GitHub una volta al giorno.', 'It asks GitHub once a day.'), checkedAt: nul(TIME), newer: nul(S), notes: S }),
  Transfer: o({
    id: S, kind: uno('export', 'import'), accountId: S, name: d(S, 'Nome del file.', 'File name.'), state: uno('running', 'done', 'failed', 'cancelled'), error: nul(S), done: d(I, 'Messaggi fatti.', 'Messages done.'),
    skipped: d(I, 'C’erano già.', 'Already there.'), failed: I, folder: d(S, 'La cartella a cui è arrivato.', 'The folder it is at.'), percent: I,
  }),
};
