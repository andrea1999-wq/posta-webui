// The tests read the texts in Italian: Node's language varies from computer to computer.
Object.defineProperty(globalThis, 'navigator', {
  value: { language: 'it-IT', languages: ['it-IT'] },
  configurable: true,
});
