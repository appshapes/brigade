// How a team's board stays current in every tab: one tab waits at the server for all of them.
//
// A browser opens about six connections to one server, so a request that waits in each tab would leave none for the
// rest. The tab that holds the lock asks `changes`, and hands each answer to the others. When it closes, the browser
// gives the lock to the next one.

import type { ChangesAnswer } from "../shapes.ts";
import { ask, Failed, isNotLetIn, isOut, LOADS, onSignedOut } from "./ask.ts";
import type { Store } from "./store.ts";

/** `live`: what is on the page is what the server has. `lost`: the server does not answer, and is asked again. */
export type State = "live" | "lost" | "out";

/** What one tab tells the others of a team's board. */
type Word =
  /** `had` names what the one that asked had sessions say: a change of that moves no position. */
  | { from: number; had: string; answer: ChangesAnswer }
  /** The one that waits heard that nothing is new, or that the server does not answer. */
  | { state: State };

const WAIT_SECONDS = 25;
/** How long a tab that is looked at hears nothing before it asks for itself, and takes the lock. */
const SILENCE = (WAIT_SECONDS + 15) * 1000;

export class Line {
  state: State = "live";
  /** Once it is `out`: whether they are signed in still, and the team lets them in no more. */
  isLetGo = false;
  /** The build of the app that the server has, once it is another than this page's. */
  newer = false;
  private store: Store;
  private build: string;
  /** The tabs of this person's that show this board, once it is known who that is. */
  private channel: BroadcastChannel | undefined;
  private name = "";
  private deaf: (() => void) | undefined;
  private heard = Date.now();
  /** This tab's turn to wait for all of them, while it has it. */
  private turn: symbol | undefined;
  /** Ends the turn at once, whatever is still on its way. */
  private letGo: (() => void) | undefined;
  /** The page was left. */
  private left = false;
  /** Gives up the place in the line for the lock. */
  private place: AbortController | undefined;
  private ended = false;
  private wait: AbortController | undefined;
  private timer: ReturnType<typeof setInterval>;
  private listeners = new Set<() => void>();
  private catching: Promise<void> | undefined;

  constructor(store: Store, build: string) {
    this.store = store;
    this.build = build;
    this.timer = setInterval(() => this.look(), 5000);
    document.addEventListener("visibilitychange", this.back);
    addEventListener("online", this.back);
    addEventListener("pagehide", this.leave);
    addEventListener("pageshow", this.come);
  }

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  /** Reads the board, and keeps it current from then on, with the other tabs of that account. `you` is who that is on this board. */
  async start(whose: Promise<{ account: string; you: string | undefined }>): Promise<void> {
    // A board that was looked at before may have begun its positions anew since.
    this.store.forget();
    this.store.lost = false;
    const [{ account, you }] = await Promise.all([whose, this.load()]);
    // Somebody else signed in between the two answers, and this board is the first one's. Every request says whose the page is
    // by now, so the next answer is theirs, or none.
    if (!this.ended && this.store.shown?.you !== you) await this.load();
    if (this.ended) return;
    // Tabs of another build speak another language, so they have a line of their own until they load themselves anew. And what
    // one person's tab hears is nothing for another's: neither what is on the board, nor that somebody is signed out.
    this.name = `brigade-board ${this.build} ${this.store.team_ref} ${account}`;
    this.channel = new BroadcastChannel(this.name);
    this.channel.onmessage = ({ data }: MessageEvent<Word>) => this.hear(data);
    // The wait for changes can last long after something else was refused.
    this.deaf = onSignedOut(() => this.state !== "out" && void this.catchUp());
    void this.queue(false);
    // What another tab told between this one's answer and its first word is asked for: nothing says that it was missed.
    const locks = await navigator.locks?.query();
    if (!this.ended && !this.turn && locks?.held?.some(({ name }) => name === this.name)) void this.catchUp();
  }

  stop(): void {
    this.ended = true;
    this.deaf?.();
    this.leave();
    clearInterval(this.timer);
    this.channel?.close();
    document.removeEventListener("visibilitychange", this.back);
    removeEventListener("online", this.back);
    removeEventListener("pagehide", this.leave);
    removeEventListener("pageshow", this.come);
  }

  /**
   * A page that is left lets go of the lock by itself, or of its place in the line for it: WebKit never finishes the
   * next page of the tab when it is still held or asked for, so a reload would show nothing.
   */
  private leave = (): void => {
    this.left = true;
    this.place?.abort();
    this.turn = undefined;
    this.wait?.abort();
    this.letGo?.();
  };

  /** The browser had kept the page, and shows it again. */
  private come = (): void => {
    if (!this.left || this.ended) return;
    this.left = false;
    // One that was left before it had read the board stands in line once it has.
    if (this.place) void this.queue(false);
  };

  private async load(): Promise<void> {
    const board = await ask("board", { team_ref: this.store.team_ref }, AbortSignal.timeout(LOADS));
    this.newer ||= board.app !== this.build;
    this.store.load(board);
    this.is("live");
  }

