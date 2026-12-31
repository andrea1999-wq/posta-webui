// Writes the description of the API from schemas.mjs and paths.mjs: `node server/api-docs/build.mjs`, after every change.
// Out come server/src/http/openapi/{it,en}.json, which the server answers with, and docs/api/README{.it,}.md, to read on GitHub.
import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { groups } from './paths.mjs';
import { ref, schemas, t } from './schemas.mjs';

const root = new URL('../../', import.meta.url);
/** The server writes its own number in its place, so a new version doesn't mean writing these files again. */
const VERSION = 'latest';

const about = t(
  `Le API del server di Posta: le stesse che usano il sito e le app per Android e PC.

**Entrare.** Si entra con \`POST /auth/password/login\`, che dà un cookie di sessione: \`__Host-posta\` con HTTPS, \`posta\` senza. Vale 30 giorni dall'ultimo uso, al massimo 90 in tutto.

**L'intestazione \`x-posta: 1\`** serve in ogni richiesta che cambia qualcosa (POST, PUT, DELETE): senza, la risposta è 403. Un altro sito non può aggiungerla.

**Lingua.** \`x-lingua: it\`, \`en\` o \`de\` sceglie la lingua dei messaggi.

**Errori.** Sempre JSON con \`error\`, un testo che si può mostrare. Gli orari sono ISO 8601 in UTC, salvo dove è scritto altro.

**Attenzione.** Sono fatte per i programmi di Posta e possono cambiare da una versione all'altra. Per collegare un assistente c'è \`/mcp\`.`,
  `The API of the Posta server: the same one used by the website and by the Android and PC apps.

**Signing in.** \`POST /auth/password/login\` gives a session cookie: \`__Host-posta\` over HTTPS, \`posta\` without. It lasts 30 days from the last use, 90 at most.

**The \`x-posta: 1\` header** is needed in every request that changes something (POST, PUT, DELETE): without it the answer is 403. Another site can't add it.

**Language.** \`x-lingua: it\`, \`en\` or \`de\` chooses the language of the messages.

**Errors.** Always JSON with \`error\`, a text that can be shown. Times are ISO 8601 in UTC, unless stated otherwise.

**Careful.** It's made for Posta's own programs and may change from one version to the next. To connect an assistant there is \`/mcp\`.`,
);

const ERRORS = {
  400: t('Richiesta non valida.', 'Invalid request.'),
  401: t('Accesso non effettuato, o credenziali sbagliate.', 'Not signed in, or wrong credentials.'),
  403: t('Non permesso, o manca `x-posta: 1`.', 'Not allowed, or `x-posta: 1` is missing.'),
  404: t('Non esiste, o è di un altro utente.', 'It doesn’t exist, or belongs to another user.'),
  409: t(
    'Non va d’accordo con lo stato attuale. Con `stale` la cartella è cambiata: rileggi l’elenco.',
    'It conflicts with the current state. With `stale` the folder changed: read the list again.',
  ),
  410: t(
    'Troppo tardi: il messaggio è già partito o sta partendo.',
    'Too late: the message already left or is leaving.',
  ),
  413: t('Troppo grande.', 'Too large.'),
  415: t('Non è un PDF.', 'Not a PDF.'),
  429: t('Troppe richieste o tentativi.', 'Too many requests or attempts.'),
  503: t('Il servizio dei file non risponde in questo momento.', 'The file service isn’t answering right now.'),
  502: t(
    'Il server di posta (o l’altro servizio) ha risposto male o non risponde.',
    'The mail server (or the other service) answered badly or not at all.',
  ),
  504: t('Il server di posta impiega troppo.', 'The mail server takes too long.'),
};
const WHO = {
  manager: t('Solo proprietario e gestori.', 'Owner and managers only.'),
  owner: t('Solo il proprietario.', 'Owner only.'),
};

const join = (...texts) =>
  t(
    ...['it', 'en'].map((l) =>
      texts
        .filter(Boolean)
        .map((x) => x[l])
        .join('\n\n'),
    ),
  );
