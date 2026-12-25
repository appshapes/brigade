// The team whose board is open, and what every part of the page shares.

import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import type { ItemWhole, MeAnswer } from "../shapes.ts";
import type { Act } from "../core/acts.ts";
import { ask, Failed, inTurn, isOf, sentence } from "../core/ask.ts";
import { leaveStars, onOthers, withStars } from "../core/stars.ts";
import { Line, type State } from "../core/line.ts";
import type { How, Store, Shown } from "../core/store.ts";
import { useWritten, writes } from "./drafts.ts";
import { Mark } from "./icons.tsx";
import { goOn } from "./keeping.ts";
import { pageNow, storeOf, tellLeft, useTelling } from "./stores.ts";

export const BUILD = document.querySelector<HTMLMetaElement>('meta[name="brigade-app"]')?.content ?? "";

export interface Team {
  store: Store;
  line: Line;
  me: MeAnswer;
  /**
   * With what the page shows of the board, where the act puts one in a place there, or with the roadmap item that it moves. Gives the
   * id of what it is about: a new one has one of its own until the server has answered.
   */
  act(act: Act, how?: Pick<How, "draft" | "moved" | "project" | "together" | "view">): string | undefined;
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
  return useSyncExternalStore(store.subscribe, () => (store.isMissing(id) ? null : store.whole(id)));
}

let who: Promise<MeAnswer> | undefined;

/** Whether another tab has found somebody else signed in: nothing of this person's is shown to them, though the page is in sight. */
let another = false;
const anothers = new Set<() => void>();
const isAnother = (is: boolean): void => {
  another = is;
  for (const heard of anothers) heard();
};
export const isAnothers = (): boolean => another;
export const useAnother = (): boolean => useSyncExternalStore((heard) => (anothers.add(heard), () => void anothers.delete(heard)), () => another);
const signedIn = new BroadcastChannel("brigade-signed-in");
/** Looks who is signed in, on a page that is signed out. */
const looks = new Set<() => void>();
// The same person signed in again elsewhere: their other tabs go on by themselves.
signedIn.onmessage = ({ data }: MessageEvent<string>) =>
  void who?.then(({ account }) => {
    // This is newer than what was asked before it.
    nextLook()();
    isAnother(account.id !== data);
    if (!another) for (const look of looks) look();
  }, () => {});
/** This page is of that account from here on, and every request says so. */
const isNow = ({ account }: MeAnswer): void => {
  isOf(account.id);
  isAnother(false);
  tellLeft(writes(account.id));
};

/** Who is signed in, asked once for as long as the page is open. */
export function me(): Promise<MeAnswer> {
  who ??= withStars(() => ask("me", {})).then((me) => {
    isNow(me);
    // Said once, when the page is loaded: tabs that answered each other would never end.
    signedIn.postMessage(me.account.id);
    return me;
  });
  who.catch(() => (who = undefined));
  return who;
}

const nextLook = inTurn();
/** Whether the person who was here is signed in again, and not somebody else, who does not get what they wrote. */
async function isBack(): Promise<boolean> {
  const isNews = nextLook();
  const before = await who?.catch(() => undefined);
  const now = await withStars(() => ask("me", {}), isSame);
  // Somebody may have signed in since this was asked, and a later look have the answer to that. One that never came says nothing.
  if (!isNews()) return false;
  if (before && before.account.id !== now.account.id) {
    isAnother(true);
    return false;
  }
  who = Promise.resolve(now);
  isNow(now);
  return true;
}

/** Whether an answer is of the person whose page this is: in another tab somebody else may have signed in. */
async function isSame(now: MeAnswer): Promise<boolean> {
  const before = await who?.catch(() => undefined);
  return !before || before.account.id === now.account.id;
}

/** The stars of now, whenever somebody comes back to this tab: they may have starred something in another browser. */
function onReturn(): void {
  if (document.visibilityState === "visible") withStars(() => ask("me", {}), isSame).catch(() => {});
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
    Promise.all([me(), line.start(me().then(({ account, teams }) => ({ account: account.id, you: teams.find((team) => team.team_ref === team_ref)?.person_id })))]).then(
      ([me]) => {
        if (left) return;
        localStorage.setItem("brigade-team", team_ref);
        setTeam({ store, line, me, act: (act, how) => store.act(act, { page: pageNow(), ...how }), again });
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
  useEffect(() => {
    document.addEventListener("visibilitychange", onReturn);
    addEventListener("pagehide", leaveStars);
    const off = onOthers(onReturn);
    return () => {
      removeEventListener("pagehide", leaveStars);
      document.removeEventListener("visibilitychange", onReturn);
      off();
    };
  }, []);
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
  // It stays when that one signs out: only the person who wrote here sees it again.
  if (useAnother()) return <p role="alert">Another account is signed in here now. What was written here is shown to the person who wrote it alone.</p>;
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
  const other = useAnother();
  // Signed in again in another tab: this one goes on where it was, with what was written in it.
  useEffect(() => {
    // Somebody else may be here already, and no other tab have said so. It is asked until there is an answer. When that was a while
    // in coming, its person may have signed in again meanwhile, and nothing else says so. A yes at once says nothing new: whoever
    // was removed from the team is signed in as well.
    let timer: ReturnType<typeof setTimeout> | undefined;
    let left = false;
    const asks = (wait: number, isNew: boolean) => {
      clearTimeout(timer);
      isBack().then(
        (is) => {
          // Whoever comes back to a tab is told of twice, by the tab and by the window: the board is read once.
          if (is && isNew && !left) again();
        },
        () => {
          clearTimeout(timer);
          if (!left) timer = setTimeout(asks, wait, Math.min(wait * 2, 60_000), true);
        },
      );
    };
    const look = () => document.visibilityState === "visible" && asks(1000, true);
    asks(1000, false);
    looks.add(look);
    addEventListener("focus", look);
    document.addEventListener("visibilitychange", look);
    return () => {
      left = true;
      clearTimeout(timer);
      looks.delete(look);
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
      {other && <Kept />}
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

/** The board: one that is read anew has nothing for a moment, or an item that an act answered, and until it is there the last one is. */
export function useLastShown(): Shown {
  const { store } = useTeam();
  const now = useShown();
  const last = useRef(now);
  if (store.position >= 0) last.current = now;
  return last.current;
}
