// Who owns each team for whoever looks: whether they do, and what they are told of the owners (work item 773). It comes with `me`, and changes while a page is
// open: an owner makes others, and any of them can take it away again.

import type { MeAnswer, OwnerTold } from "../shapes.ts";

type OfTeam = Pick<MeAnswer["teams"][number], "team_ref" | "owners_told"> & { owner?: boolean };

/** Where the owners are on the page People: the end of its address. */
export const OWNERS = "owners";

const NONE: readonly OwnerTold[] = [];
const its = new Map<string, { owner: boolean; told: readonly OwnerTold[] }>();
const listeners = new Set<() => void>();
const tells = (): void => {
  for (const listener of listeners) listener();
};
/** How often something was heard here: an answer that was asked for before that says what was so before. */
let moves = 0;
export const ownerMoves = (): number => moves;

export const onOwners = (listener: () => void): (() => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

/** Whether whoever looks is an owner of the team, as the server said last. */
export const isOwner = (team_ref: string): boolean => its.get(team_ref)?.owner ?? false;
/** What they were told of the owners and have not opened, the first of it first. */
export const toldOfOwners = (team_ref: string): readonly OwnerTold[] => its.get(team_ref)?.told ?? NONE;

const isSame = (one: readonly OwnerTold[], other: readonly OwnerTold[]): boolean => JSON.stringify(one) === JSON.stringify(other);

/** Takes from an answer whose each team is. */
export function readOwners(teams: OfTeam[]): void {
  const had = new Map(its);
  its.clear();
  for (const { team_ref, owner = false, owners_told: told = NONE } of teams) {
    const was = had.get(team_ref)?.told;
    // The same is the same thing: whoever draws it draws nothing anew.
    its.set(team_ref, { owner, told: was && isSame(was, told) ? was : told });
  }
  tells();
}

/** Another answer said whether they are one: what only an owner has is there, or is gone, at once. Whether that is news. */
export function heardOwner(team_ref: string, owner: boolean): boolean {
  const { owner: was, told } = its.get(team_ref) ?? { owner: false, told: NONE };
  if (was === owner) return false;
  moves++;
  its.set(team_ref, { owner, told });
  tells();
  return true;
}

/** What is left of what they were told, once they have opened it. */
export function heardOfOwners(team_ref: string, told: readonly OwnerTold[]): void {
  moves++;
  its.set(team_ref, { owner: isOwner(team_ref), told });
  tells();
}
