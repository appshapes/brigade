// The team whose board is open, and what every part of the page shares.

import { createContext, useCallback, useContext, useEffect, useMemo, useState, useSyncExternalStore, type ReactNode } from "react";
import type { Act, ItemWhole, MeAnswer } from "../shapes.ts";
import { ask, Failed, sentence } from "../core/ask.ts";
import { Line, type State } from "../core/line.ts";
import type { Store, Shown } from "../core/store.ts";
import { useWritten, writes } from "./drafts.ts";
import { Mark } from "./icons.tsx";
import { goOn } from "./keeping.ts";
import { storeOf, tellLeft, useTelling } from "./stores.ts";

export const BUILD = document.querySelector<HTMLMetaElement>('meta[name="brigade-app"]')?.content ?? "";

export interface Team {
  store: Store;
  line: Line;
  me: MeAnswer;
  act(act: Act): void;
  /** Reads the board again from the beginning, as after a time signed out. */
  again(): void;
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
const nameOf = ({ account: { provider, address } }: MeAnswer): string => `${provider} ${address}`;
/** Who is signed in, asked once for as long as the page is open. */
export function me(): Promise<MeAnswer> {
  who ??= ask("me", {}).then((me) => {
    tellLeft(writes(nameOf(me)));
    return me;
  });
  who.catch(() => (who = undefined));
  return who;
}

/** Whether the person who was here is signed in again. Somebody else in this browser does not get what they wrote. */
async function isBack(): Promise<boolean> {
  const before = await who?.catch(() => undefined);
  const now = await ask("me", {});
  if (before && nameOf(before) !== nameOf(now)) {
    throw new Error("Another account is signed in here now. What was written here is shown to the person who wrote it alone.");
  }
  who = Promise.resolve(now);
  tellLeft(writes(nameOf(now)));
  return true;
}

export function Open({ team_ref, children }: { team_ref: string; children: ReactNode }) {
  const [team, setTeam] = useState<Team>();
  const [failed, setFailed] = useState<unknown>();
  const [times, setTimes] = useState(0);
  const again = useCallback(() => setTimes((times) => times + 1), []);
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
        setTeam({ store, line, me, act: (act) => store.act(act), again });
        goOn(store);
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
  }, [team_ref, times, again]);
  if (failed) return <Trouble error={failed} again={again} />;
  if (!team) return <Opening />;
  return <TeamContext value={team}>{children}</TeamContext>;
}

/** The page's own outline, so that nothing jumps when the board is there. */
export function Opening() {
  return (
    <div className="app opening">
      <div className="side" aria-hidden="true"><i /><i /><i /><i /></div>
      <main>
        <h1 className="said">Opening the board…</h1>
        <div className="top" aria-hidden="true"><i /></div>
        <div className="stage" aria-hidden="true"><i /><i /><i /><i /></div>
      </main>
    </div>
  );
}

/** Why there is nothing to see, and what to do about it. */
export function Trouble({ error, again }: { error: unknown; again: () => void }) {
  if (error instanceof Failed && error.code === "unauthenticated") return <SignedOut again={again} />;
  return (
    <main className="alone">
      <Mark />
      <h1>The board could not be opened</h1>
      <p>{sentence(error)}</p>
      <button type="button" className="first" onClick={again}>Try again</button>
      <Kept />
    </main>
  );
}

/** What somebody wrote and has not sent, when there is no board to show it on. */
function Kept() {
  const drafts = useWritten();
  const { refused } = useTelling();
  const texts = [...drafts, ...refused.flatMap(({ written }) => written)];
  if (texts.length === 0) return null;
  return (
    <section className="kept">
      <h2>You wrote this, and it is not on the board</h2>
      {texts.map((text, at) => <pre key={at} tabIndex={0}>{text}</pre>)}
    </section>
  );
}

export function SignedOut({ again }: { again: () => void }) {
  const { holds } = useTelling();
  const [other, setOther] = useState("");
  // Signed in again in another tab: this one goes on where it was, with what was written in it.
  useEffect(() => {
    const look = () => {
      if (document.visibilityState !== "visible") return;
      isBack().then(again, (error) => setOther(error instanceof Failed ? "" : sentence(error)));
    };
    addEventListener("focus", look);
    document.addEventListener("visibilitychange", look);
    return () => {
      removeEventListener("focus", look);
      document.removeEventListener("visibilitychange", look);
    };
  }, [again]);
  return (
    <main className="alone">
      <Mark />
      <h1>You are signed out here</h1>
      <p>Sign in again to see the board. If somebody removed you from the team, ask its owner for a new link.</p>
      {holds && !other && <p>What you wrote is still here. Sign in in the new tab, come back to this one, and it is where you left it.</p>}
      {other && <p role="alert">{other}</p>}
      <a className="button first" href={`/app/sign-in?back=${encodeURIComponent(location.pathname + location.search)}`} {...(holds ? { target: "_blank", rel: "noopener" } : {})}>Sign in{holds && " in a new tab"}</a>
      {!other && <Kept />}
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
