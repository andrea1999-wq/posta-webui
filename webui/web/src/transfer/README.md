# Export and import

**English** · [Italiano](#esportare-e-importare) · [all the components](../../../README.md)

A mailbox in a file, and back. The server does the work ([`transfer/`](../../../../server/src/transfer/README.md)): here it is started, followed and stopped.

| File | What it does |
|---|---|
| `export.ts` | starts the download |
| `upload.ts` | sends the file to import, in pieces |
| `transferText.ts` | how it went, in a sentence |
| `components/TransferSettings.tsx` | the section of the settings |
| `components/SettingsFile.tsx` | the settings in a file, and back |
| `components/ExportForm.tsx` | what to export, and its password |
| `components/ImportForm.tsx` | what to import, and where |
| `components/TransferStatus.tsx` | how far it is, or how it ended |

---

# Esportare e importare

[English](#export-and-import) · **Italiano** · [tutti i componenti](../../../README.md)

Una casella in un file, e viceversa. Il lavoro lo fa il server ([`transfer/`](../../../../server/src/transfer/README.md)): qui lo si comincia, lo si segue e lo si ferma.

| File | Che cosa fa |
|---|---|
| `export.ts` | fa partire lo scaricamento |
| `upload.ts` | manda il file da importare, a pezzi |
| `transferText.ts` | com’è andata, in una frase |
| `components/TransferSettings.tsx` | la sezione delle impostazioni |
| `components/SettingsFile.tsx` | le impostazioni in un file, e viceversa |
| `components/ExportForm.tsx` | che cosa esportare, e la sua password |
| `components/ImportForm.tsx` | che cosa importare, e dove |
| `components/TransferStatus.tsx` | a che punto è, o com’è finita |
