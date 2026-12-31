// Reading the mail and tidying it up. What each row means is in ../paths.mjs.
import { t, d, S, I, B, single, list, nul, ref, o } from '../schemas.mjs';
import { OK, id, REF, WHICH, FLAG } from './common.mjs';

export const mail = [
  {
    name: t('Leggere la posta', 'Reading mail'),
    about: t('Cartelle, elenchi, ricerca, messaggi e allegati.', 'Folders, lists, search, messages and attachments.'),
    ops: [
      [
        'get',
        '/api/folders',
        t('Le cartelle di tutte le caselle', 'The folders of every mailbox'),
        { res: list(ref('AccountFolders')) },
      ],
      [
        'get',
        '/api/messages',
        t('Elenco e ricerca', 'List and search'),
        {
          q: {
            'accountId?': d(
              S,
              'Una sola casella. Senza, tutte insieme.',
              'A single mailbox. Without it, all together.',
            ),
            'folder?': d(
              S,
              '`path` della cartella. Senza `accountId`: vuoto per la posta in arrivo, oppure `\\Sent`, `\\Drafts`, `\\Junk`, `\\Trash`, `\\Flagged`. `\\Topic:<id>` per una categoria.',
              '`path` of the folder. Without `accountId`: empty for the inbox, or `\\Sent`, `\\Drafts`, `\\Junk`, `\\Trash`, `\\Flagged`. `\\Topic:<id>` for a category.',
            ),
            'q?': d(
              { type: 'string', maxLength: 500 },
              'Cerca. Filtri: `da:` `a:` `cc:` `oggetto:` `testo:` `ha:allegato` `è:nonletto` `dopo:` `prima:` `casella:`, anche in inglese e tedesco.',
              'Search. Filters: `from:` `to:` `cc:` `subject:` `text:` `has:attachment` `is:unread` `after:` `before:` `mailbox:`, in Italian and German too.',
            ),
            'unread?': FLAG('Solo da leggere.', 'Unread only.'),
            'cursor?': d(S, 'Quello della pagina prima.', 'The one from the previous page.'),
            'limit?': { type: 'integer', minimum: 1, maximum: 200 },
            'quick?': FLAG(
              'Subito ciò che il server ha già, se c’è, con `stale`.',
              'Whatever the server already has, at once, with `stale`.',
            ),
            'fast?': FLAG(
              'Non aspetta le caselle lente: finiscono in `pending`.',
              'Doesn’t wait for slow mailboxes: they end up in `pending`.',
            ),
          },
          res: ref('MessageList'),
          err: [404, 409, 502],
        },
      ],
      [
        'get',
        '/api/message',
        t('Apri un messaggio', 'Open a message'),
        {
          q: {
            ...REF,
            'remote?': d(
              single('0', '1'),
              'Immagini esterne: 1 le carica, 0 no. Senza, decidono le preferenze.',
              'External images: 1 loads them, 0 doesn’t. Without it, the preferences decide.',
            ),
            'pixel?': FLAG('Stavolta passano anche i pixel spia.', 'This time tracking pixels pass too.'),
          },
          res: ref('MessageDetail'),
          err: [404, 409, 502, 504],
          why: t(
            'Non lo segna come letto: per quello c’è /api/messages/actions.',
            'It doesn’t mark it as read: that’s what /api/messages/actions is for.',
          ),
        },
      ],
      [
        'get',
        '/api/offline/message',
        t('Un messaggio da tenere sul dispositivo', 'A message to keep on the device'),
        {
          q: REF,
          res: ref('MessageDetail'),
          err: [404, 409, 502, 504],
          why: t(
            'Come /api/message, ma per nessuno risulta aperto: niente immagini esterne, e Posta non ne impara niente.',
            'Like /api/message, but it doesn’t count as opened: no external images, and Posta learns nothing from it.',
          ),
        },
      ],
      [
        'post',
        '/api/message/check',
        t('Controlla virus e truffe', 'Check for viruses and fraud'),
        {
          body: {
            allOf: [
              ref('MessageRef'),
              o({
                'once?': d(
                  B,
                  'Basta l’esito dell’altra volta, se c’è.',
                  'Last time’s outcome is enough, if there is one.',
                ),
              }),
            ],
          },
          res: ref('MessageCheck'),
          err: [404, 409, 502, 504],
        },
      ],
      [
        'post',
        '/api/message/check/wrong',
        t('Segnala un avviso sbagliato', 'Report a wrong warning'),
        {
          body: {
            allOf: [
              ref('MessageRef'),
              o({
                wrong: d(B, 'false: ritira la segnalazione.', 'false: takes the report back.'),
              }),
            ],
          },
          res: ref('MessageCheck'),
          err: [404, 409, 429, 502, 504],
          why: t(
            'Vale per questo messaggio e per i suoi allegati, anche in altri messaggi. Un modello impara dalle segnalazioni di ognuno e abbassa gli avvisi simili, solo se il mittente è verificato; un virus noto non lo scusa mai da solo.',
            'It holds for this message and its attachments, in other messages too. A model learns from each user’s reports and lowers similar warnings, only if the sender is verified; it never excuses a known virus by itself.',
          ),
        },
      ],
      [
        'get',
        '/api/eml',
        t('Leggi un messaggio allegato', 'Read an attached message'),
        {
          q: { ...WHICH, 'remote?': d(single('1'), 'Con le immagini esterne.', 'With external images.') },
          res: ref('MessageDetail'),
          err: [404, 409, 502, 504],
          why: t(
            'Un allegato .eml, aperto come un messaggio qualunque.',
            'An .eml attachment, opened like any other message.',
          ),
        },
      ],
      [
        'get',
        '/api/attachment',
        t('Scarica un allegato', 'Download an attachment'),
        {
          q: {
            ...WHICH,
            'view?': d(
              single('pdf'),
              'Lo mostra nel browser, solo se è davvero un PDF.',
              'Shows it in the browser, only if it really is a PDF.',
            ),
          },
          file: 'application/octet-stream',
          err: [404, 409, 415, 502],
        },
      ],
      [
        'get',
        '/api/attachment/message',
        t('Leggi un messaggio allegato', 'Read an attached message'),
        {
          q: { ...WHICH, 'remote?': FLAG('Carica le immagini esterne.', 'Loads external images.') },
          res: ref('AttachedMessage'),
          err: [404, 409, 502, 504],
        },
      ],
      [
        'get',
        '/api/attachment/invoice',
        t('Leggi una fattura elettronica', 'Read an electronic invoice'),
        { q: WHICH, res: ref('Invoices'), err: [404, 409, 502] },
      ],
      [
        'get',
        '/api/attachments/zip',
        t('Scarica più allegati in uno zip', 'Download several attachments as a zip'),
        {
          q: {
            ...REF,
            all: d(
              { type: 'string', example: '0,2' },
              'Numeri degli allegati, o parti con la p davanti (`p2,p3.1`).',
              'Attachment numbers, or parts with a leading p (`p2,p3.1`).',
            ),
            'name?': d(S, 'La cartella dentro lo zip.', 'The folder inside the zip.'),
          },
          file: 'application/zip',
          err: [404, 409, 502],
        },
      ],
      [
        'get',
        '/api/avatar',
        t('Foto di un mittente', 'Picture of a sender'),
        {
          q: {
            email: S,
            'v?': d(
              S,
              'La versione scritta nell’elenco (`photo`): così si tiene a lungo.',
              'The version written in the list (`photo`): it can then be kept for long.',
            ),
          },
          file: 'image/png',
          err: [404],
          why: t(
            '404 se non c’è, o se le foto sono spente nelle preferenze.',
            '404 if there is none, or if pictures are off in the preferences.',
          ),
        },
      ],
      ['get', '/api/searches', t('Le ultime ricerche', 'The latest searches'), { res: list(S) }],
      ['post', '/api/searches', t('Ricorda una ricerca', 'Remember a search'), { body: o({ q: S }), res: list(S) }],
      [
        'post',
        '/api/searches/remove',
        t('Dimentica una ricerca', 'Forget a search'),
        { body: o({ 'q?': d(S, 'Senza, le dimentica tutte.', 'Without it, forgets them all.') }), res: list(S) },
      ],
    ],
  },
  {
    name: t('Mettere in ordine', 'Tidying up'),
    about: t(
      'Segnare, spostare, eliminare, iscrizioni, spam, categorie e regole.',
      'Marking, moving, deleting, subscriptions, spam, categories and rules.',
    ),
    ops: [
      [
        'post',
        '/api/messages/actions',
        t('Fai qualcosa su uno o più messaggi', 'Do something to one or more messages'),
        {
          body: o({
            messages: { ...list(ref('MessageRef')), minItems: 1, maxItems: 1000 },
            action: ref('MessageAction'),
          }),
          res: ref('ActionResult'),
          err: [404, 409, 502],
          why: t(
            'Letto, contrassegna, sposta, archivia, elimina, posticipa.',
            'Read, star, move, archive, delete, snooze.',
          ),
        },
      ],
      [
        'post',
        '/api/folders/read',
        t('Segna tutto come letto', 'Mark everything as read'),
        {
          body: o({
            'accountId?': nul(S),
            folder: d(
              S,
              'Come in /api/messages, ma obbligatorio: `INBOX` per la posta in arrivo.',
              'As in /api/messages, but required: `INBOX` for the inbox.',
            ),
          }),
          res: ref('ReadAllResult'),
          err: [404, 502],
        },
      ],
      [
        'get',
        '/api/starred/unread',
        t('Quante contrassegnate da leggere', 'How many starred messages are unread'),
        { res: o({ unread: I }) },
      ],
      [
        'get',
        '/api/star-rules',
        t('Regole che contrassegnano da sole', 'Rules that star by themselves'),
        { res: list(ref('Rule')) },
      ],
      [
        'post',
        '/api/star-rules',
        t('Aggiungi una regola', 'Add a rule'),
        {
          body: {
            allOf: [
              ref('RuleInput'),
              o({ 'existing?': d(B, 'Anche sulla posta che c’è già.', 'Also on the mail already there.') }),
            ],
          },
          res: o({
            rules: list(ref('Rule')),
            starred: d(I, 'Quante ne ha contrassegnate subito.', 'How many it starred right away.'),
            unreachable: d(list(S), 'Caselle che non hanno risposto.', 'Mailboxes that didn’t answer.'),
          }),
        },
      ],
      [
        'delete',
        '/api/star-rules/{id}',
        t('Togli una regola', 'Remove a rule'),
        { p: id('Id della regola.', 'Rule id.'), res: list(ref('Rule')) },
      ],
      ['get', '/api/topics', t('Le categorie', 'The categories'), { res: ref('Topics') }],
      [
        'post',
        '/api/topics',
        t('Aggiungi una categoria', 'Add a category'),
        { body: ref('TopicInput'), res: ref('Topics'), why: t('Al massimo 40.', 'At most 40.') },
      ],
      [
        'put',
        '/api/topics/{id}',
        t('Cambia nome e regole', 'Change name and rules'),
        { p: id('Id della categoria.', 'Category id.'), body: ref('TopicInput'), res: ref('Topics') },
      ],
      [
        'delete',
        '/api/topics/{id}',
        t('Elimina una categoria', 'Delete a category'),
        {
          p: id('Id della categoria.', 'Category id.'),
          res: ref('Topics'),
          why: t('I messaggi restano dove sono.', 'The messages stay where they are.'),
        },
      ],
      [
        'put',
        '/api/topics/{id}/menu',
        t('Mostrala o no nel menu', 'Show it in the menu or not'),
        { p: id('Id della categoria.', 'Category id.'), body: o({ on: B }), res: ref('Topics') },
      ],
      [
        'put',
        '/api/topics/settings',
        t('Accendi o spegni le categorie', 'Turn categories on or off'),
        { body: o({ on: B }), res: ref('Topics') },
      ],
      [
        'post',
        '/api/topics/defaults',
        t('Rimetti quelle di serie', 'Put the built-in ones back'),
        { res: ref('Topics') },
      ],
      [
        'post',
        '/api/topics/said',
        t('Di’ in che categoria va un messaggio', 'Say which category a message belongs to'),
        {
          body: o({
            messages: list(ref('MessageRef')),
            topic: d(nul(S), 'null: in nessuna.', 'null: in none.'),
            'sender?': d(
              B,
              'Da ora in poi tutto ciò che scrive quel mittente.',
              'From now on everything from that sender.',
            ),
          }),
          res: ref('Topics'),
          err: [404, 502],
        },
      ],
      [
        'post',
        '/api/categories',
        t('Correggi il gruppo di un mittente', 'Correct a sender’s group'),
        {
          body: o({
            address: S,
            category: d(
              nul(single('person', 'notification', 'newsletter')),
              'null: di nuovo automatico.',
              'null: automatic again.',
            ),
            'message?': d(
              ref('MessageRef'),
              'Il messaggio da cui è partita la correzione, per imparare anche da quello.',
              'The message the correction came from, to learn from that one too.',
            ),
          }),
          res: OK,
          why: t(
            'I tre gruppi della posta smart, non le categorie di /api/topics. Vale per quel mittente; un modello impara dalle correzioni e sposta fra newsletter e notifiche anche i messaggi simili di altri.',
            'The three smart mail groups, not the categories of /api/topics. It holds for that sender; a model learns from the corrections and moves similar messages of others between newsletters and notifications too.',
          ),
        },
      ],
      [
        'get',
        '/api/subscriptions',
        t('Newsletter e liste che ricevo', 'Newsletters and lists I get'),
        { res: ref('Subscriptions'), why: t('Solo dagli ultimi 3 mesi.', 'Only from the last 3 months.') },
      ],
      [
        'post',
        '/api/message/unsubscribe',
        t('Disiscriviti con un clic', 'Unsubscribe with one click'),
        {
          body: {
            allOf: [
              ref('MessageRef'),
              o({
                'forged?': d(
                  B,
                  'Il mittente non è verificato (`unsubscribeForged`) e chi legge, avvisato, va avanti.',
                  'The sender isn’t verified (`unsubscribeForged`) and the reader, once told, goes on.',
                ),
              }),
            ],
          },
          res: o({ ok: B, host: S }),
          err: [404, 409, 429, 502],
          why: t('Solo se `unsubscribe.kind` è `clic`.', 'Only if `unsubscribe.kind` is `clic`.'),
        },
      ],
      [
        'post',
        '/api/subscriptions/trash',
        t('Cestina la posta di una lista', 'Trash the mail of a list'),
        {
          body: o({ accountId: S, address: S }),
          res: o({ undo: list(ref('UndoInfo')), moved: I, remaining: I }),
          err: [404, 502],
          why: t(
            '500 messaggi alla volta: si richiama finché `remaining` è zero.',
            '500 messages at a time: call again until `remaining` is zero.',
          ),
        },
      ],
      [
        'get',
        '/api/spam',
        t('Quanto ha imparato il filtro spam', 'How much the spam filter has learnt'),
        { res: ref('SpamLearned') },
      ],
      ['delete', '/api/spam', t('Fagli dimenticare tutto', 'Make it forget everything'), { res: ref('SpamLearned') }],
      [
        'post',
        '/api/spam/learn',
        t('Fallo imparare dalla posta che c’è', 'Make it learn from the mail already there'),
        { res: { allOf: [ref('SpamLearned'), o({ errors: list(o({ accountId: S, error: S })) })] }, err: [429] },
      ],
      [
        'post',
        '/api/not-spam',
        t('“Non è spam”', '“Not spam”'),
        {
          body: o({ messages: { ...list(ref('MessageRef')), minItems: 1, maxItems: 200 } }),
          res: OK,
          err: [404, 409, 502],
        },
      ],
    ],
  },
];
