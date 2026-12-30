# Signatures

**English** · [Italiano](#firme) · [all the components](../../../README.md)

Signatures with a name, for all the mailboxes or a single one, with pictures, layouts and social icons. The server keeps them ([`mail/signatures.rs`](../../../../server/src/mail/README.md)).

| File | What it does |
|---|---|
| `choose.ts` | which signature goes where, and putting it in a message |
| `useSignatures.ts` | reading and changing them on the server |
| `layouts.ts` | the ready-made layouts, drawn from one’s details |
| `networks.ts` | the services, with their colours and shapes |
| `social.ts` | the row of social icons, drawn as pictures |
| `office.ts` | signatures for everybody: their details, and people read from a file |
| `useFields.ts` | puts a detail where one is writing |
| `components/SignatureSettings.tsx` | the section of the settings: signatures and templates |
| `components/WhereUsed.tsx` | which one to use, mailbox by mailbox |
| `components/SignatureEditor.tsx` | writing one, with the same bar as a message |
| `components/LayoutPanel.tsx` | details, look and layout |
| `components/SocialPanel.tsx` | which icons, in what order and look |
| `components/NumberField.tsx` | a number typed by hand |
| `components/SignatureMenu.tsx` | while writing: another signature, or none |
| `components/OfficeSettings.tsx` | signatures for everybody, for whoever manages the server |
| `components/OfficeEditor.tsx` | writing one: whom it’s for, when, and how it comes out |
| `components/OfficePeople.tsx` | the details of each person |
| `components/OfficeClicks.tsx` | how often their links are followed |
| `components/OfficeNote.tsx` | while writing: which one will be added |

Icons are drawn here as PNG, because Gmail and Outlook don’t show SVG. The PC and Android apps still use plain text: the server keeps it equal to the signature chosen for new messages.

---

# Firme

[English](#signatures) · **Italiano** · [tutti i componenti](../../../README.md)

Firme con un nome, per tutte le caselle o per una sola, con foto, disposizioni e icone dei social. Le conserva il server ([`mail/signatures.rs`](../../../../server/src/mail/README.md)).

| File | Che cosa fa |
|---|---|
| `choose.ts` | quale firma va dove, e come entra in un messaggio |
| `useSignatures.ts` | leggerle e cambiarle sul server |
| `layouts.ts` | le disposizioni già pronte, disegnate con i propri dati |
| `networks.ts` | i servizi, con i loro colori e disegni |
| `social.ts` | la riga di icone dei social, disegnate come immagini |
| `office.ts` | firme per tutti: i loro dati, e le persone lette da un file |
| `useFields.ts` | mette un dato dove si sta scrivendo |
| `components/SignatureSettings.tsx` | la sezione delle impostazioni: firme e modelli |
| `components/WhereUsed.tsx` | quale usare, casella per casella |
| `components/SignatureEditor.tsx` | scriverne una, con la stessa barra dei messaggi |
| `components/LayoutPanel.tsx` | dati, aspetto e disposizione |
| `components/SocialPanel.tsx` | quali icone, in che ordine e con che aspetto |
| `components/NumberField.tsx` | un numero scritto a mano |
| `components/SignatureMenu.tsx` | mentre si scrive: un’altra firma, o nessuna |
| `components/OfficeSettings.tsx` | firme per tutti, per chi gestisce il server |
| `components/OfficeEditor.tsx` | scriverne una: per chi vale, quando, e come viene |
| `components/OfficePeople.tsx` | i dati di ogni persona |
| `components/OfficeClicks.tsx` | quante volte se ne seguono i link |
| `components/OfficeNote.tsx` | mentre si scrive: quale si aggiungerà |

Le icone si disegnano qui come PNG, perché Gmail e Outlook non mostrano gli SVG. Le app per PC e Android usano ancora il solo testo: il server lo tiene uguale alla firma scelta per i messaggi nuovi.
