// Reads whole what the board's own answer has a row of: a work item, a project. One that is open on the page is read again
// whenever it changes.

import { Failed } from "./ask.ts";

export interface Read<One> {
  one: One;
  /** The position the board had when it was read. */
  at: number;
}

export class Reader<One> {
  /** What the board says it does not have. */
  readonly missing = new Set<string>();
  private held = new Map<string, Read<One>>();
  /** What is open on the page, how many times each, and the position each has to be read at. */
  private open = new Map<string, number>();
  private wanted = new Map<string, number>();
  private reading = new Set<string>();
  private readonly ask: (id: string) => Promise<Read<One>>;
  private readonly heard: () => void;

  constructor(ask: (id: string) => Promise<Read<One>>, heard: () => void) {
    this.ask = ask;
    this.heard = heard;
  }

  /** Reads one, and reads it again whenever it changes, until the page says it is closed. */
  opened(id: string): () => void {
    this.open.set(id, (this.open.get(id) ?? 0) + 1);
    if (!this.held.has(id)) void this.read(id);
    return () => {
      const left = (this.open.get(id) ?? 1) - 1;
      if (left > 0) this.open.set(id, left);
      else this.open.delete(id);
    };
  }

  /** Reads one that somebody is about to open. */
  ahead(id: string): void {
    if (!this.held.has(id) && !id.startsWith("new-")) void this.read(id);
  }

  /** Reads one that is open once more: something of it is new that is no change of the board's. */
  again(id: string): void {
    if (this.open.has(id)) void this.read(id);
  }

  get = (id: string): Read<One> | undefined => this.held.get(id);
  isReading = (id: string): boolean => this.reading.has(id);
  /** Everything that is held or open. */
  all = (): string[] => [...new Set([...this.held.keys(), ...this.open.keys()])];
  entries = (): Iterable<[string, Read<One>]> => this.held;

  /** Nothing from before can be held against what comes. */
  forget(): void {
    for (const read of this.held.values()) read.at = -1;
    this.wanted.clear();
    this.missing.clear();
  }

  /** Lets go of all of them: whoever looks is given none any more. */
  drop(): void {
    this.held.clear();
  }

  /** They have changed by this position. What is not open is let go of, and read when somebody opens it. */
  changed(ids: string[], at: number): void {
    for (const id of ids) {
      const had = this.held.get(id);
      const isRead = this.open.has(id) || this.reading.has(id);
      if (!isRead) this.missing.delete(id);
      if (had ? had.at >= at : !isRead) continue;
      if (isRead) {
        this.wanted.set(id, at);
        void this.read(id);
      } else this.held.delete(id);
    }
  }

  private async read(id: string): Promise<void> {
    if (this.reading.has(id) || id.startsWith("new-")) return;
    this.reading.add(id);
    let wait = 1000;
    let again = 20;
    for (;;) {
      try {
        const read = await this.ask(id);
        this.held.set(id, read);
        this.missing.delete(id);
        this.heard();
        if (read.at >= (this.wanted.get(id) ?? 0)) {
          this.wanted.delete(id);
          break;
        }
        // It has changed since that was answered.
        await new Promise((over) => setTimeout(over, again));
        again = Math.min(again * 2, 15_000);
      } catch (error) {
        // Only what the board says it does not have is missing. Whatever else went wrong, a sign-in that ran out too, may be over
        // the next time.
        if (error instanceof Failed && error.code === "not_found") {
          this.missing.add(id);
          this.heard();
          break;
        }
        if (!this.open.has(id)) break;
        await new Promise((over) => setTimeout(over, wait));
        wait = Math.min(wait * 2, 15_000);
      }
    }
    this.reading.delete(id);
  }
}
