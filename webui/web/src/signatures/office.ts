import { useQuery, useQueryClient } from '@tanstack/react-query';
import type { Office, OfficeField, OfficePeople, OfficeSignature, OfficeSignatureInput } from '../../../shared/types';
import { api } from '../core/api';
import { LOCALE, tr } from '../core/language';

/** What is known of a person, and what stands for it in the text: the server understands these names in the three languages. */
export const OFFICE_FIELDS: [OfficeField, string, string][] = [
  ['name', tr`Nome`, tr`nome`],
  ['role', tr`Ruolo`, tr`ruolo`],
  ['department', tr`Reparto`, tr`reparto`],
  ['company', tr`Azienda`, tr`azienda`],
  ['phone', tr`Telefono`, tr`telefono`],
  ['mobile', tr`Cellulare`, tr`cellulare`],
  ['website', tr`Sito web`, tr`sito`],
  ['address', tr`Indirizzo`, tr`indirizzo`],
];
export const mark = (name: string) => `{{${name}}}`;
export const FRESH: OfficeSignatureInput = {
  name: '',
  on: false,
  html: '<div><br></div>',
  design: null,
  place: 'instead',
  senders: [],
  except: [],
  towards: 'all',
  kind: 'all',
  from: null,
  until: null,
  clicks: false,
};

/** "@example.com, anna@example.com" as it's typed: commas, spaces or new lines. */
export const addresses = (t: string) => [
  ...new Set(
    t
      .split(/[\s,;]+/)
      .map((x) => x.trim().toLowerCase())
      .filter(Boolean),
  ),
];

/** Columns by their title, in the three languages and as Excel, Microsoft 365 and Google export them. */
const TITLES: Record<'email' | OfficeField, string[]> = {
  email: [
    'email',
    'e-mail',
    'mail',
    'indirizzo email',
    'posta',
    'user principal name',
    'userprincipalname',
    'email address [required]',
    'e-mail-adresse',
  ],
  name: ['name', 'nome', 'nome completo', 'display name', 'displayname', 'anzeigename', 'full name'],
  role: ['role', 'ruolo', 'title', 'job title', 'jobtitle', 'position', 'qualifica', 'employee title', 'titel'],
  department: ['department', 'reparto', 'abteilung', 'ufficio'],
  company: ['company', 'azienda', 'firma', 'companyname', 'company name'],
  phone: ['phone', 'telefono', 'telefon', 'phone number', 'telephonenumber', 'office phone', 'work phone'],
  mobile: ['mobile', 'cellulare', 'mobil', 'mobile phone', 'mobilephone', 'handy'],
  website: ['website', 'sito', 'sito web', 'webseite', 'web'],
  address: ['address', 'indirizzo', 'adresse', 'street address', 'streetaddress', 'work address'],
};
/** Rows of a CSV file, with quotes, whichever of the three separators it uses. */
export function rows(t: string): string[][] {
  const text = t.replace(/^\uFEFF/, '');
  const first = text.split(/\r?\n/, 1)[0]!;
  const sep = [';', '\t', ','].sort((a, b) => first.split(b).length - first.split(a).length)[0]!;
  const out: string[][] = [[]];
  let cell = '';
  let quoted = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i]!;
    if (quoted) {
      if (c !== '"') cell += c;
      else if (text[i + 1] === '"') cell += text[++i];
      else quoted = false;
    } else if (c === '"' && !cell) quoted = true;
    else if (c === sep || c === '\n') {
      out.at(-1)!.push(cell.replace(/\r$/, ''));
      cell = '';
      if (c === '\n') out.push([]);
    } else cell += c;
  }
  out.at(-1)!.push(cell.replace(/\r$/, ''));
  return out.filter((r) => r.some((x) => x.trim()));
}
/** The people of a CSV file; null if no column has the addresses. */
export function peopleFrom(csv: string): OfficePeople | null {
  const [head = [], ...body] = rows(csv);
  const titles = head.map((h) => h.trim().toLowerCase());
  const at = (k: keyof typeof TITLES) => titles.findIndex((h) => TITLES[k].includes(h));
  const email = at('email');
  if (email < 0) return null;
  const columns = OFFICE_FIELDS.map(([k]) => [k, at(k)] as const).filter(([, i]) => i >= 0);
  const people: OfficePeople = {};
  for (const r of body) {
    const who = r[email]?.trim().toLowerCase();
    if (who?.includes('@'))
      people[who] = Object.fromEntries(columns.map(([k, i]) => [k, r[i]?.trim() ?? '']).filter(([, v]) => v));
  }
  return people;
}

/** When and for whom, in one line. */
export function summary(s: OfficeSignature): string {
  const day = (d: string) => new Date(`${d}T12:00`).toLocaleDateString(LOCALE);
  return [
    s.place === 'instead' ? tr`al posto di quella personale` : tr`sotto quella personale`,
    s.senders.join(', '),
    s.towards === 'inside' ? tr`solo verso i colleghi` : s.towards === 'outside' ? tr`solo verso l’esterno` : '',
    s.kind === 'fresh' ? tr`solo messaggi nuovi` : s.kind === 'reply' ? tr`solo risposte e inoltri` : '',
    s.from ? tr`dal ${day(s.from)}` : '',
    s.until ? tr`fino al ${day(s.until)}` : '',
  ]
    .filter(Boolean)
    .join(' · ');
}

/** Every day of the period, also those without clicks. `since`: the first one. */
export const lastDays = (since: string, days: number, l: { day: string; clicks: number }[]) =>
  Array.from({ length: days }, (_, i) => {
    const day = new Date(Date.parse(`${since}T00:00:00Z`) + i * 86_400_000).toISOString().slice(0, 10);
    return { day, clicks: l.find((x) => x.day === day)?.clicks ?? 0 };
  });

const KEY = ['office'];
export const useOffice = () => useQuery({ queryKey: KEY, queryFn: api.office });
export function useOfficeChanges() {
  const qc = useQueryClient();
  const set = (f: (o: Office) => Office) => {
    qc.setQueryData<Office>(KEY, (o) => o && f(o));
    void qc.invalidateQueries({ queryKey: ['office-mine'] });
  };
  return {
    add: async (s: OfficeSignatureInput) => {
      const made = await api.addOfficeSignature(s);
      set((o) => ({ ...o, signatures: [...o.signatures, made] }));
      return made;
    },
    change: async (s: OfficeSignature) => {
      const made = await api.changeOfficeSignature(s);
      set((o) => ({ ...o, signatures: o.signatures.map((x) => (x.id === made.id ? made : x)) }));
      return made;
    },
    remove: async (id: string) => {
      await api.removeOfficeSignature(id);
      set((o) => ({ ...o, signatures: o.signatures.filter((x) => x.id !== id) }));
    },
    order: async (signatures: OfficeSignature[]) => {
      set((o) => ({ ...o, signatures }));
      await api.orderOfficeSignatures(signatures.map((s) => s.id));
    },
    people: async (people: OfficePeople) => {
      const saved = await api.saveOfficePeople(people);
      set((o) => ({ ...o, people: saved }));
    },
  };
}
