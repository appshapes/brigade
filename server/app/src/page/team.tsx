// The team whose board is open, and what every part of the page shares.

import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import type { ItemWhole, MeAnswer } from "../shapes.ts";
import type { Act } from "../core/acts.ts";
import { ask, Failed, inTurn, isNotLetIn, isOf, LOADS, sentence } from "../core/ask.ts";
import { isSureAgain } from "../core/called.ts";
import { isAnyKept } from "../core/kept.ts";
import { leaveStars, onOthers, withStars } from "../core/stars.ts";
import { Line, type State } from "../core/line.ts";
import { askMe, goWithout, isAnyMissing } from "../core/pictures.ts";
import type { How, Store, Shown } from "../core/store.ts";
import { anotherIsHere, notThere, removed, signedOut } from "../door/wrong.ts";
import type { Deed } from "../core/several.ts";
import { isOnlyHere, writes } from "./drafts.ts";

import { goesOn, pageNow, storeOf, useTelling } from "./stores.ts";
import { DidNotCome, signOut, Wrong } from "./wrong.tsx";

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
  /** Does one thing to several work items. */
  actOnAll(deed: Deed, ids: string[]): void;
  answerAll(...given: Parameters<Store["answerAll"]>): void;
  /** Reads the board again from the beginning, as after a time signed out. */
  again(): void;
  /** The server refused what only its owner may do, or whoever is let in: asks who they are here now, and reads the board again. */
  refused(error: Failed): void;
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
const isAnotherNow = (is: boolean): void => {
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
    isAnotherNow(account.id !== data);
    if (!another) for (const look of looks) look();
  }, () => {});
/** This page is of that account from here on, and every request says so. */
const isNow = ({ account }: MeAnswer): void => {
  isOf(account.id);
  isAnotherNow(false);
  writes(account.id);
};

