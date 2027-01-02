// Assistants that connect by themselves (OAuth 2.1). What each row means is in ../paths.mjs.
import { t, d, S, I, B, single, list, nul, ref, o, PASSWORD } from '../schemas.mjs';

export const assistants = [
  {
    name: t('Assistenti che si collegano da soli', 'Assistants that connect by themselves'),
    about: t(
      'ChatGPT, Claude e gli altri chiedono il permesso con OAuth 2.1, come vuole la specifica MCP: si registrano, mandano l’utente su Posta a dire sì, e ritirano un gettone per `/mcp`.',
      'ChatGPT, Claude and the others ask for the permission with OAuth 2.1, as the MCP specification wants: they register, send the user to Posta to say yes, and collect a token for `/mcp`.',
    ),
    ops: [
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
    ],
  },
];
