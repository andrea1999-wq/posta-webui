# The open message

**English** · [Italiano](#il-messaggio-aperto) · [all the components](../../../README.md)

The message’s HTML is shown in an isolated frame: never add `allow-scripts` there.

| File | What it does |
|---|---|
| `pixel.ts` | what to say about tracking pixels |
| `download.ts` | downloading attachments |
| `openAfter.ts` | what opens by itself once downloaded |
| `keep.ts` | how many messages already read stay in memory |
| `print.ts` | printing |
| `pec.ts` | certified mail (PEC): the real message, and what a receipt says |
| `pdf.ts` | export to PDF, written here |
| `pdfDocument.ts` | PDF.js, loaded only when a PDF is opened |
| `pdfZoom.ts` | sizes and pages of the PDF reader |
| `components/Reader.tsx` | the open conversation |
| `components/Summary.tsx` | the summary of a long conversation, by one’s own assistant |
| `components/MessageCard.tsx` | one message of the conversation |
| `components/MessageParts.tsx` | plain text, one-time code, unsubscribe, “looks like spam” |
| `components/AttachmentChip.tsx` | an attachment, with its download |
| `components/MessageFrame.tsx` | the isolated frame |
| `components/MessageMenu.tsx` | the “More” menu |
| `components/MessageCheck.tsx` | the shield, which opens by itself when orange or red |
| `components/AttachmentViewer.tsx` | attachments that open here |
| `components/PdfReader.tsx` | the PDF reader, on every device |
| `components/PecMessage.tsx` | a certified message, in place of its envelope |
| `components/InvoiceView.tsx` | an electronic invoice |
| `components/Pixel.tsx` | the tracking pixel icon |
| `components/QuickButton.tsx` | the reply buttons over the message |

---

# Il messaggio aperto

[English](#the-open-message) · **Italiano** · [tutti i componenti](../../../README.md)

L’HTML del messaggio si mostra in un riquadro isolato: non aggiungerci mai `allow-scripts`.

| File | Che cosa fa |
|---|---|
| `pixel.ts` | che cosa dire dei pixel spia |
| `download.ts` | scaricamento degli allegati |
| `openAfter.ts` | che cosa si apre da solo appena scaricato |
| `keep.ts` | quanti messaggi già letti restano in memoria |
| `print.ts` | stampa |
| `pec.ts` | posta certificata (PEC): il messaggio vero, e che cosa dice una ricevuta |
| `pdf.ts` | esportazione in PDF, scritta qui |
| `pdfDocument.ts` | PDF.js, caricato solo quando si apre un PDF |
| `pdfZoom.ts` | misure e pagine del lettore di PDF |
| `components/Reader.tsx` | la conversazione aperta |
| `components/Summary.tsx` | il riassunto di una conversazione lunga, dal proprio assistente |
| `components/MessageCard.tsx` | un messaggio della conversazione |
| `components/MessageParts.tsx` | testo semplice, codice monouso, disiscrizione, “sembra spam” |
| `components/AttachmentChip.tsx` | un allegato, con il suo scaricamento |
| `components/MessageFrame.tsx` | il riquadro isolato |
| `components/MessageMenu.tsx` | il menu “Altro” |
| `components/MessageCheck.tsx` | lo scudo, che si apre da solo quando è arancione o rosso |
| `components/AttachmentViewer.tsx` | allegati che si aprono qui |
| `components/PdfReader.tsx` | il lettore di PDF, su ogni dispositivo |
| `components/PecMessage.tsx` | un messaggio certificato, al posto della sua busta |
| `components/InvoiceView.tsx` | una fattura elettronica |
| `components/Pixel.tsx` | l’icona dei pixel spia |
| `components/QuickButton.tsx` | i tasti per rispondere sopra il messaggio |
