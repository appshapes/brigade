// The team whose board is open, and what every part of the page shares.

import { createContext, useContext, useEffect, useMemo, useState, useSyncExternalStore, type ReactNode } from "react";
import type { Act, ItemWhole, MeAnswer } from "../shapes.ts";
import { ask, Failed, sentence } from "../core/ask.ts";
import { Line, type State } from "../core/line.ts";
import type { Store, Shown } from "../core/store.ts";
import { storeOf } from "./stores.ts";

export const BUILD = document.querySelector<HTMLMetaElement>('meta[name="brigade-app"]')?.content ?? "";

export interface Team {
  store: Store;
  line: Line;
  me: MeAnswer;
  act(act: Act): void;
}

export const TeamContext = createContext<Team | undefined>(undefined);

export function useTeam(): Team {
  const team = useContext(TeamContext);
  if (!team) throw new Error("no team is open");
  return team;
}

/** The board as it is now. */
export function useShown(): Shown {
  const { store } = useTeam();
  return useSyncExternalStore(store.subscribe, () => store.shown)!;
}

export function useLine(): { state: State; newer: boolean } {
  const { line } = useTeam();
  const state = useSyncExternalStore(line.subscribe, () => line.state);
  const newer = useSyncExternalStore(line.subscribe, () => line.newer);
  return { state, newer };
}

/** A work item whole, read now and whenever it changes. `null` when the board has none by that id. */
export function useWhole(id: string): ItemWhole | null | undefined {
  const { store } = useTeam();
  useEffect(() => store.opened(id), [store, id]);
  return useSyncExternalStore(store.subscribe, () => (store.missing.has(id) ? null : store.whole(id)));
}

let who: Promise<MeAnswer> | undefined;
/** Who is signed in, asked once for as long as the page is open. */
export function me(): Promise<MeAnswer> {
  who ??= ask("me", {});
  who.catch(() => (who = undefined));
  return who;
}

export function Open({ team_ref, children }: { team_ref: string; children: ReactNode }) {
  const [team, setTeam] = useState<Team>();
  const [failed, setFailed] = useState<unknown>();
  const [again, setAgain] = useState(0);
  useEffect(() => {
    const store = storeOf(team_ref);
    const line = new Line(store, BUILD);
    let left = false;
    setTeam(undefined);
    setFailed(undefined);
    // Both at once: the board does not wait for who is reading it.
    Promise.all([me(), line.start()]).then(
      ([me]) => {
        if (left) return;
        localStorage.setItem("brigade-team", team_ref);
        setTeam({ store, line, me, act: (act) => store.act(act) });
      },
      (error) => {
        line.stop();
        if (!left) setFailed(error);
      },
    );
    return () => {
      left = true;
      line.stop();
    };
  }, [team_ref, again]);
  if (failed) return <Trouble error={failed} again={() => setAgain(again + 1)} />;
  if (!team) return <p className="wait" role="status">Opening the board…</p>;
  return <TeamContext value={team}>{children}</TeamContext>;
}

/** Why there is nothing to see, and what to do about it. */
export function Trouble({ error, again }: { error: unknown; again: () => void }) {
  if (error instanceof Failed && error.code === "unauthenticated") return <SignedOut />;
  return (
    <main className="alone">
      <h1>The board could not be opened</h1>
      <p>{sentence(error)}</p>
      <button type="button" className="first" onClick={again}>Try again</button>
    </main>
  );
}

export function SignedOut() {
  return (
    <main className="alone">
      <h1>You are signed out here</h1>
      <p>Sign in again to see the board. If somebody removed you from the team, ask its owner for a new link.</p>
      <a className="button first" href="/app/sign-in">Sign in</a>
    </main>
  );
}

/** Counts down to nothing: the time, said shortly, that is right when it is drawn. */
export function When({ at }: { at: string }) {
  const { short, whole } = useMemo(() => when(at), [at]);
  return <time dateTime={at} title={whole}>{short}</time>;
}

function when(at: string): { short: string; whole: string } {
  const date = new Date(at);
  const minutes = Math.round((Date.now() - date.getTime()) / 60_000);
  const whole = date.toLocaleString(undefined, { dateStyle: "long", timeStyle: "short" });
  if (minutes < 1) return { short: "now", whole };
  if (minutes < 60) return { short: `${minutes} min ago`, whole };
  if (minutes < 24 * 60) return { short: `${Math.round(minutes / 60)} h ago`, whole };
  const year = date.getFullYear() === new Date().getFullYear() ? {} : ({ year: "numeric" } as const);
  return { short: date.toLocaleDateString(undefined, { day: "numeric", month: "short", ...year }), whole };
}
