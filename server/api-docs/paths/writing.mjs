// Writing, signatures, replies, export and import. What each row means is in ../paths.mjs.
import { t, d, S, I, TIME, single, list, nul, ref, o, PASSWORD } from '../schemas.mjs';
import { OK, id, FLAG } from './common.mjs';

export const writing = [
  {
    name: t('Scrivere e inviare', 'Writing and sending'),
    about: t(
      'Invio, bozze, messaggi in uscita, pixel di lettura e file grandi.',
      'Sending, drafts, outbox, reading pixel and big files.',
    ),
    ops: [
      [
        'post',
        '/api/send',
        t('Invia un messaggio', 'Send a message'),
        {
          form: true,
          res: ref('SendResult'),
          err: [404, 413, 429, 502],
          why: t(
            '`multipart/form-data`: il messaggio in JSON nel campo `payload`, i file nei campi `files`. Con `undoSeconds` o `sendAt` resta in uscita, e si può ancora fermare.',
            '`multipart/form-data`: the message as JSON in the `payload` field, the files in the `files` fields. With `undoSeconds` or `sendAt` it waits in the outbox and can still be stopped.',
          ),
        },
      ],
      [
        'post',
        '/api/drafts',
        t('Salva una bozza', 'Save a draft'),
        {
          form: true,
          res: ref('DraftResult'),
          err: [404, 413, 502],
          why: t('Stesso formato di /api/send.', 'Same format as /api/send.'),
        },
      ],
      [
        'get',
        '/api/send-limit',
        t('Quanto possono pesare gli allegati', 'How heavy attachments can be'),
        {
          q: { accountId: S },
          res: o({ files: d(I, 'In byte, tutti insieme.', 'In bytes, all together.') }),
          err: [404],
        },
      ],
      [
        'get',
        '/api/recipients',
        t('Suggerisci destinatari', 'Suggest recipients'),
        {
          q: { 'q?': d(S, 'Le prime lettere di nome o indirizzo.', 'The first letters of name or address.') },
          res: list(ref('Address')),
        },
      ],
      ['get', '/api/outbox', t('Messaggi in uscita', 'Messages in the outbox'), { res: list(ref('OutboxItem')) }],
      [
        'delete',
        '/api/outbox/{id}',
        t('Buttane uno', 'Throw one away'),
        { p: id('Id in uscita.', 'Outbox id.'), res: OK, err: [410] },
      ],
      [
        'post',
        '/api/outbox/{id}/cancel',
        t('Annulla l’invio e rimettilo in Bozze', 'Cancel the send and put it back in Drafts'),
        {
          p: id('Id in uscita.', 'Outbox id.'),
          res: ref('DraftResult'),
          err: [410, 502],
          why: t('410: è già partito.', '410: it already left.'),
        },
      ],
      [
        'post',
        '/api/outbox/{id}/send-now',
        t('Invia subito', 'Send now'),
        { p: id('Id in uscita.', 'Outbox id.'), res: OK, err: [410] },
      ],
      [
        'get',
        '/api/autosaves',
        t('Messaggi lasciati a metà', 'Unfinished messages'),
        { res: list(o({ id: S, updatedAt: TIME, subject: S, to: S })) },
      ],
      [
        'get',
        '/api/autosaves/{id}',
        t('Riprendine uno', 'Resume one'),
        { p: id('Id del salvataggio.', 'Autosave id.'), res: ref('Autosave'), err: [404] },
      ],
      [
        'put',
        '/api/autosaves/{id}',
        t('Salva un messaggio a metà', 'Save an unfinished message'),
        {
          p: id(
            'Lo sceglie chi salva: da 8 a 64 lettere, numeri o trattini.',
            'Chosen by whoever saves: 8 to 64 letters, digits or dashes.',
          ),
          body: ref('Autosave'),
          res: o({ updatedAt: TIME }),
        },
      ],
      [
        'delete',
        '/api/autosaves/{id}',
        t('Butta un messaggio a metà', 'Throw an unfinished message away'),
        { p: id('Id del salvataggio.', 'Autosave id.'), res: OK },
      ],
      [
        'get',
        '/api/tracked',
        t('Messaggi inviati con il pixel di lettura', 'Messages sent with the reading pixel'),
        { res: o({ messages: list(ref('TrackedMessage')) }) },
      ],
      [
        'get',
        '/api/tracked/open',
        t('Dove sta quel messaggio in Inviati', 'Where that message is in Sent'),
        {
          q: { accountId: S, messageId: S },
          res: o({ url: d(S, 'Indirizzo della pagina di Posta.', 'Address of the page in Posta.') }),
          err: [404, 502],
        },
      ],
      [
        'post',
        '/api/tracked/forget',
        t('Smetti di seguirlo', 'Stop following it'),
        { body: o({ accountId: S, messageId: S }), res: OK, err: [404] },
      ],
      [
        'get',
        '/i/{name}',
        t('L’immagine del pixel di lettura', 'The reading pixel’s image'),
        {
          open: true,
          dry: true,
          p: {
            name: d(
              S,
              'Segno del messaggio, con `.gif` (o `.htm` per l’esca dei programmi).',
              'The message’s mark, with `.gif` (or `.htm` for the programs’ bait).',
            ),
          },
          file: 'image/gif',
          why: t(
            'La chiede il programma di chi riceve: chiederla conta come un’apertura. Risponde sempre allo stesso modo, anche se il segno non esiste.',
            'Fetched by the recipient’s program: asking for it counts as an opening. The answer is always the same, even if the mark doesn’t exist.',
          ),
        },
      ],
      ['get', '/api/drives', t('Spazi per i file grandi', 'Storage for big files'), { res: ref('Drives') }],
      [
        'get',
        '/api/drives/check',
        t('Google Drive è pronto?', 'Is Google Drive ready?'),
        {
          res: o({
            google: d(
              single('ok', 'off', 'missing', 'unknown'),
              '`off`: API non accesa; `missing`: nessuno collegato.',
              '`off`: API not enabled; `missing`: none connected.',
            ),
          }),
        },
      ],
      [
        'delete',
        '/api/drives/{id}',
        t('Scollega uno spazio', 'Disconnect a storage'),
        { p: id('Id dello spazio.', 'Storage id.'), res: ref('Drives'), err: [404] },
      ],
      [
        'post',
        '/api/uploads',
        t('Comincia a caricare un file grande', 'Start uploading a big file'),
        {
          body: o({ driveId: S, name: S, 'type?': S, size: I }),
          res: o({ id: S, chunk: d(I, 'Byte di ogni pezzo.', 'Bytes of each piece.') }),
          err: [404, 502, 503],
        },
      ],
      [
        'put',
        '/api/uploads/{id}',
        t('Manda un pezzo', 'Send a piece'),
        {
          p: id('Id del caricamento.', 'Upload id.'),
          q: { from: d(I, 'Da che byte comincia.', 'Which byte it starts from.') },
          raw: true,
          res: o({
            next: d(I, 'Da dove continuare.', 'Where to go on from.'),
            'url?': d(S, 'Finito: il link da mettere nella mail.', 'Done: the link to put in the message.'),
          }),
          err: [404, 413, 502, 503],
        },
      ],
      [
        'delete',
        '/api/uploads/{id}',
        t('Annulla il caricamento o cancella il file', 'Cancel the upload or delete the file'),
        { p: id('Id del caricamento.', 'Upload id.'), res: OK, err: [404, 502, 503] },
      ],
    ],
  },
  {
    name: t('Firme', 'Signatures'),
    about: t(
      'Firme con un nome, per tutte le caselle o per una sola. Quale usare si sceglie nelle preferenze (`signatureUse`).',
      'Signatures with a name, for all the mailboxes or a single one. Which to use is chosen in the preferences (`signatureUse`).',
    ),
    ops: [
      ['get', '/api/signatures', t('Firme e modelli', 'Signatures and templates'), { res: list(ref('Signature')) }],
      [
        'post',
        '/api/signatures',
        t('Aggiungi una firma o un modello', 'Add a signature or a template'),
        {
          why: t(
            'Al massimo 60. Copiarne una in un’altra casella è aggiungerla di nuovo con quell’`accountId`.',
            'At most 60. Copying one to another mailbox is adding it again with that `accountId`.',
          ),
          body: ref('SignatureInput'),
          res: ref('Signature'),
          err: [404],
        },
      ],
      [
        'put',
        '/api/signatures/{id}',
        t('Cambia una firma, o spostala', 'Change a signature, or move it'),
        { p: id('Id della firma.', 'Signature id.'), body: ref('SignatureInput'), res: ref('Signature'), err: [404] },
      ],
      [
        'delete',
        '/api/signatures/{id}',
        t('Elimina una firma', 'Delete a signature'),
        { p: id('Id della firma.', 'Signature id.'), res: OK, err: [404] },
      ],
      [
        'get',
        '/api/office/mine',
        t('Che cosa si aggiunge a ciò che scrivo', 'What is added to what I write'),
        {
          q: { accountId: d(S, 'La casella da cui si scrive.', 'The mailbox one writes from.') },
          res: o({
            instead: d(
              list(S),
              'I nomi di quelle che prendono il posto della propria.',
              'The names of those that replace one’s own.',
            ),
            below: list(S),
          }),
          err: [404],
          why: t(
            'Solo quelle che oggi possono valere per questo indirizzo; quali esattamente dipende anche dai destinatari.',
            'Only those that may apply to this address today; which ones exactly also depends on the recipients.',
          ),
        },
      ],
      [
        'get',
        '/api/office',
        t('Le firme per tutti e i dati delle persone', 'Signatures for everybody and people’s details'),
        { who: 'manager', res: o({ signatures: list(ref('OfficeSignature')), people: ref('OfficePeople') }) },
      ],
      [
        'post',
        '/api/office/signatures',
        t('Aggiungi una firma per tutti', 'Add a signature for everybody'),
        {
          who: 'manager',
          body: ref('OfficeSignature'),
          res: ref('OfficeSignature'),
          why: t('Al massimo 50.', 'At most 50.'),
        },
      ],
      [
        'put',
        '/api/office/signatures/{id}',
        t('Cambia una firma per tutti', 'Change a signature for everybody'),
        {
          who: 'manager',
          p: id('Id della firma.', 'Signature id.'),
          body: ref('OfficeSignature'),
          res: ref('OfficeSignature'),
          err: [404],
        },
      ],
      [
        'delete',
        '/api/office/signatures/{id}',
        t('Elimina una firma per tutti', 'Delete a signature for everybody'),
        { who: 'manager', p: id('Id della firma.', 'Signature id.'), res: OK, err: [404] },
      ],
      [
        'put',
        '/api/office/order',
        t('Cambia l’ordine delle firme per tutti', 'Reorder the signatures for everybody'),
        {
          who: 'manager',
          body: o({ ids: list(S) }),
          res: OK,
          why: t(
            'Fra quelle che prendono il posto della propria vale la prima.',
            'Among those that replace one’s own, the first applies.',
          ),
        },
      ],
      [
        'put',
        '/api/office/people',
        t('Salva i dati delle persone', 'Save people’s details'),
        {
          who: 'manager',
          body: o({ people: ref('OfficePeople') }),
          res: ref('OfficePeople'),
          why: t('Sostituisce tutto l’elenco; al massimo 2000.', 'Replaces the whole list; at most 2000.'),
        },
      ],
      [
        'post',
        '/api/office/preview',
        t('Come viene una firma per una persona', 'How a signature comes out for a person'),
        { who: 'manager', body: o({ html: S, email: S }), res: o({ html: S }) },
      ],
      [
        'get',
        '/api/office/clicks',
        t(
          'Quanto si seguono i link delle firme per tutti',
          'How often the links of the signatures for everybody are followed',
        ),
        {
          who: 'manager',
          res: ref('OfficeClicks'),
          why: t('Solo numeri: né chi, né da quale messaggio.', 'Only numbers: neither who, nor from which message.'),
        },
      ],
      [
        'get',
        '/c/{token}',
        t('Un link contato di una firma', 'A counted link of a signature'),
        {
          open: true,
          dry: true,
          p: { token: S },
          file: 'text/plain',
          err: [404],
          why: t(
            'Porta alla pagina (302) e aggiunge un clic al giorno.',
            'Leads to the page (302) and adds a click to the day.',
          ),
        },
      ],
    ],
  },
  {
    name: t('Risposte pronte e assenze', 'Ready-made replies and absences'),
    about: t(
      'Testi da mettere in un messaggio, risposta automatica di chi è via e messaggi che aspettano una risposta.',
      'Texts to put in a message, the automatic answer of whoever is away and messages waiting for an answer.',
    ),
    ops: [
      [
        'get',
        '/api/replies',
        t('Le mie risposte pronte', 'My ready-made replies'),
        {
          res: o({
            own: list(ref('ReadyReply')),
            shared: d(
              list(ref('ReadyReply')),
              'Condivise da chi gestisce il server.',
              'Shared by whoever manages the server.',
            ),
          }),
        },
      ],
      [
        'post',
        '/api/replies',
        t('Aggiungi una risposta pronta', 'Add a ready-made reply'),
        { body: ref('ReadyReplyInput'), res: ref('ReadyReply'), why: t('Al massimo 200.', 'At most 200.') },
      ],
      [
        'put',
        '/api/replies/{id}',
        t('Cambia una risposta pronta', 'Change a ready-made reply'),
        { p: id('Id della risposta.', 'Reply id.'), body: ref('ReadyReplyInput'), res: ref('ReadyReply'), err: [404] },
      ],
      [
        'delete',
        '/api/replies/{id}',
        t('Elimina una risposta pronta', 'Delete a ready-made reply'),
        { p: id('Id della risposta.', 'Reply id.'), res: OK, err: [404] },
      ],
      [
        'post',
        '/api/replies/{id}/text',
        t('Il testo per questo messaggio', 'The text for this message'),
        {
          p: id('Id della risposta, propria o condivisa.', 'Reply id, one’s own or shared.'),
          body: o({
            accountId: S,
            'to?': d(S, 'I destinatari, come nel messaggio.', 'The recipients, as in the message.'),
            'subject?': S,
          }),
          res: o({ html: S, text: S }),
          err: [404],
          why: t(
            'Con i dati già compilati; dove manca qualcosa della persona o del messaggio c’è “…”.',
            'With the details already filled in; where something of the message is missing there is “…”.',
          ),
        },
      ],
      [
        'get',
        '/api/office/replies',
        t('Le risposte condivise', 'The shared replies'),
        { who: 'manager', res: o({ replies: list(ref('ReadyReply')) }) },
      ],
      [
        'post',
        '/api/office/replies',
        t('Condividi una risposta', 'Share a reply'),
        { who: 'manager', body: ref('ReadyReplyInput'), res: ref('ReadyReply') },
      ],
      [
        'put',
        '/api/office/replies/{id}',
        t('Cambia una risposta condivisa', 'Change a shared reply'),
        {
          who: 'manager',
          p: id('Id della risposta.', 'Reply id.'),
          body: ref('ReadyReplyInput'),
          res: ref('ReadyReply'),
          err: [404],
        },
      ],
      [
        'delete',
        '/api/office/replies/{id}',
        t('Elimina una risposta condivisa', 'Delete a shared reply'),
        { who: 'manager', p: id('Id della risposta.', 'Reply id.'), res: OK, err: [404] },
      ],
      ['get', '/api/away', t('La mia risposta automatica', 'My automatic answer'), { res: ref('AwayStatus') }],
      [
        'put',
        '/api/away',
        t('Cambia la risposta automatica', 'Change the automatic answer'),
        { body: ref('Away'), res: ref('AwayStatus'), err: [404] },
      ],
      [
        'get',
        '/api/office/away',
        t('Le risposte automatiche decise per gli altri', 'The automatic answers decided for others'),
        { who: 'manager', res: o({ away: list(ref('OfficeAway')) }) },
      ],
      [
        'put',
        '/api/office/away',
        t('Decidi le risposte automatiche per gli altri', 'Decide the automatic answers for others'),
        {
          who: 'manager',
          body: o({ away: list(ref('OfficeAway')) }),
          res: o({ away: list(ref('OfficeAway')) }),
          why: t(
            'Sostituisce tutto l’elenco; al massimo 500 indirizzi.',
            'Replaces the whole list; at most 500 addresses.',
          ),
        },
      ],
      [
        'get',
        '/api/awaited',
        t('I messaggi che aspettano una risposta', 'The messages waiting for an answer'),
        {
          res: ref('Awaited'),
          why: t(
            'Si aggiungono spedendo con `awaitUntil`; chi risponde li toglie.',
            'They are added by sending with `awaitUntil`; whoever answers takes them away.',
          ),
        },
      ],
      [
        'put',
        '/api/awaited/{id}',
        t('Aspetta ancora', 'Wait longer'),
        { p: id('Id dell’attesa.', 'Id of the wait.'), body: o({ until: TIME }), res: ref('Awaited'), err: [404] },
      ],
      [
        'delete',
        '/api/awaited/{id}',
        t('Non aspettare più', 'Stop waiting'),
        { p: id('Id dell’attesa.', 'Id of the wait.'), res: ref('Awaited'), err: [404] },
      ],
      [
        'get',
        '/api/awaited/{id}/open',
        t('La pagina di quel messaggio', 'The page of that message'),
        { p: id('Id dell’attesa.', 'Id of the wait.'), res: o({ url: S }), err: [404, 502] },
      ],
    ],
  },
  {
    name: t('Esportare e importare', 'Export and import'),
    about: t(
      'Una casella in un file, e viceversa: uno ZIP con un MBOX per cartella.',
      'A mailbox in a file, and back: a ZIP with one MBOX per folder.',
    ),
    ops: [
      ['get', '/api/transfers', t('A che punto sono', 'How far they are'), { res: list(ref('Transfer')) }],
      [
        'delete',
        '/api/transfers/{id}',
        t('Ferma un lavoro, o dimentica com’è finito', 'Stop one, or forget how it ended'),
        { p: id('Id del lavoro.', 'Its id.'), res: OK },
      ],
      [
        'post',
        '/api/export',
        t('La password del file che sta per partire', 'The password of the file about to be exported'),
        {
          why: t(
            'Facoltativa. Vale due minuti, per l’esportazione con lo stesso `id`.',
            'Optional. It lasts two minutes, for the export with the same `id`.',
          ),
          body: o({ id: S, password: PASSWORD }),
          res: OK,
        },
      ],
      [
        'get',
        '/api/export',
        t('Scarica una casella', 'Download a mailbox'),
        {
          dry: true,
          q: {
            id: d(
              S,
              'Lo sceglie chi chiama, per seguirla in /api/transfers.',
              'Chosen by the caller, to follow it in /api/transfers.',
            ),
            accountId: S,
            'folder?': d(S, 'Solo questa cartella.', 'This folder only.'),
            'locked?': FLAG('Rifiuta se la password non è arrivata.', 'Refuses if the password didn’t arrive.'),
          },
          file: 'application/zip',
          err: [404, 409, 502],
        },
      ],
      [
        'post',
        '/api/import',
        t('Annuncia un file da importare', 'Announce a file to import'),
        {
          body: o({ name: S, size: I }),
          res: o({ id: S, chunk: d(I, 'Byte di ogni pezzo.', 'Bytes of each piece.') }),
          err: [413],
        },
      ],
      [
        'put',
        '/api/import/{id}',
        t('Manda un pezzo', 'Send a piece'),
        {
          p: id('Id del file.', 'File id.'),
          q: { at: d(I, 'Da che byte comincia.', 'Which byte it starts from.') },
          raw: true,
          res: o({ received: d(I, 'Quanto è arrivato: si continua da lì.', 'How much arrived: go on from there.') }),
          err: [404],
        },
      ],
      [
        'post',
        '/api/import/{id}',
        t('Comincia a importare', 'Start importing'),
        {
          why: t(
            '423: il file ha una password, o quella mandata non è giusta.',
            '423: the file has a password, or the one sent is wrong.',
          ),
          p: id('Id del file.', 'File id.'),
          body: o({
            accountId: S,
            'folder?': d(nul(S), 'Senza, le cartelle indicate dal file.', 'Without it, the folders the file says.'),
            'password?': PASSWORD,
          }),
          res: ref('Transfer'),
          err: [404, 409, 423],
        },
      ],
      [
        'delete',
        '/api/import/{id}',
        t('Butta il file caricato', 'Throw the uploaded file away'),
        { p: id('Id del file.', 'File id.'), res: OK },
      ],
      [
        'get',
        '/api/settings/export',
        t('Scarica le impostazioni', 'Download the settings'),
        { dry: true, res: ref('SettingsFile') },
      ],
      [
        'post',
        '/api/settings/import',
        t('Riprendi le impostazioni da un file', 'Take the settings from a file'),
        {
          body: ref('SettingsFile'),
          res: ref('SettingsImported'),
          err: [413],
          why: t(
            'Si aggiungono a ciò che c’è, senza doppioni; le preferenze lo sostituiscono. Le caselle si riconoscono dall’indirizzo.',
            'They are added to what is there, without repeating it; the preferences replace it. Mailboxes are recognised by their address.',
          ),
        },
      ],
    ],
  },
];
