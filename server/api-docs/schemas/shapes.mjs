// The shapes the API exchanges. Same names as webui/shared/types.ts, where there is one.
// `t(italian, english)` is a text in both languages: build.mjs keeps one of them in each file.

export const t = (it, en) => ({ it, en });
/** A schema with its explanation. A reference can't carry one by itself in OpenAPI 3.0. */
export const d = (schema, it, en) =>
  schema.$ref ? { allOf: [schema], description: t(it, en) } : { ...schema, description: t(it, en) };
export const S = { type: 'string' };
export const I = { type: 'integer' };
export const B = { type: 'boolean' };
export const TIME = { type: 'string', format: 'date-time', example: '2026-12-28T09:30:00.000Z' };
export const single = (...values) => ({ type: 'string', enum: values });
export const list = (items) => ({ type: 'array', items });
export const nul = (schema) =>
  schema.$ref
    ? { allOf: [schema], nullable: true }
    : { ...schema, nullable: true, ...(schema.enum ? { enum: [...schema.enum, null] } : {}) };
export const ref = (name) => ({ $ref: `#/components/schemas/${name}` });
/** An object: keys ending with "?" may be missing. */
export const o = (props) => {
  const required = Object.keys(props).filter((k) => !k.endsWith('?'));
  return {
    type: 'object',
    ...(required.length ? { required } : {}),
    properties: Object.fromEntries(Object.entries(props).map(([k, v]) => [k.replace(/\?$/, ''), v])),
  };
};
export const more = (base, props) => ({ allOf: [ref(base), o(props)] });

export const COLOR = { type: 'string', pattern: '^#[0-9a-fA-F]{6}$', example: '#0a64f0' };
export const TLS = single('tls', 'starttls', 'none');
export const CATEGORY = single('person', 'notification', 'newsletter');
export const PROVIDER = single('google', 'microsoft');
export const PASSWORD = { type: 'string', format: 'password' };
/** Minutes before the start; negative: during an all-day event. */
export const REMINDERS = { type: 'array', maxItems: 5, items: { type: 'integer', minimum: -1440, maximum: 40320 } };
export const DAY = nul({ type: 'string', format: 'date' });
export const accountError = list(o({ accountId: S, error: S }));
