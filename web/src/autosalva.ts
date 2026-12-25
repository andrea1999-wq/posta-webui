export type StatoSalvataggio = { tipo: 'fermo' } | { tipo: 'salvato'; ora: Date } | { tipo: 'errore' };

/**
 * Salva da solo ciò che si sta scrivendo: poco dopo l'ultima modifica, o comunque ogni tanto se non ci si ferma mai.
 * Una richiesta alla volta, così una vecchia non arriva mai dopo una nuova.
 */
export class Autosalva {
  private pausa: ReturnType<typeof setTimeout> | undefined;
  private limite: ReturnType<typeof setTimeout> | undefined;
  private inCorso: Promise<void> | null = null;
  private daSalvare = false;
  private fermo = false;

  constructor(
    private readonly salva: () => Promise<unknown>,
    private readonly stato: (s: StatoSalvataggio) => void,
    private readonly tempi = { pausa: 2000, limite: 15_000, riprova: 10_000 },
  ) {}

  /** È cambiato qualcosa. */
  cambiato() {
    if (this.fermo) return;
    this.daSalvare = true;
    clearTimeout(this.pausa);
    this.pausa = setTimeout(() => void this.subito(), this.tempi.pausa);
    this.limite ??= setTimeout(() => void this.subito(), this.tempi.limite);
  }
  /** Salva adesso ciò che manca, per esempio perché la pagina passa in secondo piano. */
  async subito(): Promise<void> {
    if (this.inCorso) await this.inCorso;
    if (this.fermo || !this.daSalvare || this.inCorso) return;
    this.togliAttese();
    this.daSalvare = false;
    this.inCorso = this.salva().then(
      () => !this.fermo && this.stato({ tipo: 'salvato', ora: new Date() }),
      () => {
        if (this.fermo) return;
        this.daSalvare = true;
        this.stato({ tipo: 'errore' });
        if (!this.pausa) this.pausa = setTimeout(() => void this.subito(), this.tempi.riprova);
      },
    ).then(() => { this.inCorso = null; });
    await this.inCorso;
  }
  /** Da qui non parte più niente, e ciò che era in viaggio è arrivato: solo allora si può spedire o buttare via. */
  async ferma(): Promise<void> {
    this.fermo = true;
    this.togliAttese();
    await this.inCorso;
  }
  /** L'invio non è riuscito, o la bozza è salvata e si continua a scrivere. */
  riprendi(cambiato: boolean) {
    this.fermo = false;
    this.daSalvare = false;
    if (cambiato) this.cambiato();
  }
  private togliAttese() {
    clearTimeout(this.pausa);
    clearTimeout(this.limite);
    this.pausa = this.limite = undefined;
  }
}
