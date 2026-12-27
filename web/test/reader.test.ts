import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { beforeAll, describe, expect, it } from 'vitest';
import { groupConversations } from '../../shared/threads';
import type { AccountView, EmlDetail, MessageDetail, MessageSummary, Pec } from '../../shared/types';
import { listedAttachments, LoadingMessage, Reader, replyTarget } from '../src/components/Reader';
import type { ResolvedTheme } from '../src/hooks';
import { printDocument, printTitle } from '../src/print';
import { refKey } from '../src/util';

// MessageFrame reads theme colours from the page; give it an empty stylesheet.
beforeAll(() => {
  const g = globalThis as Record<string, unknown>;
  g.document ??= { documentElement: {} };
  g.getComputedStyle ??= () => ({ getPropertyValue: () => '' });
});

const account = { id: 'a1', name: 'Work', email: 'work@example.com', color: '#3b82f6' } as AccountView;
const ref = { accountId: 'a1', folder: 'INBOX', uid: 7, uidValidity: '1' };
const noop = () => {};

function detail(overrides: Partial<MessageDetail> = {}): MessageDetail {
  return {
    ...ref,
    subject: 'Hello',
    from: [{ name: 'Ada Lovelace', address: 'ada@example.com' }],
    to: [{ name: 'Magnus', address: 'me@example.com' }],
    cc: [],
    bcc: [],
    replyTo: [],
    date: '2026-10-18T10:00:00Z',
    seen: true,
    flagged: false,
    text: 'Hi',
    html: '<p>Hi</p>',
    css: '',
    htmlStyle: 'simple',
    remoteContentBlocked: 0,
    remoteContentLoaded: false,
    senderDomain: { domain: 'example.com', display: 'example.com' },
    imagesAllowedBy: null,
    allowlistSkipped: null,
    attachments: [],
    ...overrides,
  } as MessageDetail;
}

function render(d: MessageDetail, opts: { multipleAccounts?: boolean; theme?: ResolvedTheme } = {}, prima?: (qc: QueryClient) => void) {
  const qc = new QueryClient();
  prima?.(qc);
  qc.setQueryData(['message', refKey(ref), 'auto'], d);
  return renderToStaticMarkup(
    createElement(
      QueryClientProvider,
      { client: qc },
      createElement(Reader, {
        openRef: ref,
        account,
        multipleAccounts: opts.multipleAccounts ?? false,
        folders: undefined,
        isDrafts: false,
        theme: opts.theme ?? 'dark',
        markReadOnOpen: false,
        onAction: noop,
        snoozeSignal: 0,
        onReply: noop,
        onMailto: noop,
        onBack: noop,
        onGone: noop,
      }),
    ),
  );
}

describe('pixel di tracciamento', () => {
  const con = (blocked: boolean, loaded = false) => render(detail({ trackers: { count: 2, names: ['Amazon', 'Google'], blocked, passed: [], allowedBy: null }, remoteContentLoaded: loaded }));
  it('avvisa nel messaggio e dice chi c’è dietro', () => {
    expect(con(true)).toContain('Pixel di tracciamento bloccato (Amazon, Google)');
    expect(con(true)).not.toContain('è passato');
    const passato = render(detail({ trackers: { count: 0, names: [], blocked: true, passed: ['negozio.example.com'], allowedBy: null }, remoteContentLoaded: true }));
    expect(passato).toContain('Un pixel di tracciamento è passato (negozio.example.com)');
    expect(passato).not.toContain('bloccato (');
    expect(con(false)).toContain('si attiva se mostri le immagini');
    expect(con(false, true)).toContain('può sapere che l&#x27;hai aperto');
    expect(render(detail())).not.toContain('tracciamento');
  });
});

