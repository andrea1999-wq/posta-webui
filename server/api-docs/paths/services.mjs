// Pictures, calendars, alerts, assistants and the management of the server. What each row means is in ../paths.mjs.
import { t, d, S, I, B, TIME, single, list, nul, ref, o, PASSWORD } from '../schemas.mjs';
import { OK, provider, id, REF, WHICH, FLAG, ZONE, INVITE } from './common.mjs';

export const services = [
  {
    name: t('Immagini e pixel spia', 'Images and tracking pixels'),
    about: t(
      'Di chi si mostrano le immagini e chi può sapere quando si apre un messaggio.',
      'Whose images are shown and who may know when a message is opened.',
    ),
    ops: [
      [
        'get',
        '/api/image-domains',
        t('Domini con immagini sempre visibili', 'Domains whose images are always shown'),
        { res: list(ref('DomainName')) },
      ],
      [
        'post',
        '/api/image-domains',
        t('Aggiungi un dominio', 'Add a domain'),
        { body: o({ domain: S }), res: list(ref('DomainName')) },
      ],
      [
        'delete',
        '/api/image-domains/{dominio}',
        t('Togli un dominio', 'Remove a domain'),
        { p: { dominio: d(S, 'Il dominio.', 'The domain.') }, res: list(ref('DomainName')), err: [404] },
      ],
      ['get', '/api/pixel-allowed', t('Chi può usare i pixel spia', 'Who may use tracking pixels'), { res: list(S) }],
      [
        'post',
        '/api/pixel-allowed',
        t('Permettili a qualcuno', 'Allow them to someone'),
        { body: o({ who: d(S, 'Indirizzo o dominio.', 'Address or domain.') }), res: list(S) },
      ],
      [
        'delete',
        '/api/pixel-allowed/{address}',
        t('Togli il permesso', 'Take the permission away'),
        { p: { address: d(S, 'Indirizzo o dominio.', 'Address or domain.') }, res: list(S) },
      ],
    ],
  },
  {
    name: t('Calendari', 'Calendars'),
    about: t('CalDAV, indirizzi iCal in sola lettura e Google.', 'CalDAV, read-only iCal addresses and Google.'),
    ops: [
      ['get', '/api/calendars', t('I miei calendari', 'My calendars'), { res: list(ref('CalendarSource')) }],
      [
        'put',
        '/api/calendars/{id}',
        t('Cambia nome, colore o visibilità', 'Change name, colour or visibility'),
        {
          p: id('Id del calendario.', 'Calendar id.'),
          body: o({
            name: { type: 'string', maxLength: 100 },
            color: { type: 'string', example: '#0a64f0' },
            visible: B,
          }),
          res: list(ref('CalendarSource')),
          err: [404],
        },
      ],
      [
        'post',
        '/api/calendar-sources',
        t('Collega un servizio', 'Connect a service'),
        {
          body: o({ kind: single('caldav', 'ics'), 'name?': S, url: S, 'user?': S, 'password?': PASSWORD }),
          res: list(ref('CalendarSource')),
          err: [429, 502],
          why: t(
            'Quelli di Google si collegano da /api/oauth/google/start con `calendar`.',
            'Google’s are connected through /api/oauth/google/start with `calendar`.',
          ),
        },
      ],
      [
        'delete',
        '/api/calendar-sources/{id}',
        t('Scollega un servizio', 'Disconnect a service'),
        { p: id('Id del servizio.', 'Service id.'), res: list(ref('CalendarSource')), err: [404] },
      ],
      [
        'post',
        '/api/calendar-sources/{id}/refresh',
        t('Rileggi i suoi calendari', 'Read its calendars again'),
        { p: id('Id del servizio.', 'Service id.'), res: list(ref('CalendarSource')), err: [404, 502] },
      ],
      [
        'get',
        '/api/events',
        t('Eventi di un periodo', 'Events in a period'),
        {
          q: {
            from: TIME,
            to: TIME,
            tz: { type: 'string', example: 'Europe/Rome' },
            'fast?': FLAG(
              'Subito quelli già pronti, se ci sono, con `stale`.',
              'Those already at hand, at once, with `stale`.',
            ),
          },
          res: ref('Events'),
          why: t('Quelli ripetuti arrivano già uno per volta.', 'Repeating ones already arrive one at a time.'),
        },
      ],
      [
        'post',
        '/api/events',
        t('Crea un evento', 'Create an event'),
        { body: o({ calendarId: S, event: ref('EventInput') }), res: o({ uid: S }), err: [404, 502] },
      ],
      [
        'put',
        '/api/events',
        t('Cambia un evento', 'Change an event'),
        { body: o({ target: ref('EventTarget'), event: ref('EventInput') }), res: OK, err: [404, 409, 502] },
      ],
      [
        'post',
        '/api/events/delete',
        t('Elimina un evento', 'Delete an event'),
        {
          body: o({
            target: ref('EventTarget'),
            'single?': d(B, 'Solo quella volta, le altre restano.', 'Only that occurrence, the others stay.'),
            tz: S,
          }),
          res: OK,
          err: [404, 409, 502],
        },
      ],
      [
        'get',
        '/api/events/search',
        t('Cerca fra gli eventi', 'Search the events'),
        {
          q: { q: { type: 'string', maxLength: 200 }, tz: ZONE },
          res: ref('Events'),
          why: t(
            'Da un anno fa a fra un anno, nel titolo, nel luogo, nelle note e fra gli invitati. Di una serie solo la prossima volta.',
            'From a year ago to a year from now, in title, place, notes and guests. Of a series only the next time.',
          ),
        },
      ],
      [
        'get',
        '/api/places',
        t('Cerca un luogo', 'Search for a place'),
        {
          q: { q: { type: 'string', maxLength: 200, example: 'Colosseo Roma' } },
          res: o({
            available: d(
              B,
              'false: chi gestisce il server l’ha spenta.',
              'false: whoever runs the server turned it off.',
            ),
            places: list(ref('Place')),
          }),
          err: [429, 502],
          why: t(
            'Dati di OpenStreetMap. Chiede il server, non il browser. Sotto i tre caratteri non cerca.',
            'OpenStreetMap data. The server asks, not the browser. Below three characters it doesn’t search.',
          ),
        },
      ],
      [
        'get',
        '/api/message/event',
        t('Evento proposto da un messaggio', 'Event proposed from a message'),
        {
          q: { ...REF, tz: ZONE },
          res: ref('EventProposal'),
          err: [404, 409, 502],
          why: t(
            'Giorno, ora e luogo trovati nel testo. Non crea niente.',
            'Day, time and place found in the text. It creates nothing.',
          ),
        },
      ],
      [
        'get',
        '/api/invite',
        t('Leggi un invito', 'Read an invitation'),
        {
          q: {
            ...WHICH,
            tz: ZONE,
            'saved?': FLAG('Guarda anche se è già in un calendario.', 'Also look whether it’s already in a calendar.'),
          },
          res: ref('Invite'),
          err: [404, 409, 502],
          why: t('Un allegato .ics di un messaggio.', 'An .ics attached to a message.'),
        },
      ],
      [
        'post',
        '/api/invite',
        t('Metti un invito in calendario', 'Put an invitation in a calendar'),
        {
          body: o({
            message: INVITE,
            calendarId: d(
              S,
              'Vuoto se c’è già: si aggiorna dov’è.',
              'Empty if it’s already there: it’s updated where it is.',
            ),
          }),
          res: ref('InviteResult'),
          err: [404, 409, 502],
          why: t(
            'Senza rispondere a chi invita. Se era annullato, lo toglie.',
            'Without answering whoever invites. If it was cancelled, it’s removed.',
          ),
        },
      ],
      [
        'post',
        '/api/invite/answer',
        t('Rispondi a un invito', 'Answer an invitation'),
        {
          body: o({
            message: INVITE,
            answer: single('accepted', 'declined', 'tentative'),
            'calendarId?': d(
              nul(S),
              'Dove tenerlo; senza, parte solo la risposta.',
              'Where to keep it; without, only the answer leaves.',
            ),
          }),
          res: ref('InviteResult'),
          err: [404, 409, 502],
          why: t('La risposta parte per posta, da «In uscita».', 'The answer leaves by mail, through the outbox.'),
        },
      ],
      [
        'post',
        '/api/invite/file',
        t('Leggi un file .ics', 'Read an .ics file'),
        {
          body: o({
            content: d({ type: 'string', maxLength: 2097152 }, 'Il testo del file.', 'The text of the file.'),
            'tz?': ZONE,
            'saved?': d(
              { type: 'boolean' },
              'Guarda anche se è già in un calendario.',
              'Also look whether it’s already in a calendar.',
            ),
          }),
          res: ref('Invite'),
          err: [502],
          why: t(
            'Un file aperto dal dispositivo, non arrivato per posta: `asks` è sempre falso, perché non c’è una casella da cui rispondere.',
            'A file opened from the device, not received by mail: `asks` is always false, because there’s no mailbox to answer from.',
          ),
        },
      ],
      [
        'post',
        '/api/invite/file/keep',
        t('Metti in calendario un file .ics', 'Put an .ics file in a calendar'),
        {
          body: o({
            content: d({ type: 'string', maxLength: 2097152 }, 'Il testo del file.', 'The text of the file.'),
            'tz?': ZONE,
            calendarId: d(
              S,
              'Vuoto se c’è già: si aggiorna dov’è.',
              'Empty if it’s already there: it’s updated where it is.',
            ),
          }),
          res: ref('InviteResult'),
          err: [404, 409, 502],
        },
      ],
    ],
  },
  {
    name: t('Avvisi e tempo reale', 'Alerts and live updates'),
    about: t(
      'Notifiche del browser, canale delle app e WebSocket della pagina.',
      'Browser notifications, the apps’ channel and the page’s WebSocket.',
    ),
    ops: [
      [
        'get',
        '/api/ws',
        t('WebSocket della pagina', 'The page’s WebSocket'),
        {
          dry: true,
          socket: true,
          why: t(
            'Accetta solo la pagina di questo server (`Origin`); senza sessione si chiude con il codice 4401. Manda oggetti JSON con `type`: `hello`, `mailbox`, `reset`, `changed`, `threads`, `snoozeEnded`, `outbox`, `reads`, `readAll`. La pagina può mandare `{"type":"presence","active":true}`: finché è davanti agli occhi gli altri browser non ricevono notifiche.',
            'It only accepts this server’s own page (`Origin`); without a session it closes with code 4401. It sends JSON objects with `type`: `hello`, `mailbox`, `reset`, `changed`, `threads`, `snoozeEnded`, `outbox`, `reads`, `readAll`. The page may send `{"type":"presence","active":true}`: while it’s in front of the user the other browsers get no notifications.',
          ),
        },
      ],
      [
        'get',
        '/api/notifications',
        t('Canale degli avvisi per le app', 'Alert channel for the apps'),
        {
          dry: true,
          needHeader: true,
          q: {
            'da?': d(
              I,
              'Momento dell’ultimo avviso visto, in millisecondi: si ricevono quelli persi.',
              'Time of the last alert seen, in milliseconds: the missed ones arrive.',
            ),
            'battito?': d(
              { type: 'integer', minimum: 55, maximum: 300 },
              'Secondi fra un segno di vita e l’altro.',
              'Seconds between one sign of life and the next.',
            ),
            'appuntamenti?': d(
              { type: 'integer', enum: [1] },
              'Anche i promemoria degli appuntamenti (`event: true`): chi li chiede deve poterli spegnere.',
              'Also the reminders of the appointments (`event: true`): whoever asks for them must be able to turn them off.',
            ),
          },
          file: 'text/event-stream',
          why: t(
            'Resta aperto (Server-Sent Events): prima `pronto` con l’ora del server, poi un evento `avviso` per ogni notifica.',
            'It stays open (Server-Sent Events): first `pronto` with the server’s time, then an `avviso` event for each notification.',
          ),
        },
      ],
      [
        'get',
        '/api/push',
        t('Chiave per le notifiche del browser', 'Key for browser notifications'),
        { res: o({ publicKey: d(S, 'Chiave VAPID.', 'VAPID key.') }) },
      ],
      [
        'post',
        '/api/push/subscriptions',
        t('Iscrivi questo browser', 'Subscribe this browser'),
        { body: o({ endpoint: S, keys: o({ p256dh: S, auth: S }) }), res: OK },
      ],
      [
        'delete',
        '/api/push/subscriptions',
        t('Togli l’iscrizione', 'Remove the subscription'),
        { body: o({ endpoint: S }), res: OK },
      ],
      [
        'post',
        '/api/push/test',
        t('Manda una notifica di prova', 'Send a test notification'),
        { res: o({ delivered: I }) },
      ],
    ],
  },
  {
    name: t('Assistenti (MCP)', 'Assistants (MCP)'),
    about: t(
      'Claude, ChatGPT e altri programmi che usano Posta con un gettone: una chiave creata a mano, o il permesso chiesto da soli (OAuth).',
      'Claude, ChatGPT and other programs that use Posta with a token: a key created by hand, or the permission they ask for by themselves (OAuth).',
    ),
    ops: [
      [
        'post',
        '/mcp',
        t('L’indirizzo per gli assistenti', 'The address for assistants'),
        {
          bearer: true,
          body: o({
            jsonrpc: single('2.0'),
            'id?': { oneOf: [S, I] },
            method: { type: 'string', example: 'tools/list' },
            'params?': { type: 'object' },
          }),
          res: o({
            jsonrpc: S,
            id: { oneOf: [S, I] },
            'result?': { type: 'object' },
            'error?': o({ code: I, message: S }),
          }),
          accepted: true,
          why: t(
            'Model Context Protocol via HTTP (JSON-RPC 2.0), con `Authorization: Bearer <gettone>`. Il gettone decide che cosa si vede. Un messaggio inviato da qui aspetta un minuto in uscita.',
            'Model Context Protocol over HTTP (JSON-RPC 2.0), with `Authorization: Bearer <token>`. The token decides what can be seen. A message sent from here waits a minute in the outbox.',
          ),
        },
      ],
      [
        'get',
        '/api/assistants',
        t('Gli assistenti collegati', 'The connected assistants'),
        {
          res: o({
            url: d(S, 'L’indirizzo da dare all’assistente.', 'The address to give the assistant.'),
            tokens: list(ref('Assistant')),
          }),
        },
      ],
      [
        'post',
        '/api/assistants',
        t('Collega un assistente', 'Connect an assistant'),
        {
          body: o({
            name: { type: 'string', maxLength: 60 },
            scopes: list(ref('AssistantScope')),
            'accounts?': d(nul(list(S)), 'null: tutte le caselle.', 'null: every mailbox.'),
            'days?': d(
              nul({ type: 'integer', minimum: 1, maximum: 3650 }),
              'null: senza scadenza.',
              'null: no expiry.',
            ),
            password: PASSWORD,
          }),
          res: o({ token: d(S, 'Si vede solo adesso.', 'Only seen now.') }),
          err: [404, 429],
        },
      ],
      [
        'delete',
        '/api/assistants/{id}',
        t('Scollega un assistente', 'Disconnect an assistant'),
        { p: id('Id dell’assistente.', 'Assistant id.'), res: OK, err: [404] },
      ],
      [
        'get',
        '/api/assistants/activity',
        t('Che cosa hanno fatto', 'What they did'),
        { res: list(ref('AssistantEvent')) },
      ],
      [
        'get',
        '/api/assistants/request',
        t('Chi chiede di collegarsi', 'Who is asking to connect'),
        {
          dry: true,
          q: {
            client_id: S,
            redirect_uri: S,
            response_type: single('code'),
            code_challenge: S,
            code_challenge_method: single('S256'),
            'state?': S,
            'scope?': S,
            'resource?': S,
          },
          res: ref('AssistantRequest'),
          why: t(
            'Quello che un assistente scrive nell’indirizzo `/oauth/authorize` a cui manda l’utente (OAuth 2.1 con PKCE). La pagina lo mostra prima di chiedere il permesso.',
            'What an assistant writes in the `/oauth/authorize` address it sends the user to (OAuth 2.1 with PKCE). The page shows it before asking for the permission.',
          ),
        },
      ],
      [
        'post',
        '/api/assistants/grant',
        t('Dai il permesso a un assistente', 'Allow an assistant'),
        {
          body: o({
            request: d(
              { type: 'object' },
              'Gli stessi campi di /api/assistants/request.',
              'The same fields as /api/assistants/request.',
            ),
            scopes: list(ref('AssistantScope')),
            'accounts?': d(nul(list(S)), 'null: tutte le caselle.', 'null: every mailbox.'),
            'days?': d(
              nul({ type: 'integer', minimum: 1, maximum: 3650 }),
              'null: senza scadenza.',
              'null: no expiry.',
            ),
            password: PASSWORD,
          }),
          res: o({
            redirect: d(
              S,
              'Dove tornare: dall’assistente, con il permesso.',
              'Where to go back: to the assistant, with the permission.',
            ),
          }),
          err: [404, 429],
        },
      ],
      [
        'get',
        '/.well-known/oauth-protected-resource',
        t('Dove si chiede il permesso per /mcp', 'Where to ask for the permission for /mcp'),
        {
          open: true,
          res: o({ resource: S, authorization_servers: list(S), scopes_supported: list(S) }),
          why: t(
            'Per gli assistenti che si collegano da soli (RFC 9728). Lo stesso indirizzo sta nel rifiuto di /mcp.',
            'For assistants that connect by themselves (RFC 9728). The same address is in the refusal of /mcp.',
          ),
        },
      ],
      [
        'get',
        '/.well-known/oauth-protected-resource/mcp',
        t('Lo stesso, dove lo cerca chi parte da /mcp', 'The same, where those starting from /mcp look for it'),
        { open: true, res: o({ resource: S, authorization_servers: list(S), scopes_supported: list(S) }) },
      ],
      [
        'get',
        '/.well-known/oauth-authorization-server',
        t('Come si chiede il permesso', 'How to ask for the permission'),
        {
          open: true,
          res: o({
            issuer: S,
            authorization_endpoint: S,
            token_endpoint: S,
            registration_endpoint: S,
            code_challenge_methods_supported: list(S),
          }),
          why: t(
            'OAuth 2.1 (RFC 8414): solo codice con PKCE S256, senza segreti. L’utente dice sì su `/oauth/authorize`, una pagina di Posta.',
            'OAuth 2.1 (RFC 8414): only code with PKCE S256, no secrets. The user says yes on `/oauth/authorize`, a page of Posta.',
          ),
        },
      ],
      [
        'post',
        '/oauth/register',
        t('Un assistente si registra', 'An assistant registers'),
        {
          open: true,
          noHeader: true,
          body: o({ 'client_name?': { type: 'string', maxLength: 60 }, redirect_uris: list(S) }),
          res: o({ client_id: S, client_name: S, redirect_uris: list(S) }),
          err: [429],
          why: t(
            'Registrazione dinamica (RFC 7591), risponde 201. Gli indirizzi di ritorno devono essere https, o http su localhost. Non dà accesso a niente: serve il sì dell’utente.',
            'Dynamic registration (RFC 7591), answers 201. Return addresses must be https, or http on localhost. It gives access to nothing: the user’s yes is needed.',
          ),
        },
      ],
      [
        'post',
        '/oauth/token',
        t('Un assistente ritira o rinnova il gettone', 'An assistant collects or renews its token'),
        {
          open: true,
          noHeader: true,
          urlencoded: o({
            grant_type: single('authorization_code', 'refresh_token'),
            client_id: S,
            'code?': S,
            'code_verifier?': S,
            'redirect_uri?': S,
            'refresh_token?': S,
          }),
          res: o({ access_token: S, token_type: S, expires_in: I, refresh_token: S, scope: S }),
          err: [401, 429],
          why: t(
            'Il gettone dura un’ora; quello per rinnovarlo cambia a ogni uso, e il precedente vale ancora due minuti.',
            'The token lasts an hour; the one that renews it changes at every use, and the previous one is good for two more minutes.',
          ),
        },
      ],
      [
        'post',
        '/api/writing-help',
        t('Chiedi aiuto per scrivere, o un riassunto', 'Ask for help writing, or a summary'),
        {
          body: o({
            accountId: S,
            task: d(
              single('reply', 'improve', 'summary'),
              '`reply`: una risposta. `improve`: lo stesso testo, detto meglio. `summary`: il riassunto di `thread`.',
              '`reply`: a reply. `improve`: the same text, said better. `summary`: the summary of `thread`.',
            ),
            'written?': d(
              { type: 'string', maxLength: 40000 },
              'Che cosa c’è già di scritto.',
              'What is already written.',
            ),
            'wish?': { type: 'string', maxLength: 1000 },
            'about?': d(nul(ref('MessageRef')), 'Il messaggio a cui si risponde.', 'The message being answered.'),
            'thread?': d(
              list(ref('MessageRef')),
              'La conversazione da riassumere, dal più vecchio; contano gli ultimi 25.',
              'The conversation to sum up, from the oldest; the latest 25 count.',
            ),
          }),
          res: o({
            id: S,
            prompt: d(S, 'Che cosa dire all’assistente.', 'What to tell the assistant.'),
            url: d(
              S,
              'La pagina di Claude con la richiesta già scritta.',
              'Claude’s page with the request already written.',
            ),
          }),
          err: [404, 409],
          why: t(
            'Qui non gira nessun modello: la richiesta la legge un assistente collegato con il permesso di preparare bozze (409 se non ce n’è uno per questa casella), con gli strumenti `get_writing_request` e `answer_writing_request`. Resta in memoria per 30 minuti.',
            'No model runs here: the request is read by a connected assistant allowed to prepare drafts (409 if there is none for this mailbox), with the tools `get_writing_request` and `answer_writing_request`. It stays in memory for 30 minutes.',
          ),
        },
      ],
      [
        'get',
        '/api/writing-help/{id}',
        t('A che punto è', 'How far it is'),
        {
          p: id('Id della richiesta.', 'Request id.'),
          res: o({
            id: S,
            state: d(
              single('waiting', 'read', 'done'),
              '`waiting`: nessuno l’ha letta. `read`: l’assistente ci lavora. `done`: c’è il testo.',
              '`waiting`: nobody has read it. `read`: the assistant is at it. `done`: the text is there.',
            ),
            text: S,
            by: d(S, 'Il nome dell’assistente.', 'The assistant’s name.'),
          }),
          err: [404],
        },
      ],
      [
        'delete',
        '/api/writing-help/{id}',
        t('Lascia perdere', 'Never mind'),
        { p: id('Id della richiesta.', 'Request id.'), res: OK },
      ],
    ],
  },
  {
    name: t('Gestione del server', 'Managing the server'),
    about: t(
      'Utenti, inviti, limiti, accessi di Google e Microsoft, versione. Solo per chi gestisce.',
      'Users, invitations, limits, Google and Microsoft sign-in, version. Only for whoever manages it.',
    ),
    ops: [
      [
        'get',
        '/api/users',
        t('Gli utenti del server', 'The server’s users'),
        {
          who: 'manager',
          res: ref('ServerUsers'),
          why: t('Chi c’è e quanto usa, mai la sua posta.', 'Who is there and how much they use, never their mail.'),
        },
      ],
      [
        'post',
        '/api/users/invites',
        t('Invita qualcuno', 'Invite someone'),
        {
          who: 'manager',
          body: o({ 'note?': { type: 'string', maxLength: 60 } }),
          res: ref('Link'),
          why: t('Vale 7 giorni.', 'Valid for 7 days.'),
        },
      ],
      [
        'delete',
        '/api/users/invites/{id}',
        t('Ritira un invito', 'Withdraw an invitation'),
        { who: 'manager', p: id('Id dell’invito.', 'Invitation id.'), res: ref('ServerUsers') },
      ],
      [
        'put',
        '/api/users/limits',
        t('Limiti per tutti', 'Limits for everyone'),
        { who: 'owner', body: ref('UserLimits'), res: ref('ServerUsers') },
      ],
      [
        'put',
        '/api/users/{id}/limits',
        t('Limiti di un utente', 'Limits of one user'),
        {
          who: 'manager',
          p: id('Id dell’utente.', 'User id.'),
          body: ref('UserLimits'),
          res: ref('ServerUsers'),
          err: [404],
        },
      ],
      [
        'post',
        '/api/users/{id}/reset',
        t('Fai rientrare chi è rimasto fuori', 'Let someone locked out back in'),
        {
          who: 'manager',
          p: id('Id dell’utente.', 'User id.'),
          body: o({ password: d(PASSWORD, 'La propria.', 'Your own.') }),
          res: ref('Link'),
          err: [404, 429],
          why: t(
            'Un collegamento per scegliere una password nuova, valido un giorno.',
            'A link to choose a new password, valid for one day.',
          ),
        },
      ],
      [
        'post',
        '/api/users/{id}/role',
        t('Nomina o togli un gestore', 'Appoint or remove a manager'),
        {
          who: 'owner',
          p: id('Id dell’utente.', 'User id.'),
          body: o({ manager: B, password: PASSWORD }),
          res: ref('ServerUsers'),
          err: [404, 429],
        },
      ],
      [
        'post',
        '/api/users/{id}/owner',
        t('Cedi il server', 'Hand the server over'),
        {
          who: 'owner',
          p: id('Id dell’utente.', 'User id.'),
          body: o({ password: PASSWORD }),
          res: ref('ServerUsers'),
          err: [404, 409, 429],
          why: t('Solo il nuovo proprietario può restituirlo.', 'Only the new owner can give it back.'),
        },
      ],
      [
        'post',
        '/api/users/{id}/delete',
        t('Elimina un utente', 'Delete a user'),
        {
          who: 'manager',
          p: id('Id dell’utente.', 'User id.'),
          body: o({ password: PASSWORD }),
          res: ref('ServerUsers'),
          err: [404, 429],
          why: t(
            'Con tutto ciò che ha in Posta. Non si può annullare.',
            'With everything they have in Posta. It can’t be undone.',
          ),
        },
      ],
      [
        'get',
        '/api/server/oauth',
        t('Accessi di Google e Microsoft', 'Google and Microsoft sign-in'),
        { who: 'manager', res: list(ref('ServerOauth')) },
      ],
      [
        'put',
        '/api/server/oauth/{provider}',
        t('Accendine uno', 'Turn one on'),
        {
          who: 'manager',
          p: provider,
          body: o({ clientId: S, 'secret?': PASSWORD }),
          res: list(ref('ServerOauth')),
          err: [404],
          why: t('Il segreto non torna mai indietro.', 'The secret never comes back.'),
        },
      ],
      [
        'delete',
        '/api/server/oauth/{provider}',
        t('Spegnilo', 'Turn it off'),
        { who: 'manager', p: provider, res: list(ref('ServerOauth')), err: [404] },
      ],
      [
        'get',
        '/api/server/version',
        t('Versione, e se ce n’è una nuova', 'Version, and whether a newer one is out'),
        { who: 'manager', res: ref('ServerVersion') },
      ],
      [
        'put',
        '/api/server/version',
        t('Accendi o spegni il controllo', 'Turn the check on or off'),
        { who: 'manager', body: o({ check: B }), res: ref('ServerVersion') },
      ],
      [
        'post',
        '/api/server/version/check',
        t('Controlla adesso', 'Check now'),
        { who: 'manager', res: ref('ServerVersion'), err: [502] },
      ],
    ],
  },
  {
    name: t('Altro', 'Other'),
    about: t('Stato, questa descrizione e pagine pubbliche.', 'Health, this description and public pages.'),
    ops: [
      ['get', '/healthz', t('Il server è acceso?', 'Is the server up?'), { open: true, res: OK }],
      [
        'get',
        '/api/openapi.json',
        t('Questa descrizione', 'This description'),
        {
          q: {
            'lang?': d(
              single('it', 'en'),
              'Senza, la lingua di chi chiede; il tedesco riceve l’inglese.',
              'Without it, the language of whoever asks; German gets English.',
            ),
          },
          res: { type: 'object' },
          why: t('In formato OpenAPI 3.0.', 'In OpenAPI 3.0 format.'),
        },
      ],
      ['get', '/informazioni', t('Che cos’è Posta', 'What Posta is'), { open: true, file: 'text/html' }],
      ['get', '/privacy', t('Privacy', 'Privacy'), { open: true, file: 'text/html' }],
      ['get', '/condizioni', t('Condizioni', 'Terms'), { open: true, file: 'text/html' }],
    ],
  },
];
