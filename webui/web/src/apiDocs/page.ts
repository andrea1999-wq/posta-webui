// The documentation of the API (/api-docs/): Swagger UI over the description given by the server, which wants a signed-in user.
import SwaggerUIBundle from 'swagger-ui-dist/swagger-ui-es-bundle.js';
import 'swagger-ui-dist/swagger-ui.css';
import './page.css';
import { CURRENT_LANGUAGE } from '../core/language';
import { canTry, checked, docLang } from './rules';

const lang = docLang(new URLSearchParams(location.search).get('lang'), CURRENT_LANGUAGE);
const TEXTS = {
  it: {
    back: 'Torna a Posta',
    other: 'English',
    note: 'Con «Try it out» si provano solo le chiamate che leggono, sulla tua posta vera. Le altre sono spiegate, ma da qui non partono.',
    signIn: 'Per vedere questa pagina entra in Posta, poi torna qui.',
    wrong: 'Non riesco a caricare la documentazione. Riprova fra poco.',
  },
  en: {
    back: 'Back to Posta',
    other: 'Italiano',
    note: 'With “Try it out” only the calls that read can be run, on your real mail. The others are explained, but can’t be sent from here.',
    signIn: 'To see this page sign in to Posta, then come back here.',
    wrong: 'The documentation can’t be loaded. Try again shortly.',
  },
}[lang];

const element = (tag: string, text: string, attributes: Record<string, string> = {}) => {
  const e = document.createElement(tag);
  e.textContent = text;
  for (const [k, v] of Object.entries(attributes)) e.setAttribute(k, v);
  return e;
};
document.documentElement.lang = lang;
const dark = matchMedia('(prefers-color-scheme: dark)');
const paint = () => document.documentElement.classList.toggle('dark-mode', dark.matches);
paint();
dark.addEventListener('change', paint);

document
  .getElementById('testata')!
  .append(
    element('a', TEXTS.back, { href: '/' }),
    element('a', TEXTS.other, { href: `?lang=${lang === 'it' ? 'en' : 'it'}`, lang: lang === 'it' ? 'en' : 'it' }),
  );
const main = document.getElementById('api')!;

async function start() {
  const r = await fetch(`/api/openapi.json?lang=${lang}`, {
    credentials: 'same-origin',
    headers: { 'x-lingua': lang },
  });
  if (r.status === 401) return main.replaceChildren(element('p', TEXTS.signIn, { class: 'avviso' }));
  if (!r.ok) throw new Error(String(r.status));
  const spec = await r.json();
  const swagger = element('div', '');
  main.replaceChildren(element('p', TEXTS.note, { class: 'avviso' }), swagger);
  SwaggerUIBundle({
    domNode: swagger,
    spec,
    deepLinking: true,
    filter: true,
    // Over a hundred calls: first the groups.
    docExpansion: 'none',
    defaultModelsExpandDepth: 0,
    displayRequestDuration: true,
    // Swagger's own service would be told the address of this server.
    validatorUrl: null,
    requestInterceptor: (q: { url: string; method?: string; headers?: Record<string, string> }) =>
      checked(q, location.origin, lang),
    plugins: [
      {
        statePlugins: {
          spec: {
            wrapSelectors: {
              allowTryItOutFor: () => (_: unknown, path: string, method: string) => canTry(spec, path, method),
            },
          },
        },
        // The session cookie is already in the browser and can't be typed: the padlocks would only confuse.
        wrapComponents: { authorizeBtn: () => () => null, authorizeOperationBtn: () => () => null },
      },
    ],
  });
}
start().catch(() => main.replaceChildren(element('p', TEXTS.wrong, { class: 'avviso', role: 'alert' })));
