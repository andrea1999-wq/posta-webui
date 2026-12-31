export type SaveState = { kind: 'fermo' } | { kind: 'salvato'; at: Date } | { kind: 'errore' };

/**
 * Automatically saves what is being written: shortly after the last change, or now and then if one never stops.
 * One request at a time, so an old one never arrives after a new one.
 */
export class Autosalva {
  private pause: ReturnType<typeof setTimeout> | undefined;
  private limit: ReturnType<typeof setTimeout> | undefined;
  private inProgress: Promise<void> | null = null;
  private toSave = false;
  private stopped = false;

  constructor(
    private readonly save: () => Promise<unknown>,
    private readonly state: (s: SaveState) => void,
    private readonly times = { pause: 2000, limit: 15_000, retry: 10_000 },
  ) {}

  /** Something changed. */
  changed() {
    if (this.stopped) return;
    this.toSave = true;
    clearTimeout(this.pause);
    this.pause = setTimeout(() => void this.atOnce(), this.times.pause);
    this.limit ??= setTimeout(() => void this.atOnce(), this.times.limit);
  }
  /** Saves what is missing now, for example because the page goes to the background. */
  async atOnce(): Promise<void> {
    if (this.inProgress) await this.inProgress;
    if (this.stopped || !this.toSave || this.inProgress) return;
    this.removeWaits();
    this.toSave = false;
    this.inProgress = this.save()
      .then(
        () => !this.stopped && this.state({ kind: 'salvato', at: new Date() }),
        () => {
          if (this.stopped) return;
          this.toSave = true;
          this.state({ kind: 'errore' });
          if (!this.pause) this.pause = setTimeout(() => void this.atOnce(), this.times.retry);
        },
      )
      .then(() => {
        this.inProgress = null;
      });
    await this.inProgress;
  }
  /** Nothing leaves from here any more, and what was travelling has arrived: only then can we send or throw away. */
  async stop(): Promise<void> {
    this.stopped = true;
    this.removeWaits();
    await this.inProgress;
  }
  /** The send failed, or the draft is saved and writing goes on. */
  resume(changed: boolean) {
    this.stopped = false;
    this.toSave = false;
    if (changed) this.changed();
  }
  private removeWaits() {
    clearTimeout(this.pause);
    clearTimeout(this.limit);
    this.pause = this.limit = undefined;
  }
}
