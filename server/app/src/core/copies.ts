// The work items here that somebody copied from a space of Jira by a script before the space came (work item 836), in the designer's words.
// The server says numbers and titles; the sentences are made here.

import type { BoardFollowed, CopiesHere, CopiesWaiting, LookAnswers, UnclearCopy } from "../shapes.ts";
import { count, quoted, type Said } from "./look.ts";

/** What becomes of the copies once the space is here, each only where there is something to say. `releasesAre`: what comes as releases, if anything does. */
export function copiesSaid(of: CopiesHere, releasesAre: "epics" | "versions" | undefined): Said[] {
  const { tied, first, tagged, notes, done, dropped, opened, roadmap, others } = of;
  const said: Said[] = [];
  const all = (what: string, then: string) => said.push({ what, then });
  const says = (isOne: boolean, one: [string, string], more: [string, string]) => all(...(isOne ? one : more));
  if (tied > 0) {
    const last = "A copy without the key there is not recognised, and its work item comes as a new one.";
    says(tied === 1, ["One work item here is a copy from this space.", `It has its key at the front of its title: ${quoted(first)}. Once you bring the space it follows Jira, and does not come twice. ${last}`], [`${count(tied)} work items here are copies from this space.`, `Each has its key at the front of its title, as in ${quoted(first)}. Once you bring the space they follow Jira, and none comes twice. ${last}`]);
    all("Jira’s words take the place of yours:", `title, text, list and person are then as they are in Jira. ${tied === 1 ? "If it was made without its text, the text comes too. The title and the text from before stay in its history." : "Where a copy was made without its text, the text comes too. The title and the text from before stay in the history of each."}`);
    all("What stays:", `the comments, the tags, the place under a roadmap item, and the number. Jira’s tags are added to yours${tagged ? ", and only the tag “jira” goes" : ""}. ${tied === 1 ? "It" : "Each"} is called by its key then, and its number goes on finding it.`);
  }
  if (notes > 0) says(notes === 1, ["One comment from Jira", "is on them already, and does not come again."], [`${count(notes)} comments from Jira`, "are on them already, and do not come again."]);
  const ends = done + dropped;
  if (ends > 0) {
    const as = (n: number) => (n === 1 ? "one" : count(n));
    const how = done > 0 && dropped > 0 ? `: ${as(done)} as done and ${as(dropped)} as dropped` : `, as ${done > 0 ? "done" : "dropped"}`;
    says(ends === 1, ["One of them was finished in Jira,", `and ends here at once${how}. Only its title becomes Jira’s, and its text stays as it is here.`], [`${count(ends)} of them were finished in Jira,`, `and end here at once${how}. Only their titles become Jira’s, and their texts stay as they are here.`]);
  }
  if (opened > 0) says(opened === 1, ["One of them has ended here,", "but goes on in Jira. It is open again then."], [`${count(opened)} of them have ended here,`, "but go on in Jira. They are open again then."]);
  if (roadmap > 0) {
    const themselves = releasesAre === "epics" ? " The epics themselves come as releases." : "";
    says(roadmap === 1, ["One roadmap item was made from an epic.", `It stays as it is, and your team can end it.${themselves}`], [`${count(roadmap)} roadmap items were made from epics.`, `They stay as they are, and your team can end them.${themselves}`]);
  }
  if (others > 0) {
    const more = tied > 0 ? " more" : "";
    says(others === 1, [`One${more} copy`, "has no work item that can come. It stays as it is here, and does not follow Jira."], [`${count(others)}${more} copies`, "have no work item that can come. They stay as they are here, and do not follow Jira."]);
  }
  return said;
}

