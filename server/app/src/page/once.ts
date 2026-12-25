// Whether one of the things that are said once was put away, and what counts towards saying it.

import { useCallback, useSyncExternalStore } from "react";
import { away, count, type Quick } from "../core/once.ts";
import type { Once } from "../shapes.ts";
import { useTeam } from "./team.tsx";

/** Whether this is somewhere with keys to press and a pointer to point with. A phone has neither. */
const hasKeys = (): boolean => matchMedia("(hover: hover) and (pointer: fine) and (min-width: 761px)").matches;
/** A quick way that is one with keys is said where there are any. */
export const isFor = (what: Quick): boolean => what === "stars" || hasKeys();

/** Whether it was put away, and what puts it away. */
export function useOnce(what: Once): [isAway: boolean, put: () => void] {
  const { store } = useTeam();
  const isAway = useSyncExternalStore(away.subscribe, () => away.has(store.team_ref, what));
  return [isAway, () => away.put(store.team_ref, what)];
}

/** Counts that somebody went the long way. What was put away, or cannot be said here, takes no day from the others. */
export function useLongWay(): (what: Quick, of?: string) => void {
  const { me, store } = useTeam();
  return useCallback((what, of) => {
    if (!away.has(store.team_ref, what) && isFor(what)) count(me.account.id, what, of);
  }, [me, store]);
}