describe('messaggio spedito chiedendo di sapere se viene aperto', () => {
  const niente = { opens: 0, first: null, last: null, auto: false };
  const una = { opens: 1, first: '2026-10-18T10:05:00Z', last: '2026-10-18T10:05:00Z', auto: true };
  it('dice solo ciò che si sa', () => {
    expect(render(detail())).not.toMatch(/apert[oa]/i);
    expect(render(detail({ reads: niente }))).toContain('Non risulta aperto');
    expect(render(detail({ reads: { ...niente, auto: true } }))).toContain('Scaricato in automatico');
    expect(render(detail({ reads: una }))).toContain('Probabilmente letto: ');
    expect(render(detail({ reads: una }))).not.toContain('volte');
    expect(render(detail({ reads: { ...una, opens: 3 } }))).toContain('3 volte');
    expect(render(detail({ reads: una, cc: [{ name: '', address: 'b@example.com' }] }))).toContain('almeno un destinatario');
  });
});

describe('message header', () => {
  it('makes the sender name a collapsed toggle that reveals the email address', () => {
    const html = render(detail());
    expect(html).toMatch(/<button class="msg-from-toggle" aria-expanded="false"[^>]*>Ada Lovelace<\/button>/);
    expect(html).toContain('ada@example.com');
  });

  it('shows no account dot or account name when the user has a single account', () => {
    const html = render(detail());
    expect(html).not.toContain('acct-dot');
    expect(html).not.toContain('Work');
    expect(html).toMatch(/class="msg-to "/);
  });

  it('says it by its address, and does not repeat the recipient when it is the same', () => {
    const html = render(detail({ to: [{ name: 'Io', address: 'Work@Example.com' }] }), { multipleAccounts: true });
    expect(html).toContain('class="msg-to has-account a-me"');
    expect(html).toContain('<span class="msg-casella-nome">work@example.com</span>');
    expect(render(detail({ to: [{ name: '', address: 'altri@example.com' }] }), { multipleAccounts: true })).not.toContain('a-me');
  });

  it('says which mailbox it is in when the user has several accounts', () => {
    const html = render(detail(), { multipleAccounts: true });
    expect(html).toMatch(/class="msg-to has-account"/);
    expect(html).toMatch(/<span class="acct-dot" style="background:#3b82f6" title="Work"><\/span><span class="msg-casella-nome">[^<]+@/);
  });
});

describe('message notices', () => {
  it('keeps the blocked-images notice while remote images are not loaded', () => {
    const html = render(detail({ remoteContentBlocked: 3 }));
    expect(html).toContain('Contenuti esterni bloccati (3)');
    expect(html).toContain('Solo per questa volta');
  });

  it('shows no image message once images were loaded automatically from an allowed sender', () => {
    const html = render(
      detail({ remoteContentLoaded: true, imagesAllowedBy: { domain: 'example.com', display: 'example.com' } }),
    );
    expect(html).not.toContain('class="notice"');
    expect(html).not.toMatch(/Images loaded|remote image|downloaded by the server/i);
  });

  it('in the dark theme has one icon for the white background, and the HTML/text choice in a menu', () => {
    const html = render(detail());
    expect(html).toContain('title="Messaggio su sfondo bianco"');
    expect(html).toContain('title="Altro"');
    expect(html).not.toMatch(/Foglio|view-toggles|class="segmented"/);
  });

  it('has a background icon in the light theme, and the menu even without a text version', () => {
    const html = render(detail(), { theme: 'light' });
    expect(html).toContain('Messaggio su sfondo scuro');
    expect(html).toContain('title="Altro"');
    expect(render(detail({ text: null }))).toContain('title="Altro"');
  });
});

