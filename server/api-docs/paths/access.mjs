// Signing in, the user, security and the mailboxes. What each row means is in ../paths.mjs.
import { t, d, S, I, B, TIME, single, list, nul, ref, o, PASSWORD } from '../schemas.mjs';
import { OK, provider, id } from './common.mjs';

export const access = [
  {
    name: t('Accesso', 'Sign-in'),
    about: t(
      'Entrare e uscire. Chi entra riceve il cookie di sessione.',
      'Signing in and out. Whoever signs in gets the session cookie.',
    ),
    ops: [
      [
        'get',
        '/auth/methods',
        t('Come si può entrare', 'How one can sign in'),
        {
          open: true,
          res: o({
            password: B,
            registration: d(B, 'Adesso ci si può iscrivere.', 'Signing up is possible right now.'),
            registrationCode: d(
              B,
              'Il primo utente deve scrivere il codice di avvio, che sta nel registro del server.',
              'The first user must type the startup code, found in the server’s log.',
            ),
            passkey: B,
            oidc: nul(o({ label: S })),
            dev: B,
          }),
        },
      ],
      [
        'post',
        '/auth/password/login',
        t('Entra con nome e password', 'Sign in with name and password'),
        {
          open: true,
          body: o({
            username: S,
            password: PASSWORD,
            'code?': d(
              S,
              'Codice della verifica in due passaggi, o uno di recupero.',
              'Two-step verification code, or a recovery code.',
            ),
          }),
          res: OK,
          cookie: true,
          err: [401, 429],
          why: t(
            'Con la verifica in due passaggi attiva la prima risposta è 401 con `totpRequired`: si riprova aggiungendo `code`. Chi sbaglia troppe volte resta fuori per un tempo sempre più lungo (429).',
            'With two-step verification on, the first answer is 401 with `totpRequired`: try again adding `code`. Too many mistakes lock the caller out for longer and longer (429).',
          ),
        },
      ],
      [
        'post',
        '/auth/password/register',
        t('Crea un utente', 'Create a user'),
        {
          open: true,
          body: o({
            username: { type: 'string', minLength: 2, maxLength: 64 },
            password: { ...PASSWORD, minLength: 8 },
            'code?': d(S, 'Codice di avvio, per il primo utente.', 'Startup code, for the first user.'),
          }),
          res: OK,
          cookie: true,
          err: [403, 409, 429],
        },
      ],
      [
        'post',
        '/auth/logout',
        t('Esci da questo dispositivo', 'Sign out of this device'),
        { open: true, res: o({ redirect: S }) },
      ],
      [
        'post',
        '/auth/passkey/start',
        t('Comincia l’accesso con passkey', 'Start signing in with a passkey'),
        { open: true, res: o({ challenge: S, rpId: S }) },
      ],
      [
        'post',
        '/auth/passkey/login',
        t('Entra con la passkey', 'Sign in with the passkey'),
        {
          open: true,
          body: o({ id: S, clientData: S, authenticatorData: S, signature: S, 'userHandle?': nul(S) }),
          res: OK,
          cookie: true,
          err: [401, 429],
          why: t('I valori vengono da WebAuthn, in base64url.', 'The values come from WebAuthn, in base64url.'),
        },
      ],
      [
        'post',
        '/auth/app/code',
        t('Codice per collegare un’app', 'Code to connect an app'),
        {
          body: o({
            challenge: d(
              S,
              'SHA-256 del segreto dell’app, in base64url (PKCE).',
              'SHA-256 of the app’s secret, in base64url (PKCE).',
            ),
          }),
          res: o({ code: d(S, 'Vale due minuti e una volta sola.', 'Valid for two minutes and only once.') }),
        },
      ],
      [
        'post',
        '/auth/app/token',
        t('L’app entra con il codice', 'The app signs in with the code'),
        { open: true, body: o({ code: S, verifier: S }), res: OK, cookie: true, err: [401, 429] },
      ],
      [
        'post',
        '/auth/invite',
        t('Guarda un invito', 'Look at an invitation'),
        {
          open: true,
          body: o({ code: S }),
          res: o({
            username: d(
              nul(S),
              'Se c’è, il collegamento serve a rientrare in quell’utente.',
              'If present, the link gives access back to that user.',
            ),
            expiresAt: TIME,
          }),
          err: [404, 429],
        },
      ],
      [
        'post',
        '/auth/invite/accept',
        t('Accetta un invito', 'Accept an invitation'),
        {
          open: true,
          body: o({ code: S, 'username?': S, password: { ...PASSWORD, minLength: 8 } }),
          res: OK,
          cookie: true,
          err: [404, 409, 429],
        },
      ],
      [
        'get',
        '/auth/{provider}/ritorno',
        t('Ritorno da Google o Microsoft', 'Return from Google or Microsoft'),
        {
          open: true,
          dry: true,
          p: provider,
          q: { 'state?': S, 'code?': S, 'error?': S, 'error_description?': S },
          file: 'text/html',
          err: [400],
          why: t(
            'Ci arriva il browser dopo l’accesso sul loro sito: non si chiama a mano.',
            'The browser lands here after signing in on their site: not to be called by hand.',
          ),
        },
      ],
      [
        'post',
        '/auth/{provider}/ritorno',
        t('Conferma di chi è la casella', 'Confirm whose mailbox it is'),
        {
          open: true,
          noHeader: true,
          p: provider,
          urlencoded: o({ state: S, code: S }),
          file: 'text/html',
          err: [400],
          why: t('Lo manda la domanda "Di chi è questa Posta?".', 'Sent by the question "Whose Posta is this?".'),
        },
      ],
      [
        'get',
        '/auth/dev-login',
        t('Entra senza password (solo sviluppo)', 'Sign in without a password (development only)'),
        {
          open: true,
          dry: true,
          q: { 'user?': S },
          redirect: true,
          err: [403, 404],
          why: t(
            'Esiste solo con `POSTA_DEVELOPMENT`: su un server vero risponde 404.',
            'It only exists with `POSTA_DEVELOPMENT`: on a real server it answers 404.',
          ),
        },
      ],
    ],
  },
  {
    name: t('Utente e preferenze', 'User and preferences'),
    about: t('Chi sono e come voglio Posta.', 'Who I am and how I want Posta.'),
    ops: [
      [
        'get',
        '/api/me',
        t('Chi sono', 'Who I am'),
        {
          res: ref('Me'),
          why: t(
            'La prima chiamata da fare: dice se la sessione vale (401 se no), le preferenze e il ruolo.',
            'The first call to make: it tells whether the session is valid (401 if not), the preferences and the role.',
          ),
        },
      ],
      [
        'put',
        '/api/preferences',
        t('Salva le preferenze', 'Save the preferences'),
        {
          body: ref('Preferences'),
          res: ref('Preferences'),
          why: t(
            'Vanno mandate tutte: un campo che manca torna al valore di serie.',
            'Send them all: a missing field goes back to its default.',
          ),
        },
      ],
    ],
  },
  {
    name: t('Sicurezza', 'Security'),
    about: t(
      'Password, verifica in due passaggi, passkey e dispositivi.',
      'Password, two-step verification, passkeys and devices.',
    ),
    ops: [
      [
        'put',
        '/api/password',
        t('Cambia la password', 'Change the password'),
        {
          body: o({ current: PASSWORD, next: { ...PASSWORD, minLength: 8 } }),
          res: OK,
          err: [429],
          why: t(
            'Chiude gli altri dispositivi e toglie passkey e assistenti.',
            'Closes the other devices and removes passkeys and assistants.',
          ),
        },
      ],
      [
        'get',
        '/api/2fa',
        t('Stato della verifica in due passaggi', 'State of two-step verification'),
        { res: o({ enabled: B, recoveryCodes: d(I, 'Codici di recupero rimasti.', 'Recovery codes left.') }) },
      ],
      [
        'post',
        '/api/2fa/setup',
        t('Prepara la verifica in due passaggi', 'Prepare two-step verification'),
        {
          body: o({ password: PASSWORD }),
          res: o({ secret: S, uri: S, qr: d(S, 'Immagine come `data:`.', 'Picture as `data:`.') }),
          err: [429],
        },
      ],
      [
        'post',
        '/api/2fa/enable',
        t('Attivala con il primo codice', 'Turn it on with the first code'),
        {
          body: o({ code: S }),
          res: o({ recoveryCodes: d(list(S), 'Si vedono solo adesso.', 'Only seen now.') }),
          err: [429],
        },
      ],
      [
        'post',
        '/api/2fa/disable',
        t('Disattivala', 'Turn it off'),
        { body: o({ password: PASSWORD, code: S }), res: OK, err: [429] },
      ],
      ['get', '/api/passkeys', t('Le passkey', 'The passkeys'), { res: ref('Passkeys') }],
      [
        'post',
        '/api/passkeys/start',
        t('Comincia una passkey nuova', 'Start a new passkey'),
        {
          body: o({ password: PASSWORD, 'code?': S }),
          res: o({ challenge: S, rpId: S, userId: S, userName: S, exclude: list(S) }),
          err: [429],
        },
      ],
      [
        'post',
        '/api/passkeys',
        t('Salva la passkey', 'Save the passkey'),
        {
          body: o({
            name: { type: 'string', maxLength: 60 },
            id: S,
            clientData: S,
            authenticatorData: S,
            publicKey: S,
            alg: { type: 'integer', enum: [-7, -257] },
          }),
          res: ref('Passkeys'),
          err: [409],
        },
      ],
      [
        'delete',
        '/api/passkeys/{id}',
        t('Togli una passkey', 'Remove a passkey'),
        { p: id('Id della passkey.', 'Passkey id.'), res: ref('Passkeys'), err: [404] },
      ],
      ['get', '/api/sessions', t('I dispositivi collegati', 'The connected devices'), { res: list(ref('Session')) }],
      [
        'delete',
        '/api/sessions/{id}',
        t('Scollega un dispositivo', 'Disconnect a device'),
        { p: id('Id della sessione.', 'Session id.'), res: OK, err: [404] },
      ],
      [
        'post',
        '/api/sessions/revoke-others',
        t('Scollega tutti gli altri', 'Disconnect all the others'),
        { res: o({ closed: I }) },
      ],
      [
        'get',
        '/api/security-events',
        t('Attività recente', 'Recent activity'),
        {
          res: list(ref('SecurityEvent')),
          why: t(
            'Gli ultimi 100: accessi, tentativi falliti e cambi di sicurezza.',
            'The latest 100: sign-ins, failed attempts and security changes.',
          ),
        },
      ],
    ],
  },
  {
    name: t('Caselle', 'Mailboxes'),
    about: t(
      'Le caselle di posta collegate, con password o dal sito di Google e Microsoft.',
      'The connected mailboxes, with a password or from Google’s and Microsoft’s site.',
    ),
    ops: [
      [
        'get',
        '/api/accounts',
        t('Le mie caselle', 'My mailboxes'),
        {
          res: list(ref('Account')),
          why: t(
            'Le password non tornano mai indietro. L’`id` serve in quasi tutte le altre chiamate, come `accountId`.',
            'Passwords never come back. The `id` is needed in almost every other call, as `accountId`.',
          ),
        },
      ],
      [
        'post',
        '/api/accounts',
        t('Aggiungi una casella', 'Add a mailbox'),
        {
          body: ref('AccountInput'),
          res: ref('Account'),
          err: [502],
          why: t(
            'Prima di salvarla prova IMAP e SMTP. Oltre il limite dell’utente risponde 403.',
            'It tries IMAP and SMTP before saving. Beyond the user’s limit it answers 403.',
          ),
        },
      ],
      [
        'put',
        '/api/accounts/{id}',
        t('Cambia una casella', 'Change a mailbox'),
        { p: id('Id della casella.', 'Mailbox id.'), body: ref('AccountInput'), res: ref('Account'), err: [404, 502] },
      ],
      [
        'put',
        '/api/accounts/{id}/sound',
        t('Il suono della sua posta nuova', 'The sound of its new mail'),
        {
          p: id('Id della casella.', 'Mailbox id.'),
          body: o({
            sound: d(
              S,
              'Come in `accountSounds`; vuoto per quello del dispositivo.',
              'As in `accountSounds`; empty for the device’s.',
            ),
          }),
          res: ref('Preferences'),
          err: [404],
        },
      ],
      [
        'delete',
        '/api/accounts/{id}',
        t('Togli una casella', 'Remove a mailbox'),
        {
          p: id('Id della casella.', 'Mailbox id.'),
          res: OK,
          err: [404, 409],
          why: t(
            'Da Posta, non dal servizio: i messaggi restano dove sono. 409 se ha ancora messaggi in uscita.',
            'From Posta, not from the service: the messages stay where they are. 409 if it still has messages in the outbox.',
          ),
        },
      ],
      [
        'post',
        '/api/accounts/test',
        t('Prova i dati senza salvare', 'Try the settings without saving'),
        {
          body: o({
            account: ref('AccountInput'),
            'id?': d(
              nul(S),
              'Casella già salvata, per usare la sua password.',
              'A saved mailbox, to use its password.',
            ),
          }),
          res: OK,
          err: [404, 502],
        },
      ],
      [
        'post',
        '/api/accounts/discover',
        t('Trova i server dall’indirizzo', 'Find the servers from the address'),
        { body: o({ email: S }), res: o({ found: nul(ref('DiscoveredServers')) }), err: [429] },
      ],
      [
        'post',
        '/api/oauth/{provider}/start',
        t('Collega da Google o Microsoft', 'Connect through Google or Microsoft'),
        {
          p: provider,
          body: o({
            'email?': S,
            'displayName?': S,
            'color?': d(S, 'Obbligatorio per una casella.', 'Required for a mailbox.'),
            'calendar?': d(
              B,
              'I calendari invece della posta (solo Google).',
              'The calendars instead of the mail (Google only).',
            ),
            'files?': d(B, 'Drive o OneDrive.', 'Drive or OneDrive.'),
          }),
          res: o({ id: S, url: d(S, 'Da aprire nel browser.', 'To open in the browser.') }),
          err: [404],
        },
      ],
      [
        'get',
        '/api/oauth/{provider}/start/{id}',
        t('A che punto è il collegamento', 'How the connection is going'),
        {
          p: { ...provider, ...id('Quello dato da start.', 'The one given by start.') },
          res: o({ state: single('wait', 'done', 'error'), 'accountId?': S, 'warning?': nul(S), 'error?': S }),
          err: [404],
        },
      ],
    ],
  },
];
