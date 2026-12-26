export type StatoSalvataggio = { tipo: 'fermo' } | { tipo: 'salvato'; ora: Date } | { tipo: 'errore' };

/**
 * Automatically saves what is being written: shortly after the last change, or now and then if one never stops.
 * One request at a time, so an old one never arrives after a new one.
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

  /** Something changed. */
  cambiato() {
    if (this.fermo) return;
    this.daSalvare = true;
    clearTimeout(this.pausa);
    this.pausa = setTimeout(() => void this.subito(), this.tempi.pausa);
    this.limite ??= setTimeout(() => void this.subito(), this.tempi.limite);
  }
  /** Saves what is missing now, for example because the page goes to the background. */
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
  /** Nothing leaves from here any more, and what was travelling has arrived: only then can we send or throw away. */
  async ferma(): Promise<void> {
    this.fermo = true;
    this.togliAttese();
    await this.inCorso;
  }
  /** The send failed, or the draft is saved and writing goes on. */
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