const parameters = (where, props = {}) =>
  Object.entries(props).map(([k, s]) => {
    const { description, ...schema } = s;
    return {
      name: k.replace(/\?$/, ''),
      in: where,
      required: !k.endsWith('?'),
      ...(description ? { description } : {}),
      schema,
    };
  });
const json = (schema) => ({ 'application/json': { schema } });
const answer = (text, content) => ({ description: text, ...(content ? { content } : {}) });

export function errorsOf([method, , , x]) {
  const l = new Set(x.err);
  if (!x.open) l.add(401);
  if ((method !== 'get' && !x.bearer && !x.noHeader) || x.who || x.needHeader) l.add(403);
  if (x.body || x.form || (x.q && Object.keys(x.q).length)) l.add(400);
  return [...l].sort((a, b) => a - b);
}
function operation(op, tag) {
  const [method, path, summary, x] = op;
  const header = (method !== 'get' && !x.bearer && !x.noHeader) || x.needHeader;
  const body = x.body
    ? json(x.body)
    : x.form
      ? {
          'multipart/form-data': {
            schema: {
              type: 'object',
              required: ['payload'],
              properties: {
                payload: ref('ComposePayload'),
                files: { type: 'array', items: { type: 'string', format: 'binary' } },
              },
            },
            encoding: { payload: { contentType: 'application/json' } },
          },
        }
      : x.urlencoded
        ? { 'application/x-www-form-urlencoded': { schema: x.urlencoded } }
        : x.raw
          ? { 'application/octet-stream': { schema: { type: 'string', format: 'binary' } } }
          : null;
  const good = t('Fatto.', 'Done.');
  const responses = x.socket
    ? { 101: answer(t('Il canale è aperto.', 'The channel is open.')) }
    : x.redirect
      ? {
          303: answer(
            t(
              'Rimanda alla pagina di Posta, con il cookie di sessione.',
              'Redirects to Posta’s page, with the session cookie.',
            ),
          ),
        }
      : {
          200: {
            ...answer(
              x.cookie
                ? t('Fatto: la risposta porta il cookie di sessione.', 'Done: the answer carries the session cookie.')
                : good,
              x.file
                ? {
                    [x.file]: {
                      schema: x.file.startsWith('text/') ? { type: 'string' } : { type: 'string', format: 'binary' },
                    },
                  }
                : json(x.res),
            ),
            ...(x.cookie ? { headers: { 'Set-Cookie': { schema: { type: 'string' } } } } : {}),
          },
        };
  if (x.accepted)
    responses[202] = answer(
      t('Ricevuta: era un avviso, senza risposta.', 'Received: it was a notice, with no answer.'),
    );
  for (const c of errorsOf(op)) responses[c] = answer(ERRORS[c], json(x.bearer ? { type: 'object' } : ref('Error')));
  const p = [
    ...parameters('path', x.p),
    ...parameters('query', x.q),
    ...(header ? [{ $ref: '#/components/parameters/XPosta' }] : []),
  ];
  return {
    tags: [tag],
    operationId: `${method}${path.replace(/[{}]/g, '').replace(/[^a-zA-Z0-9]+(.)/g, (_, c) => c.toUpperCase())}`,
    summary,
    ...(x.why || x.who ? { description: join(x.who && WHO[x.who], x.why) } : {}),
    ...(p.length ? { parameters: p } : {}),
    ...(body ? { requestBody: { required: true, content: body } } : {}),
    responses,
    security: x.open ? [] : [x.bearer ? { assistant: [] } : { session: [] }],
    // Whether the page inside Posta may run it: only what reads.
    'x-posta-try': method === 'get' && !x.dry,
  };
}

/** Keeps one language of every text. */
const inOne = (x, l) =>
  Array.isArray(x)
    ? x.map((y) => inOne(y, l))
    : x && typeof x === 'object'
      ? typeof x.it === 'string' && typeof x.en === 'string'
        ? x[l]
        : Object.fromEntries(Object.entries(x).map(([k, v]) => [k, inOne(v, l)]))
      : x;