  /** Nothing came: the person is let in no more, or the server does not answer. */
  private out(error: unknown): void {
    this.isLetGo = isNotLetIn(error);
    this.is(isOut(error) ? "out" : "lost");
  }

  private is(state: State): void {
    this.heard = Date.now();
    if (this.state === state) return;
    this.state = state;
    this.store.lost = state === "lost";
    for (const listener of this.listeners) listener();
  }

  /** Stands in line for the lock, and leads once it has it. */
  private async queue(steal: boolean): Promise<void> {
    // One place for a tab: what it stood in before is given up.
    this.place?.abort();
    const place = (this.place = new AbortController());
    if (this.left) return;
    const lead = async () => {
      if (this.ended || place.signal.aborted) return;
      const turn = (this.turn = Symbol());
      await Promise.race([this.lead(turn), new Promise<void>((over) => (this.letGo = over))]);
    };
    try {
      if (!("locks" in navigator)) return await lead();
      await navigator.locks.request(this.name, steal ? { steal: true } : { signal: place.signal }, lead);
    } catch {
      // A page that is gone stands in no line: it would be turned away at once, and ask again without end.
      if (this.left || place.signal.aborted) return;
      // Another tab took the lock, because it had heard nothing from this one for long.
      this.turn = undefined;
      this.wait?.abort();
      if (!this.ended) void this.queue(false);
    }
  }

  private async lead(turn: symbol): Promise<void> {
    let pause = 500;
    while (!this.ended && this.turn === turn) {
      const { position: from, sessions: { name: had } } = this.store;
      this.wait = new AbortController();
      const late = setTimeout(() => this.wait?.abort(), (WAIT_SECONDS + 10) * 1000);
      try {
        // After a time with no server the first answer comes at once, and says that it is back.
        const wait_seconds = this.state === "live" ? WAIT_SECONDS : 0;
        const asks = { team_ref: this.store.team_ref, after: this.store.cursor, sessions: had, wait_seconds };
        const answer = await ask("changes", asks, this.wait.signal);
        if (this.turn !== turn) break;
        pause = 500;
        this.say({ from, had, answer });
        await this.hearAnswer(from, had, answer);
      } catch (error) {
        if (this.ended || this.turn !== turn) break;
        if (isOut(error)) {
          this.say({ state: "out" });
          this.out(error);
          break;
        }
        if (this.hurried) {
          this.hurried = false;
          continue;
        }
        this.say({ state: "lost" });
        this.is("lost");
        await new Promise((over) => setTimeout(over, error instanceof Failed ? (error.wait ?? pause) : pause));
        pause = Math.min(pause * 2, 10_000);
      } finally {
        clearTimeout(late);
      }
    }
  }

  private say(word: Word): void {
    if (!this.ended) this.channel?.postMessage(word);
  }

  private hear(word: Word): void {
    if (this.ended) return;
    // It can be late, and the person be back in this tab by now. So who hears that nobody is signed in asks for themselves.
    if ("state" in word && word.state === "out") return void (this.state !== "out" && this.catchUp());
    if ("state" in word) return this.is(word.state);
    // What fails here is asked for again with the next word.
    this.hearAnswer(word.from, word.had, word.answer).catch((error) => this.out(error));
  }

  private async hearAnswer(from: number, had: string, answer: ChangesAnswer): Promise<void> {
    if ("reset" in answer) {
      this.store.forget();
      return this.load();
    }
    if (answer.app !== this.build) this.newer = true;
    // This tab missed what came before: it asks for that itself.
    if (from > this.store.position || (!answer.sessions && had !== this.store.sessions.name)) return this.catchUp();
    this.store.take(answer);
    this.is("live");
    if (this.newer) for (const listener of this.listeners) listener();
  }

  /** Asks for what this tab missed. */
  private catchUp(): Promise<void> {
    this.catching ??= (async () => {
      try {
        for (;;) {
          const { position: from, sessions: { name: had } } = this.store;
          const asks = { team_ref: this.store.team_ref, after: this.store.cursor, sessions: had, wait_seconds: 0 };
          const answer = await ask("changes", asks, AbortSignal.timeout(10_000));
          // Another tab told of other sentences meanwhile, and nothing says which of the two are the newer.
          if (had !== this.store.sessions.name) continue;
          await this.hearAnswer(from, had, answer);
          break;
        }
      } catch (error) {
        this.out(error);
      } finally {
        this.catching = undefined;
      }
    })();
    return this.catching;
  }

  private hurried = false;

  /** The tab is looked at again, or the network is back: what waits may wait on a connection that is gone. */
  private back = (): void => {
    if (document.visibilityState !== "visible" || this.ended || this.state === "out") return;
    this.store.hurry();
    if (Date.now() - this.heard < 5000) return;
    void this.catchUp();
    if (this.turn) {
      this.hurried = true;
      this.wait?.abort();
    }
  };

  private look(): void {
    if (this.turn || this.ended || this.state === "out" || document.visibilityState !== "visible") return;
    if (Date.now() - this.heard < SILENCE) return;
    void this.catchUp();
    void this.queue(true);
  }
}