describe('posta certificata', () => {
  const eml = { index: 1, filename: 'postacert.eml', mimeType: 'message/rfc822', size: 900, inline: false, contentId: null };
  const xml = { ...eml, index: 0, filename: 'daticert.xml', mimeType: 'application/xml' };
  const conPec = (pec: Pec, dentro?: Partial<EmlDetail>) => {
    const d = detail({ pec, attachments: [xml, eml], html: null, text: 'Testo della busta' });
    return render(d, {}, (qc) => dentro && qc.setQueryData(['eml', refKey(ref), 1, '', false], { ...d, subject: 'Contratto', html: null, text: 'Testo originale', attachments: [{ ...eml, index: 0, filename: 'x.pdf', mimeType: 'application/pdf' }], ...dentro }));
  };
  it('shows the original message, with the envelope folded away', () => {
    const html = conPec({ kind: 'message' }, {});
    expect(html).toContain('Testo originale');
    expect(html).toContain('Contratto');
    expect(html).toMatch(/index=1&amp;inside=0"/);
    expect(html).toContain('Mostra la busta');
    expect(html).not.toMatch(/Testo della busta|daticert\.xml/);
    expect(html).toContain('La firma del gestore non è verificata.');
  });
  it('shows receipts as they are, and the message attached can be read', () => {
    const html = conPec({ kind: 'receipt', receipt: 'avvenuta-consegna' });
    expect(html).toContain('Ricevuta PEC: il messaggio è stato consegnato.');
    expect(html).toContain('Testo della busta');
    expect(html).toContain('Leggi');
    expect(html).not.toContain('Mostra la busta');
  });
  it('says when it did not come from a certified mailbox', () => expect(conPec({ kind: 'anomaly' }, {})).toContain('non arriva da una casella certificata'));
});

it('offers to copy a one-time code', () => {
  expect(render(detail({ code: '048213' }))).toMatch(/048213.*Copia codice/);
  expect(render(detail())).not.toContain('Copia codice');
});

describe('stampa', () => {
  const doc = (d: Partial<MessageDetail>, testo = false) => printDocument(detail(d), testo);
  it('prints header and body on white, escaping what the sender wrote', () => {
    const h = doc({ subject: '</title><script>x</script>', from: [{ name: '<b>Eva', address: 'eva@example.com' }], html: '<p>Corpo</p>', attachments: [{ index: 0, filename: 'a<b.pdf', mimeType: 'application/pdf', size: 10, inline: false, contentId: null }] });
    expect(h).not.toMatch(/<script>|<b>Eva|a<b/);
    expect(h).toContain('<p>Corpo</p>');
    expect(h).toContain('a&lt;b.pdf');
    expect(h).toContain("script-src 'none'");
    expect(h).toContain('@page');
  });
  it('prints the plain text if that is what is being read', () => {
    expect(doc({ text: 'uno\n<due>', html: '<p>Corpo</p>' }, true)).toContain('uno\n&lt;due&gt;');
    expect(doc({ text: 'uno', html: '<p>Corpo</p>' }, true)).not.toContain('Corpo');
  });
  it('names the PDF after date and subject', () => {
    expect(printTitle({ date: '2026-10-18T10:00:00Z', subject: 'Re: a/b?  "c"' })).toBe('2026-10-18 Re a b c');
    expect(printTitle({ date: null, subject: '' })).toBe('(senza oggetto)');
  });
});

describe('conversation view', () => {
  const summary = (over: Partial<MessageSummary>): MessageSummary => ({
    ...ref,
    messageId: '<orig@example.com>',
    inReplyTo: null,
    references: [],
    subject: 'Hello',
    from: [{ name: 'Ada Lovelace', address: 'ada@example.com' }],
    to: [{ name: 'Magnus', address: 'me@example.com' }],
    date: '2026-10-18T09:00:00Z',
    snippet: 'Are you free for lunch?',
    seen: true,
    flagged: false,
    answered: false,
    draft: false,
    hasAttachments: false,
    size: 100,
    category: 'person',
    ...over,
  });
  const original = summary({});
  const myReplyRef = { accountId: 'a1', folder: 'Sent', uid: 3, uidValidity: '9' };
  const myReply = summary({
    ...myReplyRef,
    messageId: '<reply@example.com>',
    inReplyTo: '<orig@example.com>',
    references: ['<orig@example.com>'],
    subject: 'Re: Hello',
    from: [{ name: 'Magnus', address: 'me@example.com' }],
    to: [{ name: 'Ada Lovelace', address: 'ada@example.com' }],
    date: '2026-10-18T09:30:00Z',
    snippet: 'Sure, noon works',
  });

  function renderConversation() {
    const conversation = groupConversations([original], [myReply])[0]!;
    const qc = new QueryClient();
    qc.setQueryData(['message', refKey(myReplyRef), 'auto'], detail({ ...myReplyRef, subject: 'Re: Hello', from: myReply.from, to: myReply.to, text: 'Sure, noon works', html: null }));
    return renderToStaticMarkup(
      createElement(
        QueryClientProvider,
        { client: qc },
        createElement(Reader, {
          openRef: ref,
          conversation,
          account,
          multipleAccounts: false,
          folders: undefined,
          isDrafts: false,
          theme: 'dark',
          markReadOnOpen: false,
          onAction: noop,
          snoozeSignal: 0,
          onReply: noop,
          onMailto: noop,
          onBack: noop,
          onGone: noop,
        }),
      ),
    );
  }

  it('shows the original and my reply from Sent together, under the first subject with a count', () => {
    const html = renderConversation();
    expect(html).toMatch(/<h2 class="msg-subject">Hello<span class="msg-count">2<\/span><\/h2>/);
  });

  it('folds the older message to a summary line and opens the newest one', () => {
    const html = renderConversation();
    expect(html).toMatch(/<button class="msg-card msg-collapsed"[^>]*>.*Ada Lovelace.*Are you free for lunch\?/);
    expect(html).toContain('Sure, noon works');
    expect(html.indexOf('Are you free for lunch?')).toBeLessThan(html.indexOf('Sure, noon works'));
  });

  it('replies to the newest message of the conversation', () => {
    const conversation = groupConversations([original], [myReply])[0]!;
    expect(replyTarget(conversation, ref)).toEqual(myReplyRef);
    expect(replyTarget(undefined, ref)).toEqual(ref);
  });
});

describe('message bodies', () => {
  it('links email addresses in plain-text mail as mailto: links that stay in the app', () => {
    const html = render(detail({ html: null, text: 'Write to ada@example.com' }));
    expect(html).toContain('<a href="mailto:ada@example.com">ada@example.com</a>');
  });

  it('points mailto: links in HTML mail at the app’s composer', () => {
    const html = render(detail({ html: '<a href="mailto:ada@example.com" target="_blank" rel="noopener noreferrer nofollow">Ada</a>' }));
    expect(html).toContain('/?mailto=mailto%3Aada%40example.com');
    expect(html).not.toMatch(/href=&quot;mailto:/);
  });
});

describe('large messages', () => {
  const photo = { index: 0, part: '1.2', filename: 'photo.jpg', mimeType: 'image/jpeg', size: 4_000_000, inline: true, contentId: 'p@x' };
  const zip = { index: 1, part: '2', filename: 'all.zip', mimeType: 'application/zip', size: 60_000_000, inline: false, contentId: null };
  const partial = () => detail({ partial: true, html: '<p>Look!</p><img data-posta-part="1.2" />', attachments: [photo, zip] });

  it('shows the message right away, with a spinner where an image is still loading', () => {
    const html = render(partial(), {}, qc => qc.setQueryData(['check', refKey(ref)], { verdict: 'ok', notes: [] }));
    expect(html).toContain('Look!');
    expect(html).toContain('data-posta-state=&quot;loading&quot;');
    // The attachment can already be downloaded, by part.
    expect(html).toContain('all.zip');
    expect(html).toContain('part=2');
  });

  it('does not expose a direct download while checking or after a virus finding', () => {
    const flagged = render(partial(), {}, qc => qc.setQueryData(['check', refKey(ref)], { verdict: 'danger', notes: [], blocked: ['all.zip'] }));
    for (const html of [render(partial()), flagged]) {
      expect(html).toContain('all.zip');
      expect(html).not.toContain('part=2');
    }
  });

  it('lists an inline image as an attachment only if it could not be shown', () => {
    expect(listedAttachments(partial(), new Map()).map((a) => a.filename)).toEqual(['all.zip']);
    expect(listedAttachments(partial(), new Map([['1.2', { status: 'loaded', src: 'data:image/jpeg;base64,AA' }]])).map((a) => a.filename)).toEqual(['all.zip']);
    expect(listedAttachments(partial(), new Map([['1.2', { status: 'failed', reason: 'timeout' }]])).map((a) => a.filename)).toEqual(['photo.jpg', 'all.zip']);
  });

  it('says why a message is still loading once it takes a while', () => {
    expect(renderToStaticMarkup(createElement(LoadingMessage, { slow: false }))).not.toContain('Ancora un momento');
    expect(renderToStaticMarkup(createElement(LoadingMessage, { slow: true }))).toContain('Ancora un momento');
  });
});