export function openapi(l) {
  const paths = {};
  for (const g of groups) for (const op of g.ops) (paths[op[1]] ??= {})[op[0]] = operation(op, g.name);
  return inOne(
    {
      openapi: '3.0.3',
      info: {
        title: t('API di Posta', 'Posta API'),
        version: VERSION,
        description: about,
        license: { name: 'AGPL-3.0', url: 'https://www.gnu.org/licenses/agpl-3.0.html' },
      },
      servers: [{ url: '/' }],
      tags: groups.map((g) => ({ name: g.name, description: g.about })),
      paths,
      components: {
        schemas,
        parameters: {
          XPosta: {
            name: 'x-posta',
            in: 'header',
            required: true,
            description: t(
              'Sempre 1: ferma le richieste partite da altri siti.',
              'Always 1: stops requests started by other sites.',
            ),
            schema: { type: 'string', enum: ['1'] },
          },
        },
        securitySchemes: {
          session: {
            type: 'apiKey',
            in: 'cookie',
            name: '__Host-posta',
            description: t('Il cookie dato all’accesso.', 'The cookie given when signing in.'),
          },
          assistant: {
            type: 'http',
            scheme: 'bearer',
            description: t(
              'Il gettone creato in Impostazioni, Assistenti.',
              'The token created in Settings, Assistants.',
            ),
          },
        },
      },
    },
    l,
  );
}

// ---- the page to read on GitHub ---------------------------------------------------------------------

const WORDS = {
  it: {
    other: '[English](README.md) · **Italiano**',
    made: 'Questa pagina è generata: si cambia `server/api-docs`, poi `node server/api-docs/build.mjs`.',
    where:
      'La stessa descrizione, in formato OpenAPI: [`it.json`](../../server/src/openapi/it.json), da aprire con Swagger, Postman e simili. Dentro Posta sta in Impostazioni, Assistenti, "Documentazione delle API", dove le chiamate che leggono si possono anche provare.',
    send: 'Manda',
    gets: 'Riceve',
    errors: 'Errori',
    open: 'Senza accesso.',
    shapes: 'Forme dei dati',
    field: 'Campo',
    type: 'Tipo',
    what: 'Che cos’è',
    optional: 'facoltativo',
    or: 'oppure',
    file: 'file',
    listOf: (x) => `elenco di ${x}`,
    params: 'Parametri',
  },
  en: {
    other: '**English** · [Italiano](README.it.md)',
    made: 'This page is generated: change `server/api-docs`, then run `node server/api-docs/build.mjs`.',
    where:
      'The same description, in OpenAPI format: [`en.json`](../../server/src/openapi/en.json), to open with Swagger, Postman and the like. Inside Posta it is in Settings, Assistants, "API documentation", where the calls that only read can also be tried.',
    send: 'Send',
    gets: 'Get',
    errors: 'Errors',
    open: 'No sign-in needed.',
    shapes: 'Data shapes',
    field: 'Field',
    type: 'Type',
    what: 'What it is',
    optional: 'optional',
    or: 'or',
    file: 'file',
    listOf: (x) => `list of ${x}`,
    params: 'Parameters',
  },
};
function typeName(s, w) {
  const base = s.$ref
    ? ((n) => `[${n}](#${n.toLowerCase()})`)(s.$ref.split('/').pop())
    : s.allOf
      ? s.allOf.map((x) => typeName(x, w)).join(' + ')
      : s.oneOf
        ? s.oneOf.map((x) => typeName(x, w)).join(` ${w.or} `)
        : s.enum
          ? s.enum
              .filter((x) => x !== null)
              .map((x) => `\`${x}\``)
              .join(', ')
          : s.type === 'array'
            ? w.listOf(typeName(s.items, w))
            : s.properties
              ? `{ ${Object.entries(s.properties)
                  .map(([k, v]) => `${k}${s.required?.includes(k) ? '' : '?'}: ${typeName(v, w)}`)
                  .join('; ')} }`
              : s.format === 'binary'
                ? w.file
                : s.type;
  return s.nullable ? `${base} ${w.or} null` : base;
}
const cell = (s = '') => s.replace(/\|/g, '\\|').replace(/</g, '&lt;').replace(/\n+/g, ' ');
const row = (name, s, needed, w, text = s.description) =>
  `| \`${name}\`${needed ? '' : ` (${w.optional})`} | ${typeName(s, w).replace(/\|/g, '\\|')} | ${cell(text)} |`;
