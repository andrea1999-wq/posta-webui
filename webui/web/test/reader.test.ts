import { QuickButton } from '../src/reading/components/QuickButton';
import { readFileSync } from 'node:fs';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { beforeAll, describe, expect, it } from 'vitest';
import { groupConversations } from '../../shared/threads';
import type { AccountView, MessageDetail, MessageSummary, Pec } from '../../shared/types';
import { listedAttachments } from '../src/reading/components/AttachmentChip';
import { Code, Disiscrivi, LoadingMessage } from '../src/reading/components/MessageParts';
import { api } from '../src/core/api';
import { quotableDetail, Reader, replyTarget } from '../src/reading/components/Reader';
import { toEveryone } from '../src/writing/replies';
import type { ResolvedTheme } from '../src/core/hooks';
import { refKey } from '../src/core/util';
import { css } from './css';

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

function render(
  d: MessageDetail,
  opts: { multipleAccounts?: boolean; theme?: ResolvedTheme } = {},
  prepare: (qc: QueryClient) => void = noop,
) {
  const qc = new QueryClient();
  prepare(qc);
  qc.setQueryData(['message', refKey(ref), 'auto'], d);
  return renderToStaticMarkup(
    createElement(
      QueryClientProvider,
      { client: qc },
      createElement(Reader, {
        openRef: ref,
        account,
        multipleAccounts: opts.multipleAccounts ?? false,
        mine: ['me@example.com'],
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
  const including = (blocked: boolean, loaded = false) =>
    render(
      detail({
        trackers: { count: 2, names: ['Amazon', 'Google'], blocked, passed: [], allowedBy: null },
        remoteContentLoaded: loaded,
      }),
    );
  it('avvisa nel messaggio e dice chi c’è dietro', () => {
    expect(including(true)).toContain('Pixel di tracciamento bloccato (Amazon, Google)');
    expect(including(true)).not.toContain('è passato');
    const past = render(
      detail({
        trackers: { count: 0, names: [], blocked: true, passed: ['negozio.example.com'], allowedBy: null },
        remoteContentLoaded: true,
      }),
    );
    expect(past).toContain('Un pixel di tracciamento è passato (negozio.example.com)');
    expect(past).not.toContain('bloccato (');
    expect(including(false)).toContain('si attiva se mostri le immagini');
    expect(including(false, true)).toContain('può sapere che l&#x27;hai aperto');
    expect(render(detail())).not.toContain('tracciamento');
  });
});

describe('messaggio spedito chiedendo di sapere se viene aperto', () => {
  const nothing = { opens: 0, first: null, last: null, auto: false };
  const one = { opens: 1, first: '2026-10-18T10:05:00Z', last: '2026-10-18T10:05:00Z', auto: true };
  it('dice solo ciò che si sa', () => {
    expect(render(detail())).not.toMatch(/apert[oa]/i);
    expect(render(detail({ reads: nothing }))).toContain('Non risulta aperto');
    expect(render(detail({ reads: { ...nothing, auto: true } }))).toContain('Scaricato in automatico');
    expect(render(detail({ reads: one }))).toContain('Probabilmente letto: ');
    expect(render(detail({ reads: one }))).not.toContain('volte');
    expect(render(detail({ reads: { ...one, opens: 3 } }))).toContain('3 volte');
    expect(render(detail({ reads: one, cc: [{ name: '', address: 'b@example.com' }] }))).toContain(
      'almeno un destinatario',
    );
  });
});

describe('message header', () => {
  it('makes the sender name a collapsed toggle that reveals the email address', () => {
    const html = render(detail());
    expect(html).toMatch(/<button class="msg-from-toggle" aria-expanded="false"[^>]*>Ada Lovelace<\/button>/);
    expect(html).toContain('ada@example.com');
  });

  it('reply buttons have their text, float over the message and are small only on phones', () => {
    const html = renderToStaticMarkup(
      createElement(QuickButton, { name: 'Rispondi (r)', text: 'Rispondi', icon: null, onClick: () => {} }),
    );
    expect(html).toContain('<span class="rapido-testo">Rispondi</span>');
    expect(css).toMatch(/\n\.reply-bar \{ position: absolute/);
    // Hidden once, inside the rules for phones.
    expect(css.match(/\.rapido-testo \{ display: none/g)).toHaveLength(1);
    expect(css).toMatch(/\n  \.rapido-testo \{ display: none/);
    // No empty row under the message: the room is inside its frame.
    expect(render(detail({ html: '<p>x</p>' }))).toContain('html::after');
  });

  it('opens from the sender and from the recipients', () => {
    // Sender and recipients share the same click, which must not fold the message.
    const src = readFileSync(new URL('../src/reading/components/MessageCard.tsx', import.meta.url), 'utf8');
    expect(src.match(/onClick=\{showAddresses\}/g)).toHaveLength(2);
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
    expect(
      render(detail({ to: [{ name: '', address: 'altri@example.com' }] }), { multipleAccounts: true }),
    ).not.toContain('a-me');
  });

  it('says which mailbox it is in when the user has several accounts', () => {
    const html = render(detail(), { multipleAccounts: true });
    expect(html).toMatch(/class="msg-to has-account"/);
    expect(html).toMatch(
      /<span class="acct-dot" style="background:#3b82f6" title="Work"><\/span><span class="msg-casella-nome">[^<]+@/,
    );
  });
});

describe('message notices', () => {
  it('keeps the blocked-images notice while remote images are not loaded', () => {
    const html = render(detail({ remoteContentBlocked: 3 }));
    expect(html).toContain('Contenuti esterni bloccati (3)');
    expect(html).toContain('Mostra immagini');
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

  it('has the icon for the dark background in the light theme, and always the menu with print', () => {
    const html = render(detail(), { theme: 'light' });
    expect(html).toContain('title="Messaggio su sfondo scuro"');
    expect(html).toContain('title="Altro"');
    // Printing is always there; the versions only when there are two.
    expect(render(detail({ text: null }))).toContain('title="Altro"');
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
    qc.setQueryData(
      ['message', refKey(myReplyRef), 'auto'],
      detail({
        ...myReplyRef,
        subject: 'Re: Hello',
        from: myReply.from,
        to: myReply.to,
        text: 'Sure, noon works',
        html: null,
      }),
    );
    return renderToStaticMarkup(
      createElement(
        QueryClientProvider,
        { client: qc },
        createElement(Reader, {
          openRef: ref,
          conversation,
          account,
          multipleAccounts: false,
          mine: ['me@example.com'],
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
    const html = render(
      detail({ html: '<a href="mailto:ada@example.com" target="_blank" rel="noopener noreferrer nofollow">Ada</a>' }),
    );
    expect(html).toContain('/?mailto=mailto%3Aada%40example.com');
    expect(html).not.toMatch(/href=&quot;mailto:/);
  });
});

describe('large messages', () => {
  const photo = {
    index: 0,
    part: '1.2',
    filename: 'photo.jpg',
    mimeType: 'image/jpeg',
    size: 4_000_000,
    inline: true,
    contentId: 'p@x',
  };
  const zip = {
    index: 1,
    part: '2',
    filename: 'all.zip',
    mimeType: 'application/zip',
    size: 60_000_000,
    inline: false,
    contentId: null,
  };
  const partial = () =>
    detail({ partial: true, html: '<p>Look!</p><img data-posta-part="1.2" />', attachments: [photo, zip] });

  it('shows the message right away, with a spinner where an image is still loading', () => {
    const html = render(partial());
    expect(html).toContain('Look!');
    expect(html).toContain('data-posta-state=&quot;loading&quot;');
    // The attachment can already be downloaded, by part.
    expect(html).toContain('all.zip');
    expect(html).toContain('part=2');
  });

  it('lists an inline image as an attachment only if it could not be shown', () => {
    expect(listedAttachments(partial(), new Map()).map((a) => a.filename)).toEqual(['all.zip']);
    expect(
      listedAttachments(partial(), new Map([['1.2', { status: 'loaded', src: 'data:image/jpeg;base64,AA' }]])).map(
        (a) => a.filename,
      ),
    ).toEqual(['all.zip']);
    expect(
      listedAttachments(partial(), new Map([['1.2', { status: 'failed', reason: 'timeout' }]])).map((a) => a.filename),
    ).toEqual(['photo.jpg', 'all.zip']);
  });

  it('says why a message is still loading once it takes a while', () => {
    expect(renderToStaticMarkup(createElement(LoadingMessage, { slow: false }))).not.toContain('Ancora un momento');
    expect(renderToStaticMarkup(createElement(LoadingMessage, { slow: true }))).toContain('Ancora un momento');
  });
});

describe('codice monouso e newsletter', () => {
  const view = (e: ReturnType<typeof createElement>) => renderToStaticMarkup(e);
  it('mostra il codice intero con il pulsante per copiarlo', () => {
    const html = view(createElement(Code, { code: '482913' }));
    expect(html).toContain('>482913</b>');
    expect(html).toMatch(/<button[^>]*>.*Copia<\/button>/);
  });
  it('lascia dire che un mittente non è una newsletter', () => {
    const base = {
      msgRef: { accountId: 'a', folder: 'INBOX', uid: 1, uidValidity: '1' },
      how: { kind: 'clic' as const, host: 'x.example' },
      onMailto: () => {},
    };
    expect(view(createElement(Disiscrivi, { ...base, onNotList: () => {} }))).toContain('Non è una newsletter');
    expect(view(createElement(Disiscrivi, base))).not.toContain('Non è una newsletter');
  });
  it('dice che è una newsletter anche se non c’è modo di disiscriversi', () => {
    const html = render(detail({ category: 'newsletter' }));
    expect(html).toContain('È una newsletter o una lista.');
    expect(html).toContain('Non è una newsletter');
    expect(html).not.toContain('Disiscriviti');
    expect(render(detail({ category: 'notification' }))).not.toContain('È una newsletter');
  });
  it('dopo la disiscrizione dice solo che è già stata fatta', () => {
    const html = view(
      createElement(Disiscrivi, {
        msgRef: { accountId: 'a', folder: 'INBOX', uid: 1, uidValidity: '1' },
        how: { kind: 'clic' as const, host: 'x.example' },
        already: true,
        onMailto: () => {},
        onNotList: () => {},
      }),
    );
    expect(html).toContain('È una newsletter: ti sei già disiscritto.');
    expect(html).not.toMatch(/<(button|a)\b/);
  });
});

describe('rispondi a tutti', () => {
  const ada = { name: 'Ada', address: 'ada@example.com' };
  const me = { name: '', address: 'Me@example.com' };
  const other = { name: '', address: 'b@example.com' };
  it('si propone solo se c’è più di un indirizzo, i miei non contano', () => {
    expect(render(detail())).toContain('Rispondi (r)');
    expect(render(detail())).not.toContain('Rispondi a tutti');
    expect(render(detail({ cc: [other] }))).toContain('Rispondi a tutti');
    expect(toEveryone({ from: [ada], to: [me, other], cc: [], replyTo: [] }, ['me@example.com'])).toBe(true);
    expect(
      toEveryone({ from: [ada], to: [me, other], cc: [ada], replyTo: [] }, ['me@example.com', 'b@example.com']),
    ).toBe(false);
  });
  it('delle mail scritte da me contano i destinatari, e vale l’indirizzo per rispondere', () => {
    expect(toEveryone({ from: [me], to: [ada], cc: [], replyTo: [me] }, ['me@example.com'])).toBe(false);
    expect(toEveryone({ from: [me], to: [ada, other], cc: [], replyTo: [] }, ['me@example.com'])).toBe(true);
    expect(toEveryone({ from: [ada], to: [], cc: [], replyTo: [other] }, ['me@example.com'])).toBe(false);
  });
});

describe('certified mail (PEC)', () => {
  const eml = {
    index: 1,
    filename: 'postacert.eml',
    mimeType: 'message/rfc822',
    size: 900,
    inline: false,
    contentId: null,
  };
  const xml = { ...eml, index: 0, filename: 'daticert.xml', mimeType: 'application/xml' };
  const show = (pec: Pec, inside = false) => {
    const d = detail({ pec, attachments: [xml, eml], html: null, text: 'Testo della busta' });
    const original = {
      ...d,
      subject: 'Contratto',
      text: 'Testo originale',
      attachments: [{ ...eml, index: 0, filename: 'x.pdf', mimeType: 'application/pdf' }],
    };
    return render(d, {}, (qc) => inside && qc.setQueryData(['attached', api.attachmentUrl(ref, eml), false], original));
  };
  it('shows the original message, with the envelope folded away', () => {
    const html = show({ kind: 'message' }, true);
    for (const x of ['Testo originale', 'Contratto', 'Mostra la busta', 'La firma del gestore non è verificata.'])
      expect(html).toContain(x);
    // Its attachments are asked for through the envelope.
    expect(html).toMatch(/index=1&amp;inside=0/);
    expect(html).not.toMatch(/Testo della busta|daticert\.xml/);
  });
  it('shows a receipt as it is, and warns only about bad news', () => {
    const good = show({ kind: 'receipt', receipt: 'avvenuta-consegna' });
    expect(good).toContain('Ricevuta PEC: il messaggio è stato consegnato.');
    expect(good).toContain('Testo della busta');
    expect(good).not.toMatch(/Mostra la busta|notice warn/);
    expect(show({ kind: 'receipt', receipt: 'errore-consegna' })).toMatch(/notice warn.*non è stato consegnato/s);
  });
  it('says when it did not come from a certified mailbox', () =>
    expect(show({ kind: 'anomaly' }, true)).toContain('non arriva da una casella certificata'));
});

describe('citare', () => {
  it('usa il messaggio già aperto, con le immagini mostrate, senza richiederlo', async () => {
    const qc = new QueryClient();
    const d = {
      accountId: 'a',
      folder: 'INBOX',
      uid: 1,
      uidValidity: '1',
      html: '<p>x</p>',
      attachments: [],
    } as unknown as MessageDetail;
    const before = globalThis.fetch;
    globalThis.fetch = () => Promise.reject(new Error('non si deve chiedere niente'));
    try {
      expect(await quotableDetail(qc, { ...d, remoteContentLoaded: true })).toMatchObject({ html: '<p>x</p>' });
      qc.setQueryData(['message', refKey(d), 'load'], { ...d, html: '<p>con immagini</p>', remoteContentLoaded: true });
      expect(await quotableDetail(qc, d)).toMatchObject({ html: '<p>con immagini</p>' });
    } finally {
      globalThis.fetch = before;
    }
  });
});