/** What is said over the copies with another title. `isHere`: the space came already. */
export function differSaid(n: number, isHere: boolean): Said {
  return n === 1
    ? { what: "One copy has another title than in Jira.", then: "Tick it if it is the same work: it follows Jira too, and the title there takes the place of yours. If not, nothing changes here, and its work item stays in Jira." }
    : { what: `${count(n)} copies have another title than in Jira.`, then: `Tick those that are the same work: they follow Jira too, and the titles there take the place of yours. ${isHere ? "For the others nothing changes." : "For the others nothing changes here, and their work items stay in Jira."}` };
}
export const severalSaid = (n: number): Said =>
  n === 1 ? { what: "One work item has more than one copy here,", then: "and we cannot tell which one is its own. It stays in Jira, because as a new one it would be here twice." }
    : { what: `${count(n)} work items have more than one copy here,`, then: "and we cannot tell which one is theirs. They stay in Jira, because as new ones they would be here twice." };
export const SETTLE = "End the copies that you do not need, or take the key off the front of their titles. Then look again.";
/** What stands behind the numbers of the copies of one work item. */
export const allHave = (n: number): string => `here ${n === 2 ? "both" : "all"} have this key.`;

/** What is said of those that are clear since. */
export function clearSaid(n: number, isYours: boolean): Said {
  const [it, follows] = n === 1 ? ["it", "follows"] : ["they", "follow"];
  return { what: n === 1 ? "One work item is clear now." : `${count(n)} work items are clear now.`, then: isYours ? `Look again, and ${it} ${follows} Jira.` : `${n === 1 ? "It" : "They"} ${follows} Jira once an owner looks again.` };
}
/** Why an owner can settle nothing now, or nothing where they can. */
export const noneNow = (board: Pick<BoardFollowed, "paused" | "cut" | "held">): string | undefined =>
  board.paused ? "The space is paused. Once it goes on, you can settle this here."
    : board.cut || board.held === "gone" ? "Brigade cannot open the space now. Once you have brought it back, you can settle this here." : undefined;
/** What came of a press in a space that is here. */
export const followNow = (n: number): string => (n === 0 ? "Nothing is clear yet, so nothing has changed." : n === 1 ? "One more follows Jira now." : `${count(n)} more follow Jira now.`);

/** The row for them among what did not come, or none. */
export function copiesRow({ differ = [], several = [], clear = 0 }: CopiesWaiting = {}): { title: string; says: string } | undefined {
  const n = differ.length + several.length;
  const of = (n: number) => (n === 1 ? "1 work item" : `${count(n)} work items`);
  if (n > 0) return { title: `${of(n)} whose copy here is not clear`, says: n === 1 ? "It stays in Jira, because as a new one it would be here twice." : "They stay in Jira, because as new ones they would be here twice." };
  if (clear > 0) return { title: `${of(clear)} whose copy here is clear now`, says: clear === 1 ? "It follows Jira once an owner looks again." : "They follow Jira once an owner looks again." };
  return undefined;
}

/** How many work items of a space were copies here before, on its page; and once it came, where they follow since then. */
export function wereCopies({ space }: { space?: BoardFollowed["space"] | undefined }, isNews = false): string {
  const n = space?.copied ?? 0;
  if (n === 0) return "";
  return n === 1 ? ` One of them was a copy here before${isNews ? ", and follows Jira now" : ""}.` : ` ${count(n)} of them were copies here before${isNews ? ", and follow Jira now" : ""}.`;
}

const nameOf = ({ here }: UnclearCopy): string => here[0]!.title;
/** What is sent of those that are ticked. */
export const ticked = (all: readonly UnclearCopy[]): Record<string, string> => Object.fromEntries(all.filter(({ same }) => same).map((one) => [one.id, nameOf(one)]));
/** Whether the word of before is still about that copy. */
export const isTicked = (same: LookAnswers["same"], one: UnclearCopy): boolean => same?.[one.id] === nameOf(one);
/** The ticks after one of them was pressed, or all. */
export function sameThen(was: LookAnswers, all: readonly UnclearCopy[], which: string | "all" | "none"): LookAnswers {
  const is = (one: UnclearCopy) => (which === "all" || which === "none" ? which === "all" : isTicked(was.same, one) !== (one.id === which));
  return { ...was, same: ticked(all.map((one) => ({ ...one, same: is(one) }))) };
}
/** The numbers of several, as in "214, 230 and 231", with something around each. */
export const between = (n: number, at: number): string => (at === 0 ? "" : at === n - 1 ? " and " : ", ");