const table = (rows, w) => [`| ${w.field} | ${w.type} | ${w.what} |`, '|---|---|---|', ...rows, ''];

export function markdown(l) {
  const a = openapi(l);
  const w = WORDS[l];
  const anchor = (s) =>
    s
      .toLowerCase()
      .replace(/[^\p{L}\p{N} -]/gu, '')
      .replace(/ /g, '-');
  const out = [
    `# ${a.info.title}`,
    '',
    w.other,
    '',
    a.info.description,
    '',
    w.where,
    '',
    ...a.tags.map((g) => `- [${g.name}](#${anchor(g.name)}): ${g.description}`),
    `- [${w.shapes}](#${anchor(w.shapes)})`,
    '',
  ];
  for (const g of a.tags) {
    out.push(`## ${g.name}`, '', g.description, '');
    for (const [path, ops] of Object.entries(a.paths))
      for (const [method, op] of Object.entries(ops)) {
        if (op.tags[0] !== g.name) continue;
        out.push(`### ${op.summary}`, '', `\`${method.toUpperCase()} ${path}\``, '');
        if (op.description) out.push(op.description, '');
        if (!op.security.length) out.push(w.open, '');
        const p = (op.parameters ?? []).filter((x) => x.name);
        if (p.length)
          out.push(
            `**${w.params}**`,
            '',
            ...table(
              p.map((x) => row(x.name, x.schema, x.required, w, x.description)),
              w,
            ),
          );
        const body = Object.values(op.requestBody?.content ?? {})[0]?.schema;
        if (body?.properties)
          out.push(
            `**${w.send}**`,
            '',
            ...table(
              Object.entries(body.properties).map(([k, s]) => row(k, s, body.required?.includes(k), w)),
              w,
            ),
          );
        else if (body) out.push(`**${w.send}**: ${typeName(body, w)}`, '');
        const [type, res] = Object.entries(op.responses[200]?.content ?? {})[0] ?? [];
        if (res)
          out.push(`**${w.gets}**: ${type === 'application/json' ? typeName(res.schema, w) : `\`${type}\``}`, '');
        const errors = Object.keys(op.responses).filter((c) => c >= 400);
        if (errors.length) out.push(`**${w.errors}**: ${errors.join(', ')}`, '');
      }
  }
  out.push(`## ${w.shapes}`, '');
  for (const [name, s] of Object.entries(a.components.schemas)) {
    out.push(`### ${name}`, '');
    if (s.description) out.push(s.description, '');
    const parts = s.allOf ?? [s];
    const props = parts.flatMap((x) =>
      Object.entries(x.properties ?? {}).map(([k, v]) => row(k, v, x.required?.includes(k), w)),
    );
    const others = parts.filter((x) => x.$ref);
    if (others.length) out.push(`${others.map((x) => typeName(x, w)).join(' + ')} +`, '');
    if (props.length) out.push(...table(props, w));
    else if (s.oneOf) out.push(...s.oneOf.map((x) => `- ${typeName(x, w)}`), '');
    else out.push(typeName(s, w), '');
  }
  return `${[...out, '---', '', w.made].join('\n')}\n`;
}

/** Every file made from here, with what must be in it: a test compares them. */
export const files = () =>
  Object.fromEntries(
    ['it', 'en'].flatMap((l) => [
      [`server/src/http/openapi/${l}.json`, `${JSON.stringify(openapi(l), null, 1)}\n`],
      [`docs/api/README${l === 'en' ? '' : `.${l}`}.md`, markdown(l)],
    ]),
  );

if (process.argv[1] === fileURLToPath(import.meta.url))
  for (const [f, s] of Object.entries(files())) writeFileSync(new URL(f, root), s);