/** Who is signed in, asked once for as long as the page is open: with the picture of the team that opens, for which its board waits. */
export function me(team_ref?: string): Promise<MeAnswer> {
  who ??= withStars(() => askMe(team_ref, AbortSignal.timeout(LOADS))).then((me) => {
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
  const now = await withStars(() => askMe(), isSame);
  // Somebody may have signed in since this was asked, and a later look have the answer to that. One that never came says nothing.
  if (!isNews()) return false;
  if (before && before.account.id !== now.account.id) {
    isAnotherNow(true);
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

/** The stars, the pictures and the features in trial of now, whenever somebody comes back to this tab: they may have starred something in another browser. */
export function looksAgain(): void {
  if (document.visibilityState === "visible") withStars(() => askMe(undefined, AbortSignal.timeout(LOADS)), isSame).catch(goWithout);
}

/**
 * Whether what somebody pressed was refused because they are no owner any more, which their page did not know. It is said over the page
 * then, because the part that they pressed in goes.
 */
export function wasAnOwners(team_ref: string, error: unknown): boolean {
  if (!(error instanceof Failed) || error.reason !== "not_owner") return false;
  storeOf(team_ref).say(sentence(error), false, true);
  looksAgain();
  return true;
}

export function Open({ team_ref, children }: { team_ref: string; children: ReactNode }) {
  const [team, setTeam] = useState<Team>();
  const [failed, setFailed] = useState<unknown>();
  const [times, setTimes] = useState(0);
  const again = useCallback(() => setTimes((times) => times + 1), []);
  const refused = useCallback((error: Failed) => {
    // What `me` said before is what let them press it.
    void isBack().catch(() => false).then(() => {
      if (error.reason === "not_owner") storeOf(team_ref).say(sentence(error), false, true);
      again();
    });
  }, [team_ref, again]);
  useEffect(() => {
    const store = storeOf(team_ref);
    const line = new Line(store, BUILD);
    let left = false;
    isSureAgain();
    setTeam(undefined);
    setFailed(undefined);
    // Both at once: the board does not wait for who is reading it.
    Promise.all([me(team_ref), line.start(me().then(({ account, teams }) => ({ account: account.id, you: teams.find((team) => team.team_ref === team_ref)?.person_id })))]).then(
      ([me]) => {
        if (left) return;
        try {
          localStorage.setItem(LAST_TEAM, team_ref);
        } catch {
          // A full or a forbidden store: the board opens all the same.
        }
        setTeam({ store, line, me, act: (act, how) => store.act(act, { page: pageNow(), ...how }), actOnAll: (deed, ids) => store.actOnAll(deed, ids, pageNow()), answerAll: (acts, done) => store.answerAll(acts, done, pageNow()), again, refused });
        goesOn(store);
        // The other teams' pictures stand in the list of teams alone, and nothing waited for them.
        if (isAnyMissing()) looksAgain();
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
  }, [team_ref, times, again, refused]);
  useEffect(() => {
    document.addEventListener("visibilitychange", looksAgain);
    addEventListener("pagehide", leaveStars);
    const off = onOthers(looksAgain);
    return () => {
      removeEventListener("pagehide", leaveStars);
      document.removeEventListener("visibilitychange", looksAgain);
      off();
    };
  }, []);
  if (failed) return <Trouble error={failed} again={again} team_ref={team_ref} />;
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
export function Trouble({ error, again, team_ref }: { error: unknown; again: () => void; team_ref?: string }) {
  if (error instanceof Failed && error.code === "unauthenticated") return isKnownHere() ? <SignedOut again={again} /> : <FirstVisit />;
  if (isNotLetIn(error) && team_ref) return <NotLetIn refused={error} team_ref={team_ref} again={again} />;
  return <DidNotCome error={error} again={again} team_ref={team_ref} />;
}

/**
 * Whoever is signed in and is not let in to this team. They were in it, and are told so by its name, or the address is nothing to them:
 * the server says no more. `refused`: the board was asked for just now, and this was the answer.
 */
export function NotLetIn({ refused, team_ref, again }: { refused?: Failed; team_ref: string; again: () => void }) {
  const [now, setNow] = useState<{ me: MeAnswer; address: MeAnswer["account"]; isIn: boolean }>();
  const [error, setError] = useState<unknown>();
  const isAnother = useAnother();
  useEffect(() => {
    let left = false;
    const look = async (isFirst = false) => {
      const before = await who?.catch(() => undefined);
      const me = await ask("me", {});
      if (left) return;
      if (before && before.account.id !== me.account.id) return isAnotherNow(true);
      const isIn = me.teams.some((team) => team.team_ref === team_ref);
      // Refused and let in at once is no reason to ask on and on.
      if (isIn && !(refused && isFirst)) return again();
      // The server keeps nothing of somebody whom every team let go, and this page may know them still.
      setNow({ me, address: before?.account ?? me.account, isIn });
    };
    look(true).catch((error) => !left && setError(error));
    // Somebody may let them in again meanwhile.
    const back = () => void (document.visibilityState === "visible" && look().catch(() => {}));
    addEventListener("focus", back);
    return () => {
      left = true;
      removeEventListener("focus", back);
    };
  }, [refused, team_ref, again]);
  if (isAnother) return <SignedOut again={again} />;
  if (now?.isIn) return <DidNotCome error={refused} again={again} team_ref={team_ref} />;
  if (now) {
    const team = now.me.left?.find((team) => team.team_ref === team_ref);
    if (!team) return <Wrong is="not there" page={notThere} />;
    const [first] = now.me.teams;
    return <Wrong is={`removed ${team.team_name}`} page={(mine) => removed(team.team_name, now.address.address || now.address.name, first ? [`To ${first.team_name}`, () => location.assign(`/app/${first.team_ref}/home`)] : ["Sign out", signOut], mine)} />;
  }
  if (error) return <Trouble error={error} again={again} />;
  return <main className="instead" aria-busy="true" />;
}

/** Where the browser keeps which team was open last. */
export const LAST_TEAM = "brigade-team";

/** Whether anything in this browser, or on this page when the browser stores nothing more, says that somebody had a board open or wrote something. */
const isKnownHere = (): boolean => localStorage.getItem(LAST_TEAM) !== null || isAnyKept() || isOnlyHere();

/** Nobody has been signed in here, so nobody is signed out: the page that lets somebody in says what a new person needs (work item 722). */
function FirstVisit() {
  useEffect(() => location.replace(signInHere()), []);
  return <Opening />;
}

/** The sign-in that comes back to this page. */
const signInHere = (): string => `/app/sign-in?back=${encodeURIComponent(location.pathname + location.search)}`;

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
  if (other) return <Wrong is="another" page={anotherIsHere} isAnothers />;
  return <Wrong is={`signed out ${holds}`} page={(mine) => signedOut({ href: signInHere(), isNewTab: holds }, mine)} />;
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
